import { test, expect } from '@playwright/test'

test.use({ reducedMotion: 'reduce' })

test('reduced motion shows posters and hides the stage', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('[data-stage]')).toBeHidden()
  await expect(page.locator('[data-inline-media]').first()).toBeVisible()
  const sticky = await page.locator('.showcase-copy').evaluate((e) => getComputedStyle(e).position)
  expect(sticky).not.toBe('sticky')
})
test('reduced motion stacks the desktop screenshots inline', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('[data-desktop-stage]')).toBeHidden()
  await expect(page.locator('[data-desktop-inline]').first()).toBeVisible()
  await expect(page.locator('.desktop-step')).toHaveCount(4)
})
