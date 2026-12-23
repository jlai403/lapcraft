import { applyD1Migrations, env } from 'cloudflare:test'
import { describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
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

describe('moderation migration', () => {
  it('copies legacy lap audit rows, maps actors and relisted, drops lap_audit and clears deleted clip metadata', async () => {
    const moderationIndex = bindings.TEST_MIGRATIONS.findIndex((migration) =>
      migration.name.includes('0005_moderation'),
    )
    expect(moderationIndex).toBeGreaterThan(0)

    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS.slice(0, moderationIndex))
    await bindings.DB.batch([
      bindings.DB.prepare(
        'insert into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 1, ?, ?)',
      ).bind('legacy-user', 'Legacy', 'legacy@example.com', '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z'),
      bindings.DB.prepare(
        `insert into laps (id, owner_id, state, lap_time_ms, span_ms, sample_rate_hz, track_id,
          track_label, car_code, car_name, captured_at, clip_key, clip_bytes, created_at, updated_at)
         values (?, ?, 'deleted', 90000, 90000, 60, 'suzuka', 'Suzuka Circuit', 1, 'Car', ?, ?, ?, ?, ?)`,
      ).bind(
        'legacy-deleted-lap',
        'legacy-user',
        '2026-12-11T00:00:00.000Z',
        'accounts/legacy-user/laps/legacy-deleted-lap/clip.mp4',
        24,
        '2026-12-11T00:00:00.000Z',
        '2026-12-11T00:00:00.000Z',
      ),
      bindings.DB.prepare(
        `insert into laps (id, owner_id, state, lap_time_ms, span_ms, sample_rate_hz, track_id,
          track_label, car_code, car_name, captured_at, clip_key, clip_bytes, created_at, updated_at)
         values (?, ?, 'published', 90000, 90000, 60, 'suzuka', 'Suzuka Circuit', 1, 'Car', ?, ?, ?, ?, ?)`,
      ).bind(
        'legacy-published-lap',
        'legacy-user',
        '2026-12-11T00:00:00.000Z',
        'accounts/legacy-user/laps/legacy-published-lap/clip.mp4',
        24,
        '2026-12-11T00:00:00.000Z',
        '2026-12-11T00:00:00.000Z',
      ),
      bindings.DB.prepare(
        `insert into lap_audit (id, lap_id, account_id, actor, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'legacy-owner',
        'legacy-deleted-lap',
        'legacy-user',
        'owner',
        'published',
        '{"note":"owner action"}',
        '2026-12-12T00:00:00.000Z',
      ),
      bindings.DB.prepare(
        `insert into lap_audit (id, lap_id, account_id, actor, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'legacy-system',
        'legacy-published-lap',
        null,
        'system',
        'flagged',
        '{"reason":"timer_mismatch"}',
        '2026-12-12T01:00:00.000Z',
      ),
      bindings.DB.prepare(
        `insert into lap_audit (id, lap_id, account_id, actor, type, detail, at)
         values (?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        'legacy-relisted',
        'legacy-published-lap',
        'legacy-user',
        'admin',
        'relisted',
        null,
        '2026-12-12T02:00:00.000Z',
      ),
    ])

    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS.slice(moderationIndex))

    const { results } = await bindings.DB.prepare(
      'select id, lap_id, account_id, actor_account_id, type, detail, at from audit_log order by id',
    ).all<AuditRow>()
    expect(results).toEqual([
      {
        id: 'legacy-owner',
        lap_id: 'legacy-deleted-lap',
        account_id: 'legacy-user',
        actor_account_id: 'legacy-user',
        type: 'published',
        detail: '{"note":"owner action"}',
        at: '2026-12-12T00:00:00.000Z',
      },
      {
        id: 'legacy-relisted',
        lap_id: 'legacy-published-lap',
        account_id: 'legacy-user',
        actor_account_id: null,
        type: 'restored',
        detail: null,
        at: '2026-12-12T02:00:00.000Z',
      },
      {
        id: 'legacy-system',
        lap_id: 'legacy-published-lap',
        account_id: null,
        actor_account_id: null,
        type: 'flagged',
        detail: '{"reason":"timer_mismatch"}',
        at: '2026-12-12T01:00:00.000Z',
      },
    ])

    const oldTable = await bindings.DB.prepare(
      "select name from sqlite_master where type = 'table' and name = 'lap_audit'",
    ).first()
    expect(oldTable).toBeNull()

    const { results: laps } = await bindings.DB.prepare(
      'select id, clip_key, clip_bytes from laps order by id',
    ).all<{ id: string; clip_key: string | null; clip_bytes: number | null }>()
    expect(laps).toEqual([
      { id: 'legacy-deleted-lap', clip_key: null, clip_bytes: null },
      {
        id: 'legacy-published-lap',
        clip_key: 'accounts/legacy-user/laps/legacy-published-lap/clip.mp4',
        clip_bytes: 24,
      },
    ])
  })
})
