import { env } from 'cloudflare:test'
import { describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'
import { routeRequest } from '../../src/main/worker'

const bindings = env as unknown as Env['Bindings']
const app = createApp()

function assetsSpy(): { env: Env['Bindings']; paths: string[] } {
  const paths: string[] = []
  const assets = {
    async fetch(request: Request): Promise<Response> {
      paths.push(new URL(request.url).pathname)
      return new Response('asset', { status: 200 })
    },
  }
  return { env: { ...bindings, ASSETS: assets as unknown as Fetcher }, paths }
}

describe('worker host routing', () => {
  it('serves web assets on the production and preview app hosts', async () => {
    for (const host of ['app.lapcraft.jlai.ca', 'preview.app.lapcraft.jlai.ca']) {
      const { env: testEnv, paths } = assetsSpy()
      const response = await routeRequest(new Request(`https://${host}/admin`), testEnv, app)
      expect(response.status).toBe(200)
      expect(await response.text()).toBe('asset')
      expect(paths).toEqual(['/admin'])
    }
  })

  it('does not serve API or auth routes from the app hosts', async () => {
    for (const host of ['app.lapcraft.jlai.ca', 'preview.app.lapcraft.jlai.ca']) {
      for (const path of ['/v1/health', '/v1/admin/overview', '/api/auth/get-session']) {
        const { env: testEnv, paths } = assetsSpy()
        const response = await routeRequest(new Request(`https://${host}${path}`), testEnv, app)
        expect(response.status).toBe(404)
        expect(((await response.json()) as { code: string }).code).toBe('not_found')
        expect(paths).toEqual([])
      }
    }
  })

  it('serves the API on the production and preview API hosts without web assets', async () => {
    for (const host of ['api.lapcraft.jlai.ca', 'preview.api.lapcraft.jlai.ca']) {
      const { env: testEnv, paths } = assetsSpy()
      const health = await routeRequest(new Request(`https://${host}/v1/health`), testEnv, app)
      expect(health.status).toBe(200)
      expect(await health.json()).toEqual({ status: 'ok' })

      const admin = await routeRequest(new Request(`https://${host}/admin`), testEnv, app)
      expect(admin.status).toBe(404)
      expect(paths).toEqual([])
    }
  })

  it('returns 404 for unknown hosts without touching assets', async () => {
    const { env: testEnv, paths } = assetsSpy()
    const response = await routeRequest(new Request('https://example.com/admin'), testEnv, app)
    expect(response.status).toBe(404)
    expect(paths).toEqual([])
  })
})
