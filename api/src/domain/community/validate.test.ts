import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { DEFAULT_POLICY } from '../../config/limits'
import { checkTelemetry } from './validate'

const fixture = new Uint8Array(readFileSync('test/fixtures/suzuka.gt7lap'))
const START_TICK = 92_341_166_266_699
const END_TICK = 92_437_097_348_309
const LAP_TIME = 95_842

function copy(): Uint8Array {
  return fixture.slice()
}

function sampleOffset(index: number): number {
  return 32 + index * 76
}

function check(bytes: Uint8Array, overrides: Partial<{ startTickNanos: number; endTickNanos: number; lapTimeMs: number }> = {}) {
  return checkTelemetry(
    bytes,
    {
      startTickNanos: START_TICK,
      endTickNanos: END_TICK,
      lapTimeMs: LAP_TIME,
      ...overrides,
    },
    DEFAULT_POLICY,
  )
}

function reasonOf(result: ReturnType<typeof check>): string | undefined {
  return result.ok && result.value.verdict.status === 'flagged' ? result.value.verdict.reason : undefined
}

describe('checkTelemetry', () => {
  it('accepts a real lap and trims the lead-in', () => {
    const result = check(fixture)
    if (!result.ok) throw new Error(JSON.stringify(result.error))

    expect(result.value.verdict.status).toBe('ok')
    expect(result.value.facts.spanMs).toBe(95_931)
    expect(result.value.facts.sampleCount).toBeGreaterThan(5_700)
    expect(result.value.facts.sampleCount).toBeLessThan(5_760)

    const view = new DataView(result.value.normalised.buffer)
    expect(view.getUint32(8, true)).toBe(result.value.facts.sampleCount)
    expect(view.getBigInt64(16, true)).toBe(0n)
    expect(view.getBigInt64(24, true)).toBe(95_931_081_610n)
    expect(result.value.normalised.byteLength).toBe(32 + result.value.facts.sampleCount * 76)
  })

  it('refuses bytes that are not telemetry', () => {
    const magic = copy()
    magic[0] = 0x58
    expect(check(magic)).toEqual({ ok: false, error: { code: 'bad_telemetry', reason: 'bad_magic' } })

    const version = copy()
    new DataView(version.buffer).setUint16(4, 3, true)
    expect(check(version)).toEqual({ ok: false, error: { code: 'bad_telemetry', reason: 'bad_version' } })

    const rate = copy()
    new DataView(rate.buffer).setUint16(12, 59, true)
    expect(check(rate)).toEqual({ ok: false, error: { code: 'bad_telemetry', reason: 'bad_version' } })

    expect(check(fixture.subarray(0, 1_000))).toEqual({
      ok: false,
      error: { code: 'bad_telemetry', reason: 'bad_length' },
    })
  })

  it('refuses a file over the size ceiling before reading it', () => {
    const huge = new Uint8Array(DEFAULT_POLICY.maxTelemetryBytes + 1)
    expect(check(huge)).toEqual({ ok: false, error: { code: 'bad_telemetry', reason: 'too_large' } })
  })

  it('flags a sample count that does not match the span', () => {
    // Claim a lap twice as long; the file still has 5,700 samples.
    const result = check(fixture, { endTickNanos: START_TICK + 190_000_000_000, lapTimeMs: 188_000 })
    expect(reasonOf(result)).toBe('timer_mismatch')
  })

  it('flags a gap in the stream', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    const offset = sampleOffset(500)
    view.setBigInt64(offset, view.getBigInt64(offset, true) + 1_000_000_000n, true)
    expect(reasonOf(check(bytes))).toBe('timer_stalled')
  })

  it('flags a lap timer that disagrees with the reported time', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    for (let index = 0; index < 5_867; index += 1) {
      const offset = sampleOffset(index)
      const ms = (Number(view.getBigInt64(offset, true)) - START_TICK) / 1e6
      view.setInt32(offset + 72, Math.max(0, Math.min(90_000, Math.floor(ms))), true)
    }
    expect(reasonOf(check(bytes))).toBe('timer_mismatch')
  })

  it('accepts a timer that ends on the reported time', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    for (let index = 0; index < 5_867; index += 1) {
      const offset = sampleOffset(index)
      const ms = (Number(view.getBigInt64(offset, true)) - START_TICK) / 1e6
      view.setInt32(offset + 72, Math.max(0, Math.min(LAP_TIME, Math.floor(ms))), true)
    }
    expect(reasonOf(check(bytes))).toBeUndefined()
  })

  it('flags a timer that goes backwards', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    view.setInt32(sampleOffset(500) + 72, 1_000, true)
    view.setInt32(sampleOffset(501) + 72, 900, true)
    expect(reasonOf(check(bytes))).toBe('timer_stalled')
  })

  it('flags speeds that do not match the path', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    for (let index = 0; index < 5_867; index += 1) {
      const offset = sampleOffset(index)
      view.setFloat32(offset + 8, view.getFloat32(offset + 8, true) * 1.5, true)
    }
    expect(reasonOf(check(bytes))).toBe('speed_distance_mismatch')
  })

  it('flags a lap that does not return to its start', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    const offset = sampleOffset(5_866)
    view.setFloat32(offset + 19, view.getFloat32(offset + 19, true) + 150, true)
    expect(reasonOf(check(bytes))).toBe('path_not_closed')
  })

  it('flags an implausibly short path', () => {
    const bytes = copy()
    const view = new DataView(bytes.buffer)
    for (let index = 0; index < 5_867; index += 1) {
      const offset = sampleOffset(index)
      for (const field of [8, 19, 23, 27]) {
        view.setFloat32(offset + field, view.getFloat32(offset + field, true) * 0.01, true)
      }
    }
    expect(reasonOf(check(bytes))).toBe('distance_implausible')
  })

  it('falls back to the file times when the client sends no ticks', () => {
    const result = check(fixture, { startTickNanos: 0, endTickNanos: 0 })
    if (!result.ok) throw new Error(JSON.stringify(result.error))
    // The stored lead-in makes the header span a little longer than the lap.
    expect(result.value.facts.spanMs).toBe(97_915)
    expect(result.value.verdict.status).toBe('flagged')
  })
})
