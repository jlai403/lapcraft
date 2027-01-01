import { test, expect, type Page, type RecordedRequest } from './support/api'
import { seedAdminScene } from './support/admin-scene'

async function hasOverflow(page: Page): Promise<boolean> {
  return page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth)
}

function formattedDateTime(iso: string): string {
  return new Date(iso).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' })
}

function auditRequests(requests: RecordedRequest[]): RecordedRequest[] {
  return requests.filter((request) => request.pathname === '/v1/admin/audit')
}

function lapRequests(requests: RecordedRequest[]): RecordedRequest[] {
  return requests.filter((request) => request.pathname === '/v1/admin/laps')
}

test('signed out admin shows the sign in form without site chrome', async ({ page }) => {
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

test('email code sign in calls auth endpoints then loads overview', async ({ page, fixtures, requests }) => {
  await seedAdminScene(fixtures)
  await page.goto('/admin')
  await page.getByLabel('Email').fill('admin@example.com')
  await page.getByRole('button', { name: 'Send code' }).click()
  await expect(page.getByLabel('Verification code')).toBeVisible()

  const send = requests.find((r) => r.pathname === '/api/auth/email-otp/send-verification-otp')
  expect(send?.method).toBe('POST')
  expect(send?.body).toEqual({ email: 'admin@example.com', type: 'sign-in' })

  const otp = await fixtures.otp('admin@example.com')
  await page.getByLabel('Verification code').fill(otp)
  await page.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()

  const verify = requests.find((r) => r.pathname === '/api/auth/sign-in/email-otp')
  expect(verify?.method).toBe('POST')
  expect(verify?.body).toEqual({ email: 'admin@example.com', otp })
  await expect.poll(() => requests.some((r) => r.pathname === '/v1/admin/overview')).toBe(true)
})

test('signed in non-admin sees no access and can sign out', async ({ page, fixtures, requests }) => {
  await fixtures.account().id('acct-plain').email('plain@example.com').create()
  await fixtures.signIn(page, 'plain@example.com')
  await page.goto('/admin')
  await expect(page.getByText('This account does not have access.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible()
  await expect(page.locator('nav')).toHaveCount(0)
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(requests.filter((r) => r.pathname === '/api/auth/sign-out')).toHaveLength(1)
})

test('admin page is noindex and uses the dark app shell', async ({ page }) => {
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

test('passkey button follows the auth config', async ({ page, fixtures }) => {
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign in with a passkey' })).toHaveCount(0)
  await fixtures.config({ passkeys: true })
  await page.reload()
  await expect(page.getByRole('button', { name: 'Sign in with a passkey' })).toBeVisible()
})

test('mobile viewport has no horizontal overflow', async ({ page, fixtures }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const scene = await seedAdminScene(fixtures)
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)
  await fixtures.signIn(page, scene.admin.email)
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

test('narrow mobile viewport has no horizontal overflow', async ({ page, fixtures }) => {
  await page.setViewportSize({ width: 360, height: 780 })
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)

  for (const hash of ['#/laps', '#/laps/lap-1', '#/accounts', '#/accounts/acct-owner', '#/admins', '#/audit']) {
    await page.goto(`/admin${hash}`)
    expect(await hasOverflow(page)).toBe(false)
  }
})

test('mobile navigation uses bottom tabs with touch-sized targets', async ({ page, fixtures }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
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

test('mobile filters and inputs use touch-friendly sizing', async ({ page, fixtures }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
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

test('confirm dialog becomes a bottom sheet on phones', async ({ page, fixtures }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const scene = await seedAdminScene(fixtures, { ownerSuspended: false })
  await fixtures.signIn(page, scene.admin.email)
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

test('dashboard renders counts, storage totals, verdict buckets and recent audit', async ({ page, fixtures }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()

  const statValue = (label: string) =>
    page
      .locator('.paper-stat')
      .filter({ has: page.locator('.paper-stat-label', { hasText: new RegExp(`^${label}$`) }) })
      .locator('.paper-stat-value')

  await expect(statValue('Published laps')).toHaveText('1')
  await expect(statValue('Taken down laps')).toHaveText('1')
  await expect(statValue('Accounts')).toHaveText('6')
  await expect(statValue('Suspended accounts')).toHaveText('2')
  await expect(statValue('Admins')).toHaveText('3')
  await expect(statValue('Telemetry storage')).toHaveText('12 KiB')
  await expect(statValue('Clip storage')).toHaveText('4 KiB')

  const verdicts = page.getByRole('list', { name: 'Telemetry check verdicts' })
  await expect(verdicts.getByRole('listitem').filter({ hasText: 'Ok' })).toContainText('2')
  await expect(verdicts.getByRole('listitem').filter({ hasText: 'Flagged' })).toContainText('1')
  await expect(verdicts.getByRole('listitem').filter({ hasText: 'Pending' })).toContainText('0')

  const recent = page.getByRole('region', { name: 'Recent audit activity' })
  await expect(recent).toContainText('Taken down')
  await expect(recent).toContainText('admin@example.com')
  await expect(recent).toContainText('owner@example.com')
  await expect(recent).toContainText('Reason: spam')
  await expect(recent.getByRole('link', { name: 'lap-1' }).first()).toHaveAttribute(
    'href',
    '#/laps/lap-1',
  )
  await expect(recent.getByRole('link', { name: 'owner@example.com' }).first()).toHaveAttribute(
    'href',
    '#/accounts/acct-owner',
  )
  await expect(recent).toContainText('Suspended')
  await expect(recent.getByRole('link', { name: 'other@example.com' })).toHaveAttribute(
    'href',
    '#/accounts/acct-other',
  )
  await expect(recent).toContainText('Note: appeal pending')
})

test('audit log sends filters, renders details and loads the next page with the cursor', async ({
  page,
  fixtures,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.seed({
    audits: Array.from({ length: 26 }, (_, offset) => {
      const index = offset + 1
      const day = String(index).padStart(2, '0')
      return fixtures
        .auditEntry()
        .id(`audit-extra-${String(index).padStart(2, '0')}`)
        .type('taken_down')
        .at(`2026-12-${day}T00:00:00.000Z`)
        .lap('lap-1')
        .account('acct-owner')
        .actor('acct-1')
        .detail({ reason: `reason ${index}` })
    }),
  })
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/audit')
  await expect(page.getByRole('heading', { name: 'Audit log' })).toBeVisible()

  const table = page.getByRole('table')
  await expect(table.getByText('admin@example.com').first()).toBeVisible()
  await expect(table.getByText('owner@example.com').first()).toBeVisible()
  await expect(table.getByText('Reason: spam').first()).toBeVisible()
  await expect(table.getByText('Note: seen on board').first()).toBeVisible()
  await expect(table.getByText('acct-actor')).toBeVisible()
  await expect(table.getByText('acct-plain')).toBeVisible()
  await expect(table.getByText('Note: removed by operator')).toBeVisible()

  await page.getByLabel('Type').selectOption('taken_down')
  await page.getByLabel('Actor id').fill('acct-1')
  await page.getByLabel('Account id').fill('acct-owner')
  await page.getByRole('button', { name: 'Apply filters' }).click()

  await expect.poll(() => auditRequests(requests).length).toBe(2)
  const filtered = new URLSearchParams(auditRequests(requests).at(-1)?.search ?? '')
  expect(filtered.get('type')).toBe('taken_down')
  expect(filtered.get('actor')).toBe('acct-1')
  expect(filtered.get('account')).toBe('acct-owner')
  expect(filtered.get('cursor')).toBeNull()
  await expect(table.locator('tbody tr')).toHaveCount(25)
  await expect(table.getByText('Note: removed by operator')).toHaveCount(0)

  await page.getByRole('button', { name: 'Load more' }).click()
  await expect.poll(() => auditRequests(requests).length).toBe(3)
  const more = new URLSearchParams(auditRequests(requests).at(-1)?.search ?? '')
  expect(more.get('cursor')).not.toBeNull()
  expect(more.get('type')).toBe('taken_down')
  expect(more.get('actor')).toBe('acct-1')
  expect(more.get('account')).toBe('acct-owner')
  await expect(page.getByRole('button', { name: 'Load more' })).toHaveCount(0)
  await expect(table.locator('tbody tr')).toHaveCount(27)
})

test('audit log shows empty and error states', async ({ page, fixtures, faults }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  faults.respond({
    method: 'GET',
    path: '/v1/admin/audit',
    status: 200,
    body: { entries: [], next: null },
  })
  await page.goto('/admin#/audit')
  await expect(page.getByText('No audit entries match these filters.')).toBeVisible()

  faults.respond({ method: 'GET', path: '/v1/admin/audit', status: 500, body: { code: 'internal' } })
  await page.getByRole('button', { name: 'Apply filters' }).click()
  await expect(page.getByRole('alert')).toHaveText('Could not load the audit log. Try again.')
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible()
})

test('lap search sends filters, renders badges and loads the next page with the cursor', async ({
  page,
  fixtures,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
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

  await expect.poll(() => lapRequests(requests).length).toBe(2)
  const filtered = new URLSearchParams(lapRequests(requests).at(-1)?.search ?? '')
  expect(filtered.get('q')).toBe('suzuka')
  expect(filtered.get('state')).toBe('published')
  expect(filtered.get('cursor')).toBeNull()
  await expect(table.locator('tbody tr')).toHaveCount(1)
  await expect(table.getByRole('link', { name: 'lap-1' })).toBeVisible()
})

test('lap detail shows owner, check detail, lazy clip player and telemetry download', async ({
  page,
  fixtures,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/laps')
  await page.getByRole('link', { name: 'lap-1' }).click()
  await expect(page).toHaveURL(/#\/laps\/lap-1$/)
  await expect(page.getByRole('heading', { name: 'Lap detail' })).toBeVisible()

  const facts = page.getByRole('region', { name: 'Lap and owner' })
  await expect(facts.getByText('Suzuka Circuit')).toBeVisible()
  await expect(facts.getByRole('link', { name: 'owner@example.com' })).toHaveAttribute(
    'href',
    '#/accounts/acct-owner',
  )

  const telemetry = page.getByRole('link', { name: 'Download telemetry' })
  await expect(telemetry).toHaveAttribute('href', /\/v1\/admin\/laps\/lap-1\/telemetry$/)
  await expect(telemetry).toHaveAttribute('download', '')

  await expect(page.locator('video')).toHaveCount(0)
  expect(requests.filter((request) => request.pathname === '/v1/admin/laps/lap-1/clip')).toHaveLength(0)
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

test('take down requires a reason, posts it, refreshes detail and shows the taken down stamp', async ({
  page,
  fixtures,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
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
  const post = requests.find((request) => request.pathname === '/v1/admin/laps/lap-1/take-down')
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ reason: 'timer mismatch' })
  await expect
    .poll(
      () =>
        requests.filter(
          (request) => request.pathname === '/v1/admin/laps/lap-1' && request.method === 'GET',
        ).length,
    )
    .toBe(2)
  await expect(summary.getByText('Taken down', { exact: true })).toBeVisible()
  await expect(summary.getByRole('button', { name: 'Restore' })).toBeVisible()
  const audit = page.getByRole('region', { name: 'Audit history' })
  await expect(audit.getByText('Reason: timer mismatch')).toBeVisible()
})

test('restore accepts an optional note and refreshes detail', async ({ page, fixtures, requests }) => {
  const scene = await seedAdminScene(fixtures, { lapState: 'taken_down' })
  await fixtures.signIn(page, scene.admin.email)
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
  const post = requests.find((request) => request.pathname === '/v1/admin/laps/lap-1/restore')
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ note: 'reviewed after appeal' })
  await expect
    .poll(
      () =>
        requests.filter(
          (request) => request.pathname === '/v1/admin/laps/lap-1' && request.method === 'GET',
        ).length,
    )
    .toBe(2)
  await expect(summary.getByText('Published', { exact: true })).toBeVisible()
  await expect(
    page.getByRole('region', { name: 'Audit history' }).getByText('Note: reviewed after appeal'),
  ).toBeVisible()
})

test('take down shows sentence case messages for conflict, not found and invalid request', async ({
  page,
  fixtures,
  faults,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/laps/lap-1')
  await page.getByRole('region', { name: 'Lap detail' }).getByRole('button', { name: 'Take down' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel(/Reason/).fill('review me')
  const submit = dialog.getByRole('button', { name: 'Take down' })

  faults.respond({
    method: 'POST',
    path: '/v1/admin/laps/lap-1/take-down',
    status: 409,
    body: { code: 'conflict' },
  })
  await submit.click()
  await expect(dialog.getByRole('alert')).toHaveText('The lap changed on the server. Reload and try again.')

  faults.respond({
    method: 'POST',
    path: '/v1/admin/laps/lap-1/take-down',
    status: 404,
    body: { code: 'not_found' },
  })
  await submit.click()
  await expect(dialog.getByRole('alert')).toHaveText('This lap no longer exists.')

  faults.respond({
    method: 'POST',
    path: '/v1/admin/laps/lap-1/take-down',
    status: 400,
    body: { code: 'invalid_request' },
  })
  await submit.click()
  await expect(dialog.getByRole('alert')).toHaveText('Check the reason and try again.')
  await expect(dialog).toBeVisible()
})

test('deleted tombstone hides bytes actions and the clip player', async ({ page, fixtures }) => {
  const scene = await seedAdminScene(fixtures, { lapState: 'deleted' })
  await fixtures.signIn(page, scene.admin.email)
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

test('account search sends the query and renders identities, counts and links', async ({
  page,
  fixtures,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts')
  await expect(page.getByRole('heading', { name: 'Accounts' })).toBeVisible()

  const table = page.getByRole('table')
  const ownerRow = table.locator('tbody tr').filter({ hasText: 'acct-owner' })
  await expect(ownerRow.getByRole('link', { name: 'acct-owner' })).toHaveAttribute(
    'href',
    '#/accounts/acct-owner',
  )
  await expect(ownerRow.locator('td[data-label="Email"]')).toHaveText('owner@example.com')
  await expect(ownerRow.locator('td[data-label="PSN"]')).toHaveText('Speedy_One')
  await expect(ownerRow.locator('td[data-label="Uploads"]')).toHaveText('1')
  await expect(ownerRow.locator('td[data-label="Fetches"]')).toHaveText('1')
  await expect(ownerRow.locator('td[data-label="Last login"]')).toHaveText(
    formattedDateTime('2026-12-19T12:15:00.000Z'),
  )
  await expect(ownerRow.getByText('Suspended', { exact: true })).toBeVisible()

  const secondRow = table.locator('tbody tr').filter({
    has: page.getByRole('link', { name: 'acct-second', exact: true }),
  })
  await expect(secondRow.locator('td[data-label="Last login"]')).toHaveText('Never')
  await expect(secondRow.getByText('Admin', { exact: true })).toBeVisible()

  await page.getByLabel('Search').fill('speedy')
  await page.getByRole('button', { name: 'Search' }).click()
  const accountRequests = () =>
    requests.filter((request) => request.pathname === '/v1/admin/accounts')
  await expect.poll(() => accountRequests().length).toBe(2)
  const filtered = new URLSearchParams(accountRequests().at(-1)?.search ?? '')
  expect(filtered.get('q')).toBe('speedy')
  expect(filtered.get('cursor')).toBeNull()
  await expect(table.locator('tbody tr')).toHaveCount(1)
  await expect(table.getByRole('link', { name: 'acct-owner' })).toBeVisible()
})

test('account detail shows identity, suspension, laps and audit', async ({ page, fixtures }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts/acct-owner')
  await expect(page.getByRole('heading', { name: 'Account detail', exact: true })).toBeVisible()

  const identity = page.getByRole('region', { name: 'Account details' })
  const fact = (label: string) =>
    identity.locator('div').filter({ has: page.locator('dt', { hasText: new RegExp(`^${label}$`) }) }).locator('dd')
  await expect(fact('Account id')).toHaveText('acct-owner')
  await expect(fact('Email')).toHaveText('owner@example.com')
  await expect(fact('PSN')).toHaveText('Speedy_One')
  await expect(fact('Uploads')).toHaveText('1')
  await expect(fact('Fetches')).toHaveText('1')
  await expect(fact('Last login')).toHaveText(formattedDateTime('2026-12-19T12:15:00.000Z'))
  await expect(fact('Created')).toHaveText(formattedDateTime('2026-12-01T09:00:00.000Z'))
  await expect(identity.getByText('Suspended', { exact: true })).toBeVisible()

  const suspension = page.getByRole('region', { name: 'Suspension' })
  await expect(suspension.getByText('payment fraud')).toBeVisible()
  await expect(suspension.getByText(formattedDateTime('2026-12-20T12:00:00.000Z'))).toBeVisible()
  await expect(suspension.getByRole('link', { name: 'admin@example.com' })).toHaveAttribute(
    'href',
    '#/accounts/acct-1',
  )

  const laps = page.getByRole('region', { name: 'Laps' })
  await expect(laps.getByRole('link', { name: 'lap-1' })).toHaveAttribute('href', '#/laps/lap-1')
  await expect(laps.getByText('Suzuka Circuit')).toBeVisible()

  const audit = page.getByRole('region', { name: 'Audit history' })
  await expect(audit.getByText('Suspended', { exact: true }).first()).toBeVisible()
  await expect(audit.getByText('Reason: payment fraud')).toBeVisible()
  await expect(audit.getByText('admin@example.com').first()).toBeVisible()
  await expect(page.getByRole('button', { name: 'Unsuspend' })).toBeVisible()
})

test('suspend requires a reason, posts it and refreshes the detail', async ({ page, fixtures, requests }) => {
  const scene = await seedAdminScene(fixtures, { ownerSuspended: false })
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts/acct-owner')
  await expect(
    page.getByRole('region', { name: 'Suspension' }).getByText('No active suspension.'),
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
  const post = requests.find(
    (request) => request.pathname === '/v1/admin/accounts/acct-owner/suspend',
  )
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ reason: 'Repeated spam' })
  await expect
    .poll(
      () =>
        requests.filter(
          (request) =>
            request.pathname === '/v1/admin/accounts/acct-owner' && request.method === 'GET',
        ).length,
    )
    .toBe(2)
  await expect(
    page.getByRole('region', { name: 'Account details' }).getByText('Suspended', { exact: true }),
  ).toBeVisible()
  await expect(page.getByRole('button', { name: 'Unsuspend' })).toBeVisible()
  const suspension = page.getByRole('region', { name: 'Suspension' })
  await expect(suspension.getByText('Repeated spam')).toBeVisible()
  await expect(suspension.getByRole('link', { name: 'admin@example.com' })).toBeVisible()
})

test('unsuspend accepts an optional note and refreshes the detail', async ({ page, fixtures, requests }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts/acct-owner')
  await page.getByRole('button', { name: 'Unsuspend' }).click()
  const dialog = page.getByRole('dialog')
  const submit = dialog.getByRole('button', { name: 'Unsuspend' })
  await expect(submit).toBeEnabled()
  await dialog.getByLabel('Note').fill('appeal reviewed')
  await submit.click()

  await expect(dialog).toHaveCount(0)
  const post = requests.find(
    (request) => request.pathname === '/v1/admin/accounts/acct-owner/unsuspend',
  )
  expect(post?.method).toBe('POST')
  expect(post?.body).toEqual({ note: 'appeal reviewed' })
  await expect
    .poll(
      () =>
        requests.filter(
          (request) =>
            request.pathname === '/v1/admin/accounts/acct-owner' && request.method === 'GET',
        ).length,
    )
    .toBe(2)
  await expect(
    page.getByRole('region', { name: 'Account details' }).getByText('Suspended', { exact: true }),
  ).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Suspend' })).toBeVisible()
  await expect(
    page.getByRole('region', { name: 'Suspension' }).getByText('No active suspension.'),
  ).toBeVisible()
})

test('suspend shows the self suspension refusal', async ({ page, fixtures, requests }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts/acct-1')
  await page.getByRole('button', { name: 'Suspend' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel(/Reason/).fill('no reason')
  await dialog.getByRole('button', { name: 'Suspend' }).click()
  await expect(dialog.getByRole('alert')).toHaveText('You cannot suspend your own account.')
  await expect(dialog).toBeVisible()
  await expect
    .poll(
      () =>
        requests.filter(
          (request) => request.pathname === '/v1/admin/accounts/acct-1' && request.method === 'GET',
        ).length,
    )
    .toBe(1)
})

test('admins view lists grant metadata and grant by email confirms then refreshes', async ({
  page,
  fixtures,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.account().id('acct-new-admin').email('new-admin@example.com').create()
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/admins')
  await expect(page.getByRole('heading', { name: 'Admins' })).toBeVisible()

  const table = page.getByRole('table')
  const firstRow = table.locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^admin@example.com$/ }),
  })
  await expect(firstRow.getByRole('link', { name: 'acct-1' })).toHaveAttribute(
    'href',
    '#/accounts/acct-1',
  )
  await expect(firstRow.locator('td[data-label="Email"]')).toHaveText('admin@example.com')
  await expect(firstRow.locator('td[data-label="Granted"]')).toContainText(
    formattedDateTime('2026-12-01T08:00:00.000Z'),
  )
  await expect(firstRow.locator('td[data-label="Granted by"]')).toHaveText('System')

  const secondRow = table.locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^second-admin@example.com$/ }),
  })
  await expect(secondRow.getByRole('link', { name: 'acct-second-admin' })).toHaveAttribute(
    'href',
    '#/accounts/acct-second-admin',
  )
  await expect(
    secondRow.locator('td[data-label="Granted by"]').getByRole('link', { name: 'admin@example.com' }),
  ).toHaveAttribute('href', '#/accounts/acct-1')
  await expect(secondRow.getByText('Suspended', { exact: true })).toBeVisible()

  await page.getByLabel('Email').fill('new-admin@example.com')
  await page.getByRole('button', { name: 'Grant admin' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Grant admin' }).click()
  await expect(dialog).toHaveCount(0)
  const post = requests.find(
    (request) => request.pathname === '/v1/admin/admins' && request.method === 'POST',
  )
  expect(post?.body).toEqual({ email: 'new-admin@example.com' })
  await expect
    .poll(
      () =>
        requests.filter(
          (request) => request.pathname === '/v1/admin/admins' && request.method === 'GET',
        ).length,
    )
    .toBe(2)
  const newRow = table.locator('tbody tr').filter({ hasText: 'new-admin@example.com' })
  await expect(newRow.getByRole('link', { name: 'acct-new-admin' })).toHaveAttribute(
    'href',
    '#/accounts/acct-new-admin',
  )
  await expect(page.getByRole('status').filter({ hasText: 'Admin access granted.' })).toBeVisible()
})

test('revoke admin confirms, deletes and refreshes the list', async ({ page, fixtures, requests }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/admins')
  const row = page.getByRole('table').locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^second-admin@example.com$/ }),
  })
  await row.getByRole('button', { name: 'Revoke' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('heading', { name: 'Revoke admin access' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Revoke' }).click()

  await expect(dialog).toHaveCount(0)
  const del = requests.find(
    (request) => request.pathname === '/v1/admin/admins/acct-second-admin',
  )
  expect(del?.method).toBe('DELETE')
  await expect
    .poll(
      () =>
        requests.filter(
          (request) => request.pathname === '/v1/admin/admins' && request.method === 'GET',
        ).length,
    )
    .toBe(2)
  await expect(
    page.getByRole('table').locator('tbody tr').filter({ hasText: 'acct-second-admin' }),
  ).toHaveCount(0)
  await expect(page.getByRole('status').filter({ hasText: 'Admin access revoked.' })).toBeVisible()
})

test('revoke shows the last admin refusal and refreshes the list', async ({ page, fixtures }) => {
  const admin = await fixtures
    .account()
    .id('acct-1')
    .email('admin@example.com')
    .admin()
    .adminGrantedAt('2026-12-01T08:00:00.000Z')
    .create()
  await fixtures.signIn(page, admin.email)
  await page.goto('/admin#/admins')
  const row = page.getByRole('table').locator('tbody tr').filter({
    has: page.locator('td[data-label="Email"]', { hasText: /^admin@example.com$/ }),
  })
  await row.getByRole('button', { name: 'Revoke' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('button', { name: 'Revoke' }).click()

  await expect(dialog.getByRole('alert')).toHaveText('The last active admin cannot be removed.')
  await expect(dialog).toBeVisible()
  await expect(
    page.getByRole('table').locator('tbody tr').filter({
      has: page.locator('td[data-label="Email"]', { hasText: /^admin@example.com$/ }),
    }),
  ).toHaveCount(1)
})

test('suspended overview shows the suspended state and signs out', async ({
  page,
  fixtures,
  faults,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  faults.respond({
    method: 'GET',
    path: '/v1/admin/overview',
    status: 403,
    body: { code: 'account_suspended' },
  })
  await page.goto('/admin')
  const region = page.getByRole('region', { name: 'Account suspended' })
  await expect(region.getByText('This account is suspended.')).toBeVisible()
  await expect(region.getByRole('button', { name: 'Sign out' })).toBeVisible()
  await region.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(requests.filter((r) => r.pathname === '/api/auth/sign-out')).toHaveLength(1)
})

test('sign out failure keeps the session and surfaces the error', async ({
  page,
  fixtures,
  faults,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  faults.respond({
    method: 'POST',
    path: '/api/auth/sign-out',
    status: 500,
    body: { code: 'internal' },
  })
  await page.goto('/admin')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('alert')).toHaveText('Could not sign out. Try again.')
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toHaveCount(0)
  expect(requests.filter((r) => r.pathname === '/api/auth/sign-out')).toHaveLength(1)

  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
  expect(requests.filter((r) => r.pathname === '/api/auth/sign-out')).toHaveLength(2)
})

test('restore and unsuspend submit empty objects when notes are blank', async ({ page, fixtures, requests }) => {
  const scene = await seedAdminScene(fixtures, { lapState: 'taken_down' })
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/laps/lap-1')
  await page.getByRole('region', { name: 'Lap detail' }).getByRole('button', { name: 'Restore' }).click()
  const restoreDialog = page.getByRole('dialog')
  await restoreDialog.getByRole('button', { name: 'Restore' }).click()
  await expect(restoreDialog).toHaveCount(0)
  const restorePost = requests.find(
    (request) => request.pathname === '/v1/admin/laps/lap-1/restore',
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
  const unsuspendPost = requests.find(
    (request) => request.pathname === '/v1/admin/accounts/acct-owner/unsuspend',
  )
  expect(unsuspendPost?.body).toEqual({})
})

test('account detail keeps the success notice when the refresh fails', async ({ page, fixtures, faults }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts/acct-owner')
  await expect(page.getByRole('heading', { name: 'Account detail', exact: true })).toBeVisible()
  faults.respond({
    method: 'GET',
    path: '/v1/admin/accounts/acct-owner',
    status: 500,
    body: { code: 'internal' },
  })
  await page.getByRole('button', { name: 'Unsuspend' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Unsuspend' }).click()
  await expect(page.getByRole('alert')).toHaveText('Could not load the account. Try again.')
  await expect(page.getByRole('status').filter({ hasText: 'Account unsuspended.' })).toBeVisible()
})

test('confirm dialogs manage focus within the dialog and restore it on close', async ({ page, fixtures }) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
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

test('a stale load-more response is ignored after a new search', async ({
  page,
  fixtures,
  faults,
  requests,
}) => {
  const scene = await seedAdminScene(fixtures)
  const bulkLaps = Array.from({ length: 26 }, (_, offset) => {
    const index = offset + 1
    const day = String(index).padStart(2, '0')
    return fixtures
      .publishedLap()
      .id(`lap-bulk-${String(index).padStart(2, '0')}`)
      .owner(scene.owner)
      .time(100_000 + index)
      .track('Monza', 'monza')
      .driver('Grid_Racer', 'GB')
      .telemetry(16)
      .createdAt(`2026-11-${day}T00:00:00.000Z`)
      .capturedAt(`2026-11-${day}T00:00:00.000Z`)
  })
  await fixtures.seed({ laps: bulkLaps })
  await fixtures.signIn(page, scene.admin.email)
  let releaseLoadMore: () => void = () => {}
  const loadMoreGate = new Promise<void>((resolve) => {
    releaseLoadMore = resolve
  })
  let heldLoadMore = false
  faults.hold(
    {
      method: 'GET',
      path: '/v1/admin/laps',
      when: (url) => url.searchParams.has('cursor'),
    },
    loadMoreGate,
  )
  await page.goto('/admin#/laps')
  const table = page.getByRole('table')
  await expect(table.locator('tbody tr')).toHaveCount(25)
  await page.getByRole('button', { name: 'Load more' }).click()
  await expect.poll(() => lapRequests(requests).some((request) => request.search.includes('cursor='))).toBe(true)
  heldLoadMore = true

  await page.getByLabel('Search').fill('suzuka')
  await page.getByRole('button', { name: 'Search' }).click()
  await expect.poll(() => lapRequests(requests).length).toBe(3)
  const newest = lapRequests(requests).at(-1)
  expect(new URLSearchParams(newest?.search ?? '').get('q')).toBe('suzuka')
  await expect(table.locator('tbody tr')).toHaveCount(1)

  releaseLoadMore()
  await expect.poll(() => heldLoadMore).toBe(true)
  await expect(table.locator('tbody tr')).toHaveCount(1)
  await expect(table.getByText('lap-bulk-01')).toHaveCount(0)
  await expect(table.getByRole('link', { name: 'lap-1' })).toBeVisible()
})

test('accounts empty copy is neutral without a search and specific with one', async ({
  page,
  fixtures,
  faults,
}) => {
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  faults.respond({
    method: 'GET',
    path: '/v1/admin/accounts',
    status: 200,
    body: { accounts: [], next: null },
  })
  await page.goto('/admin#/accounts')
  await expect(page.getByText('No accounts yet.')).toBeVisible()
  await page.getByLabel('Search').fill('missing')
  await page.getByRole('button', { name: 'Search' }).click()
  await expect(page.getByText('No accounts match this search.')).toBeVisible()
})

test('accounts and admins views have no horizontal overflow on mobile', async ({ page, fixtures }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const scene = await seedAdminScene(fixtures)
  await fixtures.signIn(page, scene.admin.email)
  await page.goto('/admin#/accounts')
  await expect(page.getByRole('heading', { name: 'Accounts' })).toBeVisible()
  await expect(page.getByRole('table').getByRole('link', { name: 'acct-owner' })).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)

  await page.goto('/admin#/admins')
  await expect(page.getByRole('heading', { name: 'Admins' })).toBeVisible()
  await expect(page.getByRole('table').getByRole('link', { name: 'acct-1' }).first()).toBeVisible()
  expect(await hasOverflow(page)).toBe(false)
})
