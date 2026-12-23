import type { LapState } from '../../domain/community/state'
import { accountId, type AccountId } from '../../domain/core/account'
import type { AuditDetail, AuditType } from '../../domain/moderation/audit'
import type { AdminQueries } from '../../domain/moderation/ports'
import type {
  AdminAccountDetail,
  AdminAccountPage,
  AdminAccountSummary,
  AdminAuditEntry,
  AdminAuditPage,
  AdminCursor,
  AdminLapDetail,
  AdminLapPage,
  AdminLapSummary,
  AdminOverview,
  AdminRow,
} from '../../domain/moderation/queries'
import type { TelemetryRefusal } from '../../domain/refusal'

type AuditDbRow = {
  id: string
  type: string
  at: string
  lap_id: string | null
  account_id: string | null
  actor_account_id: string | null
  actor_email: string | null
  account_email: string | null
  detail: string | null
}

type LapSummaryDbRow = {
  id: string
  state: string
  lap_time_ms: number
  track_id: string
  track_label: string
  car_name: string
  driver_psn: string
  owner_id: string
  owner_email: string | null
  checked: string
  clip_key: string | null
  published_at: string | null
  created_at: string
}

type LapDetailDbRow = LapSummaryDbRow & {
  span_ms: number
  sample_rate_hz: number
  car_code: number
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
  check_reason: string | null
  check_note: string | null
  telemetry_key: string | null
  telemetry_sha256: string | null
  telemetry_bytes: number | null
  telemetry_samples: number | null
  clip_bytes: number | null
  updated_at: string
  deleted_at: string | null
  owner_psn: string | null
  owner_suspended: number
}

type OverviewDbRow = {
  published_laps: number
  taken_down_laps: number
  accounts: number
  suspended_accounts: number
  admins: number
  telemetry_bytes: number
  clip_bytes: number
  checks_ok: number
  checks_flagged: number
  checks_pending: number
}

type AccountDbRow = {
  id: string
  email: string | null
  psn: string | null
  is_admin: number
  suspended: number
  created_at: string
  last_login_at: string | null
  uploads: number
  fetches: number
  suspension_reason: string | null
  suspension_at: string | null
  suspended_by: string | null
  suspended_by_email: string | null
}

type AdminDbRow = {
  account_id: string
  email: string | null
  granted_at: string
  granted_by: string | null
  granted_by_email: string | null
  suspended: number
}

const AUDIT_SELECT = `select a.id, a.type, a.at, a.lap_id, a.account_id, a.actor_account_id,
  actor.email as actor_email, target.email as account_email, a.detail
 from audit_log a
 left join user actor on actor.id = a.actor_account_id
 left join user target on target.id = a.account_id`

const LAP_SUMMARY_SELECT = `select l.id, l.state, l.lap_time_ms, l.track_id, l.track_label, l.car_name,
  l.driver_psn, l.owner_id, owner.email as owner_email, l.checked, l.clip_key,
  l.published_at, l.created_at
 from laps l
 left join user owner on owner.id = l.owner_id`

const LAP_DETAIL_SELECT = `select l.id, l.state, l.lap_time_ms, l.span_ms, l.sample_rate_hz, l.track_id,
  l.track_label, l.car_code, l.car_name, l.driver_psn, l.driver_country, l.owner_id,
  owner.email as owner_email, l.checked, l.check_reason, l.check_note, l.captured_at, l.tyre,
  l.tcs, l.brake_balance, l.event_id, l.event_kind, l.event_label, l.event_start_ms,
  l.event_end_ms, l.telemetry_key, l.telemetry_sha256, l.telemetry_bytes, l.telemetry_samples,
  l.clip_key, l.clip_bytes, l.published_at, l.created_at, l.deleted_at, l.updated_at,
  profile.psn as owner_psn,
  case when suspension.account_id is not null then 1 else 0 end as owner_suspended
 from laps l
 left join user owner on owner.id = l.owner_id
 left join account_profile profile on profile.user_id = l.owner_id
 left join account_suspension suspension on suspension.account_id = l.owner_id`

