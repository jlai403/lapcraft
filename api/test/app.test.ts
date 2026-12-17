import { describe, expect, it, vi } from 'vitest'
import { createApp, HEALTH_BODY } from '../src/main/app'

describe('app', () => {
  it('answers liveness anonymously and uncached', async () => {
    const response = await createApp().request('/v1/health')

    expect(response.status).toBe(200)
    expect(response.headers.get('Cache-Control')).toBe('no-store')
    expect(await response.json()).toEqual(HEALTH_BODY)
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
