import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, beforeEach, describe, expect, it } from 'vitest'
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

async function expectOk(response: Response): Promise<void> {
  expect(response.status).toBe(200)
  expect(response.headers.get('cache-control')).toBe('no-store')
  expect(await response.json()).toEqual({ ok: true })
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

async function createAccount(email: string): Promise<Account> {
  const id = `account-${crypto.randomUUID()}`
  const token = `token-${crypto.randomUUID()}`
  await bindings.DB.batch([
    bindings.DB.prepare(
      'insert into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 1, ?, ?)',
    ).bind(id, email, email, NOW, NOW),
    bindings.DB.prepare(
      'insert into session (id, expiresAt, token, createdAt, updatedAt, userId) values (?, ?, ?, ?, ?, ?)',
    ).bind(`session-${crypto.randomUUID()}`, '2030-01-01T00:00:00.000Z', token, NOW, NOW, id),
  ])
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

async function auditRowsForAccount(accountId: string, type: string): Promise<AuditRow[]> {
  const { results } = await bindings.DB.prepare(
    'select * from audit_log where account_id = ? and type = ? order by at, id',
  )
    .bind(accountId, type)
    .all<AuditRow>()
  return results ?? []
}

async function lapState(id: string): Promise<string | null> {
  const row = await bindings.DB.prepare('select state from laps where id = ?')
    .bind(id)
    .first<{ state: string }>()
  return row?.state ?? null
}

async function isAdmin(accountId: string): Promise<boolean> {
  const row = await bindings.DB.prepare('select 1 as found from account_admin where account_id = ?')
    .bind(accountId)
    .first<{ found: number }>()
  return row !== null
}

async function sessionCount(accountId: string): Promise<number> {
  const row = await bindings.DB.prepare('select count(*) as total from session where userId = ?')
    .bind(accountId)
    .first<{ total: number }>()
  return row?.total ?? 0
}

let owner: Account
let viewer: Account
let admin: Account
let visibleLapId = ''

describe('moderation enforcement and audit emission', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    owner = await signIn('admin-owner@example.com')
    viewer = await signIn('admin-viewer@example.com')
    admin = await createAccount('admin-actor@example.com')
    await bindings.DB.prepare(
      'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
    )
      .bind(admin.id, NOW)
      .run()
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

  describe('admin moderation mutations', () => {
    beforeEach(async () => {
      await bindings.DB.prepare('delete from account_admin').run()
      await bindings.DB.prepare(
        'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
      )
        .bind(admin.id, NOW)
        .run()
      await bindings.DB.prepare('delete from account_suspension').run()
    })

    it('hides admin mutations from non-admins and signed-out callers', async () => {
      const nonAdmin = await post(
        `/v1/admin/laps/${visibleLapId}/take-down`,
        { reason: 'probe' },
        viewer.token,
      )
      expect(nonAdmin.status).toBe(404)
      expect(((await nonAdmin.json()) as { code: string }).code).toBe('not_found')

      const signedOut = await post(`/v1/admin/laps/${visibleLapId}/take-down`, { reason: 'probe' })
      expect(signedOut.status).toBe(401)
      expect(((await signedOut.json()) as { code: string }).code).toBe('unauthorized')
      expect(await lapState(visibleLapId)).toBe('published')
    })

    it('takes down and restores a published lap, hiding it and keeping bytes', async () => {
      const id = await publishedLap(owner.token, {}, true)
      const before = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(before.laps.map((lap) => lap.id)).toContain(id)

      await expectOk(
        await post(`/v1/admin/laps/${id}/take-down`, { reason: '  timer mismatch  ' }, admin.token),
      )
      expect(await lapState(id)).toBe('taken_down')

      const hiddenBoard = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(hiddenBoard.laps.map((lap) => lap.id)).not.toContain(id)

      for (const token of [viewer.token, owner.token]) {
        for (const path of [`/v1/laps/${id}`, `/v1/laps/${id}/telemetry`, `/v1/laps/${id}/clip`]) {
          const response = await call(path, {}, token)
          expect(response.status).toBe(404)
          expect(((await response.json()) as { code: string }).code).toBe('not_found')
        }
      }

      const publish = await post(`/v1/laps/${id}/publish`, {}, owner.token)
      expect(publish.status).toBe(409)
      expect(await publish.json()).toMatchObject({ code: 'conflict', current: 'taken_down' })

      const clip = await post(`/v1/laps/${id}/clip`, { bytes: clipBytes().byteLength }, owner.token)
      expect(clip.status).toBe(409)
      expect(await clip.json()).toMatchObject({ code: 'conflict', current: 'taken_down' })

      const takenDownRow = await auditRow(id, 'taken_down')
      expect(takenDownRow).toMatchObject({
        lap_id: id,
        account_id: owner.id,
        actor_account_id: admin.id,
        type: 'taken_down',
      })
      expect(JSON.parse(takenDownRow?.detail ?? 'null')).toEqual({ reason: 'timer mismatch' })

      await expectOk(await post(`/v1/admin/laps/${id}/restore`, { note: '  reviewed  ' }, admin.token))
      expect(await lapState(id)).toBe('published')
      expect((await call(`/v1/laps/${id}`, {}, owner.token)).status).toBe(200)
      expect((await call(`/v1/laps/${id}`, {}, viewer.token)).status).toBe(200)
      expect((await call(`/v1/laps/${id}/telemetry`, {}, viewer.token)).status).toBe(200)
      expect((await call(`/v1/laps/${id}/clip`, {}, viewer.token)).status).toBe(200)

      const restoredRow = await auditRow(id, 'restored')
      expect(restoredRow).toMatchObject({
        lap_id: id,
        account_id: owner.id,
        actor_account_id: admin.id,
        type: 'restored',
      })
      expect(JSON.parse(restoredRow?.detail ?? 'null')).toEqual({ note: 'reviewed' })
    })

    it('lets an owner unpublish a taken-down lap', async () => {
      const id = await publishedLap(owner.token, {}, true)
      await expectOk(await post(`/v1/admin/laps/${id}/take-down`, { reason: 'hide' }, admin.token))

      const deleted = await call(`/v1/laps/${id}`, { method: 'DELETE' }, owner.token)
      expect(deleted.status).toBe(204)
      expect(await lapState(id)).toBe('deleted')

      const unpublishedRow = await auditRow(id, 'unpublished')
      expect(unpublishedRow).toMatchObject({
        lap_id: id,
        account_id: owner.id,
        actor_account_id: owner.id,
        type: 'unpublished',
        detail: null,
      })
    })

    it('refuses takedown for missing or non-published laps', async () => {
      const missing = await post('/v1/admin/laps/lap-missing/take-down', { reason: 'missing' }, admin.token)
      expect(missing.status).toBe(404)
      expect(((await missing.json()) as { code: string }).code).toBe('not_found')

      const missingRestore = await post('/v1/admin/laps/lap-missing/restore', {}, admin.token)
      expect(missingRestore.status).toBe(404)
      expect(((await missingRestore.json()) as { code: string }).code).toBe('not_found')

      const draftId = await createLap(owner.token)
      const draft = await post(`/v1/admin/laps/${draftId}/take-down`, { reason: 'draft' }, admin.token)
      expect(draft.status).toBe(409)
      expect(await draft.json()).toMatchObject({ code: 'conflict', current: 'draft' })

      const storedId = await createLap(owner.token)
      expect((await uploadTelemetry(storedId, owner.token)).status).toBe(200)
      const stored = await post(`/v1/admin/laps/${storedId}/take-down`, { reason: 'stored' }, admin.token)
      expect(stored.status).toBe(409)
      expect(await stored.json()).toMatchObject({ code: 'conflict', current: 'stored' })

      const publishedId = await publishedLap(owner.token)
      await expectOk(await post(`/v1/admin/laps/${publishedId}/take-down`, { reason: 'first' }, admin.token))
      const second = await post(`/v1/admin/laps/${publishedId}/take-down`, { reason: 'second' }, admin.token)
      expect(second.status).toBe(409)
      expect(await second.json()).toMatchObject({ code: 'conflict', current: 'taken_down' })

      const deletedId = await publishedLap(owner.token)
      expect((await call(`/v1/laps/${deletedId}`, { method: 'DELETE' }, owner.token)).status).toBe(204)
      const deleted = await post(`/v1/admin/laps/${deletedId}/take-down`, { reason: 'deleted' }, admin.token)
      expect(deleted.status).toBe(409)
      expect(await deleted.json()).toMatchObject({ code: 'conflict', current: 'deleted' })
    })

    it('validates moderation reasons and notes', async () => {
      const blank = await post(`/v1/admin/laps/${visibleLapId}/take-down`, { reason: '   ' }, admin.token)
      expect(blank.status).toBe(400)
      const blankBody = (await blank.json()) as { code: string; fields: Array<{ field: string; code: string }> }
      expect(blankBody.code).toBe('invalid_request')
      expect(blankBody.fields).toContainEqual({ field: 'reason', code: 'required' })

      const missing = await post(`/v1/admin/laps/${visibleLapId}/take-down`, {}, admin.token)
      expect(missing.status).toBe(400)
      const missingBody = (await missing.json()) as { code: string; fields: Array<{ field: string }> }
      expect(missingBody.code).toBe('invalid_request')
      expect(missingBody.fields.some((issue) => issue.field === 'reason')).toBe(true)

      const long = await post(
        `/v1/admin/laps/${visibleLapId}/take-down`,
        { reason: 'x'.repeat(501) },
        admin.token,
      )
      expect(long.status).toBe(400)
      const longBody = (await long.json()) as { code: string; fields: Array<{ field: string; code: string }> }
      expect(longBody.code).toBe('invalid_request')
      expect(longBody.fields).toContainEqual({ field: 'reason', code: 'too_long' })

      const id = await publishedLap(owner.token)
      await expectOk(
        await post(`/v1/admin/laps/${id}/take-down`, { reason: ` ${'x'.repeat(500)} ` }, admin.token),
      )

      const longNote = await post(
        `/v1/admin/laps/${id}/restore`,
        { note: 'n'.repeat(501) },
        admin.token,
      )
      expect(longNote.status).toBe(400)
      const longNoteBody = (await longNote.json()) as {
        code: string
        fields: Array<{ field: string; code: string }>
      }
      expect(longNoteBody.code).toBe('invalid_request')
      expect(longNoteBody.fields).toContainEqual({ field: 'note', code: 'too_long' })

      const blankSuspend = await post(
        `/v1/admin/accounts/${viewer.id}/suspend`,
        { reason: ' ' },
        admin.token,
      )
      expect(blankSuspend.status).toBe(400)
      const blankSuspendBody = (await blankSuspend.json()) as { code: string }
      expect(blankSuspendBody.code).toBe('invalid_request')

      const longSuspend = await post(
        `/v1/admin/accounts/${viewer.id}/suspend`,
        { reason: 'r'.repeat(501) },
        admin.token,
      )
      expect(longSuspend.status).toBe(400)

      const longUnsuspend = await post(
        `/v1/admin/accounts/${viewer.id}/unsuspend`,
        { note: 'n'.repeat(501) },
        admin.token,
      )
      expect(longUnsuspend.status).toBe(400)
    })

    it('suspends an account, revoking its sessions and hiding its laps until unsuspended', async () => {
      const target = await createAccount('suspend-target@example.com')
      const id = await publishedLap(target.token, {}, true)
      const beforeBoard = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(beforeBoard.laps.map((lap) => lap.id)).toContain(id)
      expect(await sessionCount(target.id)).toBeGreaterThan(0)

      await expectOk(
        await post(
          `/v1/admin/accounts/${target.id}/suspend`,
          { reason: '  pace cheating  ' },
          admin.token,
        ),
      )

      const suspension = await bindings.DB.prepare(
        'select reason, suspended_by, suspended_at from account_suspension where account_id = ?',
      )
        .bind(target.id)
        .first<{ reason: string; suspended_by: string | null; suspended_at: string }>()
      expect(suspension).toMatchObject({ reason: 'pace cheating', suspended_by: admin.id })
      expect(suspension?.suspended_at).toEqual(expect.any(String))
      expect(await sessionCount(target.id)).toBe(0)

      const targetMe = await call('/v1/me', {}, target.token)
      expect([401, 403]).toContain(targetMe.status)
      const targetMeBody = (await targetMe.json()) as { code: string }
      expect(targetMeBody.code).toBe(targetMe.status === 403 ? 'account_suspended' : 'unauthorized')

      const hiddenBoard = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(hiddenBoard.laps.map((lap) => lap.id)).not.toContain(id)
      for (const path of [`/v1/laps/${id}`, `/v1/laps/${id}/telemetry`, `/v1/laps/${id}/clip`]) {
        const response = await call(path, {}, viewer.token)
        expect(response.status).toBe(404)
        expect(((await response.json()) as { code: string }).code).toBe('not_found')
      }

      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/unsuspend`, { note: '  appeal ok  ' }, admin.token),
      )
      expect(
        await bindings.DB.prepare('select 1 as found from account_suspension where account_id = ?')
          .bind(target.id)
          .first(),
      ).toBeNull()

      const restoredBoard = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(restoredBoard.laps.map((lap) => lap.id)).toContain(id)
      expect((await call(`/v1/laps/${id}`, {}, viewer.token)).status).toBe(200)

      const oldToken = await call('/v1/me', {}, target.token)
      expect([401, 403]).toContain(oldToken.status)
      await oldToken.json()

      const suspendedRows = await auditRowsForAccount(target.id, 'suspended')
      expect(suspendedRows).toHaveLength(1)
      expect(suspendedRows[0]).toMatchObject({
        lap_id: null,
        account_id: target.id,
        actor_account_id: admin.id,
        type: 'suspended',
      })
      expect(JSON.parse(suspendedRows[0]?.detail ?? 'null')).toEqual({ reason: 'pace cheating' })

      const unsuspendedRows = await auditRowsForAccount(target.id, 'unsuspended')
      expect(unsuspendedRows).toHaveLength(1)
      expect(unsuspendedRows[0]).toMatchObject({
        lap_id: null,
        account_id: target.id,
        actor_account_id: admin.id,
        type: 'unsuspended',
      })
      expect(JSON.parse(unsuspendedRows[0]?.detail ?? 'null')).toEqual({ note: 'appeal ok' })
    })

    it('treats repeated suspend and unsuspend as idempotent without duplicate audit rows', async () => {
      const target = await createAccount('idempotent-target@example.com')
      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/suspend`, { reason: 'first' }, admin.token),
      )
      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/suspend`, { reason: 'second' }, admin.token),
      )
      expect(await auditRowsForAccount(target.id, 'suspended')).toHaveLength(1)
      const suspension = await bindings.DB.prepare(
        'select reason from account_suspension where account_id = ?',
      )
        .bind(target.id)
        .first<{ reason: string }>()
      expect(suspension?.reason).toBe('first')

      await expectOk(await post(`/v1/admin/accounts/${target.id}/unsuspend`, { note: '' }, admin.token))
      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/unsuspend`, { note: 'again' }, admin.token),
      )
      const unsuspendedRows = await auditRowsForAccount(target.id, 'unsuspended')
      expect(unsuspendedRows).toHaveLength(1)
      expect(JSON.parse(unsuspendedRows[0]?.detail ?? 'null')).toBeNull()

      const neverSuspended = await createAccount('never-suspended@example.com')
      await expectOk(await post(`/v1/admin/accounts/${neverSuspended.id}/unsuspend`, {}, admin.token))
      expect(await auditRowsForAccount(neverSuspended.id, 'unsuspended')).toHaveLength(0)
    })

    it('refuses self suspension and unknown accounts', async () => {
      const self = await post(`/v1/admin/accounts/${admin.id}/suspend`, { reason: 'no' }, admin.token)
      expect(self.status).toBe(409)
      expect(((await self.json()) as { code: string }).code).toBe('cannot_suspend_self')
      expect(
        await bindings.DB.prepare('select 1 as found from account_suspension where account_id = ?')
          .bind(admin.id)
          .first(),
      ).toBeNull()
      expect(await auditRowsForAccount(admin.id, 'suspended')).toHaveLength(0)

      const missing = await post('/v1/admin/accounts/account-missing/suspend', { reason: 'missing' }, admin.token)
      expect(missing.status).toBe(404)
      expect(((await missing.json()) as { code: string }).code).toBe('not_found')

      const missingUnsuspend = await post('/v1/admin/accounts/account-missing/unsuspend', {}, admin.token)
      expect(missingUnsuspend.status).toBe(404)
      expect(((await missingUnsuspend.json()) as { code: string }).code).toBe('not_found')
    })

    it('grants admin by normalized email once and audits only new grants', async () => {
      const grantee = await createAccount('grant-target@example.com')
      await expectOk(
        await post('/v1/admin/admins', { email: '  GRANT-TARGET@example.com ' }, admin.token),
      )
      expect(await isAdmin(grantee.id)).toBe(true)
      const firstRows = await auditRowsForAccount(grantee.id, 'admin_granted')
      expect(firstRows).toHaveLength(1)
      expect(firstRows[0]).toMatchObject({
        lap_id: null,
        account_id: grantee.id,
        actor_account_id: admin.id,
        type: 'admin_granted',
        detail: null,
      })

      await expectOk(await post('/v1/admin/admins', { email: 'grant-target@example.com' }, admin.token))
      expect(await auditRowsForAccount(grantee.id, 'admin_granted')).toHaveLength(1)

      const missing = await post('/v1/admin/admins', { email: 'nobody@example.com' }, admin.token)
      expect(missing.status).toBe(404)
      expect(((await missing.json()) as { code: string }).code).toBe('not_found')

      const suspended = await createAccount('grant-suspended@example.com')
      await suspendAccount(suspended.id, 'test suspension')
      await expectOk(await post('/v1/admin/admins', { email: suspended.email.toUpperCase() }, admin.token))
      expect(await isAdmin(suspended.id)).toBe(true)
    })

    it('refuses revoking the last active admin or a non-admin', async () => {
      const last = await call(`/v1/admin/admins/${admin.id}`, { method: 'DELETE' }, admin.token)
      expect(last.status).toBe(409)
      expect(((await last.json()) as { code: string }).code).toBe('last_admin')
      expect(await isAdmin(admin.id)).toBe(true)

      const nonAdmin = await call(`/v1/admin/admins/${viewer.id}`, { method: 'DELETE' }, admin.token)
      expect(nonAdmin.status).toBe(404)
      expect(((await nonAdmin.json()) as { code: string }).code).toBe('not_found')

      const unknown = await call('/v1/admin/admins/account-missing', { method: 'DELETE' }, admin.token)
      expect(unknown.status).toBe(404)
      expect(((await unknown.json()) as { code: string }).code).toBe('not_found')
      expect(await auditRowsForAccount(admin.id, 'admin_revoked')).toHaveLength(0)
    })

    it('revokes an admin when another active admin remains and treats suspended admins as inactive', async () => {
      const second = await createAccount('second-admin@example.com')
      await expectOk(await post('/v1/admin/admins', { email: second.email }, admin.token))
      const suspendedAdmin = await createAccount('suspended-admin@example.com')
      await expectOk(await post('/v1/admin/admins', { email: suspendedAdmin.email }, admin.token))
      await expectOk(
        await post(
          `/v1/admin/accounts/${suspendedAdmin.id}/suspend`,
          { reason: 'inactive' },
          admin.token,
        ),
      )

      const revoked = await call(`/v1/admin/admins/${admin.id}`, { method: 'DELETE' }, admin.token)
      expect(revoked.status).toBe(204)
      expect(revoked.headers.get('cache-control')).toBe('no-store')
      expect(await revoked.text()).toBe('')
      expect(await isAdmin(admin.id)).toBe(false)
      const revokedRows = await auditRowsForAccount(admin.id, 'admin_revoked')
      expect(revokedRows).toHaveLength(1)
      expect(revokedRows[0]).toMatchObject({
        lap_id: null,
        account_id: admin.id,
        actor_account_id: admin.id,
        type: 'admin_revoked',
        detail: null,
      })

      const probed = await call(`/v1/admin/admins/${second.id}`, { method: 'DELETE' }, admin.token)
      expect(probed.status).toBe(404)
      expect(((await probed.json()) as { code: string }).code).toBe('not_found')

      const last = await call(`/v1/admin/admins/${second.id}`, { method: 'DELETE' }, second.token)
      expect(last.status).toBe(409)
      expect(((await last.json()) as { code: string }).code).toBe('last_admin')
    })
  })
})
