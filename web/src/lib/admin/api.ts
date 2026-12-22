export type LapState = 'draft' | 'stored' | 'published' | 'taken_down' | 'deleted'

export type AuditType =
  | 'published'
  | 'unpublished'
  | 'flagged'
  | 'taken_down'
  | 'restored'
  | 'reported'
  | 'suspended'
  | 'unsuspended'
  | 'admin_granted'
  | 'admin_revoked'

export type AdminEventDto = {
  id: string
  kind: 'daily' | 'time-trial' | 'championship'
  label: string
  startMs: number | null
  endMs: number | null
}

export type AuditEntryDto = {
  id: string
  type: AuditType
  at: string
  lapId: string | null
  accountId: string | null
  actorAccountId: string | null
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
  ownerId: string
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
  event: AdminEventDto | null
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
    id: string
    email: string | null
    psn: string | null
    suspended: boolean
  }
  audit: AuditEntryDto[]
}

export type AdminAccountSummaryDto = {
  id: string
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
    suspendedById: string | null
    suspendedByEmail: string | null
  } | null
  laps: AdminLapSummaryDto[]
  audit: AuditEntryDto[]
}

export type AdminRowDto = {
  accountId: string
  email: string | null
  grantedAt: string
  grantedById: string | null
  grantedByEmail: string | null
  suspended: boolean
}

export type AdminLapsQuery = {
  q?: string
  state?: LapState
  cursor?: string
  limit?: number
}

export type AdminAccountsQuery = {
  q?: string
  cursor?: string
  limit?: number
}

export type AdminAuditQuery = {
  type?: AuditType
  actor?: string
  account?: string
  lap?: string
  cursor?: string
  limit?: number
}

export type AdminLapsPage = {
  laps: AdminLapSummaryDto[]
  next: string | null
}

export type AdminAccountsPage = {
  accounts: AdminAccountSummaryDto[]
  next: string | null
}

export type AdminAuditPage = {
  entries: AuditEntryDto[]
  next: string | null
}

export type AdminApi = {
  overview: () => Promise<AdminOverviewDto>
  laps: (query?: AdminLapsQuery) => Promise<AdminLapsPage>
  lap: (id: string) => Promise<AdminLapDetailDto>
  takeDown: (id: string, input: { reason: string }) => Promise<void>
  restore: (id: string, input?: { note?: string }) => Promise<void>
  accounts: (query?: AdminAccountsQuery) => Promise<AdminAccountsPage>
  account: (id: string) => Promise<AdminAccountDetailDto>
  suspend: (id: string, input: { reason: string }) => Promise<void>
  unsuspend: (id: string, input?: { note?: string }) => Promise<void>
  admins: () => Promise<AdminRowDto[]>
  grantAdmin: (input: { email: string }) => Promise<void>
  revokeAdmin: (accountId: string) => Promise<void>
  audit: (query?: AdminAuditQuery) => Promise<AdminAuditPage>
  telemetryUrl: (lapId: string) => string
  clipUrl: (lapId: string) => string
}

const DEFAULT_API_URL = 'https://api.lapcraft.jlai.ca'

export class AdminApiError extends Error {
  readonly code: string
  readonly status: number

  constructor(code: string, status: number, message?: string) {
    super(message ?? code)
    this.name = 'AdminApiError'
    this.code = code
    this.status = status
  }
}

export function apiBaseUrl(): string {
  const configured = import.meta.env.PUBLIC_API_URL?.trim()
  const base = configured && configured.length > 0 ? configured : DEFAULT_API_URL
  return base.replace(/\/+$/, '')
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function codeFromStatus(status: number): string {
  if (status === 400 || status === 422) return 'invalid_request'
  if (status === 401) return 'unauthorized'
  if (status === 403) return 'account_suspended'
  if (status === 404) return 'not_found'
  if (status === 409) return 'conflict'
  if (status === 429) return 'rate_limited'
  return 'internal'
}

async function readError(response: Response): Promise<AdminApiError> {
  let code = codeFromStatus(response.status)
  let message = response.statusText || code
  try {
    const body: unknown = await response.json()
    if (isRecord(body) && typeof body.code === 'string') code = body.code
    if (isRecord(body) && typeof body.title === 'string') message = body.title
  } catch {
    return new AdminApiError(code, response.status, message)
  }
  return new AdminApiError(code, response.status, message)
}

function appendQuery(url: string, query?: Record<string, string | number | undefined>): string {
  if (!query) return url
  const params = new URLSearchParams()
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined) continue
    const text = String(value)
    if (text.length === 0) continue
    params.set(key, text)
  }
  const search = params.toString()
  return search.length > 0 ? `${url}?${search}` : url
}

