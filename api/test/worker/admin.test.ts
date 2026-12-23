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

async function activeAdminCount(): Promise<number> {
  const row = await bindings.DB.prepare(
    `select count(*) as total from account_admin a
     where not exists (select 1 from account_suspension s where s.account_id = a.account_id)`,
  ).first<{ total: number }>()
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
      for (const path of [
        '/v1/me',
        '/v1/me/settings',
        '/v1/community/laps',
        '/v1/admin/overview',
        `/v1/laps/${visibleLapId}`,
        `/v1/laps/${visibleLapId}/telemetry`,
        `/v1/laps/${visibleLapId}/clip`,
      ]) {
        const response = await call(path, {}, owner.token)
        expect(response.status).toBe(403)
        expect(((await response.json()) as { code: string }).code).toBe('account_suspended')
      }
      expect((await call('/v1/health')).status).toBe(200)
    } finally {
      await unsuspendAccount(owner.id)
    }
  })

  it('hides a suspended owner\'s lap from the board and direct reads', async () => {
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

      const malformed = await call(
        `/v1/admin/laps/${visibleLapId}/take-down`,
        { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{' },
        admin.token,
      )
      expect(malformed.status).toBe(400)
      const malformedBody = (await malformed.json()) as {
        code: string
        fields: Array<{ field: string; code: string }>
      }
      expect(malformedBody.code).toBe('invalid_request')
      expect(malformedBody.fields).toContainEqual({ field: 'body', code: 'invalid_json' })

      const nonObject = await call(
        `/v1/admin/laps/${visibleLapId}/take-down`,
        { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '[]' },
        admin.token,
      )
      expect(nonObject.status).toBe(400)
      expect(((await nonObject.json()) as { code: string }).code).toBe('invalid_request')

      const blankGrant = await post('/v1/admin/admins', { email: '   ' }, admin.token)
      expect(blankGrant.status).toBe(400)
      expect(((await blankGrant.json()) as { code: string }).code).toBe('invalid_request')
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
      expect(targetMe.status).toBe(401)
      expect(((await targetMe.json()) as { code: string }).code).toBe('unauthorized')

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
      expect(oldToken.status).toBe(401)
      expect(((await oldToken.json()) as { code: string }).code).toBe('unauthorized')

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

    it('does not count a suspended admin toward the last-admin guard', async () => {
      const suspendedAdmin = await createAccount('suspended-guard@example.com')
      await expectOk(await post('/v1/admin/admins', { email: suspendedAdmin.email }, admin.token))
      await expectOk(
        await post(`/v1/admin/accounts/${suspendedAdmin.id}/suspend`, { reason: 'inactive' }, admin.token),
      )
      const beforeRevoked = await auditRowsForAccount(admin.id, 'admin_revoked')

      const refused = await call(`/v1/admin/admins/${admin.id}`, { method: 'DELETE' }, admin.token)
      expect(refused.status).toBe(409)
      expect(((await refused.json()) as { code: string }).code).toBe('last_admin')
      expect(await isAdmin(admin.id)).toBe(true)
      expect(await auditRowsForAccount(admin.id, 'admin_revoked')).toHaveLength(beforeRevoked.length)
    })

    it('returns not_found to non-admin probes across every admin route shape', async () => {
      const probes: Array<{ method: string; path: string; body?: unknown }> = [
        { method: 'GET', path: '/v1/admin/overview' },
        { method: 'GET', path: '/v1/admin/laps' },
        { method: 'GET', path: `/v1/admin/laps/${visibleLapId}` },
        { method: 'GET', path: `/v1/admin/laps/${visibleLapId}/telemetry` },
        { method: 'GET', path: `/v1/admin/laps/${visibleLapId}/clip` },
        { method: 'GET', path: '/v1/admin/accounts' },
        { method: 'GET', path: `/v1/admin/accounts/${viewer.id}` },
        { method: 'GET', path: '/v1/admin/admins' },
        { method: 'GET', path: '/v1/admin/audit' },
        { method: 'POST', path: `/v1/admin/laps/${visibleLapId}/take-down`, body: { reason: 'probe' } },
        { method: 'POST', path: `/v1/admin/laps/${visibleLapId}/restore`, body: {} },
        { method: 'POST', path: `/v1/admin/accounts/${viewer.id}/suspend`, body: { reason: 'probe' } },
        { method: 'POST', path: `/v1/admin/accounts/${viewer.id}/unsuspend`, body: {} },
        { method: 'POST', path: '/v1/admin/admins', body: { email: viewer.email } },
        { method: 'DELETE', path: `/v1/admin/admins/${admin.id}` },
      ]

      for (const probe of probes) {
        const init: RequestInit = {
          method: probe.method,
          ...(probe.body === undefined
            ? {}
            : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(probe.body) }),
        }
        const nonAdmin = await call(probe.path, init, viewer.token)
        expect(nonAdmin.status).toBe(404)
        expect(((await nonAdmin.json()) as { code: string }).code).toBe('not_found')

        const signedOut = await call(probe.path, init)
        expect(signedOut.status).toBe(401)
        expect(((await signedOut.json()) as { code: string }).code).toBe('unauthorized')
      }

      expect(await lapState(visibleLapId)).toBe('published')
      expect(await isAdmin(admin.id)).toBe(true)
      expect(await auditRowsForAccount(viewer.id, 'suspended')).toHaveLength(0)
    })

    it('still serves admin lap metadata, telemetry and clip for a suspended owner', async () => {
      const target = await createAccount('suspended-owner@example.com')
      const id = await publishedLap(target.token, {}, true)
      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/suspend`, { reason: 'hide laps' }, admin.token),
      )

      const board = (await (await call('/v1/community/laps', {}, viewer.token)).json()) as {
        laps: Array<{ id: string }>
      }
      expect(board.laps.map((lap) => lap.id)).not.toContain(id)
      for (const path of [`/v1/laps/${id}`, `/v1/laps/${id}/telemetry`, `/v1/laps/${id}/clip`]) {
        const response = await call(path, {}, viewer.token)
        expect(response.status).toBe(404)
        expect(((await response.json()) as { code: string }).code).toBe('not_found')
      }

      const detail = await call(`/v1/admin/laps/${id}`, {}, admin.token)
      expect(detail.status).toBe(200)
      expect(await detail.json()).toMatchObject({
        id,
        ownerEmail: 'suspended-owner@example.com',
        owner: { id: target.id, suspended: true },
      })

      const telemetry = await call(`/v1/admin/laps/${id}/telemetry`, {}, admin.token)
      expect(telemetry.status).toBe(200)
      expect(telemetry.headers.get('content-type')).toBe('application/octet-stream')

      const clip = await call(`/v1/admin/laps/${id}/clip`, {}, admin.token)
      expect(clip.status).toBe(200)
      expect(clip.headers.get('content-type')).toBe('video/mp4')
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

    it('accepts absent and empty restore and unsuspend bodies', async () => {
      const absentLap = await publishedLap(owner.token)
      await expectOk(await post(`/v1/admin/laps/${absentLap}/take-down`, { reason: 'absent' }, admin.token))
      const absentRestore = await call(
        `/v1/admin/laps/${absentLap}/restore`,
        { method: 'POST' },
        admin.token,
      )
      await expectOk(absentRestore)
      expect(await lapState(absentLap)).toBe('published')
      expect(JSON.parse((await auditRow(absentLap, 'restored'))?.detail ?? 'null')).toBeNull()

      const emptyLap = await publishedLap(owner.token)
      await expectOk(await post(`/v1/admin/laps/${emptyLap}/take-down`, { reason: 'empty' }, admin.token))
      const emptyRestore = await call(
        `/v1/admin/laps/${emptyLap}/restore`,
        { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '' },
        admin.token,
      )
      await expectOk(emptyRestore)
      expect(await lapState(emptyLap)).toBe('published')
      expect(JSON.parse((await auditRow(emptyLap, 'restored'))?.detail ?? 'null')).toBeNull()

      const target = await createAccount('empty-unsuspend@example.com')
      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/suspend`, { reason: 'empty body' }, admin.token),
      )
      const absentUnsuspend = await call(
        `/v1/admin/accounts/${target.id}/unsuspend`,
        { method: 'POST' },
        admin.token,
      )
      await expectOk(absentUnsuspend)
      const unsuspendedRows = await auditRowsForAccount(target.id, 'unsuspended')
      expect(unsuspendedRows).toHaveLength(1)
      expect(JSON.parse(unsuspendedRows[0]?.detail ?? 'null')).toBeNull()

      await expectOk(
        await post(`/v1/admin/accounts/${target.id}/suspend`, { reason: 'empty body again' }, admin.token),
      )
      const emptyUnsuspend = await call(
        `/v1/admin/accounts/${target.id}/unsuspend`,
        { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '' },
        admin.token,
      )
      await expectOk(emptyUnsuspend)
      const updatedRows = await auditRowsForAccount(target.id, 'unsuspended')
      expect(updatedRows).toHaveLength(2)
      expect(JSON.parse(updatedRows[1]?.detail ?? 'null')).toBeNull()
    })

    it('clears clip metadata and bytes accounting when a lap is unpublished', async () => {
      const before = (await (await call('/v1/admin/overview', {}, admin.token)).json()) as {
        clipBytes: number
      }
      const id = await publishedLap(owner.token, {}, true)
      const withClip = (await (await call('/v1/admin/overview', {}, admin.token)).json()) as {
        clipBytes: number
      }
      expect(withClip.clipBytes).toBe(before.clipBytes + clipBytes().byteLength)

      const deleted = await call(`/v1/laps/${id}`, { method: 'DELETE' }, owner.token)
      expect(deleted.status).toBe(204)

      const detail = (await (await call(`/v1/admin/laps/${id}`, {}, admin.token)).json()) as {
        hasClip: boolean
        clip: unknown
      }
      expect(detail.hasClip).toBe(false)
      expect(detail.clip).toBeNull()

      const clipResponse = await call(`/v1/admin/laps/${id}/clip`, {}, admin.token)
      expect(clipResponse.status).toBe(404)
      expect(((await clipResponse.json()) as { code: string }).code).toBe('not_found')

      const after = (await (await call('/v1/admin/overview', {}, admin.token)).json()) as {
        clipBytes: number
      }
      expect(after.clipBytes).toBe(before.clipBytes)
    })

    it('keeps at least one active admin under concurrent revoke attempts', async () => {
      const left = await createAccount('race-revoke-left@example.com')
      const right = await createAccount('race-revoke-right@example.com')
      await bindings.DB.batch([
        bindings.DB.prepare('delete from account_admin'),
        bindings.DB.prepare(
          'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
        ).bind(left.id, NOW),
        bindings.DB.prepare(
          'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
        ).bind(right.id, NOW),
      ])

      const [leftRevokesRight, rightRevokesLeft] = await Promise.all([
        call(`/v1/admin/admins/${right.id}`, { method: 'DELETE' }, left.token),
        call(`/v1/admin/admins/${left.id}`, { method: 'DELETE' }, right.token),
      ])

      const statuses = [leftRevokesRight.status, rightRevokesLeft.status]
      expect(statuses.filter((status) => status === 204)).toHaveLength(1)
      expect(statuses.every((status) => status === 204 || status === 404 || status === 409)).toBe(true)
      expect(await activeAdminCount()).toBe(1)
    })

    it('keeps at least one active admin under concurrent suspend and revoke attempts', async () => {
      const suspended = await createAccount('race-suspend-left@example.com')
      const revoked = await createAccount('race-suspend-right@example.com')
      await bindings.DB.batch([
        bindings.DB.prepare('delete from account_admin'),
        bindings.DB.prepare(
          'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
        ).bind(suspended.id, NOW),
        bindings.DB.prepare(
          'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
        ).bind(revoked.id, NOW),
      ])

      const [suspendResponse, revokeResponse] = await Promise.all([
        post(`/v1/admin/accounts/${suspended.id}/suspend`, { reason: 'race' }, revoked.token),
        call(`/v1/admin/admins/${revoked.id}`, { method: 'DELETE' }, suspended.token),
      ])

      const successes = [suspendResponse.status, revokeResponse.status].filter(
        (status) => status === 200 || status === 204,
      )
      expect(successes).toHaveLength(1)
      expect(await activeAdminCount()).toBe(1)
    })
  })
})

