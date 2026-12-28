import { test, expect } from '@playwright/test'

function compareVersions(a: string, b: string): number {
  const left = a.split('.').map(Number)
  const right = b.split('.').map(Number)
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    const diff = (left[i] ?? 0) - (right[i] ?? 0)
    if (diff !== 0) return diff
  }
  return 0
}

test('release notes list every stable build, newest first', async ({ page }) => {
  await page.goto('/releases/')
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Release notes.')

  const entries = await page.locator('.release').evaluateAll((els) =>
    els.map((el) => ({
      product: el.getAttribute('data-product') ?? '',
      version: el.getAttribute('data-version') ?? '',
      date: el.querySelector('time')?.getAttribute('datetime') ?? '',
      id: el.id,
    })),
  )
  expect(entries.length).toBeGreaterThan(1)
  expect(new Set(entries.map((entry) => entry.product))).toEqual(new Set(['android', 'desktop']))

  const dates = entries.map((entry) => entry.date)
  expect(dates).toEqual([...dates].sort().reverse())

  for (const product of ['android', 'desktop']) {
    const versions = entries.filter((entry) => entry.product === product).map((entry) => entry.version)
    expect(versions.length).toBeGreaterThan(0)
    expect(versions).toEqual([...versions].sort((a, b) => compareVersions(b, a)))
  }

  for (const entry of entries) {
    await expect(page.locator(`#${entry.id} .release-title`)).not.toBeEmpty()
    await expect(page.locator(`#${entry.id} .release-items li`).first()).toBeVisible()
    await expect(page.locator(`#${entry.id} .product`)).toBeVisible()
  }
})

test('the oldest entry is the full feature list', async ({ page }) => {
  await page.goto('/releases/')
  const items = page.locator('.release').last().locator('.release-items li')
  expect(await items.count()).toBeGreaterThanOrEqual(8)
})

test('release notes feed is served as xml', async ({ request }) => {
  const response = await request.get('/releases.xml')
  expect(response.status()).toBe(200)
  expect(response.headers()['content-type']).toContain('xml')
  const body = await response.text()
  expect(body).toContain('<rss')
  expect(body).toContain('<title>LapCraft release notes</title>')
  expect(body).toMatch(/<title>LapCraft Android 0\.2\.\d+<\/title>/)
  expect(body).toContain('<title>LapCraft Desktop 0.1.0</title>')
})

test('releases is linked from the header and the footer', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('nav a[href="/releases/"]')).toBeVisible()
  await expect(page.locator('footer a[href="/releases/"]')).toBeVisible()
})

test('release notes fit a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/releases/')
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  )
  expect(overflow).toBe(false)
})
