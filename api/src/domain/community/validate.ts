import type { Policy } from '../policy'
import { err, ok, type Result } from '../core/result'
import type { Refusal, TelemetryRefusal } from '../refusal'
import type { CheckVerdict } from './values'

const HEADER = 32
const SIZE_V1 = 79
const SIZE_V2 = 76
const V1 = 1
const V2 = 2

type RawSample = {
  /** Nanoseconds from the header's absolute clock. */
  timeNanos: number
  offset: number
  speed: number
  x: number
  y: number
  z: number
  /** `currentLapTimeMs`. Zero throughout when the capture did not record it. */
  timer: number
}

type Parsed = {
  rateHz: number
  sampleSize: number
  samples: RawSample[]
}

export type TelemetryFacts = {
  sampleCount: number
  spanMs: number
  rateHz: number
}

export type CheckedTelemetry = {
  /** Samples trimmed to the lap and shifted so the first one starts at zero. */
  normalised: Uint8Array
  facts: TelemetryFacts
  verdict: CheckVerdict
}

export type CheckInput = {
  /** Both zero when the client has no boundary ticks; the file's own times are used then. */
  startTickNanos: number
  endTickNanos: number
  lapTimeMs: number
}

function bad(reason: TelemetryRefusal): Result<never, Refusal> {
  return err({ code: 'bad_telemetry', reason })
}

function parse(bytes: Uint8Array, policy: Policy): Result<Parsed, Refusal> {
  if (bytes.byteLength > policy.maxTelemetryBytes) return bad('too_large')
  if (bytes.byteLength < HEADER) return bad('bad_length')

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  if (!(bytes[0] === 0x47 && bytes[1] === 0x37 && bytes[2] === 0x4c && bytes[3] === 0x50)) {
    return bad('bad_magic')
  }

  const version = view.getUint16(4, true)
  if (version !== V1 && version !== V2) return bad('bad_version')
  if (view.getUint16(6, true) !== HEADER) return bad('bad_length')

  const count = view.getUint32(8, true)
  const sampleSize = version === V2 ? SIZE_V2 : SIZE_V1
  if (count > policy.maxSamples) return bad('too_large')
  if (bytes.byteLength !== HEADER + count * sampleSize) return bad('bad_length')

  const rateHz = view.getUint16(12, true)
  if (rateHz !== policy.sampleRateHz) return bad('bad_version')

  const timerOffset = version === V2 ? 72 : 75
  const samples: RawSample[] = new Array(count)
  for (let index = 0; index < count; index += 1) {
    const offset = HEADER + index * sampleSize
    samples[index] = {
      timeNanos: Number(view.getBigInt64(offset, true)),
      offset,
      speed: view.getFloat32(offset + 8, true),
      x: view.getFloat32(offset + 19, true),
      y: view.getFloat32(offset + 23, true),
      z: view.getFloat32(offset + 27, true),
      timer: view.getInt32(offset + timerOffset, true),
    }
  }

  return ok({ rateHz, sampleSize, samples })
}

/**
 * Checks the bytes the client claims are one lap. Structure failures refuse the upload;
 * a lap that parses but does not add up still stores and carries a flagged verdict.
 */
export function checkTelemetry(bytes: Uint8Array, input: CheckInput, policy: Policy): Result<CheckedTelemetry, Refusal> {
  const parsed = parse(bytes, policy)
  if (!parsed.ok) return parsed
  const { samples, sampleSize, rateHz } = parsed.value
  if (samples.length < 2) return bad('bad_length')

  const first = samples[0]!
  const last = samples[samples.length - 1]!
  const hasTicks = input.endTickNanos > input.startTickNanos
  const startNanos = hasTicks ? input.startTickNanos : first.timeNanos
  const spanMs = hasTicks ? (input.endTickNanos - input.startTickNanos) / 1e6 : (last.timeNanos - first.timeNanos) / 1e6

  if (!Number.isFinite(spanMs) || spanMs < policy.minLapTimeMs) return bad('bad_length')
  if (spanMs > policy.maxLapTimeMs + policy.spanSlackMs) return bad('too_large')

  // Keep only samples inside the lap. The app stores a two second lead-in, so this
  // drops the pre-roll and any trailing sample past the line.
  const kept = samples.filter((sample) => {
    const offsetMs = (sample.timeNanos - startNanos) / 1e6
    return offsetMs >= 0 && offsetMs <= spanMs + 1
  })
  if (kept.length < 2) return bad('bad_length')

  const normalised = normalise(bytes, kept, sampleSize, startNanos, spanMs)
  const facts = { sampleCount: kept.length, spanMs: Math.round(spanMs), rateHz }

  const spanMismatch = spanMs < input.lapTimeMs - 50 || spanMs > input.lapTimeMs + policy.spanSlackMs
  const verdict = spanMismatch
    ? {
        status: 'flagged' as const,
        reason: 'timer_mismatch' as const,
        detail: 'The lap span does not match the reported lap time.',
      }
    : verdictFor(kept, spanMs, input.lapTimeMs, policy)

  return ok({ normalised, facts, verdict })
}

