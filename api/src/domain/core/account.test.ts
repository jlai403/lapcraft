import { describe, expect, it } from 'vitest'
import { accountId } from './account'

describe('accountId', () => {
  it('keeps a trimmed id', () => {
    expect(accountId('  abc123 ')).toBe('abc123')
  })

  it('rejects a blank id', () => {
    expect(accountId('')).toBeNull()
    expect(accountId('   ')).toBeNull()
  })
})
