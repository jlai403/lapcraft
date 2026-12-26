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
const NOW = '2026-12-25T00:00:00.000Z'

const codes = new Map<string, string>()
const app = createApp({
  sendOtp: async ({ email, otp }) => {
    codes.set(email, otp)
  },
})

let owner: Account
let viewer: Account
let pager: Account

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

type Account = {
  id: string
  email: string
  token: string
}

async function signIn(email: string): Promise<Account> {
  const sent = await post('/api/auth/email-otp/send-verification-otp', { email, type: 'sign-in' })
  expect(sent.status).toBe(200)
  const code = codes.get(email)
  if (code === undefined) throw new Error('no code captured')

  const signed = await post('/api/auth/sign-in/email-otp', { email, otp: code })
  expect(signed.status).toBe(200)
  const token = signed.headers.get('set-auth-token')
  if (token === null) throw new Error('no session token')

  const me = await call('/v1/me', {}, token)
  expect(me.status).toBe(200)
  const { id } = (await me.json()) as { id: string }
  return { id, email, token }
}

function draftBody(id: string, overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id,
    capturedAt: '2026-12-11T20:00:00.000Z',
    lapTimeMs: LAP_TIME,
    sampleRateHz: 60,
    trackId: 'suzuka',
    trackLabel: 'Suzuka Circuit',
    carCode: 3529,
    carName: 'Dallara SF23 Super Formula / Toyota 23',
    driverPsnId: 'test_driver',
    driverCountry: 'CA',
    tyre: 'RS',
    tcs: 0,
    brakeBalance: 0,
    event: null,
    ...overrides,
  }
}

async function createLap(token: string, overrides: Record<string, unknown> = {}): Promise<string> {
  const id = `lap-${crypto.randomUUID()}`
  const created = await post('/v1/laps', draftBody(id, overrides), token)
  expect(created.status).toBe(201)
  return id
}

async function uploadTelemetry(id: string, token: string): Promise<void> {
  const uploaded = await call(
    `/v1/laps/${id}/telemetry?startTickNanos=${START_TICK}&endTickNanos=${END_TICK}`,
    { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: lapBytes() },
    token,
  )
  expect(uploaded.status).toBe(200)
}

async function publishLap(token: string, overrides: Record<string, unknown> = {}): Promise<string> {
  const id = await createLap(token, overrides)
  await uploadTelemetry(id, token)
  const published = await post(`/v1/laps/${id}/publish`, {}, token)
  expect(published.status).toBe(200)
  return id
}

type OwnLapRow = {
  id: string
  lapTimeMs: number
  trackId: string
  trackLabel: string
  carName: string
  driverPsnId: string | null
  driverCountry: string | null
  capturedAt: string
  publishedAt: string | null
  event: {
    id: string
    kind: string
    label: string
    startMs: number | null
    endMs: number | null
  } | null
  hasClip: boolean
}

type OwnLapsPage = {
  laps: OwnLapRow[]
  next: string | null
}

async function ownLaps(token?: string, query = ''): Promise<Response> {
  return call(`/v1/me/laps${query}`, {}, token)
}

