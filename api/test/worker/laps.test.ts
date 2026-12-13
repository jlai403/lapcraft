import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
  TEST_LAP_B64: string
}

const START_TICK = 92_341_166_266_699
const END_TICK = 92_437_097_348_309
const LAP_TIME = 95_842

const codes = new Map<string, string>()
const app = createApp({
  sendOtp: async ({ email, otp }) => {
    codes.set(email, otp)
  },
})

function lapBytes(): Uint8Array {
  const binary = atob(bindings.TEST_LAP_B64)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index)
  return bytes
}

async function call(path: string, init: RequestInit = {}, token?: string): Promise<Response> {
  const headers = new Headers(init.headers)
  if (token !== undefined) headers.set('Authorization', `Bearer ${token}`)
  return app.request(path, { ...init, headers }, bindings)
}

async function post(path: string, body: unknown, token?: string): Promise<Response> {
  return call(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }, token)
}

async function signIn(email: string): Promise<string> {
  const sent = await post('/api/auth/email-otp/send-verification-otp', { email, type: 'sign-in' })
  expect(sent.status).toBe(200)
  const code = codes.get(email)
  if (code === undefined) throw new Error('no code captured')

  const signed = await post('/api/auth/sign-in/email-otp', { email, otp: code })
  expect(signed.status).toBe(200)
  const token = signed.headers.get('set-auth-token')
  if (token === null) throw new Error('no session token')
  return token
}

function draftBody(id: string, overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id,
    capturedAt: '2026-12-11T20:00:00.000Z',
    lapTimeMs: LAP_TIME,
    sampleRateHz: 60,
    trackId: '6e378b',
    trackLabel: 'Suzuka Circuit',
    carCode: 3529,
    carName: 'Dallara SF23 Super Formula / Toyota 23',
    driverPsnId: 'test_driver',
    tyre: 'RS',
    tcs: 0,
    brakeBalance: 0,
    event: null,
    ...overrides,
  }
}

async function upload(id: string, token: string, bytes: Uint8Array): Promise<Response> {
  return call(
    `/v1/laps/${id}/telemetry?startTickNanos=${START_TICK}&endTickNanos=${END_TICK}`,
    { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: bytes },
    token,
  )
}

async function publish(id: string, token: string, visibility: 'listed' | 'unlisted'): Promise<Response> {
  return post(`/v1/laps/${id}/publish`, { visibility }, token)
}

let owner = ''
let viewer = ''

describe('publish and fetch', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    // Two accounts keep the OTP sends under the three-per-minute limit.
    owner = await signIn('owner@example.com')
    viewer = await signIn('viewer@example.com')
  })

  it('publishes a real lap and serves it to another account', async () => {
    const id = `lap-${crypto.randomUUID()}`

    const created = await post('/v1/laps', draftBody(id), owner)
    expect(created.status).toBe(201)
    expect(await created.json()).toEqual({ id })

    const uploaded = await upload(id, owner, lapBytes())
    expect(uploaded.status).toBe(200)
    const uploadedJson = (await uploaded.json()) as { check: { status: string }; sampleCount: number }
    expect(uploadedJson.check.status).toBe('ok')
    expect(uploadedJson.sampleCount).toBeGreaterThan(5_700)

    const listed = await publish(id, owner, 'listed')
    expect(listed.status).toBe(200)
    const published = (await listed.json()) as { id: string; visibility: string; telemetry: { sha256: string; bytes: number } }
    expect(published.id).toBe(id)
    expect(published.visibility).toBe('listed')
    expect(published.telemetry.sha256).toHaveLength(64)

    const fetched = await call(`/v1/laps/${id}`, {}, viewer)
    expect(fetched.status).toBe(200)
    const fetchedLap = (await fetched.json()) as { driverPsnId: string; check: { status: string } }
    expect(fetchedLap.driverPsnId).toBe('test_driver')
    expect(fetchedLap.check.status).toBe('ok')

    const telemetry = await call(`/v1/laps/${id}/telemetry`, {}, viewer)
    expect(telemetry.status).toBe(200)
    expect(telemetry.headers.get('ETag')).toBe(`"${published.telemetry.sha256}"`)
    const bytes = new Uint8Array(await telemetry.arrayBuffer())
    expect(bytes.byteLength).toBe(published.telemetry.bytes)

    // Unpublish removes the bytes and retires the id.
    expect((await call(`/v1/laps/${id}`, { method: 'DELETE' }, viewer)).status).toBe(404)
    expect((await call(`/v1/laps/${id}`, { method: 'DELETE' }, owner)).status).toBe(204)
    expect((await call(`/v1/laps/${id}`, {}, viewer)).status).toBe(404)
    expect((await call(`/v1/laps/${id}/telemetry`, {}, viewer)).status).toBe(404)
  })

  it('refuses to list a lap with no track, but publishes it unlisted', async () => {
    const id = `lap-${crypto.randomUUID()}`

    expect((await post('/v1/laps', draftBody(id, { trackId: '', trackLabel: 'Unknown' }), owner)).status).toBe(201)
    expect((await upload(id, owner, lapBytes())).status).toBe(200)

    const refused = await publish(id, owner, 'listed')
    expect(refused.status).toBe(422)
    expect(((await refused.json()) as { code: string }).code).toBe('track_required_for_listing')

    const unlisted = await publish(id, owner, 'unlisted')
    expect(unlisted.status).toBe(200)
    expect(((await unlisted.json()) as { visibility: string }).visibility).toBe('unlisted')
  })

  it('rejects a draft id that is already taken', async () => {
    const id = `lap-${crypto.randomUUID()}`

    expect((await post('/v1/laps', draftBody(id), owner)).status).toBe(201)
    const again = await post('/v1/laps', draftBody(id), owner)
    expect(again.status).toBe(409)
    expect(((await again.json()) as { code: string }).code).toBe('conflict')
  })

  it('refuses bytes that are not telemetry', async () => {
    const id = `lap-${crypto.randomUUID()}`
    expect((await post('/v1/laps', draftBody(id), owner)).status).toBe(201)

    const failed = await upload(id, owner, new Uint8Array(64))
    expect(failed.status).toBe(422)
    expect(((await failed.json()) as { reason: string }).reason).toBe('bad_magic')
  })
})
