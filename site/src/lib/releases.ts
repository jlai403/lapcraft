import releaseData from './releases.json'

export type Product = 'android' | 'desktop'

export interface ReleaseNote {
  product: Product
  version: string
  date: string
  title: string
  items: string[]
}

function versionParts(version: string): number[] {
  return version.split('.').map(Number)
}

function compareVersions(a: string, b: string): number {
  const left = versionParts(a)
  const right = versionParts(b)
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    const diff = (left[i] ?? 0) - (right[i] ?? 0)
    if (diff !== 0) return diff
  }
  return 0
}

function validateVersion(release: ReleaseNote): string {
  const where = `release notes: ${release.product} ${release.version || 'an entry without a version'}`
  if (release.product === 'android' && !/^0\.2\.\d+$/.test(release.version)) {
    throw new Error(`${where} is not a 0.2.N version`)
  }
  if (release.product === 'desktop' && !/^\d+\.\d+\.\d+$/.test(release.version)) {
    throw new Error(`${where} is not a major.minor.patch version`)
  }
  return where
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function parseRelease(value: unknown, index: number): ReleaseNote {
  if (!isRecord(value)) throw new Error(`release notes: entry ${index + 1} is not an object`)
  const { product, version, date, title, items } = value
  if (product !== 'android' && product !== 'desktop') {
    throw new Error(`release notes: entry ${index + 1} has an unknown product`)
  }
  if (typeof version !== 'string' || typeof date !== 'string' || typeof title !== 'string') {
    throw new Error(`release notes: entry ${index + 1} needs version, date and title strings`)
  }
  if (!Array.isArray(items) || items.some((item) => typeof item !== 'string')) {
    throw new Error(`release notes: entry ${index + 1} needs an items string array`)
  }
  return { product, version, date, title, items }
}

export function assertReleases(list: ReleaseNote[]): void {
  const seen = new Set<string>()
  const previousByProduct = new Map<Product, string>()
  let previousDate = ''
  for (const release of list) {
    const where = validateVersion(release)
    const key = `${release.product} ${release.version}`
    if (seen.has(key)) {
      throw new Error(`${where} appears twice`)
    }
    seen.add(key)
    const previousVersion = previousByProduct.get(release.product)
    if (previousVersion && compareVersions(release.version, previousVersion) >= 0) {
      throw new Error(`${where} is out of order, newest first`)
    }
    previousByProduct.set(release.product, release.version)
    if (!/^\d{4}-\d{2}-\d{2}$/.test(release.date) || Number.isNaN(Date.parse(release.date))) {
      throw new Error(`${where} has no usable date`)
    }
    if (previousDate && release.date > previousDate) {
      throw new Error(`${where} is dated after the entry above it`)
    }
    previousDate = release.date
    if (!release.title.trim() || release.items.length === 0) {
      throw new Error(`${where} needs a title and at least one line`)
    }
    for (const line of [release.title, ...release.items]) {
      if (/[\u2013\u2014\u2018\u2019\u201c\u201d]/.test(line)) {
        throw new Error(`${where} has a dash or curly quote in "${line}"`)
      }
    }
  }
}

export function parseReleases(value: unknown): ReleaseNote[] {
  if (!Array.isArray(value)) throw new Error('release notes: expected an array')
  const list = value.map(parseRelease)
  assertReleases(list)
  if (list.length === 0) throw new Error('release notes: at least one entry is required')
  return list
}

export const releases: ReleaseNote[] = parseReleases(releaseData)

const [firstRelease] = releases
if (!firstRelease) throw new Error('release notes: at least one entry is required')

export const latestRelease = firstRelease

export function latestFor(product: Product): ReleaseNote {
  const match = releases.find((release) => release.product === product)
  if (!match) throw new Error(`release notes: no ${product} release`)
  return match
}

export function isLatestForProduct(release: ReleaseNote, list: ReleaseNote[] = releases): boolean {
  return list.find((item) => item.product === release.product) === release
}

export function releaseLabel(release: ReleaseNote): string {
  return release.product === 'android' ? 'Android' : 'Desktop'
}

export function releaseAnchor(release: ReleaseNote): string {
  if (release.product === 'android') return `v${release.version.replace(/\./g, '-')}`
  return `${release.product}-${release.version.replace(/\./g, '-')}`
}

export function formatDate(iso: string): string {
  return new Date(iso).toLocaleDateString('en-GB', {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
  })
}
