import { test, expect } from '@playwright/test'

test.use({ javaScriptEnabled: false })

test('content visible without JavaScript', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible()
  const hidden = await page.$$eval('.reveal', (els) =>
    els.filter((e) => getComputedStyle(e).opacity === '0').length
  )
  expect(hidden).toBe(0)
  await expect(page.getByRole('heading', { name: 'Capture, import, compare.' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Publish a lap. Fetch a reference.' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'The same laps, on your computer.' })).toBeVisible()
  await expect(page.locator('[data-desktop-stage]')).toBeHidden()
  await expect(page.locator('[data-desktop-inline]').first()).toBeVisible()
})