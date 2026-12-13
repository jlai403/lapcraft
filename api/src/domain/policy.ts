/**
 * Thresholds for telemetry validation and publication. The type is domain; the
 * values live in `config/limits.ts` and are injected, so tests can move one number.
 */
export type Policy = {
  /** 54,000 samples at 79 bytes plus the header, rounded up. */
  maxTelemetryBytes: number
  maxSamples: number
  sampleRateHz: number
  /** A longer gap between samples means the stream stalled. Real captures show ~130 ms bursts. */
  maxSampleGapMs: number
  /** Allowed relative difference between the sample count and the span at the declared rate. */
  sampleCountToleranceRatio: number
  minLapTimeMs: number
  maxLapTimeMs: number
  /** The final `currentLapTimeMs` must land this close to `lapTimeMs`. */
  timerToleranceMs: number
  /** Real elapsed span may exceed the reported lap time by this much. */
  spanSlackMs: number
  /** First and last position must be this close for the loop to be closed. */
  closureRadiusM: number
  /** Allowed relative difference between the speed integral and the path length. */
  distanceToleranceRatio: number
  minTrackDistanceM: number
  maxTrackDistanceM: number
  draftTtlHours: number
  /** A published clip is the driver's own replay, so the ceiling is generous. */
  maxClipBytes: number
  /** Everything one account may store as clips, across every published lap. */
  maxAccountClipBytes: number
  /** R2 multipart parts. All but the last must be at least 5 MiB. */
  clipPartBytes: number
  /** The bytes read from the head of a clip to check its container. */
  clipHeadBytes: number
}
