import { describe, expect, it } from 'vitest'
import {
  MAX_SETTING_KEYS,
  MAX_SETTING_VALUE_LENGTH,
  settingsIssues,
} from './settings'

describe('settingsIssues', () => {
  it('accepts the preference keys the app syncs', () => {
    expect(
      settingsIssues({
        imperial_units: 'true',
        default_playback_speed: '1.5',
        chart_window_seconds: '5',
        replay_preset: 'Balanced',
      }),
    ).toEqual([])
  })

  it('rejects keys outside the wire pattern', () => {
    expect(settingsIssues({ 'Imperial Units': 'true' })).toEqual([
      { field: 'Imperial Units', code: 'invalid_key' },
    ])
    expect(settingsIssues({ ['a'.repeat(49)]: 'true' })).toEqual([
      { field: 'a'.repeat(49), code: 'invalid_key' },
    ])
  })

  it('rejects an oversized value', () => {
    expect(settingsIssues({ imperial_units: 'x'.repeat(MAX_SETTING_VALUE_LENGTH + 1) })).toEqual([
      { field: 'imperial_units', code: 'too_long' },
    ])
  })

  it('rejects more keys than the bound', () => {
    const settings = Object.fromEntries(
      Array.from({ length: MAX_SETTING_KEYS + 1 }, (_, index) => [`key_${index}`, 'true']),
    )
    expect(settingsIssues(settings)).toEqual([{ field: 'settings', code: 'too_many' }])
  })

  it('rejects a set that is too large in total', () => {
    const settings = Object.fromEntries(
      Array.from({ length: 40 }, (_, index) => [`bulk_${index}`, 'x'.repeat(MAX_SETTING_VALUE_LENGTH)]),
    )
    expect(settingsIssues(settings)).toEqual([{ field: 'settings', code: 'too_large' }])
  })
})
