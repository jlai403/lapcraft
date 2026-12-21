import { test, expect, type Page, type Route } from '@playwright/test'

type RecordedRequest = {
  method: string
  pathname: string
  body: unknown
}

type AdminMock = {
  signedIn: boolean
  passkeys: boolean
  overview: 'ok' | 'not-found'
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

const overview = {
  publishedLaps: 12,
  takenDownLaps: 2,
  accounts: 40,
  suspendedAccounts: 1,
  admins: 3,
  telemetryBytes: 123456,
  clipBytes: 654321,
  checks: { ok: 30, flagged: 4, pending: 6 },
  recentAudit: [],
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
  state.requests.push({ method: request.method(), pathname: new URL(request.url()).pathname, body })
}

async function mockAdminApi(
  page: Page,
  options: Partial<Pick<AdminMock, 'signedIn' | 'passkeys' | 'overview'>> = {}
): Promise<AdminMock> {
  const state: AdminMock = {
    signedIn: options.signedIn ?? false,
    passkeys: options.passkeys ?? false,
    overview: options.overview ?? 'ok',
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
