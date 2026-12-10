/**
 * Release notes, newest first. Added by hand when a stable ships, so the page
 * says what a driver notices, not what the commits say.
 *
 * The oldest entry is the baseline: it lists everything the app does as of
 * that build. Every entry after it lists only what changed.
 */
export interface ReleaseNote {
  /** Version without the leading v, for example 0.2.407. */
  version: string
  /** Stable release date, ISO. */
  date: string
  /** One line under the version. */
  title: string
  /** UI labels are wrapped in backticks and render as code. */
  items: string[]
}

export const releases: ReleaseNote[] = [
  {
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
    version: '0.2.368',
    date: '2026-11-24',
    title: 'Usage sharing is opt in.',
    items: ['Anonymous usage sharing sits off until you turn it on.'],
  },
  {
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

/** Fails the build on a version, date, order, or copy mistake. */
export function assertReleases(list: ReleaseNote[] = releases): void {
  const seen = new Set<string>()
  let previous = Number.POSITIVE_INFINITY
  for (const release of list) {
    const where = `release notes: ${release.version || 'an entry without a version'}`
    if (!/^0\.2\.\d+$/.test(release.version)) {
      throw new Error(`${where} is not a 0.2.N version`)
    }
    if (seen.has(release.version)) {
      throw new Error(`${where} appears twice`)
    }
    seen.add(release.version)
    const patch = Number(release.version.split('.')[2])
    if (patch >= previous) {
      throw new Error(`${where} is out of order, newest first`)
    }
    previous = patch
    if (!/^\d{4}-\d{2}-\d{2}$/.test(release.date) || Number.isNaN(Date.parse(release.date))) {
      throw new Error(`${where} has no usable date`)
    }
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

/** 2026-12-06 becomes 6 December 2026. */
export function formatDate(iso: string): string {
  return new Date(iso).toLocaleDateString('en-GB', {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
  })
}