const ACCOUNT_SELECT = `select u.id, u.email, profile.psn,
  case when admin.account_id is not null then 1 else 0 end as is_admin,
  case when suspension.account_id is not null then 1 else 0 end as suspended,
  u."createdAt" as created_at,
  max(session_row."createdAt") as last_login_at,
  count(distinct lap.id) as uploads,
  count(distinct fetch.lap_id) as fetches,
  suspension.reason as suspension_reason,
  suspension.suspended_at as suspension_at,
  suspension.suspended_by as suspended_by,
  suspender.email as suspended_by_email
 from user u
 left join account_profile profile on profile.user_id = u.id
 left join account_admin admin on admin.account_id = u.id
 left join account_suspension suspension on suspension.account_id = u.id
 left join user suspender on suspender.id = suspension.suspended_by
 left join session session_row on session_row."userId" = u.id
 left join laps lap on lap.owner_id = u.id and lap.state != 'draft'
 left join fetches fetch on fetch.account_id = u.id`

const ACCOUNT_GROUP = `group by u.id, u.email, profile.psn, admin.account_id, suspension.account_id,
  suspension.reason, suspension.suspended_at, suspension.suspended_by, suspender.email, u."createdAt"`

function likePattern(q: string): string {
  return `%${q.toLowerCase().replace(/[\\%_]/g, (match) => `\\${match}`)}%`
}

function parseAuditDetail(raw: string | null): AuditDetail | null {
  if (raw === null) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  if (parsed === null || typeof parsed !== 'object' || Array.isArray(parsed)) return null
  const record = parsed as Record<string, unknown>
  const detail: AuditDetail = {}
  if (typeof record.reason === 'string') detail.reason = record.reason
  if (typeof record.note === 'string') detail.note = record.note
  return detail.reason === undefined && detail.note === undefined ? null : detail
}

function accountIdOrNull(raw: string | null): AccountId | null {
  return raw === null ? null : accountId(raw)
}

function toAuditEntry(row: AuditDbRow): AdminAuditEntry {
  return {
    id: row.id,
    type: row.type as AuditType,
    at: row.at,
    lapId: row.lap_id,
    accountId: accountIdOrNull(row.account_id),
    actorAccountId: accountIdOrNull(row.actor_account_id),
    actorEmail: row.actor_email,
    accountEmail: row.account_email,
    detail: parseAuditDetail(row.detail),
  }
}

function checkStatus(raw: string): 'ok' | 'flagged' | 'pending' {
  if (raw === 'ok' || raw === 'flagged') return raw
  return 'pending'
}

function toLapSummary(row: LapSummaryDbRow): AdminLapSummary {
  const owner = accountId(row.owner_id)
  if (owner === null) throw new Error('lap row has no owner')
  return {
    id: row.id,
    state: row.state as LapState,
    lapTimeMs: row.lap_time_ms,
    trackId: row.track_id,
    trackLabel: row.track_label,
    carName: row.car_name,
    driverPsnId: row.driver_psn === '' ? null : row.driver_psn,
    ownerId: owner,
    ownerEmail: row.owner_email,
    checked: checkStatus(row.checked),
    hasClip: row.clip_key !== null,
    publishedAt: row.published_at,
    createdAt: row.created_at,
  }
}

function toLapDetail(row: LapDetailDbRow, audit: AdminAuditEntry[]): AdminLapDetail {
  const summary = toLapSummary(row)
  const status = summary.checked
  const telemetry =
    row.telemetry_key !== null &&
    row.telemetry_sha256 !== null &&
    row.telemetry_bytes !== null &&
    row.telemetry_samples !== null
      ? {
          sha256: row.telemetry_sha256,
          bytes: row.telemetry_bytes,
          sampleCount: row.telemetry_samples,
        }
      : null
  const clip = row.clip_key !== null && row.clip_bytes !== null ? { bytes: row.clip_bytes } : null
  return {
    ...summary,
    spanMs: row.span_ms,
    sampleRateHz: row.sample_rate_hz,
    carCode: row.car_code,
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
    check: {
      status,
      reason: status === 'flagged' ? (row.check_reason as TelemetryRefusal | null) : null,
      detail: status === 'flagged' ? row.check_note : null,
    },
    telemetry,
    clip,
    updatedAt: row.updated_at,
    deletedAt: row.deleted_at,
    owner: {
      id: summary.ownerId,
      email: row.owner_email,
      psn: row.owner_psn,
      suspended: row.owner_suspended === 1,
    },
    audit,
  }
}

function toAccountSummary(row: AccountDbRow): AdminAccountSummary {
  const id = accountId(row.id)
  if (id === null) throw new Error('account row has no id')
  return {
    id,
    email: row.email,
    psn: row.psn,
    isAdmin: row.is_admin === 1,
    suspended: row.suspended === 1,
    createdAt: row.created_at,
    lastLoginAt: row.last_login_at,
    uploads: Number(row.uploads),
    fetches: Number(row.fetches),
  }
}

