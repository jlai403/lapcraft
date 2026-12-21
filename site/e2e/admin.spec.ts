import { test, expect, type Page, type Route } from '@playwright/test'

type RecordedRequest = {
  method: string
  pathname: string
  search: string
  body: unknown
}

type LapState = 'draft' | 'stored' | 'published' | 'taken_down' | 'deleted'
type MutationMode = 'ok' | 'conflict' | 'not_found' | 'invalid_request'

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
  overview: 'ok' | 'not-found'
  audit: 'ok' | 'empty' | 'error'
  laps: 'ok' | 'empty' | 'error'
  mutation: MutationMode
  lapDetail: LapDetailMock
  requests: RecordedRequest[]
  overviewCalls: number
  signOutCalls: number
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
    Pick<AdminMock, 'signedIn' | 'passkeys' | 'overview' | 'audit' | 'laps' | 'mutation'>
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
    requests: [],
    overviewCalls: 0,
    signOutCalls: 0,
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
    return fulfillJson(route, { code: 'not_found' }, 404)
  })

  return state
}

async function hasOverflow(page: Page): Promise<boolean> {
  return page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth)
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

test('admin page is noindex and uses the paper shell', async ({ page }) => {
  await mockAdminApi(page)
  await page.goto('/admin')
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute('content', 'noindex, nofollow')
  await expect(page.getByRole('heading', { level: 1, name: 'LapCraft Admin' })).toBeVisible()
  const paper = await page.evaluate(() => {
    const body = getComputedStyle(document.body)
    const grain = getComputedStyle(document.body, '::before')
    return {
      background: body.backgroundColor,
      grain: grain.backgroundImage,
      font: body.fontFamily,
      paper: getComputedStyle(document.documentElement).getPropertyValue('--paper').trim(),
    }
  })
  expect(paper.paper).not.toBe('')
  expect(paper.background).toBe('rgb(244, 239, 227)')
  expect(paper.grain).not.toBe('none')
  expect(paper.font).toContain('Geist Sans')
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