type RequestOptions = {
  method?: string
  body?: unknown
  query?: Record<string, string | number | undefined>
}

async function request<T>(
  fetchImpl: typeof fetch,
  url: string,
  options: RequestOptions = {}
): Promise<T> {
  const target = appendQuery(url, options.query)
  const init: RequestInit = {
    method: options.method ?? 'GET',
    credentials: 'include',
  }
  if (options.body !== undefined) {
    init.headers = { 'Content-Type': 'application/json' }
    init.body = JSON.stringify(options.body)
  }
  let response: Response
  try {
    response = await fetchImpl(target, init)
  } catch {
    throw new AdminApiError('network', 0, 'Could not reach the admin API.')
  }
  if (!response.ok) throw await readError(response)
  if (response.status === 204) return undefined as T
  const text = await response.text()
  if (text.length === 0) return undefined as T
  try {
    return JSON.parse(text) as T
  } catch {
    throw new AdminApiError('invalid_response', response.status, 'The admin API returned an invalid response.')
  }
}

export function createAdminApi(baseUrl: string, fetchImpl: typeof fetch = fetch): AdminApi {
  const base = (baseUrl.trim() || DEFAULT_API_URL).replace(/\/+$/, '')
  const url = (path: string): string => `${base}${path}`
  const lapPath = (id: string): string => `/v1/admin/laps/${encodeURIComponent(id)}`
  const accountPath = (id: string): string => `/v1/admin/accounts/${encodeURIComponent(id)}`

  return {
    overview: () => request<AdminOverviewDto>(fetchImpl, url('/v1/admin/overview')),

    laps: (query = {}) =>
      request<AdminLapsPage>(fetchImpl, url('/v1/admin/laps'), {
        query: {
          q: query.q,
          state: query.state,
          cursor: query.cursor,
          limit: query.limit,
        },
      }),

    lap: (id) => request<AdminLapDetailDto>(fetchImpl, url(lapPath(id))),

    takeDown: async (id, input) => {
      await request<void>(fetchImpl, url(`${lapPath(id)}/take-down`), {
        method: 'POST',
        body: { reason: input.reason },
      })
    },

    restore: async (id, input = {}) => {
      await request<void>(fetchImpl, url(`${lapPath(id)}/restore`), {
        method: 'POST',
        body: input.note === undefined ? {} : { note: input.note },
      })
    },

    accounts: (query = {}) =>
      request<AdminAccountsPage>(fetchImpl, url('/v1/admin/accounts'), {
        query: {
          q: query.q,
          cursor: query.cursor,
          limit: query.limit,
        },
      }),

    account: (id) => request<AdminAccountDetailDto>(fetchImpl, url(accountPath(id))),

    suspend: async (id, input) => {
      await request<void>(fetchImpl, url(`${accountPath(id)}/suspend`), {
        method: 'POST',
        body: { reason: input.reason },
      })
    },

    unsuspend: async (id, input = {}) => {
      await request<void>(fetchImpl, url(`${accountPath(id)}/unsuspend`), {
        method: 'POST',
        body: input.note === undefined ? {} : { note: input.note },
      })
    },

    admins: async () => {
      const result = await request<{ admins: AdminRowDto[] }>(fetchImpl, url('/v1/admin/admins'))
      return result.admins
    },

    grantAdmin: async (input) => {
      await request<void>(fetchImpl, url('/v1/admin/admins'), {
        method: 'POST',
        body: { email: input.email },
      })
    },

    revokeAdmin: async (accountId) => {
      await request<void>(fetchImpl, url(`/v1/admin/admins/${encodeURIComponent(accountId)}`), {
        method: 'DELETE',
      })
    },

    audit: (query = {}) =>
      request<AdminAuditPage>(fetchImpl, url('/v1/admin/audit'), {
        query: {
          type: query.type,
          actor: query.actor,
          account: query.account,
          lap: query.lap,
          cursor: query.cursor,
          limit: query.limit,
        },
      }),

    telemetryUrl: (lapId) => url(`${lapPath(lapId)}/telemetry`),
    clipUrl: (lapId) => url(`${lapPath(lapId)}/clip`),
  }
}