describe('admin read queries and endpoints', () => {
  const fixtureBytes = lapBytes()
  const fixtureClip = clipBytes()

  let ownerAccount: Account
  let otherAccount: Account
  let adminAccount: Account
  let secondAdminAccount: Account
  let lapPublished = ''
  let lapTakenDown = ''
  let lapDeleted = ''
  let lapFlagged = ''
  let lapOther = ''
  let lapDraft = ''
  let flaggedCheckDetail = ''
  let storedTelemetryBytes = 0

  type SeededAudit = {
    id: string
    type: string
    at: string
    lapId: string | null
    accountId: string | null
    actorAccountId: string | null
    detail: string | null
  }

  let auditFixtures: SeededAudit[] = []

  async function seedAccount(input: {
    id: string
    email: string
    psn: string
    createdAt: string
    sessions: string[]
  }): Promise<Account> {
    const token = `token-${crypto.randomUUID()}`
    const statements = [
      bindings.DB.prepare(
        'insert into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 1, ?, ?)',
      ).bind(input.id, input.id, input.email, input.createdAt, input.createdAt),
      ...input.sessions.map((createdAt, index) =>
        bindings.DB.prepare(
          'insert into session (id, expiresAt, token, createdAt, updatedAt, userId) values (?, ?, ?, ?, ?, ?)',
        ).bind(
          `${input.id}-session-${index}`,
          '2030-01-01T00:00:00.000Z',
          index === 0 ? token : `${token}-${index}`,
          createdAt,
          createdAt,
          input.id,
        ),
      ),
      bindings.DB.prepare(
        'insert into account_profile (user_id, psn, psn_key, updated_at) values (?, ?, ?, ?)',
      ).bind(input.id, input.psn, input.psn.toLowerCase(), input.createdAt),
    ]
    await bindings.DB.batch(statements)
    return { id: input.id, email: input.email, token }
  }

  async function adminGet(path: string): Promise<Response> {
    return call(path, {}, adminAccount.token)
  }

  async function adminJson<T>(path: string): Promise<T> {
    const response = await adminGet(path)
    expect(response.status).toBe(200)
    expect(response.headers.get('cache-control')).toBe('no-store')
    return (await response.json()) as T
  }

  async function sha256Hex(bytes: Uint8Array): Promise<string> {
    const digest = await crypto.subtle.digest('SHA-256', bytes)
    return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('')
  }

  function sortedAuditFor(filter: (row: SeededAudit) => boolean = () => true): SeededAudit[] {
    return auditFixtures
      .filter(filter)
      .sort((left, right) => right.at.localeCompare(left.at) || right.id.localeCompare(left.id))
  }

  function sortedLapIds(rows: Array<{ id: string; createdAt: string }>): string[] {
    return rows
      .slice()
      .sort((left, right) => right.createdAt.localeCompare(left.createdAt) || right.id.localeCompare(left.id))
      .map((row) => row.id)
  }

  beforeAll(async () => {
    await bindings.DB.batch([
      bindings.DB.prepare('delete from audit_log'),
      bindings.DB.prepare('delete from fetches'),
      bindings.DB.prepare('delete from account_suspension'),
      bindings.DB.prepare('delete from account_admin'),
      bindings.DB.prepare('delete from account_profile'),
      bindings.DB.prepare('delete from account_setting'),
      bindings.DB.prepare('delete from session'),
      bindings.DB.prepare('delete from laps'),
      bindings.DB.prepare('delete from user'),
    ])

    ownerAccount = await seedAccount({
      id: 'account-owner',
      email: 'Owner@Example.com',
      psn: 'Speedy_One',
      createdAt: '2026-12-01T00:00:00.000Z',
      sessions: ['2026-12-01T00:00:00.000Z', '2026-12-20T10:00:00.000Z'],
    })
    otherAccount = await seedAccount({
      id: 'account-other',
      email: 'Other@Example.com',
      psn: 'Other_Racer',
      createdAt: '2026-12-02T00:00:00.000Z',
      sessions: ['2026-12-02T00:00:00.000Z'],
    })
    adminAccount = await seedAccount({
      id: 'account-admin',
      email: 'admin-read@example.com',
      psn: 'Admin_PSN',
      createdAt: '2026-12-03T00:00:00.000Z',
      sessions: ['2026-12-03T00:00:00.000Z'],
    })
    secondAdminAccount = await seedAccount({
      id: 'account-second-admin',
      email: 'second-admin@example.com',
      psn: 'Second_Admin_PSN',
      createdAt: '2026-12-04T00:00:00.000Z',
      sessions: ['2026-12-04T00:00:00.000Z'],
    })

    await bindings.DB.batch([
      bindings.DB.prepare(
        'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, ?)',
      ).bind(adminAccount.id, '2026-12-05T00:00:00.000Z', null),
      bindings.DB.prepare(
        'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, ?)',
      ).bind(secondAdminAccount.id, '2026-12-06T00:00:00.000Z', adminAccount.id),
    ])

    lapPublished = await publishedLap(
      ownerAccount.token,
      {
        driverPsnId: 'Grid_Racer',
        trackId: 'suzuka',
        trackLabel: 'Suzuka Circuit',
        carName: 'Dallara SF23',
      },
      true,
    )
    lapTakenDown = await publishedLap(
      ownerAccount.token,
      {
        driverPsnId: 'GridXRacer',
        trackId: 'suzuka',
        trackLabel: 'Suzuka Circuit',
        carName: 'Dallara SF23',
      },
      true,
    )
    await expectOk(
      await post(`/v1/admin/laps/${lapTakenDown}/take-down`, { reason: 'timer mismatch' }, adminAccount.token),
    )
    lapDeleted = await publishedLap(ownerAccount.token, {
      driverPsnId: 'Deleted_Racer',
      trackId: 'suzuka',
      trackLabel: 'Suzuka Circuit',
      carName: 'Dallara SF23',
    })
    expect((await call(`/v1/laps/${lapDeleted}`, { method: 'DELETE' }, ownerAccount.token)).status).toBe(204)

    lapFlagged = await createLap(ownerAccount.token, {
      driverPsnId: 'Flag_Racer',
      trackId: 'suzuka',
      trackLabel: 'Suzuka Circuit',
      carName: 'Dallara SF23',
      lapTimeMs: 120_000,
    })
    const flaggedUpload = await uploadTelemetry(lapFlagged, ownerAccount.token)
    expect(flaggedUpload.status).toBe(200)
    const flaggedBody = (await flaggedUpload.json()) as {
      check: { status: string; reason?: string; detail?: string }
    }
    flaggedCheckDetail = flaggedBody.check.detail ?? ''

    lapOther = await publishedLap(otherAccount.token, {
      driverPsnId: 'Other_Driver',
      trackId: 'monza',
      trackLabel: 'Monza',
      carName: 'Ferrari 296',
    })
    lapDraft = await createLap(ownerAccount.token, {
      driverPsnId: 'literal_driver',
      trackId: 'track%one',
      trackLabel: 'Percent Track',
      carName: 'Test Car',
    })

    const telemetryRow = await bindings.DB.prepare('select telemetry_bytes from laps where id = ?')
      .bind(lapPublished)
      .first<{ telemetry_bytes: number }>()
    storedTelemetryBytes = telemetryRow?.telemetry_bytes ?? 0

    const lapTimes: Array<[string, string]> = [
      [lapPublished, '2026-12-11T00:00:00.000Z'],
      [lapTakenDown, '2026-12-12T00:00:00.000Z'],
      [lapDeleted, '2026-12-13T00:00:00.000Z'],
      [lapOther, '2026-12-14T00:00:00.000Z'],
      [lapFlagged, '2026-12-15T00:00:00.000Z'],
      [lapDraft, '2026-12-15T00:00:00.000Z'],
    ]
    await bindings.DB.batch(
      lapTimes.map(([id, createdAt]) =>
        bindings.DB.prepare('update laps set created_at = ? where id = ?').bind(createdAt, id),
      ),
    )

    await bindings.DB.batch([
      bindings.DB.prepare(
        `insert into account_suspension (account_id, reason, suspended_at, suspended_by)
         values (?, ?, ?, ?)`,
      ).bind(otherAccount.id, 'pace cheating', '2026-12-10T00:00:00.000Z', adminAccount.id),
      bindings.DB.prepare(
        `insert into account_suspension (account_id, reason, suspended_at, suspended_by)
         values (?, ?, ?, ?)`,
      ).bind(secondAdminAccount.id, 'admin break', '2026-12-11T00:00:00.000Z', adminAccount.id),
    ])

    await bindings.DB.batch([
      bindings.DB.prepare(
        'insert into fetches (account_id, lap_id, fetched_at) values (?, ?, ?)',
      ).bind(ownerAccount.id, lapOther, '2026-12-16T00:00:00.000Z'),
      bindings.DB.prepare(
        'insert into fetches (account_id, lap_id, fetched_at) values (?, ?, ?)',
      ).bind(otherAccount.id, lapPublished, '2026-12-16T00:00:00.000Z'),
      bindings.DB.prepare(
        'insert into fetches (account_id, lap_id, fetched_at) values (?, ?, ?)',
      ).bind(otherAccount.id, lapTakenDown, '2026-12-16T00:00:00.000Z'),
    ])

    await bindings.DB.prepare('delete from audit_log').run()

    auditFixtures = [
      {
        id: 'audit-01',
        type: 'published',
        at: '2026-12-20T00:01:00.000Z',
        lapId: lapPublished,
        accountId: ownerAccount.id,
        actorAccountId: ownerAccount.id,
        detail: null,
      },
      {
        id: 'audit-02',
        type: 'restored',
        at: '2026-12-20T00:02:00.000Z',
        lapId: lapTakenDown,
        accountId: ownerAccount.id,
        actorAccountId: adminAccount.id,
        detail: '{"note":"reviewed"}',
      },
      {
        id: 'audit-03',
        type: 'unpublished',
        at: '2026-12-20T00:03:00.000Z',
        lapId: lapDeleted,
        accountId: ownerAccount.id,
        actorAccountId: ownerAccount.id,
        detail: null,
      },
      {
        id: 'audit-04',
        type: 'flagged',
        at: '2026-12-20T00:04:00.000Z',
        lapId: lapFlagged,
        accountId: ownerAccount.id,
        actorAccountId: null,
        detail: '{"reason":"timer_mismatch"}',
      },
      {
        id: 'audit-05',
        type: 'published',
        at: '2026-12-20T00:05:00.000Z',
        lapId: lapOther,
        accountId: otherAccount.id,
        actorAccountId: otherAccount.id,
        detail: null,
      },
      {
        id: 'audit-06',
        type: 'suspended',
        at: '2026-12-20T00:06:00.000Z',
        lapId: null,
        accountId: otherAccount.id,
        actorAccountId: adminAccount.id,
        detail: '{"reason":"pace cheating"}',
      },
      {
        id: 'audit-07',
        type: 'unsuspended',
        at: '2026-12-20T00:07:00.000Z',
        lapId: null,
        accountId: ownerAccount.id,
        actorAccountId: adminAccount.id,
        detail: '{"note":"appeal ok"}',
      },
      {
        id: 'audit-08',
        type: 'admin_granted',
        at: '2026-12-20T00:08:00.000Z',
        lapId: null,
        accountId: secondAdminAccount.id,
        actorAccountId: adminAccount.id,
        detail: null,
      },
      {
        id: 'audit-09',
        type: 'admin_revoked',
        at: '2026-12-20T00:09:00.000Z',
        lapId: null,
        accountId: ownerAccount.id,
        actorAccountId: adminAccount.id,
        detail: null,
      },
      {
        id: 'audit-10',
        type: 'taken_down',
        at: '2026-12-20T00:10:00.000Z',
        lapId: lapTakenDown,
        accountId: ownerAccount.id,
        actorAccountId: adminAccount.id,
        detail: '{"reason":"timer mismatch"}',
      },
      {
        id: 'audit-11',
        type: 'suspended',
        at: '2026-12-20T00:11:00.000Z',
        lapId: null,
        accountId: secondAdminAccount.id,
        actorAccountId: adminAccount.id,
        detail: '{"reason":"admin break"}',
      },
      {
        id: 'audit-12',
        type: 'reported',
        at: '2026-12-20T00:12:00.000Z',
        lapId: lapOther,
        accountId: otherAccount.id,
        actorAccountId: null,
        detail: '{"reason":"spam"}',
      },
    ]

    await bindings.DB.batch(
      auditFixtures.map((row) =>
        bindings.DB.prepare(
          `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
           values (?, ?, ?, ?, ?, ?, ?)`,
        ).bind(row.id, row.lapId, row.accountId, row.actorAccountId, row.type, row.detail, row.at),
      ),
    )
  })

  it('returns overview counts, byte totals, verdict buckets and the newest ten audit rows', async () => {
    const overview = await adminJson<{
      publishedLaps: number
      takenDownLaps: number
      accounts: number
      suspendedAccounts: number
      admins: number
      telemetryBytes: number
      clipBytes: number
      checks: { ok: number; flagged: number; pending: number }
      recentAudit: Array<{ id: string; detail: unknown }>
    }>('/v1/admin/overview')

    expect(overview).toMatchObject({
      publishedLaps: 2,
      takenDownLaps: 1,
      accounts: 4,
      suspendedAccounts: 2,
      admins: 2,
      telemetryBytes: storedTelemetryBytes * 4,
      clipBytes: fixtureClip.byteLength * 2,
      checks: { ok: 4, flagged: 1, pending: 1 },
    })
    expect(overview.recentAudit.map((entry) => entry.id)).toEqual(
      sortedAuditFor().slice(0, 10).map((entry) => entry.id),
    )
    expect(overview.recentAudit).toHaveLength(10)
    expect(overview.recentAudit[0]).toMatchObject({
      id: 'audit-12',
      detail: { reason: 'spam' },
    })
  })

  it('searches laps by id, owner email, driver PSN and track id and filters by state', async () => {
    const byId = await adminJson<{ laps: Array<{ id: string }> }>(
      `/v1/admin/laps?q=${encodeURIComponent(lapPublished.toUpperCase())}`,
    )
    expect(byId.laps.map((lap) => lap.id)).toEqual([lapPublished])

    const byEmail = await adminJson<{ laps: Array<{ id: string; ownerEmail: string }> }>(
      '/v1/admin/laps?q=OWNER%40EXAMPLE.COM',
    )
    expect(byEmail.laps.map((lap) => lap.id).sort()).toEqual(
      [lapPublished, lapTakenDown, lapDeleted, lapFlagged, lapDraft].sort(),
    )
    expect(byEmail.laps.every((lap) => lap.ownerEmail === 'Owner@Example.com')).toBe(true)

    const byPsn = await adminJson<{ laps: Array<{ id: string }> }>(
      '/v1/admin/laps?q=other_driver',
    )
    expect(byPsn.laps.map((lap) => lap.id)).toEqual([lapOther])

    const byTrack = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?q=SUZUKA')
    expect(byTrack.laps.map((lap) => lap.id).sort()).toEqual(
      [lapPublished, lapTakenDown, lapDeleted, lapFlagged].sort(),
    )

    const published = await adminJson<{ laps: Array<{ id: string }> }>(
      '/v1/admin/laps?state=published',
    )
    expect(published.laps.map((lap) => lap.id).sort()).toEqual([lapPublished, lapOther].sort())

    const takenDown = await adminJson<{ laps: Array<{ id: string }> }>(
      '/v1/admin/laps?state=taken_down',
    )
    expect(takenDown.laps.map((lap) => lap.id)).toEqual([lapTakenDown])

    const deleted = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?state=deleted')
    expect(deleted.laps.map((lap) => lap.id)).toEqual([lapDeleted])

    const draft = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?state=draft')
    expect(draft.laps.map((lap) => lap.id)).toEqual([lapDraft])

    const stored = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?state=stored')
    expect(stored.laps.map((lap) => lap.id)).toEqual([lapFlagged])

    const all = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?limit=50')
    expect(all.laps).toHaveLength(6)

    const percent = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?q=%25')
    expect(percent.laps.map((lap) => lap.id)).toEqual([lapDraft])

    const underscore = await adminJson<{ laps: Array<{ id: string }> }>('/v1/admin/laps?q=Grid_R')
    expect(underscore.laps.map((lap) => lap.id)).toEqual([lapPublished])
  })

  it('paginates laps under created_at and id without overlap', async () => {
    const all = await adminJson<{ laps: Array<{ id: string; createdAt: string }> }>(
      '/v1/admin/laps?limit=50',
    )
    const expected = sortedLapIds(all.laps)

    const seen: string[] = []
    let cursor: string | null = null
    let pages = 0
    do {
      const path: string = `/v1/admin/laps?limit=2${cursor === null ? '' : `&cursor=${encodeURIComponent(cursor)}`}`
      const page: { laps: Array<{ id: string }>; next: string | null } =
        await adminJson<{ laps: Array<{ id: string }>; next: string | null }>(path)
      expect(page.laps.length).toBeLessThanOrEqual(2)
      seen.push(...page.laps.map((lap: { id: string }) => lap.id))
      cursor = page.next
      pages += 1
    } while (cursor !== null && pages < 10)

    expect(pages).toBe(3)
    expect(new Set(seen).size).toBe(seen.length)
    expect(seen).toEqual(expected)
  })

  it('rejects malformed admin list filters with invalid_request', async () => {
    for (const path of [
      '/v1/admin/laps?state=bogus',
      '/v1/admin/laps?limit=0',
      '/v1/admin/laps?limit=51',
      '/v1/admin/laps?limit=abc',
      '/v1/admin/laps?cursor=not-a-cursor',
      '/v1/admin/laps?cursor=1~lap-1',
      '/v1/admin/laps?cursor=2026-12-11~lap-1',
      '/v1/admin/laps?cursor=2026-12-11T00%3A00%3A00.000Z~bad%20id',
      '/v1/admin/accounts?limit=0',
      '/v1/admin/accounts?cursor=bad',
      '/v1/admin/accounts?cursor=1~account-owner',
      '/v1/admin/audit?type=bogus',
      '/v1/admin/audit?actor=bad%20id',
      '/v1/admin/audit?account=bad%20id',
      '/v1/admin/audit?lap=..%2Fbad',
      '/v1/admin/audit?cursor=bad',
      '/v1/admin/audit?cursor=2026-12-11~audit-01',
      '/v1/admin/audit?limit=51',
    ]) {
      const response = await adminGet(path)
      expect(response.status).toBe(400)
      expect(response.headers.get('cache-control')).toBe('no-store')
      expect(((await response.json()) as { code: string }).code).toBe('invalid_request')
    }
  })

  it('returns lap detail with owner, check, telemetry, clip, audit and admin bytes', async () => {
    const detail = await adminJson<{
      id: string
      state: string
      lapTimeMs: number
      trackId: string
      trackLabel: string
      carName: string
      driverPsnId: string | null
      ownerId: string
      ownerEmail: string | null
      checked: string
      hasClip: boolean
      publishedAt: string | null
      createdAt: string
      spanMs: number
      sampleRateHz: number
      carCode: number
      driverCountry: string | null
      capturedAt: string
      tyre: string | null
      tcs: number | null
      brakeBalance: number | null
      event: unknown
      check: { status: string; reason: string | null; detail: string | null }
      telemetry: { sha256: string; bytes: number; sampleCount: number } | null
      clip: { bytes: number } | null
      updatedAt: string
      deletedAt: string | null
      owner: { id: string; email: string | null; psn: string | null; suspended: boolean }
      audit: Array<{
        id: string
        type: string
        at: string
        lapId: string | null
        accountId: string | null
        actorAccountId: string | null
        actorEmail: string | null
        accountEmail: string | null
        detail: unknown
      }>
    }>(`/v1/admin/laps/${lapPublished}`)

    expect(detail).toMatchObject({
      id: lapPublished,
      state: 'published',
      lapTimeMs: LAP_TIME,
      trackId: 'suzuka',
      trackLabel: 'Suzuka Circuit',
      carName: 'Dallara SF23',
      driverPsnId: 'Grid_Racer',
      ownerId: ownerAccount.id,
      ownerEmail: 'Owner@Example.com',
      checked: 'ok',
      hasClip: true,
      createdAt: '2026-12-11T00:00:00.000Z',
      spanMs: Math.round((END_TICK - START_TICK) / 1e6),
      sampleRateHz: 60,
      carCode: 3529,
      driverCountry: null,
      capturedAt: '2026-12-11T20:00:00.000Z',
      tyre: 'RS',
      tcs: 0,
      brakeBalance: 0,
      event: null,
      check: { status: 'ok', reason: null, detail: null },
      deletedAt: null,
      owner: {
        id: ownerAccount.id,
        email: 'Owner@Example.com',
        psn: 'Speedy_One',
        suspended: false,
      },
    })
    expect(detail.publishedAt).toEqual(expect.any(String))
    expect(detail.updatedAt).toEqual(expect.any(String))
    expect(detail.telemetry).not.toBeNull()
    expect(detail.telemetry?.sha256).toMatch(/^[0-9a-f]{64}$/)
    expect(detail.telemetry?.bytes).toBe(storedTelemetryBytes)
    expect(detail.telemetry?.sampleCount).toBeGreaterThan(0)
    expect(detail.clip).toEqual({ bytes: fixtureClip.byteLength })
    expect(detail.audit).toEqual([
      {
        id: 'audit-01',
        type: 'published',
        at: '2026-12-20T00:01:00.000Z',
        lapId: lapPublished,
        accountId: ownerAccount.id,
        actorAccountId: ownerAccount.id,
        actorEmail: 'Owner@Example.com',
        accountEmail: 'Owner@Example.com',
        detail: null,
      },
    ])

    const flaggedDetail = await adminJson<{
      state: string
      checked: string
      hasClip: boolean
      check: { status: string; reason: string | null; detail: string | null }
      clip: unknown
    }>(`/v1/admin/laps/${lapFlagged}`)
    expect(flaggedDetail).toMatchObject({
      state: 'stored',
      checked: 'flagged',
      hasClip: false,
      clip: null,
      check: { status: 'flagged', reason: 'timer_mismatch', detail: flaggedCheckDetail },
    })

    const takenDownDetail = await adminJson<{
      audit: Array<{ id: string; type: string; detail: unknown }>
    }>(`/v1/admin/laps/${lapTakenDown}`)
    expect(takenDownDetail.audit.map((entry) => entry.id)).toEqual(['audit-10', 'audit-02'])
    expect(takenDownDetail.audit[0]).toMatchObject({
      type: 'taken_down',
      detail: { reason: 'timer mismatch' },
    })
    expect(takenDownDetail.audit[1]).toMatchObject({
      type: 'restored',
      detail: { note: 'reviewed' },
    })

    const publicTelemetry = await call(`/v1/laps/${lapPublished}/telemetry`, {}, ownerAccount.token)
    expect(publicTelemetry.status).toBe(200)
    const storedFixtureBytes = new Uint8Array(await publicTelemetry.arrayBuffer())
    expect(storedFixtureBytes.byteLength).toBe(storedTelemetryBytes)
    expect(storedFixtureBytes.subarray(0, 4)).toEqual(fixtureBytes.subarray(0, 4))

    for (const lapId of [lapPublished, lapTakenDown, lapOther]) {
      const telemetry = await adminGet(`/v1/admin/laps/${lapId}/telemetry`)
      expect(telemetry.status).toBe(200)
      expect(telemetry.headers.get('content-type')).toBe('application/octet-stream')
      expect(telemetry.headers.get('cache-control')).toBe('no-store')
      const bytes = new Uint8Array(await telemetry.arrayBuffer())
      expect(bytes).toEqual(storedFixtureBytes)
      expect(await sha256Hex(bytes)).toBe(detail.telemetry?.sha256)
    }

    const publishedTelemetry = await adminGet(`/v1/admin/laps/${lapPublished}/telemetry`)
    expect(publishedTelemetry.headers.get('etag')).toBe(`"${detail.telemetry?.sha256}"`)

    for (const lapId of [lapPublished, lapTakenDown]) {
      const clip = await adminGet(`/v1/admin/laps/${lapId}/clip`)
      expect(clip.status).toBe(200)
      expect(clip.headers.get('content-type')).toBe('video/mp4')
      expect(clip.headers.get('cache-control')).toBe('no-store')
      const bytes = new Uint8Array(await clip.arrayBuffer())
      expect(bytes).toEqual(fixtureClip)
    }
  })

  it('loads deleted tombstone detail with null bytes metadata and 404s missing bytes or laps', async () => {
    const deleted = await adminJson<{
      state: string
      deletedAt: string | null
      driverPsnId: string | null
      telemetry: unknown
      clip: unknown
      audit: Array<{ id: string }>
    }>(`/v1/admin/laps/${lapDeleted}`)
    expect(deleted).toMatchObject({
      state: 'deleted',
      deletedAt: expect.any(String),
      driverPsnId: null,
      telemetry: null,
      clip: null,
    })
    expect(deleted.deletedAt).not.toBeNull()
    expect(deleted.audit.map((entry) => entry.id)).toEqual(['audit-03'])

    for (const path of [
      `/v1/admin/laps/${lapDeleted}/telemetry`,
      `/v1/admin/laps/${lapDeleted}/clip`,
      `/v1/admin/laps/${lapOther}/clip`,
      '/v1/admin/laps/lap-missing',
      '/v1/admin/laps/lap-missing/telemetry',
      '/v1/admin/laps/lap-missing/clip',
      '/v1/admin/laps/bad..id',
    ]) {
      const response = await adminGet(path)
      expect(response.status).toBe(404)
      expect(((await response.json()) as { code: string }).code).toBe('not_found')
    }
  })

  it('searches accounts by email, PSN and id and paginates them', async () => {
    const byEmail = await adminJson<{ accounts: Array<{ id: string }> }>(
      '/v1/admin/accounts?q=OWNER%40EXAMPLE.COM',
    )
    expect(byEmail.accounts.map((account) => account.id)).toEqual([ownerAccount.id])

    const byPsn = await adminJson<{ accounts: Array<{ id: string }> }>(
      '/v1/admin/accounts?q=other_racer',
    )
    expect(byPsn.accounts.map((account) => account.id)).toEqual([otherAccount.id])

    const byId = await adminJson<{ accounts: Array<{ id: string }> }>(
      '/v1/admin/accounts?q=account-second-admin',
    )
    expect(byId.accounts.map((account) => account.id)).toEqual([secondAdminAccount.id])

    const percent = await adminJson<{ accounts: Array<{ id: string }> }>('/v1/admin/accounts?q=%25')
    expect(percent.accounts).toEqual([])

    const percentLiteral = await adminJson<{ accounts: Array<{ id: string }> }>(
      '/v1/admin/accounts?q=Owner%25Example.com',
    )
    expect(percentLiteral.accounts).toEqual([])

    const underscore = await adminJson<{ accounts: Array<{ id: string }> }>(
      '/v1/admin/accounts?q=Speedy_One',
    )
    expect(underscore.accounts.map((account) => account.id)).toEqual([ownerAccount.id])

    const underscoreWildcard = await adminJson<{ accounts: Array<{ id: string }> }>(
      '/v1/admin/accounts?q=SpeedyXOne',
    )
    expect(underscoreWildcard.accounts).toEqual([])

    const firstPage = await adminJson<{ accounts: Array<{ id: string }>; next: string | null }>(
      '/v1/admin/accounts?limit=2',
    )
    expect(firstPage.accounts.map((account) => account.id)).toEqual([
      secondAdminAccount.id,
      adminAccount.id,
    ])
    expect(firstPage.next).not.toBeNull()
    const secondPage = await adminJson<{ accounts: Array<{ id: string }>; next: string | null }>(
      `/v1/admin/accounts?limit=2&cursor=${encodeURIComponent(firstPage.next ?? '')}`,
    )
    expect(secondPage.accounts.map((account) => account.id)).toEqual([otherAccount.id, ownerAccount.id])
    expect(secondPage.next).toBeNull()
  })

  it('returns account detail with latest session, counts, suspension, laps and audit', async () => {
    const ownerDetail = await adminJson<{
      id: string
      email: string | null
      psn: string | null
      isAdmin: boolean
      suspended: boolean
      createdAt: string
      lastLoginAt: string | null
      uploads: number
      fetches: number
      suspension: unknown
      laps: Array<{ id: string; createdAt: string; ownerEmail: string | null }>
      audit: Array<{ id: string }>
    }>(`/v1/admin/accounts/${ownerAccount.id}`)

    expect(ownerDetail).toMatchObject({
      id: ownerAccount.id,
      email: 'Owner@Example.com',
      psn: 'Speedy_One',
      isAdmin: false,
      suspended: false,
      createdAt: '2026-12-01T00:00:00.000Z',
      lastLoginAt: '2026-12-20T10:00:00.000Z',
      uploads: 4,
      fetches: 1,
      suspension: null,
    })
    expect(sortedLapIds(ownerDetail.laps)).toEqual(
      sortedLapIds([
        { id: lapPublished, createdAt: '2026-12-11T00:00:00.000Z' },
        { id: lapTakenDown, createdAt: '2026-12-12T00:00:00.000Z' },
        { id: lapDeleted, createdAt: '2026-12-13T00:00:00.000Z' },
        { id: lapFlagged, createdAt: '2026-12-15T00:00:00.000Z' },
        { id: lapDraft, createdAt: '2026-12-15T00:00:00.000Z' },
      ]),
    )
    expect(ownerDetail.laps.map((lap) => lap.id).sort()).toEqual(
      [lapPublished, lapTakenDown, lapDeleted, lapFlagged, lapDraft].sort(),
    )
    expect(ownerDetail.laps.every((lap) => lap.ownerEmail === 'Owner@Example.com')).toBe(true)
    expect(ownerDetail.audit.map((entry) => entry.id)).toEqual([
      'audit-10',
      'audit-09',
      'audit-07',
      'audit-04',
      'audit-03',
      'audit-02',
      'audit-01',
    ])

    const otherDetail = await adminJson<{
      id: string
      suspended: boolean
      lastLoginAt: string | null
      uploads: number
      fetches: number
      suspension: {
        reason: string
        suspendedAt: string
        suspendedById: string | null
        suspendedByEmail: string | null
      } | null
      laps: Array<{ id: string }>
      audit: Array<{ id: string; type: string; detail: unknown }>
    }>(`/v1/admin/accounts/${otherAccount.id}`)

    expect(otherDetail).toMatchObject({
      id: otherAccount.id,
      suspended: true,
      lastLoginAt: '2026-12-02T00:00:00.000Z',
      uploads: 1,
      fetches: 2,
      suspension: {
        reason: 'pace cheating',
        suspendedAt: '2026-12-10T00:00:00.000Z',
        suspendedById: adminAccount.id,
        suspendedByEmail: adminAccount.email,
      },
    })
    expect(otherDetail.laps.map((lap) => lap.id)).toEqual([lapOther])
    expect(otherDetail.audit.map((entry) => entry.id)).toEqual(['audit-12', 'audit-06', 'audit-05'])
    expect(otherDetail.audit[1]).toMatchObject({
      type: 'suspended',
      detail: { reason: 'pace cheating' },
    })

    const missing = await adminGet('/v1/admin/accounts/account-missing')
    expect(missing.status).toBe(404)
    expect(((await missing.json()) as { code: string }).code).toBe('not_found')
  })

  it('lists admins with grant metadata and suspended flags', async () => {
    const body = await adminJson<{
      admins: Array<{
        accountId: string
        email: string | null
        grantedAt: string
        grantedById: string | null
        grantedByEmail: string | null
        suspended: boolean
      }>
    }>('/v1/admin/admins')

    expect(body.admins).toEqual([
      {
        accountId: secondAdminAccount.id,
        email: 'second-admin@example.com',
        grantedAt: '2026-12-06T00:00:00.000Z',
        grantedById: adminAccount.id,
        grantedByEmail: 'admin-read@example.com',
        suspended: true,
      },
      {
        accountId: adminAccount.id,
        email: 'admin-read@example.com',
        grantedAt: '2026-12-05T00:00:00.000Z',
        grantedById: null,
        grantedByEmail: null,
        suspended: false,
      },
    ])
  })

  it('filters and paginates the audit log and parses detail defensively', async () => {
    const all = await adminJson<{ entries: Array<{ id: string; actorEmail: string | null; accountEmail: string | null }>; next: string | null }>(
      '/v1/admin/audit?limit=50',
    )
    expect(all.entries.map((entry) => entry.id)).toEqual(sortedAuditFor().map((entry) => entry.id))
    expect(all.next).toBeNull()
    expect(all.entries.find((entry) => entry.id === 'audit-10')).toMatchObject({
      actorEmail: 'admin-read@example.com',
      accountEmail: 'Owner@Example.com',
    })
    expect(all.entries.find((entry) => entry.id === 'audit-06')).toMatchObject({
      actorEmail: 'admin-read@example.com',
      accountEmail: 'Other@Example.com',
    })

    const byType = await adminJson<{ entries: Array<{ id: string }> }>(
      '/v1/admin/audit?type=published',
    )
    expect(byType.entries.map((entry) => entry.id)).toEqual(['audit-05', 'audit-01'])

    const byActor = await adminJson<{ entries: Array<{ id: string }> }>(
      `/v1/admin/audit?actor=${adminAccount.id}`,
    )
    expect(byActor.entries.map((entry) => entry.id)).toEqual([
      'audit-11',
      'audit-10',
      'audit-09',
      'audit-08',
      'audit-07',
      'audit-06',
      'audit-02',
    ])

    const byAccount = await adminJson<{ entries: Array<{ id: string }> }>(
      `/v1/admin/audit?account=${otherAccount.id}`,
    )
    expect(byAccount.entries.map((entry) => entry.id)).toEqual(['audit-12', 'audit-06', 'audit-05'])

    const byLap = await adminJson<{ entries: Array<{ id: string }> }>(
      `/v1/admin/audit?lap=${lapTakenDown}`,
    )
    expect(byLap.entries.map((entry) => entry.id)).toEqual(['audit-10', 'audit-02'])

    const seen: string[] = []
    let cursor: string | null = null
    let pages = 0
    do {
      const path: string = `/v1/admin/audit?limit=5${cursor === null ? '' : `&cursor=${encodeURIComponent(cursor)}`}`
      const page: { entries: Array<{ id: string }>; next: string | null } =
        await adminJson<{ entries: Array<{ id: string }>; next: string | null }>(path)
      expect(page.entries.length).toBeLessThanOrEqual(5)
      seen.push(...page.entries.map((entry: { id: string }) => entry.id))
      cursor = page.next
      pages += 1
    } while (cursor !== null && pages < 10)
    expect(pages).toBe(3)
    expect(seen).toEqual(sortedAuditFor().map((entry) => entry.id))

    await bindings.DB.batch([
      bindings.DB.prepare(
        `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'audit-corrupt',
        lapPublished,
        ownerAccount.id,
        null,
        'reported',
        '{not-json',
        '2026-12-21T00:00:00.000Z',
      ),
      bindings.DB.prepare(
        `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'audit-extra',
        lapPublished,
        ownerAccount.id,
        null,
        'reported',
        '{"reason":"kept","note":"noted","email":"leak@example.com","psn":"Leak_PSN"}',
        '2026-12-20T23:59:00.000Z',
      ),
    ])

    try {
      const detailResponse = await adminGet(`/v1/admin/audit?lap=${lapPublished}`)
      expect(detailResponse.status).toBe(200)
      const raw = await detailResponse.text()
      expect(raw).not.toContain('leak@example.com')
      expect(raw).not.toContain('Leak_PSN')
      const detailBody = JSON.parse(raw) as {
        entries: Array<{ id: string; detail: unknown }>
      }
      expect(detailBody.entries.map((entry) => entry.id)).toEqual([
        'audit-corrupt',
        'audit-extra',
        'audit-01',
      ])
      expect(detailBody.entries[0]?.detail).toBeNull()
      expect(detailBody.entries[1]?.detail).toEqual({ reason: 'kept', note: 'noted' })
    } finally {
      await bindings.DB.batch([
        bindings.DB.prepare('delete from audit_log where id = ?').bind('audit-corrupt'),
        bindings.DB.prepare('delete from audit_log where id = ?').bind('audit-extra'),
      ])
    }
  })

  it('keeps audit rows with null emails after account erasure', async () => {
    const erased = await seedAccount({
      id: 'account-erased-read',
      email: 'erased-read@example.com',
      psn: 'Erased_PSN',
      createdAt: '2026-12-09T00:00:00.000Z',
      sessions: ['2026-12-09T00:00:00.000Z'],
    })

    await bindings.DB.batch([
      bindings.DB.prepare(
        `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'audit-erased-target',
        null,
        erased.id,
        adminAccount.id,
        'suspended',
        '{"reason":"no leaks"}',
        '2026-12-20T00:14:00.000Z',
      ),
      bindings.DB.prepare(
        `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'audit-erased-actor',
        lapPublished,
        ownerAccount.id,
        erased.id,
        'taken_down',
        '{"reason":"actor erased"}',
        '2026-12-20T00:13:00.000Z',
      ),
      bindings.DB.prepare('delete from user where id = ?').bind(erased.id),
    ])

    try {
      const targetResponse = await adminGet(`/v1/admin/audit?account=${erased.id}`)
      expect(targetResponse.status).toBe(200)
      const targetRaw = await targetResponse.text()
      expect(targetRaw).not.toContain('erased-read@example.com')
      expect(targetRaw).not.toContain('Erased_PSN')
      const targetBody = JSON.parse(targetRaw) as {
        entries: Array<{
          id: string
          accountId: string | null
          accountEmail: string | null
          actorEmail: string | null
          detail: unknown
        }>
      }
      expect(targetBody.entries).toEqual([
        {
          id: 'audit-erased-target',
          type: 'suspended',
          at: '2026-12-20T00:14:00.000Z',
          lapId: null,
          accountId: erased.id,
          actorAccountId: adminAccount.id,
          actorEmail: 'admin-read@example.com',
          accountEmail: null,
          detail: { reason: 'no leaks' },
        },
      ])

      const actorResponse = await adminGet(`/v1/admin/audit?actor=${erased.id}`)
      expect(actorResponse.status).toBe(200)
      const actorRaw = await actorResponse.text()
      expect(actorRaw).not.toContain('erased-read@example.com')
      expect(actorRaw).not.toContain('Erased_PSN')
      const actorBody = JSON.parse(actorRaw) as {
        entries: Array<{ id: string; actorAccountId: string | null; actorEmail: string | null }>
      }
      expect(actorBody.entries).toHaveLength(1)
      expect(actorBody.entries[0]).toMatchObject({
        id: 'audit-erased-actor',
        actorAccountId: erased.id,
        actorEmail: null,
        accountEmail: 'Owner@Example.com',
      })

      const lapResponse = await adminGet(`/v1/admin/laps/${lapPublished}`)
      expect(lapResponse.status).toBe(200)
      const lapRaw = await lapResponse.text()
      expect(lapRaw).not.toContain('erased-read@example.com')
      expect(lapRaw).not.toContain('Erased_PSN')
      const lapBody = JSON.parse(lapRaw) as {
        audit: Array<{ id: string; actorAccountId: string | null; actorEmail: string | null }>
      }
      const erasedActorEntry = lapBody.audit.find((entry) => entry.id === 'audit-erased-actor')
      expect(erasedActorEntry).toMatchObject({
        actorAccountId: erased.id,
        actorEmail: null,
      })

      const overviewResponse = await adminGet('/v1/admin/overview')
      expect(overviewResponse.status).toBe(200)
      const overviewRaw = await overviewResponse.text()
      expect(overviewRaw).not.toContain('erased-read@example.com')
      expect(overviewRaw).not.toContain('Erased_PSN')
      const overview = JSON.parse(overviewRaw) as {
        recentAudit: Array<{ id: string; accountEmail: string | null; actorEmail: string | null }>
      }
      expect(overview.recentAudit.find((entry) => entry.id === 'audit-erased-target')).toMatchObject({
        accountEmail: null,
      })
      expect(overview.recentAudit.find((entry) => entry.id === 'audit-erased-actor')).toMatchObject({
        actorEmail: null,
      })
    } finally {
      await bindings.DB.batch([
        bindings.DB.prepare('delete from audit_log where id = ?').bind('audit-erased-target'),
        bindings.DB.prepare('delete from audit_log where id = ?').bind('audit-erased-actor'),
        bindings.DB.prepare('delete from account_profile where user_id = ?').bind(erased.id),
        bindings.DB.prepare('delete from session where userId = ?').bind(erased.id),
      ])
    }
  })
})
