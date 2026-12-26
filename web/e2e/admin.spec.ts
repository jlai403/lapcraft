import { test, expect, type Page, type Route } from '@playwright/test'

type RecordedRequest = {
  method: string
  pathname: string
  search: string
  body: unknown
}

type LapState = 'draft' | 'stored' | 'published' | 'taken_down' | 'deleted'
type MutationMode =
  | 'ok'
  | 'conflict'
  | 'not_found'
  | 'invalid_request'
  | 'cannot_suspend_self'
  | 'last_admin'

type LapSummaryMock = {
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

type AccountAuditEntry = {
  id: string
  type: string
  at: string
  lapId: string | null
  accountId: string | null
  actorAccountId: string | null
  actorEmail: string | null
  accountEmail: string | null
  detail: { reason?: string; note?: string } | null
}

type AccountSummaryMock = {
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

type AccountDetailMock = AccountSummaryMock & {
  suspension: {
    reason: string
    suspendedAt: string
    suspendedById: string | null
    suspendedByEmail: string | null
  } | null
  laps: LapSummaryMock[]
  audit: AccountAuditEntry[]
}

type AdminRowMock = {
  accountId: string
  email: string | null
  grantedAt: string
  grantedById: string | null
  grantedByEmail: string | null
  suspended: boolean
}

type LapAuditEntry = {
  id: string
  type: string
  at: string
  lapId: string
  accountId: string
  actorAccountId: string
  actorEmail: string
  accountEmail: string
  detail: { reason?: string; note?: string } | null
}

type LapDetailMock = {
  id: string
  state: LapState
  lapTimeMs: number
  trackId: string
  trackLabel: string
  carName: string
  driverPsnId: string | null
  ownerId: string
  ownerEmail: string
  checked: 'ok' | 'flagged' | 'pending'
  hasClip: boolean
  publishedAt: string | null
  createdAt: string
  spanMs: number
  sampleRateHz: number
  carCode: number
  driverCountry: string | null
  capturedAt: string
  tyre: string | null
  tcs: number | null
  brakeBalance: number | null
  event: null
  check: { status: 'ok' | 'flagged' | 'pending'; reason: string | null; detail: string | null }
  telemetry: { sha256: string; bytes: number; sampleCount: number } | null
  clip: { bytes: number } | null
  updatedAt: string
  deletedAt: string | null
  owner: { id: string; email: string; psn: string; suspended: boolean }
  audit: LapAuditEntry[]
}

type AdminMock = {
  signedIn: boolean
  passkeys: boolean
  overview: 'ok' | 'not-found' | 'suspended'
  audit: 'ok' | 'empty' | 'error'
  laps: 'ok' | 'empty' | 'error'
  mutation: MutationMode
  lapDetail: LapDetailMock
  accounts: AccountSummaryMock[]
  accountDetails: Record<string, AccountDetailMock>
  admins: AdminRowMock[]
  requests: RecordedRequest[]
  overviewCalls: number
  signOutCalls: number
  signOutFails: boolean
}

const user = {
  id: 'acct-1',
  email: 'admin@example.com',
  name: 'Admin',
  emailVerified: true,
  image: null,
  createdAt: '2026-12-01T00:00:00.000Z',
  updatedAt: '2026-12-01T00:00:00.000Z',
}

const session = {
  id: 'sess-1',
  token: 'token-1',
  userId: 'acct-1',
  expiresAt: '2027-01-01T00:00:00.000Z',
  createdAt: '2026-12-01T00:00:00.000Z',
  updatedAt: '2026-12-01T00:00:00.000Z',
  ipAddress: '127.0.0.1',
  userAgent: 'playwright',
}

const recentAudit = [
  {
    id: 'audit-recent-1',
    type: 'taken_down',
    at: '2026-12-20T10:00:00.000Z',
    lapId: 'lap-1',
    accountId: 'acct-owner',
    actorAccountId: 'acct-1',
    actorEmail: 'admin@example.com',
    accountEmail: 'owner@example.com',
    detail: { reason: 'spam' },
  },
  {
    id: 'audit-recent-2',
    type: 'suspended',
    at: '2026-12-19T09:00:00.000Z',
    lapId: null,
    accountId: 'acct-other',
    actorAccountId: null,
    actorEmail: null,
    accountEmail: null,
    detail: { note: 'appeal pending' },
  },
]

const auditEntries = [
  {
    id: 'audit-1',
    type: 'taken_down',
    at: '2026-12-20T10:00:00.000Z',
    lapId: 'lap-1',
    accountId: 'acct-owner',
    actorAccountId: 'acct-1',
    actorEmail: 'admin@example.com',
    accountEmail: 'owner@example.com',
    detail: { reason: 'spam', note: 'seen on board' },
  },
  {
    id: 'audit-2',
    type: 'admin_revoked',
    at: '2026-12-19T08:00:00.000Z',
    lapId: null,
    accountId: 'acct-plain',
    actorAccountId: 'acct-actor',
    actorEmail: null,
    accountEmail: null,
    detail: { note: 'removed by operator' },
  },
]

const nextAuditEntry = {
  id: 'audit-3',
  type: 'published',
  at: '2026-12-18T07:00:00.000Z',
  lapId: 'lap-2',
  accountId: 'acct-owner',
  actorAccountId: null,
  actorEmail: null,
  accountEmail: 'owner@example.com',
  detail: null,
}

const overview = {
  publishedLaps: 12,
  takenDownLaps: 2,
  accounts: 40,
  suspendedAccounts: 1,
  admins: 3,
  telemetryBytes: 123456,
  clipBytes: 654321,
  checks: { ok: 30, flagged: 4, pending: 6 },
  recentAudit,
}

const lapSummaryPublished = {
  id: 'lap-1',
  state: 'published' as const,
  lapTimeMs: 134567,
  trackId: 'suzuka',
  trackLabel: 'Suzuka Circuit',
  carName: 'Dallara SF23',
  driverPsnId: 'Grid_Racer',
  ownerId: 'acct-owner',
  ownerEmail: 'owner@example.com',
  checked: 'ok' as const,
  hasClip: true,
  publishedAt: '2026-12-20T00:00:00.000Z',
  createdAt: '2026-12-11T00:00:00.000Z',
}

const lapSummaryFlagged = {
  id: 'lap-flagged',
  state: 'stored' as const,
  lapTimeMs: 143210,
  trackId: 'spa',
  trackLabel: 'Spa-Francorchamps',
  carName: 'McLaren F1 GTR',
  driverPsnId: 'Other_Driver',
  ownerId: 'acct-other',
  ownerEmail: 'other@example.com',
  checked: 'flagged' as const,
  hasClip: false,
  publishedAt: null,
  createdAt: '2026-12-12T00:00:00.000Z',
}

const lapSummaryNext = {
  id: 'lap-2',
  state: 'taken_down' as const,
  lapTimeMs: 98001,
  trackId: 'monza',
  trackLabel: 'Autodromo Nazionale Monza',
  carName: 'Ferrari 458',
  driverPsnId: 'Third_Driver',
  ownerId: 'acct-third',
  ownerEmail: 'third@example.com',
  checked: 'ok' as const,
  hasClip: true,
  publishedAt: '2026-12-19T00:00:00.000Z',
  createdAt: '2026-12-10T00:00:00.000Z',
}

const publishedAudit: LapAuditEntry = {
  id: 'audit-lap-0',
  type: 'published',
  at: '2026-12-20T00:01:00.000Z',
  lapId: 'lap-1',
  accountId: 'acct-owner',
  actorAccountId: 'acct-owner',
  actorEmail: 'owner@example.com',
  accountEmail: 'owner@example.com',
  detail: null,
}

const accountAuditEntry: AccountAuditEntry = {
  id: 'audit-account-1',
  type: 'suspended',
  at: '2026-12-20T12:00:00.000Z',
  lapId: null,
  accountId: 'acct-owner',
  actorAccountId: 'acct-1',
  actorEmail: 'admin@example.com',
  accountEmail: 'owner@example.com',
  detail: { reason: 'payment fraud' },
}

const accountOwnerSummary: AccountSummaryMock = {
  id: 'acct-owner',
  email: 'owner@example.com',
  psn: 'Speedy_One',
  isAdmin: false,
  suspended: true,
  createdAt: '2026-12-01T09:00:00.000Z',
  lastLoginAt: '2026-12-19T12:15:00.000Z',
  uploads: 7,
  fetches: 3,
}

const accountSecondSummary: AccountSummaryMock = {
  id: 'acct-second',
  email: 'second@example.com',
  psn: 'Second_Racer',
  isAdmin: true,
  suspended: false,
  createdAt: '2026-12-05T10:00:00.000Z',
  lastLoginAt: null,
  uploads: 2,
  fetches: 1,
}

function makeAccountDetail(suspended: boolean): AccountDetailMock {
  return {
    ...accountOwnerSummary,
    suspended,
    suspension: suspended
      ? {
          reason: 'payment fraud',
          suspendedAt: '2026-12-20T12:00:00.000Z',
          suspendedById: 'acct-1',
          suspendedByEmail: 'admin@example.com',
        }
      : null,
    laps: [lapSummaryPublished],
    audit: suspended ? [accountAuditEntry] : [],
  }
}

const adminRows: AdminRowMock[] = [
  {
    accountId: 'acct-1',
    email: 'admin@example.com',
    grantedAt: '2026-12-01T08:00:00.000Z',
    grantedById: null,
    grantedByEmail: null,
    suspended: false,
  },
  {
    accountId: 'acct-second-admin',
    email: 'second-admin@example.com',
    grantedAt: '2026-12-10T08:30:00.000Z',
    grantedById: 'acct-1',
    grantedByEmail: 'admin@example.com',
    suspended: true,
  },
]

function makeLapDetail(state: LapState): LapDetailMock {
  const deleted = state === 'deleted'
  return {
    ...lapSummaryPublished,
    state,
    driverPsnId: deleted ? null : lapSummaryPublished.driverPsnId,
    hasClip: deleted ? false : lapSummaryPublished.hasClip,
    spanMs: 134567,
    sampleRateHz: 60,
    carCode: 3529,
    driverCountry: 'GB',
    capturedAt: '2026-12-11T20:00:00.000Z',
    tyre: 'RS',
    tcs: 0,
    brakeBalance: 0,
    event: null,
    check: { status: 'ok', reason: null, detail: null },
    telemetry: deleted ? null : { sha256: 'a'.repeat(64), bytes: 4096, sampleCount: 8074 },
    clip: deleted ? null : { bytes: 2048 },
    updatedAt: '2026-12-20T00:00:00.000Z',
    deletedAt: deleted ? '2026-12-21T00:00:00.000Z' : null,
    owner: { id: 'acct-owner', email: 'owner@example.com', psn: 'Speedy_One', suspended: false },
    audit: [publishedAudit],
  }
}

const flaggedLapDetail: LapDetailMock = {
  ...lapSummaryFlagged,
  spanMs: 143210,
  sampleRateHz: 60,
  carCode: 3529,
  driverCountry: 'FR',
  capturedAt: '2026-12-12T20:00:00.000Z',
  tyre: 'RM',
  tcs: 1,
  brakeBalance: 2,
  event: null,
  check: {
    status: 'flagged',
    reason: 'timer_mismatch',
    detail: 'The lap timer ends 120 ms away from the reported time.',
  },
  telemetry: { sha256: 'b'.repeat(64), bytes: 4096, sampleCount: 8593 },
  clip: null,
  updatedAt: '2026-12-12T00:00:00.000Z',
  deletedAt: null,
  owner: { id: 'acct-other', email: 'other@example.com', psn: 'Other_Driver', suspended: false },
  audit: [],
}

function corsHeaders(route: Route): Record<string, string> {
  const origin = route.request().headers()['origin'] ?? 'http://localhost:4321'
  return {
    'access-control-allow-origin': origin,
    'access-control-allow-credentials': 'true',
    vary: 'Origin',
  }
}

async function fulfillJson(route: Route, body: unknown, status = 200): Promise<void> {
  await route.fulfill({
    status,
    headers: { ...corsHeaders(route), 'content-type': 'application/json' },
    body: JSON.stringify(body),
  })
}

async function fulfillPreflight(route: Route): Promise<void> {
  const headers = route.request().headers()
  await route.fulfill({
    status: 204,
    headers: {
      ...corsHeaders(route),
      'access-control-allow-methods': 'GET, POST, DELETE, OPTIONS',
      'access-control-allow-headers': headers['access-control-request-headers'] ?? 'content-type',
      'access-control-max-age': '600',
    },
  })
}

function record(state: AdminMock, route: Route): void {
  const request = route.request()
  let body: unknown = null
  try {
    body = request.postDataJSON()
  } catch {
    body = request.postData() ?? null
  }
  const url = new URL(request.url())
  state.requests.push({
    method: request.method(),
    pathname: url.pathname,
    search: url.search,
    body,
  })
}

async function mockAdminApi(
  page: Page,
  options: Partial<
    Pick<AdminMock, 'signedIn' | 'passkeys' | 'overview' | 'audit' | 'laps' | 'mutation' | 'signOutFails'>
  > & { lapState?: LapState } = {}
): Promise<AdminMock> {
  const state: AdminMock = {
    signedIn: options.signedIn ?? false,
    passkeys: options.passkeys ?? false,
    overview: options.overview ?? 'ok',
    audit: options.audit ?? 'ok',
    laps: options.laps ?? 'ok',
    mutation: options.mutation ?? 'ok',
    lapDetail: makeLapDetail(options.lapState ?? 'published'),
    accounts: [accountOwnerSummary, accountSecondSummary],
    accountDetails: { 'acct-owner': makeAccountDetail(true) },
    admins: adminRows.map((row) => ({ ...row })),
    requests: [],
    overviewCalls: 0,
    signOutCalls: 0,
    signOutFails: options.signOutFails ?? false,
  }

  await page.route('**/api/auth/**', async (route) => {
    if (route.request().method() === 'OPTIONS') return fulfillPreflight(route)
    record(state, route)
    const pathname = new URL(route.request().url()).pathname
    if (pathname === '/api/auth/get-session') {
      return fulfillJson(route, state.signedIn ? { session, user } : null)
    }
    if (pathname === '/api/auth/email-otp/send-verification-otp') {
      return fulfillJson(route, { success: true })
    }
    if (pathname === '/api/auth/sign-in/email-otp') {
      state.signedIn = true
      return fulfillJson(route, { token: session.token, user })
    }
    if (pathname === '/api/auth/sign-out') {
      if (state.signOutFails) return fulfillJson(route, { code: 'internal' }, 500)
      state.signedIn = false
      state.signOutCalls += 1
      return fulfillJson(route, { success: true })
    }
    return fulfillJson(route, {})
  })

  await page.route('**/v1/auth/config', async (route) => {
    if (route.request().method() === 'OPTIONS') return fulfillPreflight(route)
    return fulfillJson(route, { passkeys: state.passkeys })
  })

  await page.route('**/v1/admin/**', async (route) => {
    if (route.request().method() === 'OPTIONS') return fulfillPreflight(route)
    record(state, route)
    const pathname = new URL(route.request().url()).pathname
    if (pathname === '/v1/admin/overview') {
      state.overviewCalls += 1
      if (state.overview === 'not-found') return fulfillJson(route, { code: 'not_found' }, 404)
      if (state.overview === 'suspended') return fulfillJson(route, { code: 'account_suspended' }, 403)
      return fulfillJson(route, overview)
    }
    if (pathname === '/v1/admin/audit') {
      if (state.audit === 'error') return fulfillJson(route, { code: 'internal' }, 500)
      if (state.audit === 'empty') return fulfillJson(route, { entries: [], next: null })
      const cursor = new URL(route.request().url()).searchParams.get('cursor')
      if (cursor === 'cursor-1') return fulfillJson(route, { entries: [nextAuditEntry], next: null })
      return fulfillJson(route, { entries: auditEntries, next: 'cursor-1' })
    }
    if (pathname === '/v1/admin/laps') {
      if (state.laps === 'error') return fulfillJson(route, { code: 'internal' }, 500)
      if (state.laps === 'empty') return fulfillJson(route, { laps: [], next: null })
      const cursor = new URL(route.request().url()).searchParams.get('cursor')
      if (cursor === 'cursor-laps') return fulfillJson(route, { laps: [lapSummaryNext], next: null })
      return fulfillJson(route, {
        laps: [lapSummaryPublished, lapSummaryFlagged],
        next: 'cursor-laps',
      })
    }
    if (pathname === '/v1/admin/laps/lap-flagged') {
      return fulfillJson(route, flaggedLapDetail)
    }
    if (pathname === '/v1/admin/laps/lap-1') {
      return fulfillJson(route, state.lapDetail)
    }
    if (pathname === '/v1/admin/laps/lap-1/clip') {
      return route.fulfill({
        status: 200,
        headers: { ...corsHeaders(route), 'content-type': 'video/mp4' },
        body: '',
      })
    }
    if (pathname === '/v1/admin/laps/lap-1/telemetry') {
      return route.fulfill({
        status: 200,
        headers: { ...corsHeaders(route), 'content-type': 'application/octet-stream' },
        body: 'telemetry',
      })
    }
    if (pathname === '/v1/admin/laps/lap-1/take-down' || pathname === '/v1/admin/laps/lap-1/restore') {
      if (state.mutation === 'conflict') return fulfillJson(route, { code: 'conflict' }, 409)
      if (state.mutation === 'not_found') return fulfillJson(route, { code: 'not_found' }, 404)
      if (state.mutation === 'invalid_request') {
        return fulfillJson(route, { code: 'invalid_request' }, 400)
      }
      const request = state.requests.at(-1)
      const body = (request?.body ?? {}) as { reason?: string; note?: string }
      if (pathname.endsWith('/take-down')) {
        state.lapDetail = {
          ...state.lapDetail,
          state: 'taken_down',
          updatedAt: '2026-12-21T01:00:00.000Z',
          audit: [
            {
              id: 'audit-lap-take-down',
              type: 'taken_down',
              at: '2026-12-21T01:00:00.000Z',
              lapId: 'lap-1',
              accountId: 'acct-owner',
              actorAccountId: 'acct-1',
              actorEmail: 'admin@example.com',
              accountEmail: 'owner@example.com',
              detail: { reason: body.reason },
            },
            ...state.lapDetail.audit,
          ],
        }
      } else {
        state.lapDetail = {
          ...state.lapDetail,
          state: 'published',
          updatedAt: '2026-12-21T01:00:00.000Z',
          audit: [
            {
              id: 'audit-lap-restore',
              type: 'restored',
              at: '2026-12-21T01:00:00.000Z',
              lapId: 'lap-1',
              accountId: 'acct-owner',
              actorAccountId: 'acct-1',
              actorEmail: 'admin@example.com',
              accountEmail: 'owner@example.com',
              detail: body.note ? { note: body.note } : null,
            },
            ...state.lapDetail.audit,
          ],
        }
      }
      return fulfillJson(route, { ok: true })
    }
    if (pathname === '/v1/admin/accounts') {
      const params = new URL(route.request().url()).searchParams
      const q = (params.get('q') ?? '').trim().toLowerCase()
      const accounts =
        q.length === 0
          ? state.accounts
          : state.accounts.filter((account) =>
              [account.id, account.email ?? '', account.psn ?? ''].some((value) =>
                value.toLowerCase().includes(q)
              )
            )
      return fulfillJson(route, { accounts, next: null })
    }
    const suspendMatch = pathname.match(/^\/v1\/admin\/accounts\/([^/]+)\/(suspend|unsuspend)$/)
    if (suspendMatch) {
      const targetId = decodeURIComponent(suspendMatch[1] ?? '')
      const action = suspendMatch[2]
      if (action === 'suspend' && state.mutation === 'cannot_suspend_self') {
        return fulfillJson(route, { code: 'cannot_suspend_self' }, 409)
      }
      if (state.mutation === 'conflict') return fulfillJson(route, { code: 'conflict' }, 409)
      if (state.mutation === 'not_found') return fulfillJson(route, { code: 'not_found' }, 404)
      if (state.mutation === 'invalid_request') {
        return fulfillJson(route, { code: 'invalid_request' }, 400)
      }
      const detail = state.accountDetails[targetId]
      if (!detail) return fulfillJson(route, { code: 'not_found' }, 404)
      const body = (state.requests.at(-1)?.body ?? {}) as { reason?: string; note?: string }
      const updated: AccountDetailMock =
        action === 'suspend'
          ? {
              ...detail,
              suspended: true,
              suspension: {
                reason: body.reason ?? '',
                suspendedAt: '2026-12-21T02:00:00.000Z',
                suspendedById: 'acct-1',
                suspendedByEmail: 'admin@example.com',
              },
            }
          : { ...detail, suspended: false, suspension: null }
      state.accountDetails[targetId] = updated
      state.accounts = state.accounts.map((account) =>
        account.id === targetId ? { ...account, suspended: updated.suspended } : account
      )
      return fulfillJson(route, { ok: true })
    }
    const accountMatch = pathname.match(/^\/v1\/admin\/accounts\/([^/]+)$/)
    if (accountMatch) {
      const targetId = decodeURIComponent(accountMatch[1] ?? '')
      const detail = state.accountDetails[targetId]
      if (!detail) return fulfillJson(route, { code: 'not_found' }, 404)
      return fulfillJson(route, detail)
    }
    if (pathname === '/v1/admin/admins') {
      const method = route.request().method()
      if (method === 'GET') return fulfillJson(route, { admins: state.admins })
      if (method === 'POST') {
        if (state.mutation === 'not_found') return fulfillJson(route, { code: 'not_found' }, 404)
        if (state.mutation === 'invalid_request') {
          return fulfillJson(route, { code: 'invalid_request' }, 400)
        }
        if (state.mutation === 'conflict') return fulfillJson(route, { code: 'conflict' }, 409)
        const body = (state.requests.at(-1)?.body ?? {}) as { email?: string }
        const email = (body.email ?? '').trim().toLowerCase()
        const accountId = `acct-${email.split('@')[0] ?? 'new'}`
        state.admins = [
          ...state.admins,
          {
            accountId,
            email,
            grantedAt: '2026-12-21T03:00:00.000Z',
            grantedById: 'acct-1',
            grantedByEmail: 'admin@example.com',
            suspended: false,
          },
        ]
        return fulfillJson(route, { ok: true })
      }
    }
    const revokeMatch = pathname.match(/^\/v1\/admin\/admins\/([^/]+)$/)
    if (revokeMatch) {
      if (state.mutation === 'last_admin') return fulfillJson(route, { code: 'last_admin' }, 409)
      if (state.mutation === 'not_found') return fulfillJson(route, { code: 'not_found' }, 404)
      if (state.mutation === 'invalid_request') {
        return fulfillJson(route, { code: 'invalid_request' }, 400)
      }
      const targetId = decodeURIComponent(revokeMatch[1] ?? '')
      const exists = state.admins.some((admin) => admin.accountId === targetId)
      if (!exists) return fulfillJson(route, { code: 'not_found' }, 404)
      state.admins = state.admins.filter((admin) => admin.accountId !== targetId)
      return fulfillJson(route, { ok: true })
    }
    return fulfillJson(route, { code: 'not_found' }, 404)
  })

  return state
}

async function hasOverflow(page: Page): Promise<boolean> {
  return page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth)
}

function formattedDateTime(iso: string): string {
  return new Date(iso).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' })
}

test('signed out admin shows the sign in form without site chrome', async ({ page }) => {
  await mockAdminApi(page)
  await page.goto('/admin')
  await expect(page.getByRole('heading', { level: 1, name: 'LapCraft Admin' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByLabel('Email')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Send code' })).toBeVisible()
  await expect(page.locator('nav')).toHaveCount(0)
  await expect(page.locator('footer')).toHaveCount(0)
  await expect(page.getByRole('link', { name: 'Download' })).toHaveCount(0)
  await expect(page.getByRole('link', { name: 'Guide' })).toHaveCount(0)
})

test('email code sign in calls auth endpoints then loads overview', async ({ page }) => {
  const state = await mockAdminApi(page)
  await page.goto('/admin')
  await page.getByLabel('Email').fill('admin@example.com')
  await page.getByRole('button', { name: 'Send code' }).click()
  await expect(page.getByLabel('Verification code')).toBeVisible()

  const send = state.requests.find((r) => r.pathname === '/api/auth/email-otp/send-verification-otp')
  expect(send).toBeDefined()
  expect(send?.method).toBe('POST')
  expect(send?.body).toEqual({ email: 'admin@example.com', type: 'sign-in' })

  await page.getByLabel('Verification code').fill('123456')
  await page.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()

  const verify = state.requests.find((r) => r.pathname === '/api/auth/sign-in/email-otp')
  expect(verify).toBeDefined()
  expect(verify?.method).toBe('POST')
  expect(verify?.body).toEqual({ email: 'admin@example.com', otp: '123456' })
  expect(state.requests.some((r) => r.pathname === '/v1/admin/overview')).toBe(true)
  expect(state.overviewCalls).toBeGreaterThan(0)
})

test('signed in non-admin sees no access and can sign out', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true, overview: 'not-found' })
  await page.goto('/admin')
  await expect(page.getByText('This account does not have access.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible()
  await expect(page.locator('nav')).toHaveCount(0)
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(state.signOutCalls).toBe(1)
})

test('admin page is noindex and uses the dark app shell', async ({ page }) => {
  await mockAdminApi(page)
  await page.goto('/admin')
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute('content', 'noindex, nofollow')
  await expect(page.getByRole('heading', { level: 1, name: 'LapCraft Admin' })).toBeVisible()
  const shell = await page.evaluate(() => {
    const body = getComputedStyle(document.body)
    const grain = getComputedStyle(document.body, '::before')
    const root = getComputedStyle(document.documentElement)
    return {
      background: body.backgroundColor,
      grain: grain.backgroundImage,
      font: body.fontFamily,
      bg: root.getPropertyValue('--bg').trim(),
      scheme: root.colorScheme,
      themeColor: document.querySelector('meta[name="theme-color"]')?.getAttribute('content'),
    }
  })
  expect(shell.bg).toBe('#0d1114')
  expect(shell.background).toBe('rgb(13, 17, 20)')
  expect(shell.grain).toBe('none')
  expect(shell.font).toContain('Geist Sans')
  expect(shell.scheme).toContain('dark')
  expect(shell.themeColor).toBe('#0d1114')
})

test('passkey button follows the auth config', async ({ page }) => {
  const state = await mockAdminApi(page, { passkeys: false })
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign in with a passkey' })).toHaveCount(0)
  state.passkeys = true
  await page.reload()
  await expect(page.getByRole('button', { name: 'Sign in with a passkey' })).toBeVisible()
})

test('mobile viewport has no horizontal overflow', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const state = await mockAdminApi(page)
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)
  state.signedIn = true
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)

  const routes: Array<{ hash: string; heading: string }> = [
    { hash: '#/audit', heading: 'Audit log' },
    { hash: '#/laps', heading: 'Laps' },
    { hash: '#/laps/lap-1', heading: 'Lap detail' },
    { hash: '#/accounts', heading: 'Accounts' },
    { hash: '#/accounts/acct-owner', heading: 'Account detail' },
    { hash: '#/admins', heading: 'Admins' },
  ]
  for (const route of routes) {
    await page.goto(`/admin${route.hash}`)
    await expect(page.getByRole('heading', { name: route.heading, exact: true })).toBeVisible()
    expect(await hasOverflow(page)).toBe(false)
  }
})

