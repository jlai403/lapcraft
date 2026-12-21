import { test, expect, type Page, type Route } from '@playwright/test'

type RecordedRequest = {
  method: string
  pathname: string
  search: string
  body: unknown
}

type AdminMock = {
  signedIn: boolean
  passkeys: boolean
  overview: 'ok' | 'not-found'
  audit: 'ok' | 'empty' | 'error'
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
  options: Partial<Pick<AdminMock, 'signedIn' | 'passkeys' | 'overview' | 'audit'>> = {}
): Promise<AdminMock> {
  const state: AdminMock = {
    signedIn: options.signedIn ?? false,
    passkeys: options.passkeys ?? false,
    overview: options.overview ?? 'ok',
    audit: options.audit ?? 'ok',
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
