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

function clipBytes(): Uint8Array {
  const bytes = new Uint8Array(24)
  const view = new DataView(bytes.buffer)
  view.setUint32(0, 24)
  bytes.set([0x66, 0x74, 0x79, 0x70], 4)
  bytes.set([0x69, 0x73, 0x6f, 0x6d], 8)
  view.setUint32(12, 0x200)
  bytes.set([0x69, 0x73, 0x6f, 0x6d], 16)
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

async function publishedLap(token: string): Promise<string> {
  const id = `lap-${crypto.randomUUID()}`
  const created = await post(
    '/v1/laps',
    {
      id,
      capturedAt: '2026-12-11T20:00:00.000Z',
      lapTimeMs: LAP_TIME,
      sampleRateHz: 60,
      trackId: 'suzuka',
      trackLabel: 'Suzuka Circuit',
      carCode: 3529,
      carName: 'Dallara SF23 Super Formula / Toyota 23',
      driverPsnId: 'test_driver',
      tyre: 'RS',
      tcs: 0,
      brakeBalance: 0,
      event: null,
    },
    token,
  )
  expect(created.status).toBe(201)

  const uploaded = await call(
    `/v1/laps/${id}/telemetry?startTickNanos=${START_TICK}&endTickNanos=${END_TICK}`,
    { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: lapBytes() },
    token,
  )
  expect(uploaded.status).toBe(200)

  const published = await post(`/v1/laps/${id}/publish`, {}, token)
  expect(published.status).toBe(200)
  return id
}

async function uploadClip(id: string, token: string, bytes: Uint8Array): Promise<Response> {
  const started = await post(`/v1/laps/${id}/clip`, { bytes: bytes.byteLength }, token)
  expect(started.status).toBe(201)
  const ticket = (await started.json()) as { uploadId: string }

  const part = await call(
    `/v1/laps/${id}/clip/parts/1?uploadId=${encodeURIComponent(ticket.uploadId)}`,
    { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: bytes },
    token,
  )
  expect(part.status).toBe(200)
  const uploadedPart = (await part.json()) as { partNumber: number; etag: string }

  return post(
    `/v1/laps/${id}/clip/complete`,
    {
      uploadId: ticket.uploadId,
      bytes: bytes.byteLength,
      parts: [{ partNumber: uploadedPart.partNumber, etag: uploadedPart.etag }],
    },
    token,
  )
}

let owner = ''
let ownerId = ''
let viewer = ''

describe('clips', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    owner = await signIn('owner@example.com')
    const me = await call('/v1/me', {}, owner)
    ownerId = ((await me.json()) as { id: string }).id
    viewer = await signIn('viewer@example.com')
  })

  it('uploads a clip in parts and serves it to another account', async () => {
    const id = await publishedLap(owner)
    const bytes = clipBytes()

    const before = await call(`/v1/laps/${id}`, {}, viewer)
    expect(before.status).toBe(200)
    expect(((await before.json()) as { hasClip: boolean }).hasClip).toBe(false)

    const completed = await uploadClip(id, owner, bytes)
    expect(completed.status).toBe(200)
    expect(((await completed.json()) as { bytes: number }).bytes).toBe(bytes.byteLength)

    const after = await call(`/v1/laps/${id}`, {}, viewer)
    expect(after.status).toBe(200)
    expect(((await after.json()) as { hasClip: boolean }).hasClip).toBe(true)

    const own = await call('/v1/me/laps', {}, owner)
    expect(own.status).toBe(200)
    const ownPage = (await own.json()) as { laps: Array<{ id: string; hasClip: boolean }> }
    expect(ownPage.laps.find((lap) => lap.id === id)?.hasClip).toBe(true)

    const key = `accounts/${ownerId}/laps/${id}/clip.mp4`
    expect(await bindings.OBJECTS.head(key)).not.toBeNull()

    const fetched = await call(`/v1/laps/${id}/clip`, {}, viewer)
    expect(fetched.status).toBe(200)
    expect(fetched.headers.get('Content-Type')).toBe('video/mp4')
    expect(new Uint8Array(await fetched.arrayBuffer())).toEqual(bytes)

    expect((await call(`/v1/laps/${id}`, { method: 'DELETE' }, owner)).status).toBe(204)
    expect(await bindings.OBJECTS.get(key)).toBeNull()
    expect((await call(`/v1/laps/${id}/clip`, {}, viewer)).status).toBe(404)
  })

  it('refuses a clip that does not open with ftyp and deletes the object', async () => {
    const id = await publishedLap(owner)
    const junk = new Uint8Array(64)

    const completed = await uploadClip(id, owner, junk)
    expect(completed.status).toBe(422)
    expect(((await completed.json()) as { code: string }).code).toBe('bad_clip')
    expect(await bindings.OBJECTS.get(`accounts/${ownerId}/laps/${id}/clip.mp4`)).toBeNull()
  })

  it('refuses a declared size past the ceiling before any upload starts', async () => {
    const id = await publishedLap(owner)

    const started = await post(`/v1/laps/${id}/clip`, { bytes: 600 * 1024 * 1024 }, owner)
    expect(started.status).toBe(400)
    expect(((await started.json()) as { code: string }).code).toBe('invalid_request')
  })

  it('only lets the owner attach a clip', async () => {
    const id = await publishedLap(owner)
    const started = await post(`/v1/laps/${id}/clip`, { bytes: 24 }, viewer)
    expect(started.status).toBe(404)
  })

  it('requires the lap to be published', async () => {
    const id = `lap-${crypto.randomUUID()}`
    expect(
      (
        await post(
          '/v1/laps',
          {
            id,
            capturedAt: '2026-12-11T20:00:00.000Z',
            lapTimeMs: LAP_TIME,
            sampleRateHz: 60,
            trackId: 'suzuka',
            trackLabel: 'Suzuka Circuit',
            carCode: 3529,
            carName: 'Dallara SF23',
            driverPsnId: 'test_driver',
            tyre: null,
            tcs: null,
            brakeBalance: null,
            event: null,
          },
          owner,
        )
      ).status,
    ).toBe(201)

    const started = await post(`/v1/laps/${id}/clip`, { bytes: 24 }, owner)
    expect(started.status).toBe(409)
    expect(((await started.json()) as { code: string }).code).toBe('conflict')
  })
})
