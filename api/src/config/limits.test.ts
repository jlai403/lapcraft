import { describe, expect, it } from 'vitest'
import { DEFAULT_POLICY } from './limits'

describe('DEFAULT_POLICY', () => {
  it('is frozen', () => {
    expect(Object.isFrozen(DEFAULT_POLICY)).toBe(true)
  })

  it('leaves room for the largest file the app can produce', () => {
    const header = 32
    const widestSample = 79
    expect(header + DEFAULT_POLICY.maxSamples * widestSample).toBeLessThanOrEqual(DEFAULT_POLICY.maxTelemetryBytes)
  })

  it('keeps its windows in order', () => {
    expect(DEFAULT_POLICY.sampleCountToleranceRatio).toBeGreaterThan(0)
    expect(DEFAULT_POLICY.sampleCountToleranceRatio).toBeLessThan(1)
    expect(DEFAULT_POLICY.minLapTimeMs).toBeLessThan(DEFAULT_POLICY.maxLapTimeMs)
    expect(DEFAULT_POLICY.minTrackDistanceM).toBeLessThan(DEFAULT_POLICY.maxTrackDistanceM)
    expect(DEFAULT_POLICY.distanceToleranceRatio).toBeGreaterThan(0)
    expect(DEFAULT_POLICY.distanceToleranceRatio).toBeLessThan(1)
  })

  it('matches the app capture rate and lap ceiling', () => {
    expect(DEFAULT_POLICY.sampleRateHz).toBe(60)
    // 15 minutes at 60 Hz is the buffer's ceiling, and 30 minutes the lap detector's.
    expect(DEFAULT_POLICY.maxSamples / DEFAULT_POLICY.sampleRateHz).toBe(15 * 60)
    expect(DEFAULT_POLICY.maxLapTimeMs).toBe(30 * 60 * 1000)
  })
})
