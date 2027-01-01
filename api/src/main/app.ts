import { Hono, type MiddlewareHandler } from 'hono'
import { requireAccount } from '../http/auth'
import type { AppEnv } from '../http/context'
import { cors, mutationOriginGuard } from '../http/cors'
import { problem } from '../http/problem'
import { lapRoutes } from '../http/routes/laps'
import { communityRoutes } from '../http/routes/community'
import { meRoutes } from '../http/routes/me'
import { adminRoutes, requireAdmin } from '../http/routes/admin'
import type { OtpMessage } from '../persistence/resend/email'
import { createAuth, parseTrustedOrigins } from './auth'
import { createRequestServices } from './services'

export const HEALTH_BODY = { status: 'ok' } as const

export type AppOptions = {
  sendOtp?: (message: OtpMessage) => Promise<void>
  rateLimit?: boolean
}

export function createApp(options: AppOptions = {}) {
  const app = new Hono<AppEnv>()

  type OriginMiddleware = { cors: MiddlewareHandler<AppEnv>; guard: MiddlewareHandler<AppEnv> }
  let originKey: string | undefined
  let originMiddleware: OriginMiddleware | null = null
  function originMiddlewares(key: string | undefined): OriginMiddleware {
    if (originMiddleware === null || originKey !== key) {
      originKey = key
      const origins = key === undefined ? [] : parseTrustedOrigins(key)
      originMiddleware = { cors: cors(origins), guard: mutationOriginGuard(origins) }
    }
    return originMiddleware
  }
  app.use('/v1/*', (c, next) => originMiddlewares(c.env?.AUTH_TRUSTED_ORIGINS).cors(c, next))
  app.use('/api/auth/*', (c, next) => originMiddlewares(c.env?.AUTH_TRUSTED_ORIGINS).cors(c, next))

  app.use('/v1/*', (c, next) => {
    if (c.req.path === '/v1/health' || c.req.path === '/v1/auth/config') return next()
    c.set('services', createRequestServices(c.env))
    c.set('auth', createAuth(c.env, options.sendOtp, options.rateLimit))
    return requireAccount(c.get('auth'), c.get('services').adminRepository)(c, next)
  })
  app.use('/v1/*', (c, next) => originMiddlewares(c.env?.AUTH_TRUSTED_ORIGINS).guard(c, next))

  app.get('/v1/health', (c) => {
    c.header('Cache-Control', 'no-store')
    return c.json(HEALTH_BODY)
  })

  app.get('/v1/auth/config', (c) => {
    c.header('Cache-Control', 'no-store')
    return c.json({ passkeys: c.env.PASSKEYS_ENABLED === 'true' })
  })

  app.route('/v1/me', meRoutes())
  app.route('/v1/laps', lapRoutes())
  app.route('/v1/community', communityRoutes())
  app.use('/v1/admin/*', (c, next) => requireAdmin(c.get('services').adminRepository)(c, next))
  app.route('/v1/admin', adminRoutes())

  app.use('/api/auth/*', async (c, next) => {
    c.set('auth', createAuth(c.env, options.sendOtp, options.rateLimit))
    await next()
  })
  app.on(['GET', 'POST'], '/api/auth/*', (c) => c.get('auth').handle(c.req.raw))

  app.notFound(() => problem({ code: 'not_found' }))

  app.onError((error, c) => {
    console.error(
      JSON.stringify({
        message: 'unhandled error',
        method: c.req.method,
        path: c.req.path,
        error: error instanceof Error ? error.stack ?? error.message : String(error),
      }),
    )
    return problem({ code: 'internal' })
  })

  return app
}

export default createApp()
