import type { Policy } from '../policy'
import type { AccountId } from '../core/account'
import { err, ok, type Result } from '../core/result'
import type { FieldIssue, Refusal } from '../refusal'
import type { LapState } from './state'
import {
  EVENT_KINDS,
  TYRE_CODES,
  driverName,
  isLapId,
  trackRef,
  type CheckVerdict,
  type DriverName,
  type EventRef,
  type TelemetryRef,
  type TrackRef,
  type Visibility,
} from './values'

export type { CheckVerdict, DriverName, EventRef, TelemetryRef, TrackRef, Visibility } from './values'

export type Lap = {
  id: string
  ownerId: AccountId
  state: LapState
  visibility: Visibility
  check: CheckVerdict
  lapTimeMs: number
  spanMs: number
  sampleRateHz: number
  track: TrackRef
  carCode: number
  carName: string
  driver: DriverName | null
  capturedAt: string
  tyre: string | null
  tcs: number | null
  brakeBalance: number | null
  event: EventRef | null
  telemetry: TelemetryRef | null
  clip: { key: string; bytes: number } | null
  createdAt: string
  publishedAt: string | null
  deletedAt: string | null
  updatedAt: string
}

/** The client mints the id and owns the facts; the server checks them. */
export type DraftInput = {
  id: string
  capturedAt: string
  lapTimeMs: number
  sampleRateHz: number
  trackId: string
  trackLabel: string
  carCode: number
  carName: string
  driverPsnId: string | null
  tyre: string | null
  tcs: number | null
  brakeBalance: number | null
  event: EventRef | null
}

/** Metadata a published lap may still edit. Telemetry never changes. */
export type LapFacts = Pick<DraftInput, 'trackId' | 'trackLabel' | 'carName' | 'driverPsnId' | 'tyre' | 'tcs' | 'brakeBalance'> & {
  event: EventRef | null
}

function isInteger(value: number, min: number, max: number): boolean {
  return Number.isInteger(value) && value >= min && value <= max
}

function isText(value: string, max: number, required = false): boolean {
  return value.length <= max && (!required || value.trim().length > 0)
}

function eventIssues(event: EventRef | null): FieldIssue[] {
  if (event === null) return []
  if (!EVENT_KINDS.has(event.kind)) return [{ field: 'event.kind', code: 'unsupported' }]
  if (!isText(event.id, 160)) return [{ field: 'event.id', code: 'too_long' }]
  if (!isText(event.label, 160, true)) return [{ field: 'event.label', code: 'required' }]
  if (event.startMs !== null && event.endMs !== null && event.endMs < event.startMs) {
    return [{ field: 'event', code: 'window_inverted' }]
  }
  return []
}

function inputIssues(input: DraftInput, policy: Policy): FieldIssue[] {
  const issues: FieldIssue[] = []
  if (!isLapId(input.id)) issues.push({ field: 'id', code: 'invalid' })
  if (Number.isNaN(Date.parse(input.capturedAt))) issues.push({ field: 'capturedAt', code: 'invalid' })
  if (!isInteger(input.lapTimeMs, policy.minLapTimeMs, policy.maxLapTimeMs)) {
    issues.push({ field: 'lapTimeMs', code: 'out_of_range' })
  }
  if (input.sampleRateHz !== policy.sampleRateHz) issues.push({ field: 'sampleRateHz', code: 'unsupported' })
  if (!isText(input.trackId, 64)) issues.push({ field: 'trackId', code: 'too_long' })
  if (!isText(input.trackLabel, 120)) issues.push({ field: 'trackLabel', code: 'too_long' })
  if (!isInteger(input.carCode, 0, 1_000_000)) issues.push({ field: 'carCode', code: 'out_of_range' })
  if (!isText(input.carName, 120, true)) issues.push({ field: 'carName', code: 'required' })
  if (input.driverPsnId !== null && !isText(input.driverPsnId, 32)) {
    issues.push({ field: 'driverPsnId', code: 'too_long' })
  }
  if (input.tyre !== null && !TYRE_CODES.has(input.tyre)) issues.push({ field: 'tyre', code: 'unsupported' })
  if (input.tcs !== null && !isInteger(input.tcs, 0, 5)) issues.push({ field: 'tcs', code: 'out_of_range' })
  if (input.brakeBalance !== null && !isInteger(input.brakeBalance, -5, 5)) {
    issues.push({ field: 'brakeBalance', code: 'out_of_range' })
  }
  issues.push(...eventIssues(input.event))
  return issues
}

