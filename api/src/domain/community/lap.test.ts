import { describe, expect, it } from 'vitest'
import { DEFAULT_POLICY } from '../../config/limits'
import { accountId } from '../core/account'
import {
  attachClip,
  deleteLap,
  draftLap,
  publish,
  restore,
  storeTelemetry,
  takeDown,
  tombstone,
  updateFacts,
  type DraftInput,
  type Lap,
  type TelemetryRef,
} from './lap'

const owner = accountId('acct_1')!
const now = '2026-12-12T00:00:00.000Z'
const later = '2026-12-12T01:00:00.000Z'

function input(overrides: Partial<DraftInput> = {}): DraftInput {
  return {
    id: 'lap-1',
    capturedAt: '2026-12-11T20:00:00.000Z',
    lapTimeMs: 95_842,
    sampleRateHz: 60,
    trackId: '6e378b',
    trackLabel: 'Suzuka Circuit',
    carCode: 3529,
    carName: 'Dallara SF23',
    driverPsnId: 'driver_one',
    tyre: 'RS',
    tcs: 0,
    brakeBalance: 0,
    event: null,
    ...overrides,
  }
}

const telemetry: TelemetryRef = {
  key: 'accounts/acct_1/laps/lap-1/telemetry.gt7lap',
  sha256: 'a'.repeat(64),
  bytes: 445_924,
  sampleCount: 5750,
  spanMs: 95_931,
  rateHz: 60,
}

function draft(overrides: Partial<DraftInput> = {}): Lap {
  const result = draftLap(input(overrides), owner, now, DEFAULT_POLICY)
  if (!result.ok) throw new Error(JSON.stringify(result.error))
  return result.value
}

function stored(overrides: Partial<DraftInput> = {}): Lap {
  const result = storeTelemetry(draft(overrides), telemetry, { status: 'ok' }, now)
  if (!result.ok) throw new Error(JSON.stringify(result.error))
  return result.value
}

function published(overrides: Partial<DraftInput> = {}): Lap {
  const result = publish(stored(overrides), now)
  if (!result.ok) throw new Error(JSON.stringify(result.error))
  return result.value
}

describe('draftLap', () => {
  it('starts a pending draft with no server presence yet', () => {
    const lap = draft()
    expect(lap.state).toBe('draft')
    expect(lap.check.status).toBe('pending')
    expect(lap.telemetry).toBeNull()
    expect(lap.publishedAt).toBeNull()
  })

  it('keeps a two-letter driver country and rejects anything else', () => {
    expect(draft({ driverCountry: 'GB' }).driverCountry).toBe('GB')
    expect(draft({ driverCountry: null }).driverCountry).toBeNull()
    const bad = draftLap(input({ driverCountry: 'british' }), owner, now, DEFAULT_POLICY)
    expect(bad.ok).toBe(false)
    if (!bad.ok && bad.error.code === 'invalid_request') {
      expect(bad.error.fields.map((issue) => issue.field)).toContain('driverCountry')
    }
  })

  it('reports every bad field at once', () => {
    const result = draftLap(
      input({ id: '../escape', lapTimeMs: 5, tyre: 'XX', tcs: 9, brakeBalance: 7, driverCountry: 'X' }),
      owner,
      now,
      DEFAULT_POLICY,
    )
    expect(result.ok).toBe(false)
    if (!result.ok) {
      expect(result.error.code).toBe('invalid_request')
      if (result.error.code === 'invalid_request') {
        expect(result.error.fields.map((issue) => issue.field).sort()).toEqual([
          'brakeBalance',
          'driverCountry',
          'id',
          'lapTimeMs',
          'tcs',
          'tyre',
        ])
      }
    }
  })

  it('allows an unknown track and no driver; they only block publishing', () => {
    const lap = draft({ trackId: '', trackLabel: 'Unknown', driverPsnId: null })
    expect(lap.track.id).toBe('')
    expect(lap.driver).toBeNull()
  })
})

describe('storeTelemetry', () => {
  it('moves a draft to stored and takes the span from the file', () => {
    const lap = stored()
    expect(lap.state).toBe('stored')
    expect(lap.spanMs).toBe(95_931)
    expect(lap.check.status).toBe('ok')
  })

  it('refuses new telemetry on a published lap', () => {
    const result = storeTelemetry(published(), telemetry, { status: 'ok' }, now)
    expect(result).toEqual({ ok: false, error: { code: 'conflict', current: 'published' } })
  })
})

describe('publish', () => {
  it('refuses a draft with no telemetry', () => {
    expect(publish(draft(), now)).toEqual({ ok: false, error: { code: 'not_checked' } })
  })

  it('refuses a flagged file and stays local', () => {
    const flagged = storeTelemetry(
      draft(),
      telemetry,
      { status: 'flagged', reason: 'path_not_closed', detail: 'gap' },
      now,
    )
    if (!flagged.ok) throw new Error('expected stored')
    expect(publish(flagged.value, now)).toEqual({
      ok: false,
      error: { code: 'bad_telemetry', reason: 'path_not_closed' },
    })
  })

  it('refuses without a track', () => {
    expect(publish(stored({ trackId: '' }), now)).toEqual({
      ok: false,
      error: { code: 'track_required_for_listing' },
    })
  })

  it('refuses without a driver', () => {
    expect(publish(stored({ driverPsnId: null }), now)).toEqual({
      ok: false,
      error: { code: 'driver_required_for_listing' },
    })
  })

  it('stamps the publication time and carries the driver country', () => {
    const lap = published({ driverCountry: 'JP' })
    expect(lap.state).toBe('published')
    expect(lap.publishedAt).toBe(now)
    expect(lap.driverCountry).toBe('JP')
  })

  it('refuses a second publish', () => {
    expect(publish(published(), now)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'published' },
    })
  })
})

