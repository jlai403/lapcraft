import {
  formatDate,
  isLatestForProduct,
  releaseAnchor,
  releaseLabel,
  type ReleaseNote,
} from './releases'

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

function escapeXml(value: string): string {
  return escapeHtml(value).replace(/'/g, '&apos;')
}

function renderItem(item: string): string {
  return item
    .split('`')
    .map((part, index) => (index % 2 === 1 ? `<code>${escapeHtml(part)}</code>` : escapeHtml(part)))
    .join('')
}

export function renderReleaseList(list: ReleaseNote[]): string {
  return list
    .map((release) => {
      const latest = isLatestForProduct(release, list) ? '<span class="latest">Latest</span>' : ''
      const items = release.items.map((item) => `<li>${renderItem(item)}</li>`).join('')
      return [
        `<li class="release" id="${releaseAnchor(release)}" data-product="${release.product}" data-version="${escapeHtml(release.version)}">`,
        '<div class="release-meta">',
        `<a class="version" href="#${releaseAnchor(release)}">${escapeHtml(release.version)}</a>`,
        `<span class="product ${release.product}">${releaseLabel(release)}</span>`,
        `<time datetime="${release.date}">${escapeHtml(formatDate(release.date))}</time>`,
        latest,
        '</div>',
        '<div class="release-body">',
        `<h2 class="release-title">${escapeHtml(release.title)}</h2>`,
        `<ul class="release-items">${items}</ul>`,
        '</div>',
        '</li>',
      ]
        .filter(Boolean)
        .join('')
    })
    .join('')
}

export function renderReleasesXml(list: ReleaseNote[], site: string): string {
  const items = list
    .map((release) => {
      const url = `${site}/releases/#${releaseAnchor(release)}`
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

  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<rss version="2.0">',
    '  <channel>',
    '    <title>LapCraft release notes</title>',
    `    <link>${site}/releases/</link>`,
    '    <description>What changed in each stable LapCraft build.</description>',
    '    <language>en</language>',
    items,
    '  </channel>',
    '</rss>',
    '',
  ].join('\n')
}
