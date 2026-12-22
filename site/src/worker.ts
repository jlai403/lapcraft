export type AssetFetcher = {
  fetch(request: Request): Promise<Response>
}

export type SiteEnv = {
  ASSETS: AssetFetcher
}

const APP_HOST = 'app.lapcraft.jlai.ca'
const MARKETING_HOST = 'lapcraft.jlai.ca'

export function isAdminPath(pathname: string): boolean {
  return pathname === '/admin' || pathname.startsWith('/admin/')
}

function isSharedAsset(pathname: string): boolean {
  return (
    pathname.startsWith('/_astro/') ||
    pathname.startsWith('/fonts/') ||
    pathname === '/favicon-32.png' ||
    pathname === '/apple-touch-icon.png' ||
    pathname === '/icon-128.png' ||
    pathname === '/icon-512.png'
  )
}

function notFound(): Response {
  return new Response('Not found', {
    status: 404,
    headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store' },
  })
}

export function routeSiteRequest(request: Request, assets: AssetFetcher): Promise<Response> {
  const url = new URL(request.url)
  if (url.hostname === APP_HOST) {
    return isAdminPath(url.pathname) || isSharedAsset(url.pathname) ? assets.fetch(request) : Promise.resolve(notFound())
  }
  if (url.hostname === MARKETING_HOST && isAdminPath(url.pathname)) {
    return Promise.resolve(notFound())
  }
  return assets.fetch(request)
}

export default {
  fetch(request: Request, env: SiteEnv): Promise<Response> {
    return routeSiteRequest(request, env.ASSETS)
  },
}
