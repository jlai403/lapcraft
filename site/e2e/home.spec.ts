import { test, expect } from '@playwright/test'

test('home loads without console errors', async ({ page }) => {
  const errors: string[] = []
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()) })
  const failed: string[] = []
  page.on('requestfailed', (r) => {
    if (!r.url().match(/\.(mp4|webm|jpg|png|webp)$/)) failed.push(r.url())
  })
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Find the tenth.')
  expect(errors, errors.join('\n')).toHaveLength(0)
  expect(failed, failed.join('\n')).toHaveLength(0)
})

test('every reveal resolves to visible after scroll', async ({ page }) => {
  await page.goto('/')
  await page.evaluate(async () => {
    const step = 400
    for (let y = 0; y < document.body.scrollHeight; y += step) {
      window.scrollTo(0, y)
      await new Promise((r) => requestAnimationFrame(() => r(null)))
    }
    window.scrollTo(0, document.body.scrollHeight)
    await new Promise((r) => setTimeout(r, 2000))
  })
  const hidden = await page.$$eval('.reveal', (els) =>
    els.filter((e) => getComputedStyle(e).opacity === '0').length
  )
  expect(hidden).toBe(0)
})

test('primary ctas and sections present', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('link', { name: /Download LapCraft/i }).first()).toBeVisible()
  await expect(page.getByRole('link', { name: /Source on GitHub/i }).first()).toBeVisible()
  for (const h of [
    'The replay shows the lap.',
    'Capture, import, compare.',
    'Two laps, one clock.',
    'Publish a lap. Fetch a reference.',
    'The same laps, on your computer.',
    'Download LapCraft.',
  ]) {
    await expect(page.getByRole('heading', { name: h })).toBeVisible()
  }
})

test('download section offers each platform', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('#download .window')).toHaveCount(0)
  await expect(page.locator('#download .download-option')).toHaveCount(3)
  await expect(page.locator('#download .download-option[data-primary]')).toHaveCount(1)
  for (const href of [
    'releases/latest/download/LapCraft.apk',
    'releases/download/desktop-stable/LapCraft.dmg',
    'releases/download/desktop-stable/LapCraft-x86_64.AppImage',
  ]) {
    await expect(page.locator(`#download a[href*="${href}"]`)).toBeVisible()
  }
  await expect(page.locator('#download a[href="/releases/"]')).toBeVisible()
})

test('download section prioritises the visitor OS', async ({ browser }) => {
  const cases = [
    { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/131.0 Safari/537.36', platform: 'macos' },
    { userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36', platform: 'linux' },
    { userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 Chrome/131.0 Mobile Safari/537.36', platform: 'android' },
    { userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36', platform: 'android' },
  ]
  for (const { userAgent, platform } of cases) {
    const context = await browser.newContext({ userAgent })
    const page = await context.newPage()
    await page.goto('/')
    const primary = page.locator('#download .download-option[data-primary]')
    await expect(primary).toHaveCount(1)
    await expect(primary).toHaveAttribute('data-platform', platform)
    await expect(primary).toHaveCSS('order', '-1')
    await context.close()
  }
})

test('desktop section walks through the app tabs with parallax', async ({ page }) => {
  await page.goto('/')
  const steps = page.locator('[data-desktop-step]')
  await expect(steps).toHaveCount(4)
  for (const label of ['Library', 'Community', 'Record', 'Settings']) {
    await expect(page.locator('.desktop-step h3', { hasText: label })).toHaveCount(1)
  }

  await page.evaluate(() => {
    const flow = document.querySelector('.desktop-flow')
    if (!flow) return
    window.scrollTo({ top: flow.getBoundingClientRect().top + window.scrollY - 64, behavior: 'instant' as ScrollBehavior })
  })
  await steps.nth(2).evaluate((el) => {
    const stage = document.querySelector('[data-desktop-stage]')
    const stageBottom = stage ? stage.getBoundingClientRect().bottom : 0
    const top = Math.max(0, Math.min(stageBottom, window.innerHeight))
    const target = top + (window.innerHeight - top) * 0.3
    const rect = el.getBoundingClientRect()
    window.scrollBy({ top: rect.top + rect.height / 2 - target, behavior: 'instant' as ScrollBehavior })
  })
  await expect(steps.nth(2)).toHaveClass(/active/)
  await expect(page.locator('[data-desktop-shot="2"]')).toHaveClass(/active/)
  await expect(page.locator('[data-desktop-shot="0"]')).not.toHaveClass(/active/)

  const image = page.locator('[data-desktop-shot="2"] img')
  await expect(image).toBeVisible()
  await expect
    .poll(() => image.evaluate((el) => (el as HTMLImageElement).complete && (el as HTMLImageElement).naturalWidth > 0))
    .toBe(true)

  const shots = page.locator('.desktop-shots')
  const before = await shots.evaluate((el) => getComputedStyle(el).transform)
  await page.evaluate(() => window.scrollBy(0, 320))
  await expect
    .poll(() => shots.evaluate((el) => getComputedStyle(el).transform))
    .not.toBe(before)
})