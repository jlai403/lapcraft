import type { LapState } from '../community/state'
import type { EventRef } from '../community/values'
import type { AccountId } from '../core/account'
import type { TelemetryRefusal } from '../refusal'
import type { AuditDetail, AuditType } from './audit'

export type AdminCursor = {
  at: string
  id: string
}

export type AdminLapQuery = {
  q: string
  state: LapState | null
  after: AdminCursor | null
  limit: number
}

export type AdminAccountQuery = {
  q: string
  after: AdminCursor | null
  limit: number
}

export type AdminAuditQuery = {
  type: AuditType | null
  actor: AccountId | null
  account: AccountId | null
  lap: string | null
  after: AdminCursor | null
  limit: number
}

export type AdminAuditEntry = {
  id: string
  type: AuditType
  at: string
  lapId: string | null
  accountId: AccountId | null
  actorAccountId: AccountId | null
  actorEmail: string | null
  accountEmail: string | null
  detail: AuditDetail | null
}

export type AdminOverview = {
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
  recentAudit: AdminAuditEntry[]
}

export type AdminLapSummary = {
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

export type AdminLapDetail = AdminLapSummary & {
  spanMs: number
  sampleRateHz: number
  carCode: number
  driverCountry: string | null
  capturedAt: string
  tyre: string | null
  tcs: number | null
  brakeBalance: number | null
  event: EventRef | null
  check: {
    status: 'ok' | 'flagged' | 'pending'
    reason: TelemetryRefusal | null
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
  audit: AdminAuditEntry[]
}

export type AdminAccountSummary = {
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

export type AdminAccountDetail = AdminAccountSummary & {
  suspension: {
    reason: string
    suspendedAt: string
    suspendedById: AccountId | null
    suspendedByEmail: string | null
  } | null
  laps: AdminLapSummary[]
  audit: AdminAuditEntry[]
}

export type AdminRow = {
  accountId: AccountId
  email: string | null
  grantedAt: string
  grantedById: AccountId | null
  grantedByEmail: string | null
  suspended: boolean
}

export type AdminLapPage = {
  laps: AdminLapSummary[]
  next: AdminCursor | null
}

export type AdminAccountPage = {
  accounts: AdminAccountSummary[]
  next: AdminCursor | null
}

export type AdminAuditPage = {
  entries: AdminAuditEntry[]
  next: AdminCursor | null
}
