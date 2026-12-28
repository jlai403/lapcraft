import { test, expect } from '@playwright/test'

test('closing cta is a grid with a gap', async ({ page }) => {
  await page.goto('/')
  const cta = page.locator('.closing .cta')
  await expect(cta).toHaveCSS('display', 'grid')
  await expect(cta).toHaveCSS('gap', '12px')
})

test('desktop: no horizontal overflow', async ({ page }) => {
  await page.goto('/')
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth)
  expect(overflow).toBe(false)
})

test('mobile: download options stack and fit', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.locator('#download').scrollIntoViewIfNeeded()
  const options = page.locator('.download-option')
  await expect(options).toHaveCount(3)
  for (let i = 0; i < await options.count(); i++) {
    expect(await options.nth(i).evaluate((e) => getComputedStyle(e).flexDirection)).toBe('column')
  }
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  )
  expect(overflow).toBe(false)
})

test('mobile: community and desktop sections fit the phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.locator('#community').scrollIntoViewIfNeeded()
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  )
  expect(overflow).toBe(false)
})