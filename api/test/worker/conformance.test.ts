import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import type { ConformanceCase, ConformanceStart } from '../conformance/types'
import testWorker from '../support/test-worker'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
}

async function request(path: string, init?: RequestInit): Promise<Response> {
  return testWorker.fetch(new Request(`http://localhost${path}`, init), bindings)
}

async function post(path: string, body: unknown): Promise<Response> {
  return request(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
}

describe('conformance test routes', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
  })

  it('lists cases with steps', async () => {
    const response = await request('/__test/conformance')
    expect(response.status).toBe(200)
    const body = (await response.json()) as { cases: ConformanceCase[] }
    const ids = body.cases.map((entry) => entry.id)
    expect(ids).toContain('profile-settings-board-fetch-clip')
    expect(ids).toContain('email-code-sign-in')
    for (const entry of body.cases) {
      expect(entry.steps.length).toBeGreaterThan(0)
    }
  })

  it('seeds the profile case actors and lap', async () => {
    const response = await post('/__test/conformance/start', {
      id: 'profile-settings-board-fetch-clip',
    })
    expect(response.status).toBe(200)
    const start = (await response.json()) as ConformanceStart
    const owner = start.actors.owner
    const rival = start.actors.rival
    expect(owner?.id).toBe('acct-owner')
    expect(owner?.token).toBe('token-owner')
    expect(rival?.id).toBe('acct-rival')
    expect(rival?.token).toBe('token-rival')
    const lap = start.laps.rivalLap
    expect(lap?.id).toBe('lap-rival')
    expect(lap?.ownerId).toBe('acct-rival')
  })

  it('resets fixtures before starting a case', async () => {
    const seeded = await post('/__test/accounts', {
      id: 'acct-extra',
      email: 'extra@example.com',
    })
    expect(seeded.status).toBe(200)
    const before = await bindings.DB.prepare('select id from user where id = ?')
      .bind('acct-extra')
      .first<{ id: string }>()
    expect(before?.id).toBe('acct-extra')

    const response = await post('/__test/conformance/start', {
      id: 'profile-settings-board-fetch-clip',
    })
    expect(response.status).toBe(200)

    const rows = await bindings.DB.prepare('select id from user order by id').all<{ id: string }>()
    expect(rows.results.map((row) => row.id)).toEqual(['acct-owner', 'acct-rival'])
  })

  it('returns 404 for an unknown case', async () => {
    const response = await post('/__test/conformance/start', { id: 'unknown-case' })
    expect(response.status).toBe(404)
    expect(await response.json()).toEqual({ code: 'not_found' })
  })
})