test('narrow mobile viewport has no horizontal overflow', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 780 })
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)

  for (const hash of ['#/laps', '#/laps/lap-1', '#/accounts', '#/accounts/acct-owner', '#/admins', '#/audit']) {
    await page.goto(`/admin${hash}`)
    expect(await hasOverflow(page)).toBe(false)
  }
})

test('mobile navigation uses bottom tabs with touch-sized targets', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()

  const tabbar = page.locator('.admin-tabbar')
  await expect(tabbar).toBeVisible()
  await expect(page.locator('.admin-nav')).toBeHidden()
  const tabs = tabbar.getByRole('link')
  await expect(tabs).toHaveCount(5)

  const boxes = await tabs.evaluateAll((elements) =>
    elements.map((element) => {
      const box = element.getBoundingClientRect()
      return { width: box.width, height: box.height }
    }),
  )
  for (const box of boxes) {
    expect(box.width).toBeGreaterThanOrEqual(44)
    expect(box.height).toBeGreaterThanOrEqual(44)
  }
  expect(await tabbar.evaluate((element) => getComputedStyle(element).position)).toBe('fixed')

  await tabbar.getByRole('link', { name: 'Accounts', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Accounts', exact: true })).toBeVisible()
  await expect(tabbar.getByRole('link', { name: 'Accounts', exact: true })).toHaveAttribute(
    'aria-current',
    'page',
  )
})

test('mobile filters and inputs use touch-friendly sizing', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/laps')
  await expect(page.getByRole('heading', { name: 'Laps', exact: true })).toBeVisible()

  const search = page.getByLabel('Search')
  expect(await search.evaluate((element) => getComputedStyle(element).fontSize)).toBe('16px')
  const form = page.locator('.paper-filter-bar')
  const boxes = await form
    .locator('.paper-input, .paper-select, .paper-btn')
    .evaluateAll((elements) =>
      elements.map((element) => {
        const box = element.getBoundingClientRect()
        return { width: box.width, height: box.height }
      }),
    )
  for (const box of boxes) {
    expect(box.height).toBeGreaterThanOrEqual(44)
  }
  const formWidth = await form.evaluate((element) => element.getBoundingClientRect().width)
  expect(boxes.at(-1)?.width).toBeGreaterThanOrEqual(formWidth - 2)
})

