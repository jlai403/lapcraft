import { parseReleases, releases as fallbackReleases, type ReleaseNote } from './lib/releases'
import { renderReleaseList, renderReleasesXml } from './lib/release-markup'
import { article, toJsonLd } from './lib/seo'

const SITE = 'https://lapcraft.jlai.ca'
const RELEASES_DESCRIPTION = 'What changed in each stable LapCraft build for Android and desktop, newest first, with the full Android feature list at the bottom.'

interface AssetFetcher {
  fetch(request: Request): Promise<Response>
}

interface Env {
  ASSETS: AssetFetcher
  RELEASES_FEED_URL?: string
}

interface RewriterElement {
  setInnerContent(content: string, options?: { html?: boolean }): void
}

interface Rewriter {
  on(selector: string, handlers: { element(element: RewriterElement): void }): Rewriter
  transform(response: Response): Response
}

declare const HTMLRewriter: {
  new (): Rewriter
}

async function loadReleases(env: Env): Promise<ReleaseNote[]> {
  const url = env.RELEASES_FEED_URL
  if (!url) return fallbackReleases
  try {
    const init = {
      headers: { accept: 'application/json' },
      cf: { cacheTtl: 300, cacheEverything: true },
      signal: AbortSignal.timeout(3000),
    }
    const response = await fetch(url, init as RequestInit)
    if (!response.ok) return fallbackReleases
    return parseReleases(await response.json())
  } catch {
    return fallbackReleases
  }
}

async function renderReleasesPage(request: Request, env: Env, list: ReleaseNote[]): Promise<Response> {
  const assetUrl = new URL('/releases/', request.url)
  const asset = await env.ASSETS.fetch(new Request(assetUrl, request))
  const published = list.at(-1)?.date ?? list[0]?.date ?? ''
  const modified = list[0]?.date ?? published
  const jsonLd = toJsonLd(
    article({
      headline: 'LapCraft release notes',
      description: RELEASES_DESCRIPTION,
      datePublished: published,
      dateModified: modified,
      path: '/releases/',
    }),
  )
  const rewritten = new HTMLRewriter()
    .on('ol#release-list', {
      element(element) {
        element.setInnerContent(renderReleaseList(list), { html: true })
      },
    })
    .on('#release-article-jsonld', {
      element(element) {
        element.setInnerContent(jsonLd, { html: true })
      },
    })
    .transform(asset)
  const headers = new Headers(rewritten.headers)
  headers.set('Cache-Control', 'public, max-age=300')
  return new Response(rewritten.body, { status: rewritten.status, headers })
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const { pathname } = new URL(request.url)
    if (pathname === '/releases.xml') {
      const list = await loadReleases(env)
      return new Response(renderReleasesXml(list, SITE), {
        headers: {
          'Content-Type': 'application/xml; charset=utf-8',
          'Cache-Control': 'public, max-age=300',
        },
      })
    }
    if (pathname === '/releases' || pathname === '/releases/') {
      const list = await loadReleases(env)
      return renderReleasesPage(request, env, list)
    }
    return env.ASSETS.fetch(request)
  },
}
