import type { Policy } from '../domain/policy'

export type { Policy }

export const DEFAULT_POLICY: Policy = Object.freeze({
  maxTelemetryBytes: 4_500_000,
  maxSamples: 54_000,
  sampleRateHz: 60,
  maxSampleGapMs: 500,
  sampleCountToleranceRatio: 0.05,
  minLapTimeMs: 10_000,
  maxLapTimeMs: 1_800_000,
  timerToleranceMs: 100,
  spanSlackMs: 2_000,
  closureRadiusM: 75,
  distanceToleranceRatio: 0.05,
  minTrackDistanceM: 500,
  maxTrackDistanceM: 30_000,
  draftTtlHours: 24,
})