test('confirm dialog becomes a bottom sheet on phones', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const state = await mockAdminApi(page, { signedIn: true })
  state.accountDetails['acct-owner'] = makeAccountDetail(false)
  await page.goto('/admin#/accounts/acct-owner')
  await page.getByRole('button', { name: 'Suspend', exact: true }).click()
  const dialog = page.locator('.paper-dialog')
  await expect(dialog).toBeVisible()
  await dialog.evaluate((element) => Promise.all(element.getAnimations().map((animation) => animation.finished)))
  const box = await dialog.evaluate((element) => {
    const rect = element.getBoundingClientRect()
    return {
      left: rect.left,
      right: rect.right,
      bottom: rect.bottom,
      width: rect.width,
      height: rect.height,
      viewportWidth: window.innerWidth,
      viewportHeight: window.innerHeight,
      radius: getComputedStyle(element).borderTopLeftRadius,
    }
  })
  expect(box.left).toBeGreaterThanOrEqual(0)
  expect(box.right).toBeLessThanOrEqual(box.viewportWidth)
  expect(box.bottom).toBeLessThanOrEqual(box.viewportHeight)
  expect(box.viewportHeight - box.bottom).toBeLessThanOrEqual(1)
  expect(box.width).toBeGreaterThanOrEqual(box.viewportWidth - 1)
  expect(box.height).toBeLessThanOrEqual(box.viewportHeight * 0.9 + 1)
  expect(box.radius).toBe('22px')
})

