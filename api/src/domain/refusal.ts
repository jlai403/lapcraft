import type { LapState } from './community/state'

/** A field the client sent that the use case could not accept. */
export type FieldIssue = {
  field: string
  code: string
}

/** Why the telemetry check refused a lap. Frozen: the app matches on these. */
export type TelemetryRefusal =
  | 'bad_magic'
  | 'bad_version'
  | 'bad_length'
  | 'too_large'
  | 'timer_stalled'
  | 'timer_mismatch'
  | 'speed_distance_mismatch'
  | 'path_not_closed'
  | 'distance_implausible'

/**
 * Every expected failure. Use cases return `Result<T, Refusal>` and never throw,
 * so a thrown error is always a 500.
 */
export type Refusal =
  | { code: 'unauthorized' }
  | { code: 'not_found' }
  | { code: 'invalid_request'; fields: FieldIssue[] }
  | { code: 'bad_telemetry'; reason: TelemetryRefusal }
  | { code: 'bad_clip'; reason: 'bad_container' }
  | { code: 'quota_exceeded' }
  | { code: 'track_required_for_listing' }
  | { code: 'driver_required_for_listing' }
  | { code: 'not_checked' }
  | { code: 'conflict'; current: LapState }
  | { code: 'not_entitled'; action: 'clip_upload' | 'clip_fetch' }
  | { code: 'rate_limited'; retryAfterSec: number }
