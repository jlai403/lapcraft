import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
}
const NOW = '2026-12-21T00:00:00.000Z'
const APP_ORIGIN = 'https://app.lapcraft.jlai.ca'
const MARKETING_ORIGIN = 'https://lapcraft.jlai.ca'

const codes = new Map<string, string>()
const app = createApp({
  sendOtp: async ({ email, otp }) => {
    codes.set(email, otp)
  },
})

async function post(path: string, body: unknown, headers: Record<string, string> = {}): Promise<Response> {
  return await app.request(
    path,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', ...headers },
      body: JSON.stringify(body),
    },
    bindings,
  )
}

function cookieHeader(response: Response): string {
  const cookies = (response.headers as Headers & { getSetCookie(): string[] })
    .getSetCookie()
    .map((value: string) => value.split(';')[0])
    .filter((value: string | undefined): value is string => value !== undefined)
  expect(cookies.length).toBeGreaterThan(0)
  return cookies.join('; ')
}

async function signIn(email: string): Promise<{ cookie: string; token: string }> {
  const sent = await post('/api/auth/email-otp/send-verification-otp', { email, type: 'sign-in' })
  expect(sent.status).toBe(200)
  const code = codes.get(email)
  if (code === undefined) throw new Error('no code captured')
  const signed = await post('/api/auth/sign-in/email-otp', { email, otp: code })
  expect(signed.status).toBe(200)
  const token = signed.headers.get('set-auth-token')
  if (token === null) throw new Error('no session token')
  return { cookie: cookieHeader(signed), token }
}

async function insertUser(id: string, email: string): Promise<void> {
  await bindings.DB.prepare(
    'insert into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 1, ?, ?)',
  )
    .bind(id, id, email, NOW, NOW)
    .run()
}

async function isAdmin(id: string): Promise<boolean> {
  const row = await bindings.DB.prepare('select 1 as found from account_admin where account_id = ?')
    .bind(id)
    .first<{ found: number }>()
  return row !== null
}

describe('mutation origin guard', () => {
  let adminId = ''
  let adminCookie = ''
  let adminToken = ''

  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    const signInResult = await signIn('origin-admin@example.com')
    adminCookie = signInResult.cookie
    adminToken = signInResult.token
    const me = await app.request('/v1/me', { headers: { Cookie: adminCookie } }, bindings)
    expect(me.status).toBe(200)
    adminId = ((await me.json()) as { id: string }).id
    await bindings.DB.prepare('insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)')
      .bind(adminId, NOW)
      .run()
  })

  it('rejects cookie-authenticated mutations from untrusted and missing origins', async () => {
    await insertUser('target-marketing', 'target-marketing@example.com')
    await insertUser('target-missing', 'target-missing@example.com')

    const marketing = await app.request(
      '/v1/admin/admins',
      {
        method: 'POST',
        headers: {
          Cookie: adminCookie,
          Origin: MARKETING_ORIGIN,
          'Content-Type': 'text/plain',
        },
        body: JSON.stringify({ email: 'target-marketing@example.com' }),
      },
      bindings,
    )
    expect(marketing.status).toBe(403)
    expect(((await marketing.json()) as { code: string }).code).toBe('forbidden')
    expect(await isAdmin('target-marketing')).toBe(false)

    const missing = await app.request(
      '/v1/admin/admins',
      {
        method: 'POST',
        headers: {
          Cookie: adminCookie,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ email: 'target-missing@example.com' }),
      },
      bindings,
    )
    expect(missing.status).toBe(403)
    expect(await isAdmin('target-missing')).toBe(false)
  })

  it('requires JSON bodies from the trusted app origin', async () => {
    await insertUser('target-plain', 'target-plain@example.com')

    const plain = await app.request(
      '/v1/admin/admins',
      {
        method: 'POST',
        headers: {
          Cookie: adminCookie,
          Origin: APP_ORIGIN,
          'Content-Type': 'text/plain',
        },
        body: JSON.stringify({ email: 'target-plain@example.com' }),
      },
      bindings,
    )
    expect(plain.status).toBe(400)
    expect(await isAdmin('target-plain')).toBe(false)

    const json = await app.request(
      '/v1/admin/admins',
      {
        method: 'POST',
        headers: {
          Cookie: adminCookie,
          Origin: APP_ORIGIN,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ email: 'target-plain@example.com' }),
      },
      bindings,
    )
    expect(json.status).toBe(200)
    expect(await isAdmin('target-plain')).toBe(true)
  })

  it('allows Bearer mutations without an origin or cookie', async () => {
    await insertUser('target-bearer', 'target-bearer@example.com')

    const response = await app.request(
      '/v1/admin/admins',
      {
        method: 'POST',
        headers: {
          Authorization: `Bearer ${adminToken}`,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ email: 'target-bearer@example.com' }),
      },
      bindings,
    )
    expect(response.status).toBe(200)
    expect(await isAdmin('target-bearer')).toBe(true)
  })
})
