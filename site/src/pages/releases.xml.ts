import type { APIRoute } from 'astro'
import { releases, releaseAnchor, releaseLabel } from '../lib/releases'

const SITE = 'https://lapcraft.jlai.ca'

function escapeXml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

export const GET: APIRoute = () => {
  const items = releases
    .map((release) => {
      const url = `${SITE}/releases/#${releaseAnchor(release)}`
      const lines = release.items
        .map((item) => `<li>${escapeXml(item.replace(/`/g, ''))}</li>`)
        .join('')
      const description = `<p>${escapeXml(release.title)}</p><ul>${lines}</ul>`
      return [
        '    <item>',
        `      <title>LapCraft ${releaseLabel(release)} ${release.version}</title>`,
        `      <link>${url}</link>`,
        `      <guid isPermaLink="true">${url}</guid>`,
        `      <pubDate>${new Date(release.date).toUTCString()}</pubDate>`,
        `      <description>${escapeXml(description)}</description>`,
        '    </item>',
      ].join('\n')
    })
    .join('\n')

  const body = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<rss version="2.0">',
    '  <channel>',
    '    <title>LapCraft release notes</title>',
    `    <link>${SITE}/releases/</link>`,
    `    <description>What changed in each stable LapCraft build.</description>`,
    '    <language>en</language>',
    items,
    '  </channel>',
    '</rss>',
    '',
  ].join('\n')

  return new Response(body, {
    headers: { 'Content-Type': 'application/xml; charset=utf-8' },
  })
}
