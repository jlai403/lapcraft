import type { MiddlewareHandler } from 'hono'
import type { AccountId } from '../domain/core/account'
import type { AdminRepository } from '../domain/moderation/ports'
import type { AppEnv } from './context'
import { problem } from './problem'

export type AccountIdentity = {
  id: AccountId
  email: string
}

export type Auth = {
  accountFor(headers: Headers): Promise<AccountIdentity | null>
  handle(request: Request): Promise<Response>
}

export function requireAccount(
  auth: Auth,
  adminRepository: Pick<AdminRepository, 'isSuspended'>,
): MiddlewareHandler<AppEnv> {
  return async (c, next) => {
    const account = await auth.accountFor(c.req.raw.headers)
    if (account === null) return problem({ code: 'unauthorized' })
    if (await adminRepository.isSuspended(account.id)) return problem({ code: 'account_suspended' })

    c.set('account', account)
    await next()
  }
}
