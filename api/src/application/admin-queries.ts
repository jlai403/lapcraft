import { isLapId } from '../domain/community/values'
import type { LapState } from '../domain/community/state'
import { accountId, type AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { AuditType } from '../domain/moderation/audit'
import type { AdminCursor } from '../domain/moderation/queries'
import type {
  AdminAccountDetail,
  AdminAccountPage,
  AdminAuditPage,
  AdminLapDetail,
  AdminLapPage,
  AdminOverview,
  AdminRow,
} from '../domain/moderation/queries'
import type { Refusal } from '../domain/refusal'
import type { RequestServices } from './ports'

type AdminQueryServices = Pick<RequestServices, 'adminQueries'>
type AdminLapReadServices = Pick<RequestServices, 'adminQueries' | 'lapRepository' | 'objectStore' | 'clipStore'>

export const ADMIN_PAGE_SIZE = 25
export const ADMIN_MAX_PAGE_SIZE = 50
export const ADMIN_QUERY_MAX_CHARS = 64

const LAP_STATES: readonly LapState[] = ['draft', 'stored', 'published', 'taken_down', 'deleted']
const AUDIT_TYPES: readonly AuditType[] = [
  'published',
  'unpublished',
  'flagged',
  'taken_down',
  'restored',
  'reported',
  'suspended',
  'unsuspended',
  'admin_granted',
  'admin_revoked',
]
const SAFE_ID = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/
const ISO_TIMESTAMP = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?Z$/

export type AdminLapListInput = {
  q?: string
  state?: string
  cursor?: string
  limit?: string
}

export type AdminAccountListInput = {
  q?: string
  cursor?: string
  limit?: string
}

export type AdminAuditListInput = {
  type?: string
  actor?: string
  account?: string
  lap?: string
  cursor?: string
  limit?: string
}

export type AdminLapTelemetry = {
  bytes: Uint8Array
  sha256: string
}

export type AdminLapClip = {
  body: ReadableStream
  bytes: number
}

function invalid(field: string): Refusal {
  return { code: 'invalid_request', fields: [{ field, code: 'invalid' }] }
}

function isSafeId(value: string): boolean {
  return SAFE_ID.test(value) && !value.includes('..')
}

function queryText(raw: string | undefined): string {
  return (raw ?? '').trim().slice(0, ADMIN_QUERY_MAX_CHARS)
}

function parseLimit(raw: string | undefined): Result<number, Refusal> {
  if (raw === undefined || raw === '') return ok(ADMIN_PAGE_SIZE)
  if (!/^[0-9]+$/.test(raw)) return err(invalid('limit'))
  const value = Number(raw)
  if (!Number.isSafeInteger(value) || value < 1 || value > ADMIN_MAX_PAGE_SIZE) {
    return err(invalid('limit'))
  }
  return ok(value)
}

function parseState(raw: string | undefined): Result<LapState | null, Refusal> {
  if (raw === undefined || raw === '') return ok(null)
  if (!(LAP_STATES as readonly string[]).includes(raw)) return err(invalid('state'))
  return ok(raw as LapState)
}

function parseAuditType(raw: string | undefined): Result<AuditType | null, Refusal> {
  if (raw === undefined || raw === '') return ok(null)
  if (!(AUDIT_TYPES as readonly string[]).includes(raw)) return err(invalid('type'))
  return ok(raw as AuditType)
}

function isIsoTimestamp(value: string): boolean {
  if (!ISO_TIMESTAMP.test(value)) return false
  const parsed = Date.parse(value)
  if (Number.isNaN(parsed)) return false
  return new Date(parsed).toISOString().slice(0, 19) === value.slice(0, 19)
}

function parseCursor(
  raw: string | undefined,
  validId: (value: string) => boolean,
): Result<AdminCursor | null, Refusal> {
  if (raw === undefined || raw === '') return ok(null)
  const parts = raw.split('~')
  if (parts.length !== 2) return err(invalid('cursor'))
  const [at, id] = parts
  if (
    at === undefined ||
    id === undefined ||
    !isIsoTimestamp(at) ||
    !validId(id)
  ) {
    return err(invalid('cursor'))
  }
  return ok({ at, id })
}

function parseAccountFilter(raw: string | undefined, field: string): Result<AccountId | null, Refusal> {
  if (raw === undefined || raw.trim() === '') return ok(null)
  const value = raw.trim()
  if (!isSafeId(value)) return err(invalid(field))
  return ok(accountId(value))
}

function parseLapFilter(raw: string | undefined): Result<string | null, Refusal> {
  if (raw === undefined || raw.trim() === '') return ok(null)
  const value = raw.trim()
  if (!isLapId(value)) return err(invalid('lap'))
  return ok(value)
}

export function getAdminOverview(services: AdminQueryServices): Promise<AdminOverview> {
  return services.adminQueries.overview()
}

export async function searchAdminLaps(
  services: AdminQueryServices,
  input: AdminLapListInput,
): Promise<Result<AdminLapPage, Refusal>> {
  const state = parseState(input.state)
  if (!state.ok) return state
  const limit = parseLimit(input.limit)
  if (!limit.ok) return limit
  const after = parseCursor(input.cursor, isLapId)
  if (!after.ok) return after

  const page = await services.adminQueries.searchLaps({
    q: queryText(input.q),
    state: state.value,
    after: after.value,
    limit: limit.value,
  })
  return ok(page)
}

export async function getAdminLap(
  services: AdminQueryServices,
  lapId: string,
): Promise<Result<AdminLapDetail, Refusal>> {
  if (!isLapId(lapId)) return err({ code: 'not_found' })
  const detail = await services.adminQueries.lapDetail(lapId)
  if (detail === null) return err({ code: 'not_found' })
  return ok(detail)
}

export async function searchAdminAccounts(
  services: AdminQueryServices,
  input: AdminAccountListInput,
): Promise<Result<AdminAccountPage, Refusal>> {
  const limit = parseLimit(input.limit)
  if (!limit.ok) return limit
  const after = parseCursor(input.cursor, isSafeId)
  if (!after.ok) return after

  const page = await services.adminQueries.searchAccounts({
    q: queryText(input.q),
    after: after.value,
    limit: limit.value,
  })
  return ok(page)
}

export async function getAdminAccount(
  services: AdminQueryServices,
  id: AccountId,
): Promise<Result<AdminAccountDetail, Refusal>> {
  const detail = await services.adminQueries.accountDetail(id)
  if (detail === null) return err({ code: 'not_found' })
  return ok(detail)
}

export function listAdminRows(services: AdminQueryServices): Promise<AdminRow[]> {
  return services.adminQueries.listAdmins()
}

export async function searchAdminAudit(
  services: AdminQueryServices,
  input: AdminAuditListInput,
): Promise<Result<AdminAuditPage, Refusal>> {
  const type = parseAuditType(input.type)
  if (!type.ok) return type
  const actor = parseAccountFilter(input.actor, 'actor')
  if (!actor.ok) return actor
  const account = parseAccountFilter(input.account, 'account')
  if (!account.ok) return account
  const lap = parseLapFilter(input.lap)
  if (!lap.ok) return lap
  const limit = parseLimit(input.limit)
  if (!limit.ok) return limit
  const after = parseCursor(input.cursor, isSafeId)
  if (!after.ok) return after

  const page = await services.adminQueries.listAudit({
    type: type.value,
    actor: actor.value,
    account: account.value,
    lap: lap.value,
    after: after.value,
    limit: limit.value,
  })
  return ok(page)
}

export async function getAdminLapTelemetry(
  services: AdminLapReadServices,
  lapId: string,
): Promise<Result<AdminLapTelemetry, Refusal>> {
  if (!isLapId(lapId)) return err({ code: 'not_found' })
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null || lap.telemetry === null) return err({ code: 'not_found' })

  const object = await services.objectStore.get(lap.telemetry.key)
  if (object === null) return err({ code: 'not_found' })
  return ok({
    bytes: object.bytes,
    sha256: object.sha256 === '' ? lap.telemetry.sha256 : object.sha256,
  })
}

export async function getAdminLapClip(
  services: AdminLapReadServices,
  lapId: string,
): Promise<Result<AdminLapClip, Refusal>> {
  if (!isLapId(lapId)) return err({ code: 'not_found' })
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null || lap.clip === null) return err({ code: 'not_found' })

  const stream = await services.clipStore.stream(lap.clip.key)
  if (stream === null) return err({ code: 'not_found' })
  return ok(stream)
}
