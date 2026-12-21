import type { MiddlewareHandler } from 'hono'
import type { AppEnv } from './context'

const ALLOW_METHODS = 'GET, POST, PUT, PATCH, DELETE, OPTIONS'
const ALLOW_HEADERS = 'Content-Type, Authorization'

function appendVaryOrigin(headers: Headers): void {
  const vary = headers.get('Vary')
  if (vary === null) {
    headers.set('Vary', 'Origin')
    return
  }
  const hasOrigin = vary.split(',').some((value) => value.trim().toLowerCase() === 'origin')
  if (!hasOrigin) headers.set('Vary', `${vary}, Origin`)
}

export function cors(origins: string[]): MiddlewareHandler<AppEnv> {
  const allowed = new Set(origins)
  return async (c, next) => {
    const origin = c.req.header('Origin')
    const trusted = origin !== undefined && allowed.has(origin)
    if (c.req.method === 'OPTIONS') {
      if (!trusted) return c.text('Forbidden', 403)
      c.header('Access-Control-Allow-Origin', origin)
      c.header('Access-Control-Allow-Credentials', 'true')
      c.header('Vary', 'Origin')
      c.header('Access-Control-Allow-Methods', ALLOW_METHODS)
      c.header('Access-Control-Allow-Headers', ALLOW_HEADERS)
      return c.body(null, 204)
    }
    await next()
    if (!trusted) return
    c.res.headers.set('Access-Control-Allow-Origin', origin)
    c.res.headers.set('Access-Control-Allow-Credentials', 'true')
    appendVaryOrigin(c.res.headers)
  }
}
