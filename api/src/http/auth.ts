import type { MiddlewareHandler } from 'hono'
import type { Env } from '../config/env'
import { accountId } from '../domain/core/account'
import { problem } from './problem'

export type SessionSource = {
  api: {
    getSession(input: { headers: Headers }): Promise<{ user: { id: string; email: string } } | null>
  }
}

export function requireAccount(auth: SessionSource): MiddlewareHandler<Env> {
  return async (c, next) => {
    const session = await auth.api.getSession({ headers: c.req.raw.headers })
    const id = session === null ? null : accountId(session.user.id)
    if (session === null || id === null) {
      return problem({ code: 'unauthorized' })
    }

    c.set('account', { id, email: session.user.email })
    await next()
  }
}
