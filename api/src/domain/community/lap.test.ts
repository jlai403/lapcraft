import { describe, expect, it } from 'vitest'
import { DEFAULT_POLICY } from '../../config/limits'
import { accountId } from '../core/account'
import {
  deleteLap,
  draftLap,
  publish,
  setVisibility,
  storeTelemetry,
  tombstone,
  updateFacts,
  type DraftInput,
  type Lap,
  type TelemetryRef,
} from './lap'

const owner = accountId('acct_1')!
const now = '2026-12-12T00:00:00.000Z'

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
  key: 'laps/lap-1/telemetry.gt7lap',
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
  const result = publish(stored(overrides), 'listed', now)
  if (!result.ok) throw new Error(JSON.stringify(result.error))
  return result.value
}

describe('draftLap', () => {
  it('starts a pending draft', () => {
    const lap = draft()
    expect(lap.state).toBe('draft')
    expect(lap.visibility).toBe('unlisted')
    expect(lap.check.status).toBe('pending')
    expect(lap.telemetry).toBeNull()
  })

  it('reports every bad field at once', () => {
    const result = draftLap(
      input({ id: '../escape', lapTimeMs: 5, tyre: 'XX', tcs: 9, brakeBalance: 7 }),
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
          'id',
          'lapTimeMs',
          'tcs',
          'tyre',
        ])
      }
    }
  })

  it('allows an unknown track and no driver; they only block listing', () => {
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
    expect(publish(draft(), 'unlisted', now)).toEqual({ ok: false, error: { code: 'not_checked' } })
  })

  it('publishes unlisted when the check flagged the file', () => {
    const flagged = storeTelemetry(
      draft(),
      telemetry,
      { status: 'flagged', reason: 'path_not_closed', detail: 'gap' },
      now,
    )
    if (!flagged.ok) throw new Error('expected stored')
    const result = publish(flagged.value, 'unlisted', now)
    expect(result.ok).toBe(true)
  })

  it('refuses to list a flagged file, naming the reason', () => {
    const flagged = storeTelemetry(
      draft(),
      telemetry,
      { status: 'flagged', reason: 'path_not_closed', detail: 'gap' },
      now,
    )
    if (!flagged.ok) throw new Error('expected stored')
    expect(publish(flagged.value, 'listed', now)).toEqual({
      ok: false,
      error: { code: 'bad_telemetry', reason: 'path_not_closed' },
    })
  })

  it('refuses to list without a track', () => {
    expect(publish(stored({ trackId: '' }), 'listed', now)).toEqual({
      ok: false,
      error: { code: 'track_required_for_listing' },
    })
  })

  it('refuses to list without a driver', () => {
    expect(publish(stored({ driverPsnId: null }), 'listed', now)).toEqual({
      ok: false,
      error: { code: 'driver_required_for_listing' },
    })
  })

  it('stamps the publication time', () => {
    const lap = published()
    expect(lap.state).toBe('published')
    expect(lap.visibility).toBe('listed')
    expect(lap.publishedAt).toBe(now)
  })

  it('refuses a second publish', () => {
    expect(publish(published(), 'unlisted', now)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'published' },
    })
  })
})

describe('setVisibility', () => {
  it('moves a published lap between the two states', () => {
    const hidden = setVisibility(published(), 'unlisted', now)
    expect(hidden.ok && hidden.value.visibility).toBe('unlisted')
    if (!hidden.ok) return
    const shown = setVisibility(hidden.value, 'listed', now)
    expect(shown.ok && shown.value.visibility).toBe('listed')
  })

  it('refuses on a stored lap', () => {
    expect(setVisibility(stored(), 'listed', now)).toEqual({
      ok: false,
      error: { code: 'conflict', current: 'stored' },
    })
  })
})

describe('updateFacts', () => {
  it('demotes a listed lap when the driver is removed', () => {
    const result = updateFacts(
      published(),
      {
        trackId: '6e378b',
        trackLabel: 'Suzuka Circuit',
        carName: 'Dallara SF23',
        driverPsnId: null,
        tyre: null,
        tcs: null,
        brakeBalance: null,
        event: null,
      },
      now,
      DEFAULT_POLICY,
    )
    expect(result.ok && result.value.visibility).toBe('unlisted')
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
  it('keeps no telemetry reference and no driver', () => {
    const deleted = deleteLap(published(), now)
    if (!deleted.ok) throw new Error('expected deleted')
    const cleared = tombstone(deleted.value, now)
    expect(cleared.telemetry).toBeNull()
    expect(cleared.driver).toBeNull()
  })
})
