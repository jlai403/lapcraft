import type { Lap } from '../../src/domain/community/lap'
import type { LapState } from '../../src/domain/community/state'
import type { TelemetryRefusal } from '../../src/domain/refusal'
import { accountId } from '../../src/domain/core/account'
import { LAP_COLUMNS, toColumns } from '../../src/persistence/d1/row'
import { r2ObjectStore } from '../../src/persistence/r2/object-store'

export type FixtureBindings = {
  DB: D1Database
  OBJECTS: R2Bucket
}

export type AccountInput = {
  id?: string
  email: string
  name?: string
  psn?: string | null
  admin?: boolean
  adminGrantedAt?: string
  adminGrantedBy?: string | null
  suspended?: boolean | { reason?: string; at?: string; by?: string | null }
  createdAt?: string
  updatedAt?: string
  lastLoginAt?: string | null
  sessionToken?: string
  emailVerified?: boolean
}

export type AccountHandle = {
  id: string
  email: string
  psn: string | null
  token: string | null
}

export type TelemetryInput = {
  bytes?: Uint8Array | string
  byteLength?: number
  sampleCount?: number
  rateHz?: number
}

export type ClipInput = {
  bytes?: Uint8Array | string
  byteLength?: number
}

export type EventInput = {
  id: string
  kind: 'daily' | 'time-trial' | 'championship'
  label: string
  startMs: number | null
  endMs: number | null
}

export type LapInput = {
  id?: string
  ownerId: string
  state?: LapState
  checked?: 'ok' | 'flagged' | 'pending'
  checkReason?: TelemetryRefusal
  checkDetail?: string
  lapTimeMs?: number
  spanMs?: number
  sampleRateHz?: number
  trackId?: string
  trackLabel?: string
  carCode?: number
  carName?: string
  driverPsnId?: string | null
  driverCountry?: string | null
  capturedAt?: string
  tyre?: string | null
  tcs?: number | null
  brakeBalance?: number | null
  event?: EventInput | null
  telemetry?: TelemetryInput | null
  clip?: ClipInput | null
  createdAt?: string
  publishedAt?: string | null
  deletedAt?: string | null
  updatedAt?: string
}

export type LapHandle = {
  id: string
  ownerId: string
  state: LapState
}

export type AuditInput = {
  id?: string
  type: string
  at?: string
  lapId?: string | null
  accountId?: string | null
  actorAccountId?: string | null
  detail?: { reason?: string; note?: string } | null
}

export type AuditHandle = {
  id: string
}

export type FetchInput = {
  accountId: string
  lapId: string
  fetchedAt?: string
}

const DEFAULT_TIME = '2026-12-01T00:00:00.000Z'
const SESSION_EXPIRES_AT = '2030-01-01T00:00:00.000Z'

const RESET_TABLES = [
  'reports',
  'fetches',
  'audit_log',
  'laps',
  'account_setting',
  'account_profile',
  'account_suspension',
  'account_admin',
  'session',
  'account',
  'verification',
  'passkey',
  'user',
] as const

function defaultAccountId(email: string): string {
  const local = email.split('@')[0] ?? 'account'
  const safe = local.toLowerCase().replace(/[^a-z0-9._-]+/g, '-')
  return `acct-${safe}`
}

function toBytes(value: Uint8Array | string | undefined, byteLength: number | undefined): Uint8Array {
  if (value instanceof Uint8Array) return value
  if (typeof value === 'string') return new TextEncoder().encode(value)
  return new Uint8Array(byteLength ?? 0)
}

export async function resetFixtures(bindings: FixtureBindings): Promise<void> {
  for (const table of RESET_TABLES) {
    await bindings.DB.prepare(`delete from ${table}`).run()
  }
  const keys: string[] = []
  let cursor: string | undefined
  do {
    const page = await bindings.OBJECTS.list(cursor === undefined ? undefined : { cursor })
    for (const object of page.objects) keys.push(object.key)
    cursor = page.truncated ? page.cursor : undefined
  } while (cursor !== undefined)
  for (const key of keys) {
    await bindings.OBJECTS.delete(key)
  }
}

export async function createAccount(
  bindings: FixtureBindings,
  input: AccountInput,
): Promise<AccountHandle> {
  const id = input.id ?? defaultAccountId(input.email)
  const createdAt = input.createdAt ?? DEFAULT_TIME
  const updatedAt = input.updatedAt ?? createdAt
  const psn = input.psn ?? null
  await bindings.DB.prepare(
    `insert into user (id, name, email, emailVerified, image, createdAt, updatedAt)
     values (?, ?, ?, ?, null, ?, ?)`,
  )
    .bind(id, input.name ?? '', input.email, input.emailVerified === false ? 0 : 1, createdAt, updatedAt)
    .run()

  if (psn !== null) {
    await bindings.DB.prepare(
      `insert into account_profile (user_id, psn, psn_key, updated_at) values (?, ?, ?, ?)`,
    )
      .bind(id, psn, psn.toLowerCase(), updatedAt)
      .run()
  }

  const grantedAt = input.adminGrantedAt ?? createdAt
  if (input.admin === true) {
    await bindings.DB.prepare(
      `insert into account_admin (account_id, granted_at, granted_by) values (?, ?, ?)`,
    )
      .bind(id, grantedAt, input.adminGrantedBy ?? null)
      .run()
  }

  if (input.suspended !== undefined && input.suspended !== false) {
    const suspension = typeof input.suspended === 'object' ? input.suspended : {}
    await bindings.DB.prepare(
      `insert into account_suspension (account_id, reason, suspended_at, suspended_by)
       values (?, ?, ?, ?)`,
    )
      .bind(
        id,
        suspension.reason ?? 'Suspended',
        suspension.at ?? createdAt,
        suspension.by ?? null,
      )
      .run()
  }

  let token: string | null = null
  if (input.sessionToken !== undefined || input.lastLoginAt !== undefined) {
    token = input.sessionToken ?? `token-${id}`
    const sessionAt = input.lastLoginAt ?? createdAt
    await bindings.DB.prepare(
      `insert into session (id, expiresAt, token, createdAt, updatedAt, ipAddress, userAgent, userId)
       values (?, ?, ?, ?, ?, null, ?, ?)`,
    )
      .bind(`sess-${id}`, SESSION_EXPIRES_AT, token, sessionAt, sessionAt, 'fixture', id)
      .run()
  }

  return { id, email: input.email, psn, token }
}

