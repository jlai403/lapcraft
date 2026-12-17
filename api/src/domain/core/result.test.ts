import { describe, expect, it } from 'vitest'
import { err, map, mapErr, ok } from './result'

describe('Result', () => {
  it('carries a value on success', () => {
    expect(ok(3)).toEqual({ ok: true, value: 3 })
  })

  it('carries an error on failure', () => {
    expect(err('bad')).toEqual({ ok: false, error: 'bad' })
  })

  it('maps a value and leaves an error alone', () => {
    expect(map(ok(3), (n) => n * 2)).toEqual({ ok: true, value: 6 })
    expect(map(err('bad'), (n: number) => n * 2)).toEqual({ ok: false, error: 'bad' })
  })

  it('maps an error and leaves a value alone', () => {
    expect(mapErr(err('bad'), (e) => e.length)).toEqual({ ok: false, error: 3 })
    expect(mapErr(ok(3), (e: string) => e.length)).toEqual({ ok: true, value: 3 })
  })

  it('chains', () => {
    const doubled = map(map(ok(2), (n) => n + 1), (n) => n * 2)
    expect(doubled).toEqual({ ok: true, value: 6 })
  })
})
