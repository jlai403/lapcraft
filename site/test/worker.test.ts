import { describe, expect, it } from 'bun:test'
import { routeSiteRequest, type AssetFetcher } from '../src/worker'

function recordingAssets(): { assets: AssetFetcher; paths: string[] } {
  const paths: string[] = []
  return {
    paths,
    assets: {
      async fetch(request) {
        paths.push(new URL(request.url).pathname)
        return new Response('asset', { status: 200 })
      },
    },
  }
}

function request(url: string): Request {
  return new Request(url)
}

describe('site worker host routing', () => {
  it('serves admin routes and shared assets on the app host', async () => {
    const { assets, paths } = recordingAssets()

    const admin = await routeSiteRequest(request('https://app.lapcraft.jlai.ca/admin'), assets)
    const adminChild = await routeSiteRequest(request('https://app.lapcraft.jlai.ca/admin/'), assets)
    const css = await routeSiteRequest(request('https://app.lapcraft.jlai.ca/_astro/admin.css'), assets)

    expect(admin.status).toBe(200)
    expect(adminChild.status).toBe(200)
    expect(css.status).toBe(200)
    expect(paths).toEqual(['/admin', '/admin/', '/_astro/admin.css'])
  })

  it('does not serve marketing pages on the app host', async () => {
    const { assets, paths } = recordingAssets()

    for (const path of ['/', '/guide/', '/privacy/', '/releases/', '/releases.xml', '/prototypes/hero/']) {
      const response = await routeSiteRequest(request(`https://app.lapcraft.jlai.ca${path}`), assets)
      expect(response.status).toBe(404)
    }
    expect(paths).toEqual([])
  })

  it('serves marketing routes on the marketing host', async () => {
    const { assets, paths } = recordingAssets()

    for (const path of ['/', '/guide/', '/privacy/', '/releases/', '/releases.xml', '/_astro/site.css']) {
      const response = await routeSiteRequest(request(`https://lapcraft.jlai.ca${path}`), assets)
      expect(response.status).toBe(200)
    }
    expect(paths).toEqual(['/', '/guide/', '/privacy/', '/releases/', '/releases.xml', '/_astro/site.css'])
  })

  it('does not serve admin on the marketing host', async () => {
    const { assets, paths } = recordingAssets()

    for (const path of ['/admin', '/admin/', '/admin/laps']) {
      const response = await routeSiteRequest(request(`https://lapcraft.jlai.ca${path}`), assets)
      expect(response.status).toBe(404)
    }
    expect(paths).toEqual([])
  })

  it('passes other hosts through to assets for local and preview access', async () => {
    const { assets, paths } = recordingAssets()

    const marketing = await routeSiteRequest(request('http://localhost:8788/guide/'), assets)
    const admin = await routeSiteRequest(request('http://localhost:8788/admin'), assets)

    expect(marketing.status).toBe(200)
    expect(admin.status).toBe(200)
    expect(paths).toEqual(['/guide/', '/admin'])
  })
})