function toAdminRow(row: AdminDbRow): AdminRow {
  const id = accountId(row.account_id)
  if (id === null) throw new Error('admin row has no account id')
  return {
    accountId: id,
    email: row.email,
    grantedAt: row.granted_at,
    grantedById: accountIdOrNull(row.granted_by),
    grantedByEmail: row.granted_by_email,
    suspended: row.suspended === 1,
  }
}

function pageCursor(at: string, id: string): AdminCursor {
  return { at, id }
}

export function d1AdminQueries(db: D1Database): AdminQueries {
  async function queryAudit(
    where: string,
    args: unknown[],
    limit?: number,
  ): Promise<AdminAuditEntry[]> {
    const sql = `${AUDIT_SELECT} where ${where} order by a.at desc, a.id desc${limit === undefined ? '' : ' limit ?'}`
    const bound = limit === undefined ? args : [...args, limit]
    const result = await db
      .prepare(sql)
      .bind(...bound)
      .all<AuditDbRow>()
    return (result.results ?? []).map(toAuditEntry)
  }

  async function accountRowById(id: AccountId): Promise<AccountDbRow | null> {
    return db
      .prepare(`${ACCOUNT_SELECT} where u.id = ? ${ACCOUNT_GROUP}`)
      .bind(id)
      .first<AccountDbRow>()
  }

  return {
    async overview(): Promise<AdminOverview> {
      const row = await db
        .prepare(
          `select
            (select count(*) from laps where state = 'published') as published_laps,
            (select count(*) from laps where state = 'taken_down') as taken_down_laps,
            (select count(*) from user) as accounts,
            (select count(*) from account_suspension) as suspended_accounts,
            (select count(*) from account_admin) as admins,
            (select coalesce(sum(telemetry_bytes), 0) from laps where telemetry_bytes is not null) as telemetry_bytes,
            (select coalesce(sum(clip_bytes), 0) from laps where clip_bytes is not null) as clip_bytes,
            (select count(*) from laps where checked = 'ok') as checks_ok,
            (select count(*) from laps where checked = 'flagged') as checks_flagged,
            (select count(*) from laps where checked = 'pending') as checks_pending`,
        )
        .first<OverviewDbRow>()
      const recentAudit = await queryAudit('1 = 1', [], 10)
      return {
        publishedLaps: Number(row?.published_laps ?? 0),
        takenDownLaps: Number(row?.taken_down_laps ?? 0),
        accounts: Number(row?.accounts ?? 0),
        suspendedAccounts: Number(row?.suspended_accounts ?? 0),
        admins: Number(row?.admins ?? 0),
        telemetryBytes: Number(row?.telemetry_bytes ?? 0),
        clipBytes: Number(row?.clip_bytes ?? 0),
        checks: {
          ok: Number(row?.checks_ok ?? 0),
          flagged: Number(row?.checks_flagged ?? 0),
          pending: Number(row?.checks_pending ?? 0),
        },
        recentAudit,
      }
    },

    async searchLaps(query): Promise<AdminLapPage> {
      const where: string[] = []
      const args: unknown[] = []

      if (query.state !== null) {
        where.push('l.state = ?')
        args.push(query.state)
      }
      if (query.q !== '') {
        const like = likePattern(query.q)
        where.push(
          `(lower(l.id) like ? escape '\\' or lower(coalesce(owner.email, '')) like ? escape '\\'
            or lower(l.driver_psn) like ? escape '\\' or lower(l.track_id) like ? escape '\\')`,
        )
        args.push(like, like, like, like)
      }
      if (query.after !== null) {
        where.push('(l.created_at < ? or (l.created_at = ? and l.id < ?))')
        args.push(query.after.at, query.after.at, query.after.id)
      }

      const whereSql = where.length === 0 ? '1 = 1' : where.join(' and ')
      const result = await db
        .prepare(
          `${LAP_SUMMARY_SELECT} where ${whereSql} order by l.created_at desc, l.id desc limit ?`,
        )
        .bind(...args, query.limit + 1)
        .all<LapSummaryDbRow>()
      const rows = result.results ?? []
      const overflow = rows.length > query.limit
      const laps = rows.slice(0, query.limit).map(toLapSummary)
      const last = overflow ? rows[query.limit - 1] : undefined
      return {
        laps,
        next: last === undefined ? null : pageCursor(last.created_at, last.id),
      }
    },

    async lapDetail(id): Promise<AdminLapDetail | null> {
      const row = await db
        .prepare(`${LAP_DETAIL_SELECT} where l.id = ?`)
        .bind(id)
        .first<LapDetailDbRow>()
      if (row === null) return null
      const audit = await queryAudit('a.lap_id = ?', [id])
      return toLapDetail(row, audit)
    },

    async searchAccounts(query): Promise<AdminAccountPage> {
      const where: string[] = []
      const args: unknown[] = []

      if (query.q !== '') {
        const like = likePattern(query.q)
        where.push(
          `(lower(u.email) like ? escape '\\' or lower(coalesce(profile.psn, '')) like ? escape '\\'
            or lower(u.id) like ? escape '\\')`,
        )
        args.push(like, like, like)
      }
      if (query.after !== null) {
        where.push('(u."createdAt" < ? or (u."createdAt" = ? and u.id < ?))')
        args.push(query.after.at, query.after.at, query.after.id)
      }

      const whereSql = where.length === 0 ? '1 = 1' : where.join(' and ')
      const result = await db
        .prepare(
          `${ACCOUNT_SELECT} where ${whereSql} ${ACCOUNT_GROUP}
           order by u."createdAt" desc, u.id desc limit ?`,
        )
        .bind(...args, query.limit + 1)
        .all<AccountDbRow>()
      const rows = result.results ?? []
      const overflow = rows.length > query.limit
      const accounts = rows.slice(0, query.limit).map(toAccountSummary)
      const last = overflow ? rows[query.limit - 1] : undefined
      return {
        accounts,
        next: last === undefined ? null : pageCursor(last.created_at, last.id),
      }
    },

    async accountDetail(id): Promise<AdminAccountDetail | null> {
      const row = await accountRowById(id)
      if (row === null) return null
      const summary = toAccountSummary(row)
      const suspension =
        summary.suspended && row.suspension_reason !== null
          ? {
              reason: row.suspension_reason,
              suspendedAt: row.suspension_at ?? '',
              suspendedById: accountIdOrNull(row.suspended_by),
              suspendedByEmail: row.suspended_by_email,
            }
          : null
      const lapResult = await db
        .prepare(
          `${LAP_SUMMARY_SELECT} where l.owner_id = ?
           order by l.created_at desc, l.id desc`,
        )
        .bind(id)
        .all<LapSummaryDbRow>()
      const audits = await queryAudit('a.account_id = ?', [id])
      return {
        ...summary,
        suspension,
        laps: (lapResult.results ?? []).map(toLapSummary),
        audit: audits,
      }
    },

    async listAdmins(): Promise<AdminRow[]> {
      const result = await db
        .prepare(
          `select a.account_id, u.email, a.granted_at, a.granted_by,
             grantor.email as granted_by_email,
             case when s.account_id is not null then 1 else 0 end as suspended
           from account_admin a
           left join user u on u.id = a.account_id
           left join user grantor on grantor.id = a.granted_by
           left join account_suspension s on s.account_id = a.account_id
           order by a.granted_at desc, a.account_id asc`,
        )
        .all<AdminDbRow>()
      return (result.results ?? []).map(toAdminRow)
    },

    async listAudit(query): Promise<AdminAuditPage> {
      const where: string[] = []
      const args: unknown[] = []

      if (query.type !== null) {
        where.push('a.type = ?')
        args.push(query.type)
      }
      if (query.actor !== null) {
        where.push('a.actor_account_id = ?')
        args.push(query.actor)
      }
      if (query.account !== null) {
        where.push('a.account_id = ?')
        args.push(query.account)
      }
      if (query.lap !== null) {
        where.push('a.lap_id = ?')
        args.push(query.lap)
      }
      if (query.after !== null) {
        where.push('(a.at < ? or (a.at = ? and a.id < ?))')
        args.push(query.after.at, query.after.at, query.after.id)
      }

      const whereSql = where.length === 0 ? '1 = 1' : where.join(' and ')
      const result = await db
        .prepare(`${AUDIT_SELECT} where ${whereSql} order by a.at desc, a.id desc limit ?`)
        .bind(...args, query.limit + 1)
        .all<AuditDbRow>()
      const rows = result.results ?? []
      const overflow = rows.length > query.limit
      const entries = rows.slice(0, query.limit).map(toAuditEntry)
      const last = overflow ? rows[query.limit - 1] : undefined
      return {
        entries,
        next: last === undefined ? null : pageCursor(last.at, last.id),
      }
    },
  }
}