test('dashboard renders counts, storage totals, verdict buckets and recent audit', async ({ page }) => {
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()

  const statValue = (label: string) =>
    page
      .locator('.paper-stat')
      .filter({ has: page.locator('.paper-stat-label', { hasText: new RegExp(`^${label}$`) }) })
      .locator('.paper-stat-value')

  await expect(statValue('Published laps')).toHaveText('12')
  await expect(statValue('Taken down laps')).toHaveText('2')
  await expect(statValue('Accounts')).toHaveText('40')
  await expect(statValue('Suspended accounts')).toHaveText('1')
  await expect(statValue('Admins')).toHaveText('3')
  await expect(statValue('Telemetry storage')).toHaveText('120.6 KiB')
  await expect(statValue('Clip storage')).toHaveText('639 KiB')

  const verdicts = page.getByRole('list', { name: 'Telemetry check verdicts' })
  await expect(verdicts.getByRole('listitem').filter({ hasText: 'Ok' })).toContainText('30')
  await expect(verdicts.getByRole('listitem').filter({ hasText: 'Flagged' })).toContainText('4')
  await expect(verdicts.getByRole('listitem').filter({ hasText: 'Pending' })).toContainText('6')

  const recent = page.getByRole('region', { name: 'Recent audit activity' })
  await expect(recent).toContainText('Taken down')
  await expect(recent).toContainText('admin@example.com')
  await expect(recent).toContainText('owner@example.com')
  await expect(recent).toContainText('Reason: spam')
  await expect(recent.getByRole('link', { name: 'lap-1' })).toHaveAttribute('href', '#/laps/lap-1')
  await expect(recent.getByRole('link', { name: 'owner@example.com' })).toHaveAttribute(
    'href',
    '#/accounts/acct-owner',
  )
  await expect(recent).toContainText('Suspended')
  await expect(recent.getByRole('link', { name: 'acct-other' })).toHaveAttribute(
    'href',
    '#/accounts/acct-other',
  )
  await expect(recent).toContainText('Note: appeal pending')
})

