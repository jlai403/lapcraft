import { chromium } from '@playwright/test';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, a) => {
    const m = a.match(/^--([^=]+)=(.*)$/);
    if (m) acc.push([m[1], m[2]]);
    return acc;
  }, [])
);

const base = args.base || 'http://localhost:4321';
const urls = (args.url || '/').split(',').map(s => s.trim());
const widths = (args.widths || '390,1440').split(',').map(n => parseInt(n, 10));
const out = args.out || '/tmp/shots';

await mkdir(out, { recursive: true });
const browser = await chromium.launch();
for (const url of urls) {
  for (const w of widths) {
    const ctx = await browser.newContext({ viewport: { width: w, height: 900 } });
    const page = await ctx.newPage();
    await page.goto(base + url, { waitUntil: 'networkidle' });
    await page.waitForTimeout(400);
    const name = `${url.replace(/[^a-z0-9]/gi, '_') || 'home'}-${w}.png`;
    await page.screenshot({ path: path.join(out, name), fullPage: true });
    console.log(path.join(out, name));
    await ctx.close();
  }
}
await browser.close();