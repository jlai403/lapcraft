import { describe, expect, it } from 'vitest'
import { problem, type Problem } from '../src/http/problem'

async function body(refusal: Problem) {
  const response = problem(refusal)
  return { response, json: (await response.json()) as Record<string, unknown> }
}

describe('problem', () => {
  it('maps every frozen code to its status', async () => {
    const cases: Array<[Problem, number]> = [
      [{ code: 'unauthorized' }, 401],
      [{ code: 'not_found' }, 404],
      [{ code: 'invalid_request', fields: [] }, 400],
      [{ code: 'bad_telemetry', reason: 'bad_magic' }, 422],
      [{ code: 'track_required_for_listing' }, 422],
      [{ code: 'driver_required_for_listing' }, 422],
      [{ code: 'not_checked' }, 409],
      [{ code: 'conflict', current: 'stored' }, 409],
      [{ code: 'not_entitled', action: 'clip_upload' }, 402],
      [{ code: 'rate_limited', retryAfterSec: 5 }, 429],
      [{ code: 'account_suspended' }, 403],
      [{ code: 'last_admin' }, 409],
      [{ code: 'cannot_suspend_self' }, 409],
      [{ code: 'internal' }, 500],
    ]

    for (const [refusal, status] of cases) {
      const { response, json } = await body(refusal)
      expect(response.status).toBe(status)
      expect(json.code).toBe(refusal.code)
      expect(json.status).toBe(status)
      expect(response.headers.get('Content-Type')).toBe('application/problem+json')
      expect(response.headers.get('Cache-Control')).toBe('no-store')
    }
  })

  it('keeps the code-specific fields', async () => {
    const invalid = await body({ code: 'invalid_request', fields: [{ field: 'trackId', code: 'required' }] })
    expect(invalid.json.fields).toEqual([{ field: 'trackId', code: 'required' }])

    const telemetry = await body({ code: 'bad_telemetry', reason: 'timer_stalled' })
    expect(telemetry.json.reason).toBe('timer_stalled')

    const conflict = await body({ code: 'conflict', current: 'published' })
    expect(conflict.json.current).toBe('published')
  })

  it('asks for a retry after the given seconds', async () => {
    const { response } = await body({ code: 'rate_limited', retryAfterSec: 30 })
    expect(response.headers.get('Retry-After')).toBe('30')
  })

  it('says nothing extra when the cause is unexpected', async () => {
    const { json } = await body({ code: 'internal' })
    expect(Object.keys(json).sort()).toEqual(['code', 'status', 'title', 'type'])
  })

  it('describes itself at a stable type url', async () => {
    const { json } = await body({ code: 'not_found' })
    expect(json.type).toBe('https://lapcraft.jlai.ca/problems/not_found')
    expect(json.title).toBe('Not found')
  })

  it('titles the admin refusal codes', async () => {
    expect((await body({ code: 'account_suspended' })).json.title).toBe('Account suspended')
    expect((await body({ code: 'last_admin' })).json.title).toBe('Last admin')
    expect((await body({ code: 'cannot_suspend_self' })).json.title).toBe('Cannot suspend yourself')
  })
})
