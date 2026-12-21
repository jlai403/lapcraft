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
const NOW = '2026-12-21T00:00:00.000Z'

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

type Account = {
  token: string
  id: string
  email: string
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
  return { token, id, email }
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

async function uploadTelemetry(id: string, token: string, bytes: Uint8Array = lapBytes()): Promise<Response> {
  return call(
    `/v1/laps/${id}/telemetry?startTickNanos=${START_TICK}&endTickNanos=${END_TICK}`,
    { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: bytes },
    token,
  )
}

async function uploadClip(id: string, token: string): Promise<Response> {
  const bytes = clipBytes()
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

async function publishedLap(
  token: string,
  overrides: Record<string, unknown> = {},
  withClip = false,
): Promise<string> {
  const id = await createLap(token, overrides)
  const uploaded = await uploadTelemetry(id, token)
  expect(uploaded.status).toBe(200)
  const published = await post(`/v1/laps/${id}/publish`, {}, token)
  expect(published.status).toBe(200)
  if (withClip) {
    const completed = await uploadClip(id, token)
    expect(completed.status).toBe(200)
  }
  return id
}

async function suspendAccount(id: string, reason: string): Promise<void> {
  await bindings.DB.prepare(
    `insert into account_suspension (account_id, reason, suspended_at, suspended_by)
     values (?, ?, ?, null)
     on conflict(account_id) do update set reason = excluded.reason,
       suspended_at = excluded.suspended_at, suspended_by = excluded.suspended_by`,
  )
    .bind(id, reason, NOW)
    .run()
}

async function unsuspendAccount(id: string): Promise<void> {
  await bindings.DB.prepare('delete from account_suspension where account_id = ?').bind(id).run()
}

type AuditRow = {
  id: string
  lap_id: string | null
  account_id: string | null
  actor_account_id: string | null
  type: string
  detail: string | null
  at: string
}

async function auditRow(lapId: string, type: string): Promise<AuditRow | null> {
  return bindings.DB.prepare('select * from audit_log where lap_id = ? and type = ?')
    .bind(lapId, type)
    .first<AuditRow>()
}

let owner: Account
let viewer: Account
let visibleLapId = ''

describe('moderation enforcement and audit emission', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    owner = await signIn('admin-owner@example.com')
    viewer = await signIn('admin-viewer@example.com')
    visibleLapId = await publishedLap(owner.token, {}, true)
  })

  it('hides admin overview from non-admins and signed-out callers', async () => {
    const nonAdmin = await call('/v1/admin/overview', {}, viewer.token)
    expect(nonAdmin.status).toBe(404)
    expect(((await nonAdmin.json()) as { code: string }).code).toBe('not_found')

    const signedOut = await call('/v1/admin/overview')
    expect(signedOut.status).toBe(401)
    expect(((await signedOut.json()) as { code: string }).code).toBe('unauthorized')
  })

  it('refuses an existing token for a suspended account except on health', async () => {
    await suspendAccount(owner.id, 'test suspension')
    try {
      for (const path of ['/v1/me', `/v1/laps/${visibleLapId}`]) {
        const response = await call(path, {}, owner.token)
        expect(response.status).toBe(403)
        expect(((await response.json()) as { code: string }).code).toBe('account_suspended')
      }
      expect((await call('/v1/health')).status).toBe(200)
    } finally {
      await unsuspendAccount(owner.id)
    }
  })

  it('hides a suspended owner\u2019s lap from the board and direct reads', async () => {
    const before = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
      laps: Array<{ id: string }>
    }
    expect(before.laps.map((lap) => lap.id)).toContain(visibleLapId)

    await suspendAccount(owner.id, 'test suspension')
    try {
      const board = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(board.laps.map((lap) => lap.id)).not.toContain(visibleLapId)

      for (const path of [
        `/v1/laps/${visibleLapId}`,
        `/v1/laps/${visibleLapId}/telemetry`,
        `/v1/laps/${visibleLapId}/clip`,
      ]) {
        const response = await call(path, {}, viewer.token)
        expect(response.status).toBe(404)
        expect(((await response.json()) as { code: string }).code).toBe('not_found')
      }
    } finally {
      await unsuspendAccount(owner.id)
    }
  })

  it('refuses OTP sign-in for a suspended email', async () => {
    await suspendAccount(owner.id, 'test suspension')
    try {
      const sent = await post('/api/auth/email-otp/send-verification-otp', {
        email: owner.email,
        type: 'sign-in',
      })
      expect(sent.status).toBe(200)
      const code = codes.get(owner.email)
      if (code === undefined) throw new Error('no code captured')

      const signed = await post('/api/auth/sign-in/email-otp', { email: owner.email, otp: code })
      expect(signed.status).not.toBe(200)
    } finally {
      await unsuspendAccount(owner.id)
    }
  })

  it('appends audit rows for publish, unpublish and flagged telemetry', async () => {
    const id = await createLap(owner.token)
    const uploaded = await uploadTelemetry(id, owner.token)
    expect(uploaded.status).toBe(200)
    const published = await post(`/v1/laps/${id}/publish`, {}, owner.token)
    expect(published.status).toBe(200)

    const publishedRow = await auditRow(id, 'published')
    expect(publishedRow).toMatchObject({
      lap_id: id,
      account_id: owner.id,
      actor_account_id: owner.id,
      type: 'published',
      detail: null,
    })

    const deleted = await call(`/v1/laps/${id}`, { method: 'DELETE' }, owner.token)
    expect(deleted.status).toBe(204)

    const unpublishedRow = await auditRow(id, 'unpublished')
    expect(unpublishedRow).toMatchObject({
      lap_id: id,
      account_id: owner.id,
      actor_account_id: owner.id,
      type: 'unpublished',
      detail: null,
    })

    const flaggedId = await createLap(owner.token, { lapTimeMs: 120_000 })
    const flaggedUpload = await uploadTelemetry(flaggedId, owner.token)
    expect(flaggedUpload.status).toBe(200)
    const flaggedBody = (await flaggedUpload.json()) as { check: { status: string; reason: string } }
    expect(flaggedBody.check).toMatchObject({ status: 'flagged', reason: 'timer_mismatch' })

    const flaggedRow = await auditRow(flaggedId, 'flagged')
    expect(flaggedRow).toMatchObject({
      lap_id: flaggedId,
      account_id: owner.id,
      actor_account_id: null,
      type: 'flagged',
    })
    expect(JSON.parse(flaggedRow?.detail ?? 'null')).toEqual({ reason: 'timer_mismatch' })
  })
})