test('audit log sends filters, renders details and loads the next page with the cursor', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/audit')
  await expect(page.getByRole('heading', { name: 'Audit log' })).toBeVisible()

  const table = page.getByRole('table')
  await expect(table.getByText('admin@example.com')).toBeVisible()
  await expect(table.getByText('owner@example.com')).toBeVisible()
  await expect(table.getByText('Reason: spam')).toBeVisible()
  await expect(table.getByText('Note: seen on board')).toBeVisible()
  await expect(table.getByText('acct-actor')).toBeVisible()
  await expect(table.getByText('acct-plain')).toBeVisible()
  await expect(table.getByText('Note: removed by operator')).toBeVisible()

  await page.getByLabel('Type').selectOption('taken_down')
  await page.getByLabel('Actor id').fill('acct-1')
  await page.getByLabel('Account id').fill('acct-owner')
  await page.getByRole('button', { name: 'Apply filters' }).click()

  const auditRequests = () => state.requests.filter((request) => request.pathname === '/v1/admin/audit')
  await expect.poll(() => auditRequests().length).toBe(2)
  const filtered = new URLSearchParams(auditRequests().at(-1)?.search ?? '')
  expect(filtered.get('type')).toBe('taken_down')
  expect(filtered.get('actor')).toBe('acct-1')
  expect(filtered.get('account')).toBe('acct-owner')
  expect(filtered.get('cursor')).toBeNull()

  await page.getByRole('button', { name: 'Load more' }).click()
  await expect.poll(() => auditRequests().length).toBe(3)
  const more = new URLSearchParams(auditRequests().at(-1)?.search ?? '')
  expect(more.get('cursor')).toBe('cursor-1')
  expect(more.get('type')).toBe('taken_down')
  expect(more.get('actor')).toBe('acct-1')
  expect(more.get('account')).toBe('acct-owner')
  await expect(table.getByRole('link', { name: 'lap-2' })).toHaveAttribute('href', '#/laps/lap-2')
  await expect(table.getByText('admin@example.com')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Load more' })).toHaveCount(0)
})

test('audit log shows empty and error states', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true, audit: 'empty' })
  await page.goto('/admin#/audit')
  await expect(page.getByText('No audit entries match these filters.')).toBeVisible()

  state.audit = 'error'
  await page.getByRole('button', { name: 'Apply filters' }).click()
  await expect(page.getByRole('alert')).toHaveText('Could not load the audit log. Try again.')
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible()
})

test('lap search sends filters, renders badges and loads the next page with the cursor', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/laps')
  await expect(page.getByRole('heading', { name: 'Laps' })).toBeVisible()
  await expect(page.getByText('Search and review laps across every state.')).toBeVisible()
  await expect(page.getByPlaceholder('Lap id, owner email, driver PSN or track id')).toBeVisible()

  const table = page.getByRole('table')
  const publishedRow = table.locator('tbody tr').filter({ hasText: 'lap-1' })
  await expect(publishedRow.getByText('Suzuka Circuit')).toBeVisible()
  await expect(publishedRow.getByText('Published', { exact: true })).toBeVisible()
  await expect(publishedRow.getByText('Ok', { exact: true })).toBeVisible()
  const flaggedRow = table.locator('tbody tr').filter({ hasText: 'lap-flagged' })
  await expect(flaggedRow.getByText('Spa-Francorchamps')).toBeVisible()
  await expect(flaggedRow.getByText('Stored', { exact: true })).toBeVisible()
  await expect(flaggedRow.getByText('Flagged', { exact: true })).toBeVisible()

  await page.getByLabel('Search').fill('suzuka')
  await page.getByLabel('State').selectOption('published')
  await page.getByRole('button', { name: 'Search' }).click()

  const lapRequests = () => state.requests.filter((request) => request.pathname === '/v1/admin/laps')
  await expect.poll(() => lapRequests().length).toBe(2)
  const filtered = new URLSearchParams(lapRequests().at(-1)?.search ?? '')
  expect(filtered.get('q')).toBe('suzuka')
  expect(filtered.get('state')).toBe('published')
  expect(filtered.get('cursor')).toBeNull()

  await page.getByRole('button', { name: 'Load more' }).click()
  await expect.poll(() => lapRequests().length).toBe(3)
  const more = new URLSearchParams(lapRequests().at(-1)?.search ?? '')
  expect(more.get('q')).toBe('suzuka')
  expect(more.get('state')).toBe('published')
  expect(more.get('cursor')).toBe('cursor-laps')
  const nextRow = table.locator('tbody tr').filter({ hasText: 'lap-2' })
  await expect(nextRow.getByText('Taken down', { exact: true })).toBeVisible()
  await expect(nextRow.getByRole('link', { name: 'lap-2' })).toHaveAttribute('href', '#/laps/lap-2')
  await expect(page.getByRole('button', { name: 'Load more' })).toHaveCount(0)
})

