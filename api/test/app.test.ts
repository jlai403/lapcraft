import { Hono } from 'hono'
import { describe, expect, it, vi } from 'vitest'
import type { Env } from '../src/config/env'
import { DEFAULT_POLICY } from '../src/config/limits'
import type { AppEnv } from '../src/http/context'
import { createApp, HEALTH_BODY } from '../src/main/app'
import { createRequestServices } from '../src/main/services'

describe('app', () => {
  it('answers liveness anonymously and uncached', async () => {
    const response = await createApp().request('/v1/health')

    expect(response.status).toBe(200)
    expect(response.headers.get('Cache-Control')).toBe('no-store')
    expect(await response.json()).toEqual(HEALTH_BODY)
  })

  it('puts request services on context for route handlers', async () => {
    const app = new Hono<AppEnv>()
    app.use('*', async (c, next) => {
      const bindings = { DB: {} as D1Database, OBJECTS: {} as R2Bucket } as Env['Bindings']
      c.set('services', createRequestServices(bindings))
      await next()
    })
    app.get('/', (c) => c.json({ maxClipBytes: c.get('services').policy.maxClipBytes }))

    const response = await app.request('/')

    expect(response.status).toBe(200)
    expect(await response.json()).toEqual({ maxClipBytes: DEFAULT_POLICY.maxClipBytes })
  })

  it('turns an unknown path into not_found', async () => {
    const response = await createApp().request('/nope')

    expect(response.status).toBe(404)
    expect(response.headers.get('Content-Type')).toBe('application/problem+json')
    expect(((await response.json()) as { code: string }).code).toBe('not_found')
  })

  it('turns a thrown error into a bare internal', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const app = createApp()
    app.get('/boom', () => {
      throw new Error('secret detail')
    })

    const response = await app.request('/boom')
    const json = (await response.json()) as Record<string, unknown>

    expect(response.status).toBe(500)
    expect(json.code).toBe('internal')
    expect(JSON.stringify(json)).not.toContain('secret detail')
    vi.restoreAllMocks()
  })
})