export function draftLap(input: DraftInput, ownerId: AccountId, nowIso: string, policy: Policy): Result<Lap, Refusal> {
  const issues = inputIssues(input, policy)
  if (issues.length > 0) return err({ code: 'invalid_request', fields: issues })

  return ok({
    id: input.id,
    ownerId,
    state: 'draft',
    visibility: 'unlisted',
    check: { status: 'pending' },
    lapTimeMs: input.lapTimeMs,
    spanMs: input.lapTimeMs,
    sampleRateHz: input.sampleRateHz,
    track: trackRef(input.trackId, input.trackLabel),
    carCode: input.carCode,
    carName: input.carName,
    driver: driverName(input.driverPsnId),
    capturedAt: input.capturedAt,
    tyre: input.tyre,
    tcs: input.tcs,
    brakeBalance: input.brakeBalance,
    event: input.event,
    telemetry: null,
    clip: null,
    createdAt: nowIso,
    publishedAt: null,
    deletedAt: null,
    updatedAt: nowIso,
  })
}

/** Why a lap may not be listed, or null when every gate passes. */
export function listingRefusal(lap: Lap): Refusal | null {
  if (lap.track.id === '') return { code: 'track_required_for_listing' }
  if (lap.driver === null) return { code: 'driver_required_for_listing' }
  if (lap.check.status === 'pending') return { code: 'not_checked' }
  if (lap.check.status === 'flagged') return { code: 'bad_telemetry', reason: lap.check.reason }
  return null
}

export function storeTelemetry(
  lap: Lap,
  telemetry: TelemetryRef,
  check: CheckVerdict,
  nowIso: string,
): Result<Lap, Refusal> {
  if (lap.state !== 'draft' && lap.state !== 'stored') {
    return err({ code: 'conflict', current: lap.state })
  }
  return ok({ ...lap, state: 'stored', telemetry, check, spanMs: telemetry.spanMs, updatedAt: nowIso })
}

export function publish(lap: Lap, visibility: Visibility, nowIso: string): Result<Lap, Refusal> {
  if (lap.state === 'published' || lap.state === 'deleted') {
    return err({ code: 'conflict', current: lap.state })
  }
  if (lap.state === 'draft' || lap.telemetry === null) return err({ code: 'not_checked' })

  if (visibility === 'listed') {
    const refusal = listingRefusal(lap)
    if (refusal !== null) return err(refusal)
  }

  return ok({ ...lap, state: 'published', visibility, publishedAt: nowIso, updatedAt: nowIso })
}

export function setVisibility(lap: Lap, visibility: Visibility, nowIso: string): Result<Lap, Refusal> {
  if (lap.state !== 'published') return err({ code: 'conflict', current: lap.state })

  if (visibility === 'listed') {
    const refusal = listingRefusal(lap)
    if (refusal !== null) return err(refusal)
  }

  return ok({ ...lap, visibility, updatedAt: nowIso })
}

/** Editing metadata re-runs the listing gate; a listed lap that no longer passes is demoted. */
export function updateFacts(lap: Lap, facts: LapFacts, nowIso: string, policy: Policy): Result<Lap, Refusal> {
  if (lap.state === 'deleted') return err({ code: 'conflict', current: lap.state })

  const issues = inputIssues({ ...toDraftInput(lap), ...facts }, policy)
  if (issues.length > 0) return err({ code: 'invalid_request', fields: issues })

  const next: Lap = {
    ...lap,
    track: trackRef(facts.trackId, facts.trackLabel),
    carName: facts.carName,
    driver: driverName(facts.driverPsnId),
    tyre: facts.tyre,
    tcs: facts.tcs,
    brakeBalance: facts.brakeBalance,
    event: facts.event,
    updatedAt: nowIso,
  }

  if (next.state === 'published' && next.visibility === 'listed' && listingRefusal(next) !== null) {
    next.visibility = 'unlisted'
  }

  return ok(next)
}

export function deleteLap(lap: Lap, nowIso: string): Result<Lap, Refusal> {
  if (lap.state === 'deleted') return err({ code: 'conflict', current: 'deleted' })
  return ok({ ...lap, state: 'deleted', deletedAt: nowIso, updatedAt: nowIso })
}

/** A clip is attached after the lap is published, so it never delays the telemetry. */
export function attachClip(lap: Lap, clip: { key: string; bytes: number }, nowIso: string): Result<Lap, Refusal> {
  if (lap.state !== 'published') return err({ code: 'conflict', current: lap.state })
  return ok({ ...lap, clip, updatedAt: nowIso })
}

/** After the bytes are gone, the row keeps no personal data. */
export function tombstone(lap: Lap, nowIso: string): Lap {
  return { ...lap, telemetry: null, driver: null, updatedAt: nowIso }
}

function toDraftInput(lap: Lap): DraftInput {
  return {
    id: lap.id,
    capturedAt: lap.capturedAt,
    lapTimeMs: lap.lapTimeMs,
    sampleRateHz: lap.sampleRateHz,
    trackId: lap.track.id,
    trackLabel: lap.track.label,
    carCode: lap.carCode,
    carName: lap.carName,
    driverPsnId: lap.driver?.psn ?? null,
    tyre: lap.tyre,
    tcs: lap.tcs,
    brakeBalance: lap.brakeBalance,
    event: lap.event,
  }
}