test('lap detail shows owner, check detail, lazy clip player and telemetry download', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/laps')
  await page.getByRole('link', { name: 'lap-1' }).click()
  await expect(page).toHaveURL(/#\/laps\/lap-1$/)
  await expect(page.getByRole('heading', { name: 'Lap detail' })).toBeVisible()

  const facts = page.getByRole('region', { name: 'Lap and owner' })
  await expect(facts.getByText('Suzuka Circuit')).toBeVisible()
  await expect(facts.getByRole('link', { name: 'owner@example.com' })).toHaveAttribute(
    'href',
    '#/accounts/acct-owner'
  )

  const telemetry = page.getByRole('link', { name: 'Download telemetry' })
  await expect(telemetry).toHaveAttribute('href', /\/v1\/admin\/laps\/lap-1\/telemetry$/)
  await expect(telemetry).toHaveAttribute('download', '')

  await expect(page.locator('video')).toHaveCount(0)
  expect(state.requests.filter((request) => request.pathname === '/v1/admin/laps/lap-1/clip')).toHaveLength(0)
  await page.getByRole('button', { name: 'Load clip' }).click()
  const video = page.locator('video')
  await expect(video).toHaveCount(1)
  await expect(video).toHaveAttribute('src', /\/v1\/admin\/laps\/lap-1\/clip$/)

  const audit = page.getByRole('region', { name: 'Audit history' })
  await expect(audit.getByText('Published', { exact: true })).toBeVisible()
  await expect(audit.getByText('owner@example.com')).toBeVisible()

  await page.getByRole('link', { name: 'Back to laps' }).click()
  await page.getByRole('link', { name: 'lap-flagged' }).click()
  await expect(page).toHaveURL(/#\/laps\/lap-flagged$/)
  const check = page.getByRole('region', { name: 'Telemetry check' })
  await expect(check.getByText('timer_mismatch')).toBeVisible()
  await expect(check.getByText('The lap timer ends 120 ms away from the reported time.')).toBeVisible()
})

test('take down requires a reason, posts it, refreshes detail and shows the taken down stamp', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/laps/lap-1')
  const summary = page.getByRole('region', { name: 'Lap detail' })
  await expect(summary.getByText('Published', { exact: true })).toBeVisible()

  await summary.getByRole('button', { name: 'Take down' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  const submit = dialog.getByRole('button', { name: 'Take down' })
  await expect(submit).toBeDisabled()
  await dialog.getByLabel(/Reason/).fill('timer mismatch')
  await expect(submit).toBeEnabled()
  await submit.click()

  await expect(dialog).toHaveCount(0)
  const post = state.requests.find((request) => request.pathname === '/v1/admin/laps/lap-1/take-down')
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ reason: 'timer mismatch' })
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) => request.pathname === '/v1/admin/laps/lap-1' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  await expect(summary.getByText('Taken down', { exact: true })).toBeVisible()
  await expect(summary.getByRole('button', { name: 'Restore' })).toBeVisible()
  const audit = page.getByRole('region', { name: 'Audit history' })
  await expect(audit.getByText('Reason: timer mismatch')).toBeVisible()
})

test('restore accepts an optional note and refreshes detail', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true, lapState: 'taken_down' })
  await page.goto('/admin#/laps/lap-1')
  const summary = page.getByRole('region', { name: 'Lap detail' })
  await expect(summary.getByText('Taken down', { exact: true })).toBeVisible()

  await summary.getByRole('button', { name: 'Restore' }).click()
  const dialog = page.getByRole('dialog')
  const submit = dialog.getByRole('button', { name: 'Restore' })
  await expect(submit).toBeEnabled()
  await dialog.getByLabel('Note').fill('reviewed after appeal')
  await submit.click()

  await expect(dialog).toHaveCount(0)
  const post = state.requests.find((request) => request.pathname === '/v1/admin/laps/lap-1/restore')
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ note: 'reviewed after appeal' })
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) => request.pathname === '/v1/admin/laps/lap-1' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  await expect(summary.getByText('Published', { exact: true })).toBeVisible()
  await expect(page.getByRole('region', { name: 'Audit history' }).getByText('Note: reviewed after appeal')).toBeVisible()
})