function normalise(
  bytes: Uint8Array,
  kept: RawSample[],
  sampleSize: number,
  startNanos: number,
  spanMs: number,
): Uint8Array {
  const out = new Uint8Array(HEADER + kept.length * sampleSize)
  out.set(bytes.subarray(0, HEADER), 0)
  const view = new DataView(out.buffer)
  view.setUint32(8, kept.length, true)
  view.setBigInt64(16, 0n, true)
  view.setBigInt64(24, BigInt(Math.round(spanMs * 1e6)), true)

  let write = HEADER
  for (const sample of kept) {
    out.set(bytes.subarray(sample.offset, sample.offset + sampleSize), write)
    view.setBigInt64(write, BigInt(Math.round(sample.timeNanos - startNanos)), true)
    write += sampleSize
  }
  return out
}

function verdictFor(samples: RawSample[], spanMs: number, lapTimeMs: number, policy: Policy): CheckVerdict {
  const expected = (spanMs / 1000) * policy.sampleRateHz
  if (Math.abs(samples.length - expected) / expected > policy.sampleCountToleranceRatio) {
    return { status: 'flagged', reason: 'timer_mismatch', detail: 'The sample count does not match the lap span.' }
  }

  let speedIntegral = 0
  let pathIntegral = 0
  let maxGap = 0
  let maxTimer = 0
  let previousTimer = 0
  let resetSeen = false

  for (let index = 0; index < samples.length; index += 1) {
    const sample = samples[index]!
    if (index > 0) {
      const before = samples[index - 1]!
      const dt = (sample.timeNanos - before.timeNanos) / 1e6
      if (dt <= 0) return { status: 'flagged', reason: 'timer_stalled', detail: 'Sample times are not increasing.' }
      if (dt > maxGap) maxGap = dt
      pathIntegral += Math.hypot(sample.x - before.x, sample.y - before.y, sample.z - before.z)
      speedIntegral += ((sample.speed + before.speed) / 2) * (dt / 1000)
    }

    if (sample.timer > 0) {
      if (resetSeen) {
        return { status: 'flagged', reason: 'timer_stalled', detail: 'The lap timer started again after the line.' }
      }
      if (sample.timer < previousTimer) {
        return { status: 'flagged', reason: 'timer_stalled', detail: 'The lap timer went backwards.' }
      }
      previousTimer = sample.timer
      if (sample.timer > maxTimer) maxTimer = sample.timer
    } else if (maxTimer > 0) {
      resetSeen = true
    }
  }

  if (maxGap > policy.maxSampleGapMs) {
    return { status: 'flagged', reason: 'timer_stalled', detail: 'Telemetry has a gap longer than half a second.' }
  }

  if (maxTimer > 0 && Math.abs(maxTimer - lapTimeMs) > policy.timerToleranceMs) {
    return {
      status: 'flagged',
      reason: 'timer_mismatch',
      detail: `The lap timer ends ${Math.abs(maxTimer - lapTimeMs)} ms away from the reported time.`,
    }
  }

  if (speedIntegral <= 1 || Math.abs(pathIntegral - speedIntegral) / speedIntegral > policy.distanceToleranceRatio) {
    return {
      status: 'flagged',
      reason: 'speed_distance_mismatch',
      detail: 'The driven path and the speed trace disagree.',
    }
  }

  const first = samples[0]!
  const last = samples[samples.length - 1]!
  if (Math.hypot(last.x - first.x, last.y - first.y, last.z - first.z) > policy.closureRadiusM) {
    return { status: 'flagged', reason: 'path_not_closed', detail: 'The lap does not return to its start.' }
  }

  if (pathIntegral < policy.minTrackDistanceM || pathIntegral > policy.maxTrackDistanceM) {
    return {
      status: 'flagged',
      reason: 'distance_implausible',
      detail: `The path is ${Math.round(pathIntegral)} m, outside the plausible range.`,
    }
  }

  return { status: 'ok' }
}
