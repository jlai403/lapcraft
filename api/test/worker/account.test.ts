import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
}

const codes = new Map<string, string>()
const app = createApp({
  sendOtp: async ({ email, otp }) => {
    codes.set(email, otp)
  },
})

async function call(path: string, init: RequestInit = {}, token?: string): Promise<Response> {
  const headers = new Headers(init.headers)
  if (token !== undefined) headers.set('Authorization', `Bearer ${token}`)
  return app.request(path, { ...init, headers }, bindings)
}

async function send(path: string, method: string, body: unknown, token?: string): Promise<Response> {
  return call(
    path,
    { method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) },
    token,
  )
}

async function signIn(email: string): Promise<string> {
  const sent = await send('/api/auth/email-otp/send-verification-otp', 'POST', { email, type: 'sign-in' })
  expect(sent.status).toBe(200)
  const code = codes.get(email)
  if (code === undefined) throw new Error('no code captured')

  const signed = await send('/api/auth/sign-in/email-otp', 'POST', { email, otp: code })
  expect(signed.status).toBe(200)
  const token = signed.headers.get('set-auth-token')
  if (token === null) throw new Error('no session token')
  return token
}

describe('account', () => {
  let token = ''

  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    token = await signIn('account@example.com')
  })

  it('starts with no PSN and no settings', async () => {
    const me = await call('/v1/me', {}, token)
    expect(me.status).toBe(200)
    expect(await me.json()).toEqual({
      id: expect.any(String),
      email: 'account@example.com',
      psn: null,
    })

    const settings = await call('/v1/me/settings', {}, token)
    expect(settings.status).toBe(200)
    expect(await settings.json()).toEqual({ settings: {} })
  })

  it('stores a trimmed PSN and clears it', async () => {
    const saved = await send('/v1/me', 'PUT', { psn: '  Skino2024 ' }, token)
    expect(saved.status).toBe(200)
    expect(((await saved.json()) as { psn: string }).psn).toBe('Skino2024')

    const me = await call('/v1/me', {}, token)
    expect(((await me.json()) as { psn: string }).psn).toBe('Skino2024')

    const cleared = await send('/v1/me', 'PUT', { psn: null }, token)
    expect(cleared.status).toBe(200)
    expect(((await cleared.json()) as { psn: string | null }).psn).toBeNull()
  })

  it('rejects a PSN that is too long or the wrong type', async () => {
    const long = await send('/v1/me', 'PUT', { psn: 'x'.repeat(33) }, token)
    expect(long.status).toBe(400)
    expect(((await long.json()) as { code: string }).code).toBe('invalid_request')

    const wrong = await send('/v1/me', 'PUT', { psn: 42 }, token)
    expect(wrong.status).toBe(400)
  })

  it('refuses an account write without a session', async () => {
    const response = await send('/v1/me', 'PUT', { psn: 'nobody' })
    expect(response.status).toBe(401)
  })

  it('merges settings and leaves untouched keys alone', async () => {
    const first = await send(
      '/v1/me/settings',
      'PUT',
      { settings: { imperial_units: 'true', default_playback_speed: '1.5' } },
      token,
    )
    expect(first.status).toBe(200)
    expect(((await first.json()) as { settings: Record<string, string> }).settings).toEqual({
      imperial_units: 'true',
      default_playback_speed: '1.5',
    })

    const second = await send('/v1/me/settings', 'PUT', { settings: { imperial_units: 'false' } }, token)
    expect(second.status).toBe(200)
    expect(((await second.json()) as { settings: Record<string, string> }).settings).toEqual({
      imperial_units: 'false',
      default_playback_speed: '1.5',
    })

    const fetched = await call('/v1/me/settings', {}, token)
    expect(((await fetched.json()) as { settings: Record<string, string> }).settings).toEqual({
      imperial_units: 'false',
      default_playback_speed: '1.5',
    })
  })

  it('rejects a bad key, an oversized value, too many keys, and too much data', async () => {
    const badKey = await send('/v1/me/settings', 'PUT', { settings: { 'Imperial Units': 'true' } }, token)
    expect(badKey.status).toBe(400)

    const longValue = await send('/v1/me/settings', 'PUT', { settings: { imperial_units: 'x'.repeat(257) } }, token)
    expect(longValue.status).toBe(400)

    const tooMany = Object.fromEntries(
      Array.from({ length: 65 }, (_, index) => [`extra_${index}`, 'true']),
    )
    expect((await send('/v1/me/settings', 'PUT', { settings: tooMany }, token)).status).toBe(400)

    const tooLarge = Object.fromEntries(
      Array.from({ length: 40 }, (_, index) => [`bulk_${index}`, 'x'.repeat(256)]),
    )
    expect((await send('/v1/me/settings', 'PUT', { settings: tooLarge }, token)).status).toBe(400)

    const fetched = await call('/v1/me/settings', {}, token)
    expect(((await fetched.json()) as { settings: Record<string, string> }).settings).toEqual({
      imperial_units: 'false',
      default_playback_speed: '1.5',
    })
  })
})