export async function createLap(bindings: FixtureBindings, input: LapInput): Promise<LapHandle> {
  const id = input.id ?? `lap-${crypto.randomUUID().slice(0, 8)}`
  const owner = accountId(input.ownerId)
  if (owner === null) throw new Error(`invalid owner id: ${input.ownerId}`)
  const state = input.state ?? 'draft'
  const checked = input.checked ?? (state === 'published' ? 'ok' : 'pending')
  const createdAt = input.createdAt ?? DEFAULT_TIME
  const updatedAt = input.updatedAt ?? createdAt
  const capturedAt = input.capturedAt ?? createdAt
  const objects = r2ObjectStore(bindings.OBJECTS)

  let telemetry: NonNullable<Lap['telemetry']> | null = null
  if (input.telemetry !== null && input.telemetry !== undefined) {
    const bytes = toBytes(input.telemetry.bytes, input.telemetry.byteLength)
    const key = `accounts/${owner}/laps/${id}/telemetry.gt7lap`
    const stored = await objects.put(key, bytes)
    telemetry = {
      key,
      sha256: stored.sha256,
      bytes: stored.bytes,
      sampleCount: input.telemetry.sampleCount ?? bytes.byteLength,
      spanMs: input.spanMs ?? input.lapTimeMs ?? 90_000,
      rateHz: input.telemetry.rateHz ?? input.sampleRateHz ?? 60,
    }
  }

  let clip: NonNullable<Lap['clip']> | null = null
  if (input.clip !== null && input.clip !== undefined) {
    const bytes = toBytes(input.clip.bytes, input.clip.byteLength)
    const key = `accounts/${owner}/laps/${id}/clip.mp4`
    await bindings.OBJECTS.put(key, bytes, {
      httpMetadata: { contentType: 'video/mp4' },
    })
    clip = { key, bytes: bytes.byteLength }
  }

  const driverPsn = input.driverPsnId ?? null
  const check =
    checked === 'flagged'
      ? {
          status: 'flagged' as const,
          reason: input.checkReason ?? 'bad_length',
          detail: input.checkDetail ?? '',
        }
      : checked === 'ok'
        ? { status: 'ok' as const }
        : { status: 'pending' as const }

  const lap: Lap = {
    id,
    ownerId: owner,
    state,
    check,
    lapTimeMs: input.lapTimeMs ?? 90_000,
    spanMs: input.spanMs ?? input.lapTimeMs ?? 90_000,
    sampleRateHz: input.sampleRateHz ?? 60,
    track: {
      id: input.trackId ?? 'suzuka',
      label: input.trackLabel ?? 'Suzuka Circuit',
    },
    carCode: input.carCode ?? 3529,
    carName: input.carName ?? 'Dallara SF23',
    driver: driverPsn === null || driverPsn === '' ? null : { psn: driverPsn, key: driverPsn.toLowerCase() },
    driverCountry: input.driverCountry ?? null,
    capturedAt,
    tyre: input.tyre ?? null,
    tcs: input.tcs ?? null,
    brakeBalance: input.brakeBalance ?? null,
    event: input.event ?? null,
    telemetry,
    clip,
    createdAt,
    publishedAt:
      input.publishedAt ??
      (state === 'published' || state === 'taken_down' ? capturedAt : null),
    deletedAt: input.deletedAt ?? (state === 'deleted' ? updatedAt : null),
    updatedAt,
  }

  const columns = toColumns(lap)
  const sql = `insert into laps (${LAP_COLUMNS.join(', ')}) values (${LAP_COLUMNS.map(() => '?').join(', ')})`
  await bindings.DB.prepare(sql)
    .bind(...LAP_COLUMNS.map((column) => columns[column]))
    .run()
  return { id, ownerId: owner, state }
}

export async function createAudit(
  bindings: FixtureBindings,
  input: AuditInput,
): Promise<AuditHandle> {
  const id = input.id ?? `audit-${crypto.randomUUID().slice(0, 8)}`
  const detail =
    input.detail === null || input.detail === undefined
      ? null
      : Object.keys(input.detail).length === 0
        ? null
        : JSON.stringify(input.detail)
  await bindings.DB.prepare(
    `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
     values (?, ?, ?, ?, ?, ?, ?)`,
  )
    .bind(
      id,
      input.lapId ?? null,
      input.accountId ?? null,
      input.actorAccountId ?? null,
      input.type,
      detail,
      input.at ?? DEFAULT_TIME,
    )
    .run()
  return { id }
}

export async function createFetch(bindings: FixtureBindings, input: FetchInput): Promise<void> {
  await bindings.DB.prepare(
    `insert or ignore into fetches (account_id, lap_id, fetched_at) values (?, ?, ?)`,
  )
    .bind(input.accountId, input.lapId, input.fetchedAt ?? DEFAULT_TIME)
    .run()
}
