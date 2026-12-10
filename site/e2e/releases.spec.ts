import { test, expect } from '@playwright/test'

test('release notes list every stable build, newest first', async ({ page }) => {
  await page.goto('/releases/')
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Release notes.')

  const ids = await page
    .locator('.release')
    .evaluateAll((els) => els.map((el) => el.id))
  expect(ids.length).toBeGreaterThan(1)

  const versions = ids.map((id) => id.replace('v', '').replace(/-/g, '.'))
  expect(versions).toEqual([...versions].sort((a, b) => Number(b.split('.')[2]) - Number(a.split('.')[2])))

  for (const id of ids) {
    await expect(page.locator(`#${id} .release-title`)).not.toBeEmpty()
    await expect(page.locator(`#${id} .release-items li`).first()).toBeVisible()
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
  expect(body).toMatch(/<title>LapCraft 0\.2\.\d+<\/title>/)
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
