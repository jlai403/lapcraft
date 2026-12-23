import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
}

let otp = ''
let signedIn = ''
const app = createApp({
  sendOtp: async ({ email, otp: code }) => {
    otp = `${email}:${code}`
  },
})

function post(path: string, body: unknown, token?: string) {
  return app.request(
    path,
    {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        ...(token === undefined ? {} : { Authorization: `Bearer ${token}` }),
      },
      body: JSON.stringify(body),
    },
    bindings,
  )
}

describe('auth', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
  })

  it('leaves health anonymous', async () => {
    const response = await app.request('/v1/health', {}, bindings)
    expect(response.status).toBe(200)
  })

  it('refuses /v1/me without a session', async () => {
    const response = await app.request('/v1/me', {}, bindings)
    expect(response.status).toBe(401)
    expect(((await response.json()) as { code: string }).code).toBe('unauthorized')
  })

  it('signs in with an emailed code and accepts the bearer token', async () => {
    const email = 'driver@example.com'

    const send = await post('/api/auth/email-otp/send-verification-otp', { email, type: 'sign-in' })
    expect(send.status).toBe(200)
    expect(otp.startsWith(`${email}:`)).toBe(true)

    const code = otp.slice(email.length + 1)
    const signIn = await post('/api/auth/sign-in/email-otp', { email, otp: code })
    expect(signIn.status).toBe(200)

    const token = signIn.headers.get('set-auth-token')
    expect(token).not.toBeNull()
    signedIn = token ?? ''

    const me = await app.request('/v1/me', { headers: { Authorization: `Bearer ${signedIn}` } }, bindings)
    expect(me.status).toBe(200)
    expect(await me.json()).toEqual({ id: expect.any(String), email, psn: null })
  })

  it('rejects a token that was not issued', async () => {
    const response = await app.request('/v1/me', { headers: { Authorization: 'Bearer nope' } }, bindings)
    expect(response.status).toBe(401)
  })

  it('sets host-only session cookies in production', async () => {
    const productionBindings = {
      ...bindings,
      ENVIRONMENT: 'production' as const,
      BETTER_AUTH_URL: 'https://api.lapcraft.jlai.ca',
    }
    const email = 'production-cookie@example.com'
    const send = await app.request(
      '/api/auth/email-otp/send-verification-otp',
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email, type: 'sign-in' }),
      },
      productionBindings,
    )
    expect(send.status).toBe(200)
    expect(otp.startsWith(`${email}:`)).toBe(true)
    const code = otp.slice(email.length + 1)

    const signIn = await app.request(
      '/api/auth/sign-in/email-otp',
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email, otp: code }),
      },
      productionBindings,
    )
    expect(signIn.status).toBe(200)
    const cookies = (signIn.headers as Headers & { getSetCookie(): string[] }).getSetCookie()
    expect(cookies.length).toBeGreaterThan(0)
    for (const cookie of cookies) {
      expect(cookie.toLowerCase()).not.toContain('domain=')
      expect(cookie.toLowerCase()).toContain('httponly')
      expect(cookie.toLowerCase()).toContain('secure')
    }
  })
})
