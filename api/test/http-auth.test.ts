import { Hono } from 'hono'
import { describe, expect, it } from 'vitest'
import type { AccountId } from '../src/domain/core/account'
import { requireAccount, type Auth } from '../src/http/auth'
import type { AppEnv } from '../src/http/context'

function appWith(auth: Auth, isSuspended: (userId: string) => Promise<boolean> = async () => false) {
  const app = new Hono<AppEnv>()
  app.use('*', requireAccount(auth, { isSuspended }))
  app.get('/', (c) => c.json(c.get('account')))
  return app
}

describe('requireAccount', () => {
  it('sets the authenticated account from the auth port', async () => {
    const auth: Auth = {
      accountFor: async () => ({ id: 'account-1' as AccountId, email: 'driver@example.com' }),
      handle: async () => new Response(null),
    }

    const response = await appWith(auth).request('/', { headers: { Authorization: 'Bearer token' } })

    expect(response.status).toBe(200)
    expect(await response.json()).toEqual({ id: 'account-1', email: 'driver@example.com' })
  })

  it('returns unauthorized when the auth port has no account', async () => {
    const auth: Auth = {
      accountFor: async () => null,
      handle: async () => new Response(null),
    }

    const response = await appWith(auth).request('/')
    expect(response.status).toBe(401)
    expect(((await response.json()) as { code: string }).code).toBe('unauthorized')
  })

  it('returns account_suspended for a suspended account', async () => {
    const auth: Auth = {
      accountFor: async () => ({ id: 'account-1' as AccountId, email: 'driver@example.com' }),
      handle: async () => new Response(null),
    }

    const response = await appWith(auth, async () => true).request('/')

    expect(response.status).toBe(403)
    expect(((await response.json()) as { code: string }).code).toBe('account_suspended')
  })
})
