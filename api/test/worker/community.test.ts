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

type Draft = {
  trackId: string
  trackLabel: string
  carName: string
  driverPsnId?: string
  driverCountry?: string
  event?: Record<string, unknown> | null
}

async function published(token: string, draft: Draft, publish = true): Promise<string> {
  const id = `lap-${crypto.randomUUID()}`
  const created = await post(
    '/v1/laps',
    {
      id,
      capturedAt: '2026-12-11T20:00:00.000Z',
      lapTimeMs: LAP_TIME,
      sampleRateHz: 60,
      trackId: draft.trackId,
      trackLabel: draft.trackLabel,
      carCode: 3529,
      carName: draft.carName,
      driverPsnId: draft.driverPsnId ?? 'test_driver',
      driverCountry: draft.driverCountry ?? null,
      tyre: 'RS',
      tcs: 0,
      brakeBalance: 0,
      event: draft.event ?? null,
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

  if (publish) {
    const result = await post(`/v1/laps/${id}/publish`, {}, token)
    expect(result.status).toBe(200)
  }
  return id
}

type BoardPage = { laps: Array<{ id: string; trackLabel: string; driverPsnId: string | null }>; next: string | null }

const daily = {
  id: 'daily-2026-w47-a',
  kind: 'daily',
  label: 'Daily Race A · W47',
  startMs: 1_763_000_000_000,
  endMs: 1_763_600_000_000,
}

const timeTrial = {
  id: 'tt-monza-2026',
  kind: 'time-trial',
  label: 'Time Trial · Monza',
  startMs: null,
  endMs: null,
}

let owner = ''
let viewer = ''
let suzukaDaily = ''
let monzaTrial = ''
let suzukaStored = ''

describe('the community board', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    owner = await signIn('owner@example.com')
    viewer = await signIn('viewer@example.com')

    suzukaDaily = await published(owner, {
      trackId: 'suzuka',
      trackLabel: 'Suzuka Circuit',
      carName: 'Dallara SF23 Super Formula / Toyota 23',
      event: daily,
    })
    monzaTrial = await published(owner, {
      trackId: 'monza',
      trackLabel: 'Autodromo Nazionale Monza',
      carName: 'Ferrari 458 Italia GT3',
      driverPsnId: 'other_driver',
      driverCountry: 'JP',
      event: timeTrial,
    })
    suzukaStored = await published(
      owner,
      { trackId: 'suzuka', trackLabel: 'Suzuka Circuit', carName: 'Honda NSX GT500' },
      false,
    )
  })

  it('lists another account\u2019s published laps, never your own or a local draft', async () => {
    const seen = (await (await call('/v1/community/laps', {}, viewer)).json()) as BoardPage
    const ids = seen.laps.map((lap) => lap.id)
    expect(ids).toContain(suzukaDaily)
    expect(ids).toContain(monzaTrial)
    expect(ids).not.toContain(suzukaStored)

    const mine = (await (await call('/v1/community/laps', {}, owner)).json()) as BoardPage
    expect(mine.laps.map((lap) => lap.id)).not.toContain(suzukaDaily)
  })

  it('searches track, car, driver and event with one field', async () => {
    async function search(q: string): Promise<string[]> {
      const page = (await (await call(`/v1/community/laps?q=${encodeURIComponent(q)}`, {}, viewer)).json()) as BoardPage
      return page.laps.map((lap) => lap.id)
    }

    expect(await search('suzuka')).toEqual([suzukaDaily])
    expect(await search('FERRARI')).toEqual([monzaTrial])
    expect(await search('other_driver')).toEqual([monzaTrial])
    expect(await search('time trial')).toEqual([monzaTrial])
    expect(await search('nothing')).toEqual([])
  })

  it('returns the driver country on every row', async () => {
    const page = (await (await call('/v1/community/laps', {}, viewer)).json()) as {
      laps: Array<{ id: string; driverCountry: string | null }>
    }
    const row = page.laps.find((lap) => lap.id === monzaTrial)
    expect(row?.driverCountry).toBe('JP')
  })

  it('filters by kind, track and car', async () => {
    async function ids(query: string): Promise<string[]> {
      const page = (await (await call(`/v1/community/laps?${query}`, {}, viewer)).json()) as BoardPage
      return page.laps.map((lap) => lap.id)
    }

    expect(await ids('kind=time-trial')).toEqual([monzaTrial])
    expect(await ids('kind=daily')).toEqual([suzukaDaily])
    expect(await ids('track=suzuka')).toEqual([suzukaDaily])
    expect(await ids(`car=${encodeURIComponent('Dallara SF23 Super Formula / Toyota 23')}`)).toEqual([suzukaDaily])
    expect(await ids(`car=${encodeURIComponent('Honda NSX GT500')}`)).toEqual([])
  })

  it('pages with a cursor and refuses a cursor from another sort', async () => {
    const first = (await (await call('/v1/community/laps?limit=1', {}, viewer)).json()) as BoardPage
    expect(first.laps).toHaveLength(1)
    expect(first.next).not.toBeNull()

    const second = (await (
      await call(`/v1/community/laps?limit=1&cursor=${encodeURIComponent(first.next ?? '')}`, {}, viewer)
    ).json()) as BoardPage
    expect(second.laps).toHaveLength(1)
    expect(second.laps[0]?.id).not.toBe(first.laps[0]?.id)

    const refused = await call(
      `/v1/community/laps?sort=newest&cursor=${encodeURIComponent(first.next ?? '')}`,
      {},
      viewer,
    )
    expect(refused.status).toBe(400)
    expect(((await refused.json()) as { code: string }).code).toBe('invalid_request')
  })

  it('rejects a malformed cursor and an unknown kind', async () => {
    expect((await call('/v1/community/laps?cursor=nonsense', {}, viewer)).status).toBe(400)
    expect((await call('/v1/community/laps?kind=endurance', {}, viewer)).status).toBe(400)
    expect((await call('/v1/community/laps', {})).status).toBe(401)
  })
})
