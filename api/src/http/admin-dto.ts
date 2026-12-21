import type { LapState } from '../domain/community/state'
import type { AccountId } from '../domain/core/account'
import type { AuditDetail, AuditType } from '../domain/moderation/audit'
import type {
  AdminAccountDetail,
  AdminAccountSummary,
  AdminAuditEntry,
  AdminCursor,
  AdminLapDetail,
  AdminLapSummary,
  AdminOverview,
  AdminRow,
} from '../domain/moderation/queries'

export type AuditEntryDto = {
  id: string
  type: AuditType
  at: string
  lapId: string | null
  accountId: AccountId | null
  actorAccountId: AccountId | null
  actorEmail: string | null
  accountEmail: string | null
  detail: { reason?: string; note?: string } | null
}

export type AdminOverviewDto = {
  publishedLaps: number
  takenDownLaps: number
  accounts: number
  suspendedAccounts: number
  admins: number
  telemetryBytes: number
  clipBytes: number
  checks: {
    ok: number
    flagged: number
    pending: number
  }
  recentAudit: AuditEntryDto[]
}

export type AdminLapSummaryDto = {
  id: string
  state: LapState
  lapTimeMs: number
  trackId: string
  trackLabel: string
  carName: string
  driverPsnId: string | null
  ownerId: AccountId
  ownerEmail: string | null
  checked: 'ok' | 'flagged' | 'pending'
  hasClip: boolean
  publishedAt: string | null
  createdAt: string
}

export type AdminLapDetailDto = AdminLapSummaryDto & {
  spanMs: number
  sampleRateHz: number
  carCode: number
  driverCountry: string | null
  capturedAt: string
  tyre: string | null
  tcs: number | null
  brakeBalance: number | null
  event: AdminLapDetail['event']
  check: {
    status: 'ok' | 'flagged' | 'pending'
    reason: string | null
    detail: string | null
  }
  telemetry: {
    sha256: string
    bytes: number
    sampleCount: number
  } | null
  clip: {
    bytes: number
  } | null
  updatedAt: string
  deletedAt: string | null
  owner: {
    id: AccountId
    email: string | null
    psn: string | null
    suspended: boolean
  }
  audit: AuditEntryDto[]
}

export type AdminAccountSummaryDto = {
  id: AccountId
  email: string | null
  psn: string | null
  isAdmin: boolean
  suspended: boolean
  createdAt: string
  lastLoginAt: string | null
  uploads: number
  fetches: number
}

export type AdminAccountDetailDto = AdminAccountSummaryDto & {
  suspension: {
    reason: string
    suspendedAt: string
    suspendedById: AccountId | null
    suspendedByEmail: string | null
  } | null
  laps: AdminLapSummaryDto[]
  audit: AuditEntryDto[]
}

export type AdminRowDto = {
  accountId: AccountId
  email: string | null
  grantedAt: string
  grantedById: AccountId | null
  grantedByEmail: string | null
  suspended: boolean
}

function detailDto(detail: AuditDetail | null): AuditEntryDto['detail'] {
  if (detail === null) return null
  const dto: { reason?: string; note?: string } = {}
  if (detail.reason !== undefined) dto.reason = detail.reason
  if (detail.note !== undefined) dto.note = detail.note
  return dto.reason === undefined && dto.note === undefined ? null : dto
}

export function auditEntryDto(entry: AdminAuditEntry): AuditEntryDto {
  return {
    id: entry.id,
    type: entry.type,
    at: entry.at,
    lapId: entry.lapId,
    accountId: entry.accountId,
    actorAccountId: entry.actorAccountId,
    actorEmail: entry.actorEmail,
    accountEmail: entry.accountEmail,
    detail: detailDto(entry.detail),
  }
}

export function adminOverviewDto(overview: AdminOverview): AdminOverviewDto {
  return {
    publishedLaps: overview.publishedLaps,
    takenDownLaps: overview.takenDownLaps,
    accounts: overview.accounts,
    suspendedAccounts: overview.suspendedAccounts,
    admins: overview.admins,
    telemetryBytes: overview.telemetryBytes,
    clipBytes: overview.clipBytes,
    checks: {
      ok: overview.checks.ok,
      flagged: overview.checks.flagged,
      pending: overview.checks.pending,
    },
    recentAudit: overview.recentAudit.map(auditEntryDto),
  }
}

export function adminLapSummaryDto(lap: AdminLapSummary): AdminLapSummaryDto {
  return {
    id: lap.id,
    state: lap.state,
    lapTimeMs: lap.lapTimeMs,
    trackId: lap.trackId,
    trackLabel: lap.trackLabel,
    carName: lap.carName,
    driverPsnId: lap.driverPsnId,
    ownerId: lap.ownerId,
    ownerEmail: lap.ownerEmail,
    checked: lap.checked,
    hasClip: lap.hasClip,
    publishedAt: lap.publishedAt,
    createdAt: lap.createdAt,
  }
}

export function adminLapDetailDto(lap: AdminLapDetail): AdminLapDetailDto {
  return {
    ...adminLapSummaryDto(lap),
    spanMs: lap.spanMs,
    sampleRateHz: lap.sampleRateHz,
    carCode: lap.carCode,
    driverCountry: lap.driverCountry,
    capturedAt: lap.capturedAt,
    tyre: lap.tyre,
    tcs: lap.tcs,
    brakeBalance: lap.brakeBalance,
    event: lap.event,
    check: {
      status: lap.check.status,
      reason: lap.check.reason,
      detail: lap.check.detail,
    },
    telemetry:
      lap.telemetry === null
        ? null
        : {
            sha256: lap.telemetry.sha256,
            bytes: lap.telemetry.bytes,
            sampleCount: lap.telemetry.sampleCount,
          },
    clip: lap.clip === null ? null : { bytes: lap.clip.bytes },
    updatedAt: lap.updatedAt,
    deletedAt: lap.deletedAt,
    owner: {
      id: lap.owner.id,
      email: lap.owner.email,
      psn: lap.owner.psn,
      suspended: lap.owner.suspended,
    },
    audit: lap.audit.map(auditEntryDto),
  }
}

export function adminAccountSummaryDto(account: AdminAccountSummary): AdminAccountSummaryDto {
  return {
    id: account.id,
    email: account.email,
    psn: account.psn,
    isAdmin: account.isAdmin,
    suspended: account.suspended,
    createdAt: account.createdAt,
    lastLoginAt: account.lastLoginAt,
    uploads: account.uploads,
    fetches: account.fetches,
  }
}

export function adminAccountDetailDto(account: AdminAccountDetail): AdminAccountDetailDto {
  return {
    ...adminAccountSummaryDto(account),
    suspension:
      account.suspension === null
        ? null
        : {
            reason: account.suspension.reason,
            suspendedAt: account.suspension.suspendedAt,
            suspendedById: account.suspension.suspendedById,
            suspendedByEmail: account.suspension.suspendedByEmail,
          },
    laps: account.laps.map(adminLapSummaryDto),
    audit: account.audit.map(auditEntryDto),
  }
}

export function adminRowDto(row: AdminRow): AdminRowDto {
  return {
    accountId: row.accountId,
    email: row.email,
    grantedAt: row.grantedAt,
    grantedById: row.grantedById,
    grantedByEmail: row.grantedByEmail,
    suspended: row.suspended,
  }
}

export function adminCursorDto(cursor: AdminCursor | null): string | null {
  return cursor === null ? null : `${cursor.at}~${cursor.id}`
}
