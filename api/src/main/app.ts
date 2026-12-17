import { Hono } from 'hono'
import type { Env } from '../config/env'
import { requireAccount } from '../http/auth'
import { problem } from '../http/problem'
import { lapRoutes } from '../http/routes/laps'
import { communityRoutes } from '../http/routes/community'
import { meRoutes } from '../http/routes/me'
import type { OtpMessage } from '../persistence/resend/email'
import { createAuth } from './auth'
import { createRequestServices } from './services'

export const HEALTH_BODY = { status: 'ok' } as const

export type AppOptions = {
  sendOtp?: (message: OtpMessage) => Promise<void>
}

export function createApp(options: AppOptions = {}) {
  const app = new Hono<Env>()

  app.use('/v1/*', (c, next) => {
    if (c.req.path === '/v1/health') return next()
    return requireAccount(createAuth(c.env, options.sendOtp))(c, next)
  })

  app.get('/v1/health', (c) => {
    c.header('Cache-Control', 'no-store')
    return c.json(HEALTH_BODY)
  })

  app.route('/v1/me', meRoutes(createRequestServices))
  app.route('/v1/laps', lapRoutes(createRequestServices))
  app.route('/v1/community', communityRoutes(createRequestServices))

  app.on(['GET', 'POST'], '/api/auth/*', (c) => createAuth(c.env, options.sendOtp).handler(c.req.raw))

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