describe('updateFacts', () => {
  it('keeps a published lap published and updates the country', () => {
    const result = updateFacts(
      published(),
      {
        trackId: '6e378b',
        trackLabel: 'Suzuka Circuit',
        carName: 'Dallara SF23',
        driverPsnId: 'driver_one',
        driverCountry: 'GB',
        tyre: null,
        tcs: null,
        brakeBalance: null,
        event: null,
      },
      now,
      DEFAULT_POLICY,
    )
    expect(result.ok && result.value.state).toBe('published')
    expect(result.ok && result.value.driverCountry).toBe('GB')
  })

  it('refuses to edit a deleted lap', () => {
    const deleted = deleteLap(published(), now)
    if (!deleted.ok) throw new Error('expected deleted')
    const result = updateFacts(
      deleted.value,
      {
        trackId: 'x',
        trackLabel: 'X',
        carName: 'Car',
        driverPsnId: 'a',
        tyre: null,
        tcs: null,
        brakeBalance: null,
        event: null,
      },
      now,
      DEFAULT_POLICY,
    )
    expect(result).toEqual({ ok: false, error: { code: 'conflict', current: 'deleted' } })
  })
})

describe('deleteLap', () => {
  it('is terminal', () => {
    const deleted = deleteLap(published(), now)
    if (!deleted.ok) throw new Error('expected deleted')
    expect(deleted.value.state).toBe('deleted')
    expect(deleteLap(deleted.value, now)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'deleted' },
    })
  })
})

describe('tombstone', () => {
  it('keeps no telemetry reference, clip, driver or country', () => {
    const clipped = attachClip(
      published({ driverCountry: 'GB' }),
      { key: 'accounts/acct_1/laps/lap-1/clip.mp4', bytes: 24 },
      now,
    )
    if (!clipped.ok) throw new Error('expected clip')
    const deleted = deleteLap(clipped.value, now)
    if (!deleted.ok) throw new Error('expected deleted')
    const cleared = tombstone(deleted.value, now)
    expect(cleared.telemetry).toBeNull()
    expect(cleared.clip).toBeNull()
    expect(cleared.driver).toBeNull()
    expect(cleared.driverCountry).toBeNull()
  })
})

const facts = {
  trackId: '6e378b',
  trackLabel: 'Suzuka Circuit',
  carName: 'Dallara SF23',
  driverPsnId: 'driver_one',
  tyre: null,
  tcs: null,
  brakeBalance: null,
  event: null,
}

function takenDown(): Lap {
  const result = takeDown(published(), later)
  if (!result.ok) throw new Error(JSON.stringify(result.error))
  return result.value
}

describe('takeDown', () => {
  it('moves a published lap to taken_down and updates updatedAt', () => {
    const result = takeDown(published(), later)
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.value.state).toBe('taken_down')
    expect(result.value.updatedAt).toBe(later)
  })

  it('refuses a draft', () => {
    expect(takeDown(draft(), later)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'draft' },
    })
  })

  it('refuses a stored lap', () => {
    expect(takeDown(stored(), later)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'stored' },
    })
  })

  it('refuses a lap already taken down', () => {
    expect(takeDown(takenDown(), later)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'taken_down' },
    })
  })

  it('refuses a deleted lap', () => {
    const deleted = deleteLap(published(), now)
    if (!deleted.ok) throw new Error('expected deleted')
    expect(takeDown(deleted.value, later)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'deleted' },
    })
  })
})

describe('restore', () => {
  it('moves a taken down lap back to published and keeps publishedAt', () => {
    const lap = takenDown()
    const result = restore(lap, later)
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.value.state).toBe('published')
    expect(result.value.publishedAt).toBe(lap.publishedAt)
    expect(result.value.updatedAt).toBe(later)
  })

  it('refuses every other state', () => {
    const deleted = deleteLap(published(), now)
    if (!deleted.ok) throw new Error('expected deleted')
    const cases: Array<[Lap, 'draft' | 'stored' | 'published' | 'deleted']> = [
      [draft(), 'draft'],
      [stored(), 'stored'],
      [published(), 'published'],
      [deleted.value, 'deleted'],
    ]
    for (const [lap, current] of cases) {
      expect(restore(lap, later)).toEqual({
        ok: false,
        error: { code: 'conflict', current },
      })
    }
  })
})

describe('taken down lap guards', () => {
  it('refuses publish with taken_down', () => {
    expect(publish(takenDown(), later)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'taken_down' },
    })
  })

  it('lets deleteLap move taken_down to deleted', () => {
    const result = deleteLap(takenDown(), later)
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.value.state).toBe('deleted')
    expect(result.value.deletedAt).toBe(later)
  })

  it('refuses attachClip on taken_down', () => {
    expect(attachClip(takenDown(), { key: 'clip.mp4', bytes: 10 }, later)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'taken_down' },
    })
  })

  it('refuses updateFacts on taken_down', () => {
    expect(updateFacts(takenDown(), facts, later, DEFAULT_POLICY)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'taken_down' },
    })
  })
})
