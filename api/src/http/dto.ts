import type { Lap } from '../domain/community/lap'
import type { BoardRow } from '../domain/community/board'

export type LapDto = {
  id: string
  state: Lap['state']
  check: { status: Lap['check']['status']; reason?: string }
  lapTimeMs: number
  spanMs: number
  sampleRateHz: number
  trackId: string
  trackLabel: string
  carCode: number
  carName: string
  driverPsnId: string | null
  driverCountry: string | null
  capturedAt: string
  tyre: string | null
  tcs: number | null
  brakeBalance: number | null
  event: Lap['event']
  telemetry: { sha256: string; bytes: number } | null
  publishedAt: string | null
}

/** The wire shape. Internal fields (owner, keys) never cross this boundary. */
export function lapDto(lap: Lap): LapDto {
  return {
    id: lap.id,
    state: lap.state,
    check:
      lap.check.status === 'flagged'
        ? { status: 'flagged', reason: lap.check.reason }
        : { status: lap.check.status },
    lapTimeMs: lap.lapTimeMs,
    spanMs: lap.spanMs,
    sampleRateHz: lap.sampleRateHz,
    trackId: lap.track.id,
    trackLabel: lap.track.label,
    carCode: lap.carCode,
    carName: lap.carName,
    driverPsnId: lap.driver?.psn ?? null,
    driverCountry: lap.driverCountry,
    capturedAt: lap.capturedAt,
    tyre: lap.tyre,
    tcs: lap.tcs,
    brakeBalance: lap.brakeBalance,
    event: lap.event,
    telemetry: lap.telemetry === null ? null : { sha256: lap.telemetry.sha256, bytes: lap.telemetry.bytes },
    publishedAt: lap.publishedAt,
  }
}

export type BoardLapDto = {
  id: string
  lapTimeMs: number
  trackId: string
  trackLabel: string
  carName: string
  driverPsnId: string | null
  driverCountry: string | null
  capturedAt: string
  publishedAt: string | null
  event: BoardRow['event']
  hasClip: boolean
}

export function boardLapDto(row: BoardRow): BoardLapDto {
  return {
    id: row.id,
    lapTimeMs: row.lapTimeMs,
    trackId: row.trackId,
    trackLabel: row.trackLabel,
    carName: row.carName,
    driverPsnId: row.driverPsnId,
    driverCountry: row.driverCountry,
    capturedAt: row.capturedAt,
    publishedAt: row.publishedAt,
    event: row.event,
    hasClip: row.hasClip,
  }
}
