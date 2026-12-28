export type Product = 'android' | 'desktop'

export interface ReleaseNote {
  product: Product
  version: string
  date: string
  title: string
  items: string[]
}

export const releases: ReleaseNote[] = [
  {
    product: 'android',
    version: '0.2.431',
    date: '2026-12-27',
    title: 'Publish laps to the community.',
    items: [
      'The `Community` tab signs in with an account by email one-time code. The library stays local and works signed out.',
      'Publish a lap and its replay, browse and search published laps, and fetch a lap into your library to compare.',
      '`Yours` lists your published laps with `Unpublish` and `Download`. `Unpublish` removes the lap from the server.',
      'Background publish jobs keep the metadata and replay upload running outside the app. `Auto publish` is opt in and off by default.',
      '`Sync settings` copies account preferences to another signed-in device. It never carries laps, the PS5 address, consent or keys.',
      'Published state follows the account. A lap published by another account stays in your library and cannot be published by you.',
    ],
  },
  {
    product: 'desktop',
    version: '0.1.0',
    date: '2026-12-27',
    title: 'LapCraft comes to the desktop.',
    items: [
      'A native app for macOS 13 or later on Apple Silicon and Linux x86_64 as an AppImage.',
      'Full parity with Android: capture, library, replay sync and trim, playback, compare and the community.',
      'Keyboard-first navigation with a command palette, native menus, file dialogs, drag and drop and open-with.',
      'Lap folders and library archives are the same formats as Android, so a library moves between them.',
      'The app checks its update channel on launch and at most once every 24 hours, and installs a signed update only after you accept it.',
      'Streaming and capture run while the app is open. macOS adds a menu bar item for capture state.',
      'The macOS build is ad-hoc signed and not notarized. The first launch needs Open Anyway in System Settings.',
      'Windows has no package or support claim yet.',
    ],
  },
  {
    product: 'android',
    version: '0.2.407',
    date: '2026-12-06',
    title: 'Clips sync to their laps automatically.',
    items: [
      'Sync clip reads the lap timer off the replay and picks the first frame after the line. No more guessing from the clip length.',
      'Probes fill in as they decode, each with its timer read. `Review frames` shows the crop it used and the start it implies.',
      'If the read fails, the start stays empty and `Save clip` stays off until you pick a frame.',
      'The ruler and trim strip still work if you want to set the start by hand.',
    ],
  },
  {
    product: 'android',
    version: '0.2.392',
    date: '2026-11-28',
    title: 'Edit a lap as soon as it saves.',
    items: [
      'The edit sheet opens over Record right after a save, so you can tag the event while it is still fresh.',
      'The telemetry notification has a `Capture lap` action while you are connected.',
      'You can group the library by track instead of event.',
      'The player header shows the track, car and driver.',
      'Library rows are three lines now, with sticky group headers.',
    ],
  },
  {
    product: 'android',
    version: '0.2.368',
    date: '2026-11-24',
    title: 'Usage sharing is opt in.',
    items: ['Anonymous usage sharing sits off until you turn it on.'],
  },
  {
    product: 'android',
    version: '0.2.362',
    date: '2026-11-23',
    title: 'Tyre, TCS and brake balance per lap.',
    items: [
      'Every lap can carry a tyre compound, TCS and brake balance. Set them when you record or later in the edit sheet.',
      'The app ships with two Suzuka laps, so a fresh install has something to open.',
      'The championship schedule follows your region now.',
      'Untagged laps no longer show up under Past events.',
      '`Remove replay` drops the clip and keeps the telemetry.',
    ],
  },
  {
    product: 'android',
    version: '0.2.345',
    date: '2026-11-21',
    title: 'What the app does.',
    items: [
      'It reads GT7 telemetry over your own network at 60 Hz: speed, gear, RPM, throttle, brake and steering angle.',
      "Import the PS5 replay and LapCraft trims it to the lap's real span, at the quality you choose.",
      'The library groups laps by event, with tabs, filters and sort. Tags come from GridStats and the championship schedule.',
      'The player has the HUD, charts, tyre heatmap and track map. Share the video, a screenshot or the CSV.',
      'Compare two laps on one clock, with a delta aligned by distance.',
      'Add a GridStats key for DR and SR.',
      'Export and import the library as a zip.',
      'Update checks open the release page. Nothing installs itself.',
    ],
  },
]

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

export function assertReleases(list: ReleaseNote[] = releases): void {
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

assertReleases()

const [firstRelease] = releases
if (!firstRelease) throw new Error('release notes: at least one entry is required')

export const latestRelease = firstRelease

export function latestFor(product: Product): ReleaseNote {
  const match = releases.find((release) => release.product === product)
  if (!match) throw new Error(`release notes: no ${product} release`)
  return match
}

export function isLatestForProduct(release: ReleaseNote): boolean {
  return latestFor(release.product) === release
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