describe('own published laps', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    owner = await signIn('own-owner@example.com')
    viewer = await signIn('own-viewer@example.com')
    pager = await signIn('own-pager@example.com')
  })

  it('lists only the caller own published laps with board fields', async () => {
    const event = {
      id: 'daily-2026-w52-a',
      kind: 'daily',
      label: 'Daily Race A',
      startMs: 1_766_000_000_000,
      endMs: 1_766_600_000_000,
    }

    const ownerLap = await publishLap(owner.token, {
      driverPsnId: 'owner_driver',
      driverCountry: 'CA',
      event,
    })
    const draftId = await createLap(owner.token)
    const storedId = await createLap(owner.token)
    await uploadTelemetry(storedId, owner.token)
    const unpublishedId = await publishLap(owner.token)
    const unpublished = await call(`/v1/laps/${unpublishedId}`, { method: 'DELETE' }, owner.token)
    expect(unpublished.status).toBe(204)
    const viewerLap = await publishLap(viewer.token)

    const response = await ownLaps(owner.token)
    expect(response.status).toBe(200)
    expect(response.headers.get('cache-control')).toBe('no-store')
    const page = (await response.json()) as OwnLapsPage
    const ids = page.laps.map((lap) => lap.id)
    expect(ids).toContain(ownerLap)
    expect(ids).not.toContain(viewerLap)
    expect(ids).not.toContain(draftId)
    expect(ids).not.toContain(storedId)
    expect(ids).not.toContain(unpublishedId)
    expect(page.laps.find((lap) => lap.id === ownerLap)).toEqual({
      id: ownerLap,
      lapTimeMs: LAP_TIME,
      trackId: 'suzuka',
      trackLabel: 'Suzuka Circuit',
      carName: 'Dallara SF23 Super Formula / Toyota 23',
      driverPsnId: 'owner_driver',
      driverCountry: 'CA',
      capturedAt: '2026-12-11T20:00:00.000Z',
      publishedAt: expect.any(String),
      event,
      hasClip: false,
    })

    const viewerResponse = await ownLaps(viewer.token)
    expect(viewerResponse.status).toBe(200)
    const viewerPage = (await viewerResponse.json()) as OwnLapsPage
    expect(viewerPage.laps.map((lap) => lap.id)).toEqual([viewerLap])
  })

  it('pages newest first with an opaque cursor', async () => {
    const ids = [
      await publishLap(pager.token),
      await publishLap(pager.token),
      await publishLap(pager.token),
    ]

    const firstResponse = await ownLaps(pager.token, '?limit=2')
    expect(firstResponse.status).toBe(200)
    const first = (await firstResponse.json()) as OwnLapsPage
    expect(first.laps).toHaveLength(2)
    expect(first.next).not.toBeNull()
    for (const lap of first.laps) expect(ids).toContain(lap.id)

    const secondResponse = await ownLaps(
      pager.token,
      `?limit=2&cursor=${encodeURIComponent(first.next ?? '')}`,
    )
    expect(secondResponse.status).toBe(200)
    const second = (await secondResponse.json()) as OwnLapsPage
    expect(second.laps).toHaveLength(1)
    expect(second.next).toBeNull()

    const seen = [...first.laps, ...second.laps].map((lap) => lap.id)
    expect(seen).toHaveLength(3)
    expect(new Set(seen).size).toBe(3)
    expect(seen.sort()).toEqual([...ids].sort())
  })

  it('rejects malformed cursors and out-of-range limits', async () => {
    const cases: Array<{ query: string; field: string }> = [
      { query: '?cursor=broken', field: 'cursor' },
      { query: '?cursor=not-a-date~id', field: 'cursor' },
      { query: `?cursor=${encodeURIComponent('~lap-1')}`, field: 'cursor' },
      { query: `?cursor=${encodeURIComponent('2026-12-11T20:00:10.000Z~')}`, field: 'cursor' },
      { query: `?cursor=${encodeURIComponent('~')}`, field: 'cursor' },
      { query: `?cursor=${encodeURIComponent('2026-12-11T20:00:10.000Z~bad id')}`, field: 'cursor' },
      { query: '?limit=0', field: 'limit' },
      { query: '?limit=51', field: 'limit' },
    ]

    for (const { query, field } of cases) {
      const response = await ownLaps(viewer.token, query)
      expect(response.status, query).toBe(400)
      const body = (await response.json()) as {
        code: string
        fields: Array<{ field: string; code: string }>
      }
      expect(body.code, query).toBe('invalid_request')
      expect(body.fields, query).toContainEqual({ field, code: 'invalid' })
    }
  })

  it('requires sign-in', async () => {
    const response = await ownLaps()
    expect(response.status).toBe(401)
    expect(((await response.json()) as { code: string }).code).toBe('unauthorized')
  })

  it('refuses a suspended account', async () => {
    await bindings.DB.prepare(
      'insert into account_suspension (account_id, reason, suspended_at, suspended_by) values (?, ?, ?, null)',
    )
      .bind(viewer.id, 'test suspension', NOW)
      .run()

    try {
      const response = await ownLaps(viewer.token)
      expect(response.status).toBe(403)
      expect(((await response.json()) as { code: string }).code).toBe('account_suspended')
    } finally {
      await bindings.DB.prepare('delete from account_suspension where account_id = ?')
        .bind(viewer.id)
        .run()
    }
  })
})