test('take down shows sentence case messages for conflict, not found and invalid request', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/laps/lap-1')
  await page.getByRole('region', { name: 'Lap detail' }).getByRole('button', { name: 'Take down' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel(/Reason/).fill('review me')
  const submit = dialog.getByRole('button', { name: 'Take down' })

  state.mutation = 'conflict'
  await submit.click()
  await expect(dialog.getByRole('alert')).toHaveText('The lap changed on the server. Reload and try again.')

  state.mutation = 'not_found'
  await submit.click()
  await expect(dialog.getByRole('alert')).toHaveText('This lap no longer exists.')

  state.mutation = 'invalid_request'
  await submit.click()
  await expect(dialog.getByRole('alert')).toHaveText('Check the reason and try again.')
  await expect(dialog).toBeVisible()
})

test('deleted tombstone hides bytes actions and the clip player', async ({ page }) => {
  await mockAdminApi(page, { signedIn: true, lapState: 'deleted' })
  await page.goto('/admin#/laps/lap-1')
  const summary = page.getByRole('region', { name: 'Lap detail' })
  await expect(summary.getByText('Deleted', { exact: true })).toBeVisible()

  const files = page.getByRole('region', { name: 'Telemetry and clip' })
  await expect(files.getByText('This lap was deleted. Its telemetry and clip bytes were removed.')).toBeVisible()
  await expect(page.getByRole('link', { name: 'Download telemetry' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Load clip' })).toHaveCount(0)
  await expect(page.locator('video')).toHaveCount(0)
  await expect(summary.getByRole('button', { name: 'Take down' })).toHaveCount(0)
  await expect(summary.getByRole('button', { name: 'Restore' })).toHaveCount(0)
})

test('account search sends the query and renders identities, counts and links', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/accounts')
  await expect(page.getByRole('heading', { name: 'Accounts' })).toBeVisible()

  const table = page.getByRole('table')
  const ownerRow = table.locator('tbody tr').filter({ hasText: 'acct-owner' })
  await expect(ownerRow.getByRole('link', { name: 'acct-owner' })).toHaveAttribute(
    'href',
    '#/accounts/acct-owner'
  )
  await expect(ownerRow.locator('td[data-label="Email"]')).toHaveText('owner@example.com')
  await expect(ownerRow.locator('td[data-label="PSN"]')).toHaveText('Speedy_One')
  await expect(ownerRow.locator('td[data-label="Uploads"]')).toHaveText('7')
  await expect(ownerRow.locator('td[data-label="Fetches"]')).toHaveText('3')
  await expect(ownerRow.locator('td[data-label="Last login"]')).toHaveText(
    formattedDateTime('2026-12-19T12:15:00.000Z')
  )
  await expect(ownerRow.getByText('Suspended', { exact: true })).toBeVisible()

  const secondRow = table.locator('tbody tr').filter({ hasText: 'acct-second' })
  await expect(secondRow.locator('td[data-label="Last login"]')).toHaveText('Never')
  await expect(secondRow.getByText('Admin', { exact: true })).toBeVisible()

  await page.getByLabel('Search').fill('speedy')
  await page.getByRole('button', { name: 'Search' }).click()
  const accountRequests = () =>
    state.requests.filter((request) => request.pathname === '/v1/admin/accounts')
  await expect.poll(() => accountRequests().length).toBe(2)
  const filtered = new URLSearchParams(accountRequests().at(-1)?.search ?? '')
  expect(filtered.get('q')).toBe('speedy')
  expect(filtered.get('cursor')).toBeNull()
  await expect(table.locator('tbody tr')).toHaveCount(1)
  await expect(table.getByRole('link', { name: 'acct-owner' })).toBeVisible()
})

test('account detail shows identity, suspension, laps and audit', async ({ page }) => {
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/accounts/acct-owner')
  await expect(page.getByRole('heading', { name: 'Account detail', exact: true })).toBeVisible()

  const identity = page.getByRole('region', { name: 'Account details' })
  const fact = (label: string) =>
    identity.locator('div').filter({ has: page.locator('dt', { hasText: new RegExp(`^${label}$`) }) }).locator('dd')
  await expect(fact('Account id')).toHaveText('acct-owner')
  await expect(fact('Email')).toHaveText('owner@example.com')
  await expect(fact('PSN')).toHaveText('Speedy_One')
  await expect(fact('Uploads')).toHaveText('7')
  await expect(fact('Fetches')).toHaveText('3')
  await expect(fact('Last login')).toHaveText(formattedDateTime('2026-12-19T12:15:00.000Z'))
  await expect(fact('Created')).toHaveText(formattedDateTime('2026-12-01T09:00:00.000Z'))
  await expect(identity.getByText('Suspended', { exact: true })).toBeVisible()

  const suspension = page.getByRole('region', { name: 'Suspension' })
  await expect(suspension.getByText('payment fraud')).toBeVisible()
  await expect(suspension.getByText(formattedDateTime('2026-12-20T12:00:00.000Z'))).toBeVisible()
  await expect(suspension.getByRole('link', { name: 'admin@example.com' })).toHaveAttribute(
    'href',
    '#/accounts/acct-1'
  )

  const laps = page.getByRole('region', { name: 'Laps' })
  await expect(laps.getByRole('link', { name: 'lap-1' })).toHaveAttribute('href', '#/laps/lap-1')
  await expect(laps.getByText('Suzuka Circuit')).toBeVisible()

  const audit = page.getByRole('region', { name: 'Audit history' })
  await expect(audit.getByText('Suspended', { exact: true })).toBeVisible()
  await expect(audit.getByText('Reason: payment fraud')).toBeVisible()
  await expect(audit.getByText('admin@example.com')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Unsuspend' })).toBeVisible()
})

test('suspend requires a reason, posts it and refreshes the detail', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  state.accountDetails['acct-owner'] = makeAccountDetail(false)
  await page.goto('/admin#/accounts/acct-owner')
  await expect(
    page.getByRole('region', { name: 'Suspension' }).getByText('No active suspension.')
  ).toBeVisible()

  await page.getByRole('button', { name: 'Suspend' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  const submit = dialog.getByRole('button', { name: 'Suspend' })
  await expect(submit).toBeDisabled()
  await dialog.getByLabel(/Reason/).fill('Repeated spam')
  await expect(submit).toBeEnabled()
  await submit.click()

  await expect(dialog).toHaveCount(0)
  const post = state.requests.find(
    (request) => request.pathname === '/v1/admin/accounts/acct-owner/suspend'
  )
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ reason: 'Repeated spam' })
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) =>
            request.pathname === '/v1/admin/accounts/acct-owner' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  await expect(
    page.getByRole('region', { name: 'Account details' }).getByText('Suspended', { exact: true })
  ).toBeVisible()
  await expect(page.getByRole('button', { name: 'Unsuspend' })).toBeVisible()
  const suspension = page.getByRole('region', { name: 'Suspension' })
  await expect(suspension.getByText('Repeated spam')).toBeVisible()
  await expect(suspension.getByRole('link', { name: 'admin@example.com' })).toBeVisible()
})

test('unsuspend accepts an optional note and refreshes the detail', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/accounts/acct-owner')
  await page.getByRole('button', { name: 'Unsuspend' }).click()
  const dialog = page.getByRole('dialog')
  const submit = dialog.getByRole('button', { name: 'Unsuspend' })
  await expect(submit).toBeEnabled()
  await dialog.getByLabel('Note').fill('appeal reviewed')
  await submit.click()

  await expect(dialog).toHaveCount(0)
  const post = state.requests.find(
    (request) => request.pathname === '/v1/admin/accounts/acct-owner/unsuspend'
  )
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ note: 'appeal reviewed' })
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) =>
            request.pathname === '/v1/admin/accounts/acct-owner' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  await expect(
    page.getByRole('region', { name: 'Account details' }).getByText('Suspended', { exact: true })
  ).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Suspend' })).toBeVisible()
  await expect(
    page.getByRole('region', { name: 'Suspension' }).getByText('No active suspension.')
  ).toBeVisible()
})

test('suspend shows the self suspension refusal', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  state.accountDetails['acct-owner'] = makeAccountDetail(false)
  await page.goto('/admin#/accounts/acct-owner')
  await page.getByRole('button', { name: 'Suspend' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel(/Reason/).fill('no reason')
  state.mutation = 'cannot_suspend_self'
  await dialog.getByRole('button', { name: 'Suspend' }).click()
  await expect(dialog.getByRole('alert')).toHaveText('You cannot suspend your own account.')
  await expect(dialog).toBeVisible()
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) =>
            request.pathname === '/v1/admin/accounts/acct-owner' && request.method === 'GET'
        ).length
    )
    .toBe(1)
})

test('admins view lists grant metadata and grant by email confirms then refreshes', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/admins')
  await expect(page.getByRole('heading', { name: 'Admins' })).toBeVisible()

  const table = page.getByRole('table')
  const firstRow = table.locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^admin@example.com$/ }),
  })
  await expect(firstRow.getByRole('link', { name: 'acct-1' })).toHaveAttribute(
    'href',
    '#/accounts/acct-1'
  )
  await expect(firstRow.locator('td[data-label="Email"]')).toHaveText('admin@example.com')
  await expect(firstRow.locator('td[data-label="Granted"]')).toContainText(
    formattedDateTime('2026-12-01T08:00:00.000Z')
  )
  await expect(firstRow.locator('td[data-label="Granted by"]')).toHaveText('System')

  const secondRow = table.locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^second-admin@example.com$/ }),
  })
  await expect(secondRow.getByRole('link', { name: 'acct-second-admin' })).toHaveAttribute(
    'href',
    '#/accounts/acct-second-admin'
  )
  await expect(
    secondRow.locator('td[data-label="Granted by"]').getByRole('link', { name: 'admin@example.com' })
  ).toHaveAttribute('href', '#/accounts/acct-1')
  await expect(secondRow.getByText('Suspended', { exact: true })).toBeVisible()

  await page.getByLabel('Email').fill('new-admin@example.com')
  await page.getByRole('button', { name: 'Grant admin' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Grant admin' }).click()
  await expect(dialog).toHaveCount(0)
  const post = state.requests.find(
    (request) => request.pathname === '/v1/admin/admins' && request.method === 'POST'
  )
  expect(post?.body).toEqual({ email: 'new-admin@example.com' })
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) => request.pathname === '/v1/admin/admins' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  const newRow = table.locator('tbody tr').filter({ hasText: 'new-admin@example.com' })
  await expect(newRow.getByRole('link', { name: 'acct-new-admin' })).toHaveAttribute(
    'href',
    '#/accounts/acct-new-admin'
  )
  await expect(page.getByRole('status').filter({ hasText: 'Admin access granted.' })).toBeVisible()
})

