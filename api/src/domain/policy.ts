export type Policy = {
  maxTelemetryBytes: number
  maxSamples: number
  sampleRateHz: number
  maxSampleGapMs: number
  sampleCountToleranceRatio: number
  minLapTimeMs: number
  maxLapTimeMs: number
  timerToleranceMs: number
  spanSlackMs: number
  closureRadiusM: number
  distanceToleranceRatio: number
  minTrackDistanceM: number
  maxTrackDistanceM: number
  draftTtlHours: number
  maxClipBytes: number
  maxAccountClipBytes: number
  /** R2 multipart; all but the last part must be at least 5 MiB. */
  clipPartBytes: number
  clipHeadBytes: number
}
