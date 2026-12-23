import type { LapState } from './community/state'

export type FieldIssue = {
  field: string
  code: string
}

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
  | { code: 'account_suspended' }
  | { code: 'last_admin' }
  | { code: 'cannot_suspend_self' }
