const SITE = 'https://lapcraft.jlai.ca'
const GITHUB = 'https://github.com/jlai403/lapcraft'

export type JsonLd = Record<string, unknown>

export function toJsonLd(data: JsonLd): string {
  return JSON.stringify(data).replace(/</g, '\\u003c')
}

export function softwareApplication(input: { description: string; version?: string }): JsonLd {
  return {
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: 'LapCraft',
    description: input.description,
    image: `${SITE}/og.png`,
    screenshot: `${SITE}/media/replay-poster.jpg`,
    url: `${SITE}/`,
    operatingSystem: 'Android 10 or later, macOS 13 or later (Apple Silicon), Linux x86_64',
    applicationCategory: 'UtilitiesApplication',
    ...(input.version ? { softwareVersion: input.version } : {}),
    releaseNotes: `${SITE}/releases/`,
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
    downloadUrl: `${GITHUB}/releases/latest`,
    author: { '@type': 'Person', name: 'jlai403', url: 'https://github.com/jlai403' },
    license: 'https://www.gnu.org/licenses/gpl-3.0.html',
    sameAs: [GITHUB],
    inLanguage: 'en',
  }
}

export function breadcrumbs(items: { name: string; path: string }[]): JsonLd {
  return {
    '@context': 'https://schema.org',
    '@type': 'BreadcrumbList',
    itemListElement: items.map((item, index) => ({
      '@type': 'ListItem',
      position: index + 1,
      name: item.name,
      item: new URL(item.path, SITE).href,
    })),
  }
}

export function article(input: {
  headline: string
  description: string
  datePublished: string
  dateModified: string
  path: string
}): JsonLd {
  return {
    '@context': 'https://schema.org',
    '@type': 'TechArticle',
    headline: input.headline,
    description: input.description,
    datePublished: input.datePublished,
    dateModified: input.dateModified,
    mainEntityOfPage: new URL(input.path, SITE).href,
    image: `${SITE}/og.png`,
    author: { '@type': 'Person', name: 'jlai403', url: 'https://github.com/jlai403' },
    inLanguage: 'en',
  }
}
