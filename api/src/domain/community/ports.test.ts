import { describe, expect, it } from 'vitest'
import { accountId } from '../core/account'
import { clipKey, telemetryKey } from './ports'

const owner = accountId('account-1')!

describe('lap object keys', () => {
  it('scopes telemetry and clip objects to the owner account', () => {
    expect(telemetryKey(owner, 'lap-1')).toBe('accounts/account-1/laps/lap-1/telemetry.gt7lap')
    expect(clipKey(owner, 'lap-1')).toBe('accounts/account-1/laps/lap-1/clip.mp4')
  })
})
