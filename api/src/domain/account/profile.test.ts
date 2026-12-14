import { describe, expect, it } from 'vitest'
import { normalizePsn } from './profile'

describe('normalizePsn', () => {
  it('trims and keeps the driver casing', () => {
    expect(normalizePsn('  Skino2024 ')).toEqual({ value: 'Skino2024', issue: null })
  })

  it('clears blank input', () => {
    expect(normalizePsn('   ')).toEqual({ value: null, issue: null })
    expect(normalizePsn(null)).toEqual({ value: null, issue: null })
  })

  it('rejects a value longer than 32 characters', () => {
    expect(normalizePsn('x'.repeat(33))).toEqual({
      value: null,
      issue: { field: 'psn', code: 'too_long' },
    })
  })

  it('rejects control characters', () => {
    expect(normalizePsn('bad\u0000id')).toEqual({
      value: null,
      issue: { field: 'psn', code: 'invalid' },
    })
  })
})
