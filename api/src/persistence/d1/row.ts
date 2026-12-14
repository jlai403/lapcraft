import type { TelemetryRefusal } from '../../domain/refusal'
import type { Lap } from '../../domain/community/lap'
import { accountId } from '../../domain/core/account'

export type LapRow = {
  id: string
  owner_id: string
  state: string
  checked: string
  check_reason: string | null
  check_note: string | null
  lap_time_ms: number
  span_ms: number
  sample_rate_hz: number
  track_id: string
  track_label: string
  car_code: number
  car_name: string
  driver_psn: string
  driver_psn_key: string
  driver_country: string | null
  captured_at: string
  tyre: string | null
  tcs: number | null
  brake_balance: number | null
  event_id: string | null
  event_kind: string | null
  event_label: string | null
  event_start_ms: number | null
  event_end_ms: number | null
  telemetry_key: string | null
  telemetry_sha256: string | null
  telemetry_bytes: number | null
  telemetry_samples: number | null
  telemetry_rate_hz: number | null
  clip_key: string | null
  clip_bytes: number | null
  created_at: string
  published_at: string | null
  deleted_at: string | null
  updated_at: string
}

/** Every column, in the order inserts and updates bind them. */
export const LAP_COLUMNS = [
  'id',
  'owner_id',
  'state',
  'checked',
  'check_reason',
  'check_note',
  'lap_time_ms',
  'span_ms',
  'sample_rate_hz',
  'track_id',
  'track_label',
  'car_code',
  'car_name',
  'driver_psn',
  'driver_psn_key',
  'driver_country',
  'captured_at',
  'tyre',
  'tcs',
  'brake_balance',
  'event_id',
  'event_kind',
  'event_label',
  'event_start_ms',
  'event_end_ms',
  'telemetry_key',
  'telemetry_sha256',
  'telemetry_bytes',
  'telemetry_samples',
  'telemetry_rate_hz',
  'clip_key',
  'clip_bytes',
  'created_at',
  'published_at',
  'deleted_at',
  'updated_at',
] as const

export type LapColumn = (typeof LAP_COLUMNS)[number]

export function toLap(row: LapRow): Lap {
  const owner = accountId(row.owner_id)
  if (owner === null) throw new Error('lap row has no owner')

  const check =
    row.checked === 'ok'
      ? { status: 'ok' as const }
      : row.checked === 'flagged'
        ? {
            status: 'flagged' as const,
            reason: (row.check_reason ?? 'bad_length') as TelemetryRefusal,
            detail: row.check_note ?? '',
          }
        : { status: 'pending' as const }

  return {
    id: row.id,
    ownerId: owner,
    state: row.state as Lap['state'],
    check,
    lapTimeMs: row.lap_time_ms,
    spanMs: row.span_ms,
    sampleRateHz: row.sample_rate_hz,
    track: { id: row.track_id, label: row.track_label },
    carCode: row.car_code,
    carName: row.car_name,
    driver:
      row.driver_psn === '' ? null : { psn: row.driver_psn, key: row.driver_psn_key },
    driverCountry: row.driver_country,
    capturedAt: row.captured_at,
    tyre: row.tyre,
    tcs: row.tcs,
    brakeBalance: row.brake_balance,
    event:
      row.event_label === null
        ? null
        : {
            id: row.event_id ?? '',
            kind: (row.event_kind ?? 'championship') as 'daily' | 'time-trial' | 'championship',
            label: row.event_label,
            startMs: row.event_start_ms,
            endMs: row.event_end_ms,
          },
    telemetry:
      row.telemetry_key === null ||
      row.telemetry_sha256 === null ||
      row.telemetry_bytes === null ||
      row.telemetry_samples === null ||
      row.telemetry_rate_hz === null
        ? null
        : {
            key: row.telemetry_key,
            sha256: row.telemetry_sha256,
            bytes: row.telemetry_bytes,
            sampleCount: row.telemetry_samples,
            spanMs: row.span_ms,
            rateHz: row.telemetry_rate_hz,
          },
    clip: row.clip_key === null || row.clip_bytes === null ? null : { key: row.clip_key, bytes: row.clip_bytes },
    createdAt: row.created_at,
    publishedAt: row.published_at,
    deletedAt: row.deleted_at,
    updatedAt: row.updated_at,
  }
}

export function toColumns(lap: Lap): Record<LapColumn, unknown> {
  return {
    id: lap.id,
    owner_id: lap.ownerId,
    state: lap.state,
    checked: lap.check.status,
    check_reason: lap.check.status === 'flagged' ? lap.check.reason : null,
    check_note: lap.check.status === 'flagged' ? lap.check.detail : null,
    lap_time_ms: lap.lapTimeMs,
    span_ms: lap.spanMs,
    sample_rate_hz: lap.sampleRateHz,
    track_id: lap.track.id,
    track_label: lap.track.label,
    car_code: lap.carCode,
    car_name: lap.carName,
    driver_psn: lap.driver?.psn ?? '',
    driver_psn_key: lap.driver?.key ?? '',
    driver_country: lap.driverCountry,
    captured_at: lap.capturedAt,
    tyre: lap.tyre,
    tcs: lap.tcs,
    brake_balance: lap.brakeBalance,
    event_id: lap.event?.id ?? null,
    event_kind: lap.event?.kind ?? null,
    event_label: lap.event?.label ?? null,
    event_start_ms: lap.event?.startMs ?? null,
    event_end_ms: lap.event?.endMs ?? null,
    telemetry_key: lap.telemetry?.key ?? null,
    telemetry_sha256: lap.telemetry?.sha256 ?? null,
    telemetry_bytes: lap.telemetry?.bytes ?? null,
    telemetry_samples: lap.telemetry?.sampleCount ?? null,
    telemetry_rate_hz: lap.telemetry?.rateHz ?? null,
    clip_key: lap.clip?.key ?? null,
    clip_bytes: lap.clip?.bytes ?? null,
    created_at: lap.createdAt,
    published_at: lap.publishedAt,
    deleted_at: lap.deletedAt,
    updated_at: lap.updatedAt,
  }
}
