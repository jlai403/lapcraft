import { Hono } from 'hono'
import type { Env } from '../config/env'
import { requireAccount } from '../http/auth'
import { problem } from '../http/problem'
import { lapRoutes } from '../http/routes/laps'
import { communityRoutes } from '../http/routes/community'
import { meRoutes } from '../http/routes/me'
import type { OtpMessage } from '../persistence/resend/email'
import { createAuth } from './auth'
import { createContainer } from './container'

export const HEALTH_BODY = { status: 'ok' } as const

export type AppOptions = {
  /** Tests capture the code instead of sending it. */
  sendOtp?: (message: OtpMessage) => Promise<void>
}

export function createApp(options: AppOptions = {}) {
  const app = new Hono<Env>()

  // Everything under /v1 is private by default. Adding a route cannot accidentally
  // expose it; only the paths listed here stay anonymous.
  app.use('/v1/*', (c, next) => {
    if (c.req.path === '/v1/health') return next()
    return requireAccount(createAuth(c.env, options.sendOtp))(c, next)
  })

  app.get('/v1/health', (c) => {
    c.header('Cache-Control', 'no-store')
    return c.json(HEALTH_BODY)
  })

  app.route('/v1/me', meRoutes(createContainer))
  app.route('/v1/laps', lapRoutes(createContainer))
  app.route('/v1/community', communityRoutes(createContainer))

  app.on(['GET', 'POST'], '/api/auth/*', (c) => createAuth(c.env, options.sendOtp).handler(c.req.raw))

  // Anything the caller may not see is a 404, so an id never leaks existence.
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