test('revoke admin confirms, deletes and refreshes the list', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/admins')
  const row = page.getByRole('table').locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^second-admin@example.com$/ }),
  })
  await row.getByRole('button', { name: 'Revoke' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('heading', { name: 'Revoke admin access' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Revoke' }).click()

  await expect(dialog).toHaveCount(0)
  const del = state.requests.find(
    (request) => request.pathname === '/v1/admin/admins/acct-second-admin'
  )
  expect(del?.method).toBe('DELETE')
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) => request.pathname === '/v1/admin/admins' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  await expect(
    page.getByRole('table').locator('tbody tr').filter({ hasText: 'acct-second-admin' })
  ).toHaveCount(0)
  await expect(page.getByRole('status').filter({ hasText: 'Admin access revoked.' })).toBeVisible()
})

test('revoke shows the last admin refusal and refreshes the list', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/admins')
  const row = page.getByRole('table').locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^admin@example.com$/ }),
  })
  await row.getByRole('button', { name: 'Revoke' }).click()
  const dialog = page.getByRole('dialog')
  state.mutation = 'last_admin'
  await dialog.getByRole('button', { name: 'Revoke' }).click()

  await expect(dialog.getByRole('alert')).toHaveText('The last active admin cannot be removed.')
  await expect(dialog).toBeVisible()
  await expect
    .poll(
      () =>
        state.requests.filter(
          (request) => request.pathname === '/v1/admin/admins' && request.method === 'GET'
        ).length
    )
    .toBe(2)
  await expect(
    page.getByRole('table').locator('tbody tr').filter({
      has: page.locator('td[data-label="Email"]', { hasText: /^admin@example.com$/ }),
    })
  ).toHaveCount(1)
})

test('suspended overview shows the suspended state and signs out', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true, overview: 'suspended' })
  await page.goto('/admin')
  const region = page.getByRole('region', { name: 'Account suspended' })
  await expect(region.getByText('This account is suspended.')).toBeVisible()
  await expect(region.getByRole('button', { name: 'Sign out' })).toBeVisible()
  await region.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(state.signOutCalls).toBe(1)
})

test('sign out failure keeps the session and surfaces the error', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true, signOutFails: true })
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('alert')).toHaveText('Could not sign out. Try again.')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toHaveCount(0)
  expect(state.signOutCalls).toBe(0)

  state.signOutFails = false
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
  expect(state.signOutCalls).toBe(1)
})

test('restore and unsuspend submit empty objects when notes are blank', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true, lapState: 'taken_down' })
  await page.goto('/admin#/laps/lap-1')
  await page.getByRole('region', { name: 'Lap detail' }).getByRole('button', { name: 'Restore' }).click()
  const restoreDialog = page.getByRole('dialog')
  await restoreDialog.getByRole('button', { name: 'Restore' }).click()
  await expect(restoreDialog).toHaveCount(0)
  const restorePost = state.requests.find(
    (request) => request.pathname === '/v1/admin/laps/lap-1/restore'
  )
  expect(restorePost?.body).toEqual({})

  await page.evaluate(() => {
    window.location.hash = '#/accounts/acct-owner'
  })
  await expect(page.getByRole('heading', { name: 'Account detail', exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Unsuspend' }).click()
  const unsuspendDialog = page.getByRole('dialog')
  await unsuspendDialog.getByRole('button', { name: 'Unsuspend' }).click()
  await expect(unsuspendDialog).toHaveCount(0)
  const unsuspendPost = state.requests.find(
    (request) => request.pathname === '/v1/admin/accounts/acct-owner/unsuspend'
  )
  expect(unsuspendPost?.body).toEqual({})
})

test('account detail keeps the success notice when the refresh fails', async ({ page }) => {
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/accounts/acct-owner')
  await expect(page.getByRole('heading', { name: 'Account detail', exact: true })).toBeVisible()
  let failRefresh = true
  await page.route('**/v1/admin/accounts/acct-owner', async (route) => {
    if (route.request().method() === 'GET' && failRefresh) {
      failRefresh = false
      return fulfillJson(route, { code: 'internal' }, 500)
    }
    await route.fallback()
  })
  await page.getByRole('button', { name: 'Unsuspend' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Unsuspend' }).click()
  await expect(page.getByRole('alert')).toHaveText('Could not load the account. Try again.')
  await expect(page.getByRole('status').filter({ hasText: 'Account unsuspended.' })).toBeVisible()
})

test('confirm dialogs manage focus within the dialog and restore it on close', async ({ page }) => {
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/laps')
  await page.getByRole('link', { name: 'lap-1' }).click()
  const summary = page.getByRole('region', { name: 'Lap detail' })
  const trigger = summary.getByRole('button', { name: 'Take down' })
  await trigger.click()
  const dialog = page.getByRole('dialog')
  const reason = dialog.getByLabel(/Reason/)
  await expect(reason).toBeFocused()
  await reason.fill('focus check')
  const cancel = dialog.getByRole('button', { name: 'Cancel' })
  const submit = dialog.getByRole('button', { name: 'Take down' })
  await page.keyboard.press('Tab')
  await expect(cancel).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(submit).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(reason).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await expect(submit).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(trigger).toBeFocused()
})

test('a stale load-more response is ignored after a new search', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  let releaseLoadMore: () => void = () => {}
  const loadMoreGate = new Promise<void>((resolve) => {
    releaseLoadMore = resolve
  })
  let heldLoadMore = false
  await page.route('**/v1/admin/laps*', async (route) => {
    const url = new URL(route.request().url())
    if (!heldLoadMore && url.searchParams.get('cursor') === 'cursor-laps') {
      heldLoadMore = true
      await loadMoreGate
    }
    await route.fallback()
  })

  await page.goto('/admin#/laps')
  const table = page.getByRole('table')
  await expect(table.locator('tbody tr')).toHaveCount(2)
  await page.getByRole('button', { name: 'Load more' }).click()
  await expect.poll(() => heldLoadMore).toBe(true)

  await page.getByLabel('Search').fill('suzuka')
  await page.getByRole('button', { name: 'Search' }).click()
  await expect.poll(() => state.requests.filter((request) => request.pathname === '/v1/admin/laps').length).toBe(2)
  const newest = state.requests
    .filter((request) => request.pathname === '/v1/admin/laps')
    .at(-1)
  expect(new URLSearchParams(newest?.search ?? '').get('q')).toBe('suzuka')
  await expect(table.locator('tbody tr')).toHaveCount(2)

  releaseLoadMore()
  await expect(table.getByText('lap-2')).toHaveCount(0)
  await expect(table.locator('tbody tr')).toHaveCount(2)
  await expect(page.getByRole('button', { name: 'Load more' })).toBeVisible()
})

test('accounts empty copy is neutral without a search and specific with one', async ({ page }) => {
  const state = await mockAdminApi(page, { signedIn: true })
  state.accounts = []
  await page.goto('/admin#/accounts')
  await expect(page.getByText('No accounts yet.')).toBeVisible()
  await page.getByLabel('Search').fill('missing')
  await page.getByRole('button', { name: 'Search' }).click()
  await expect(page.getByText('No accounts match this search.')).toBeVisible()
})

test('accounts and admins views have no horizontal overflow on mobile', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mockAdminApi(page, { signedIn: true })
  await page.goto('/admin#/accounts')
  await expect(page.getByRole('heading', { name: 'Accounts' })).toBeVisible()
  await expect(page.getByRole('table').getByRole('link', { name: 'acct-owner' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)

  await page.goto('/admin#/admins')
  await expect(page.getByRole('heading', { name: 'Admins' })).toBeVisible()
  await expect(page.getByRole('table').getByRole('link', { name: 'acct-1' }).first()).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)
})
