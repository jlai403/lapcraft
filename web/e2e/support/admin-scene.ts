import type { AccountHandle, Fixtures } from './api'

export type AdminSceneOptions = {
  ownerSuspended?: boolean
  lapState?: 'published' | 'taken_down' | 'deleted'
}

export type AdminScene = {
  admin: AccountHandle
  owner: AccountHandle
  other: AccountHandle
  third: AccountHandle
  second: AccountHandle
  secondAdmin: AccountHandle
  publishedLap: { id: string }
  flaggedLap: { id: string }
  takenDownLap: { id: string }
}

export async function seedAdminScene(
  fixtures: Fixtures,
  options: AdminSceneOptions = {},
): Promise<AdminScene> {
  const lapState = options.lapState ?? 'published'
  const deleted = lapState === 'deleted'
  const ownerSuspended = options.ownerSuspended !== false

  const accounts = [
    fixtures
      .account()
      .id('acct-1')
      .email('admin@example.com')
      .admin()
      .adminGrantedAt('2026-12-01T08:00:00.000Z')
      .createdAt('2026-12-01T00:00:00.000Z'),
    fixtures
      .account()
      .id('acct-second')
      .email('second@example.com')
      .psn('Second_Racer')
      .admin()
      .createdAt('2026-12-05T10:00:00.000Z'),
    fixtures
      .account()
      .id('acct-second-admin')
      .email('second-admin@example.com')
      .admin()
      .adminGrantedBy('acct-1')
      .adminGrantedAt('2026-12-10T08:30:00.000Z')
      .suspended({ reason: 'Policy', at: '2026-12-15T00:00:00.000Z', by: 'acct-1' })
      .createdAt('2026-12-05T10:00:00.000Z'),
    fixtures
      .account()
      .id('acct-owner')
      .email('owner@example.com')
      .psn('Speedy_One')
      .createdAt('2026-12-01T09:00:00.000Z')
      .lastLoginAt('2026-12-19T12:15:00.000Z')
      .suspended(
        ownerSuspended
          ? { reason: 'payment fraud', at: '2026-12-20T12:00:00.000Z', by: 'acct-1' }
          : false,
      ),
    fixtures
      .account()
      .id('acct-other')
      .email('other@example.com')
      .psn('Other_Driver')
      .createdAt('2026-12-02T00:00:00.000Z'),
    fixtures
      .account()
      .id('acct-third')
      .email('third@example.com')
      .psn('Third_Driver')
      .createdAt('2026-12-03T00:00:00.000Z'),
  ]

  const publishedLap = fixtures
    .lap()
    .id('lap-1')
    .owner('acct-owner')
    .state(lapState)
    .checked('ok')
    .time(134567)
    .track('Suzuka Circuit', 'suzuka')
    .car('Dallara SF23', 3529)
    .driver(deleted ? null : 'Grid_Racer', 'GB')
    .setup('RS', 0, 0)
    .capturedAt('2026-12-11T20:00:00.000Z')
    .createdAt('2026-12-11T00:00:00.000Z')
    .publishedAt(deleted ? null : '2026-12-20T00:00:00.000Z')
    .updatedAt('2026-12-20T00:00:00.000Z')
  if (deleted) {
    publishedLap.deletedAt('2026-12-21T00:00:00.000Z')
  } else {
    publishedLap.telemetry(4096, 8074).clip(2048)
  }

  const laps = [
    publishedLap,
    fixtures
      .lap()
      .id('lap-flagged')
      .owner('acct-other')
      .state('stored')
      .flagged('timer_mismatch', 'The lap timer ends 120 ms away from the reported time.')
      .time(143210)
      .track('Spa-Francorchamps', 'spa')
      .car('McLaren F1 GTR', 3529)
      .driver('Other_Driver', 'FR')
      .setup('RM', 1, 2)
      .telemetry(4096, 8593)
      .capturedAt('2026-12-12T20:00:00.000Z')
      .createdAt('2026-12-12T00:00:00.000Z')
      .updatedAt('2026-12-12T00:00:00.000Z'),
    fixtures
      .lap()
      .id('lap-2')
      .owner('acct-third')
      .state('taken_down')
      .checked('ok')
      .time(98001)
      .track('Autodromo Nazionale Monza', 'monza')
      .car('Ferrari 458')
      .driver('Third_Driver', 'IT')
      .setup('RS', 0, 0)
      .telemetry(4096)
      .clip(2048)
      .capturedAt('2026-12-10T20:00:00.000Z')
      .createdAt('2026-12-10T00:00:00.000Z')
      .publishedAt('2026-12-19T00:00:00.000Z')
      .updatedAt('2026-12-19T00:00:00.000Z'),
  ]

  const audits = [
    fixtures
      .auditEntry()
      .id('audit-lap-0')
      .type('published')
      .at('2026-12-20T00:01:00.000Z')
      .lap('lap-1')
      .account('acct-owner')
      .actor('acct-owner'),
    fixtures
      .auditEntry()
      .id('audit-1')
      .type('taken_down')
      .at('2026-12-20T10:00:00.000Z')
      .lap('lap-1')
      .account('acct-owner')
      .actor('acct-1')
      .detail({ reason: 'spam', note: 'seen on board' }),
    fixtures
      .auditEntry()
      .id('audit-2')
      .type('suspended')
      .at('2026-12-19T09:00:00.000Z')
      .account('acct-other')
      .detail({ note: 'appeal pending' }),
    fixtures
      .auditEntry()
      .id('audit-3')
      .type('admin_revoked')
      .at('2026-12-19T08:00:00.000Z')
      .account('acct-plain')
      .actor('acct-actor')
      .detail({ note: 'removed by operator' }),
    fixtures
      .auditEntry()
      .id('audit-4')
      .type('published')
      .at('2026-12-18T07:00:00.000Z')
      .lap('lap-2')
      .account('acct-owner'),
  ]
  if (ownerSuspended) {
    audits.push(
      fixtures
        .auditEntry()
        .id('audit-owner-suspension')
        .type('suspended')
        .at('2026-12-20T12:00:00.000Z')
        .account('acct-owner')
        .actor('acct-1')
        .detail({ reason: 'payment fraud' }),
    )
  }

  const seeded = await fixtures.seed({
    accounts,
    laps,
    audits,
    fetches: [{ account: 'acct-owner', lap: 'lap-flagged', at: '2026-12-19T13:00:00.000Z' }],
  })
  const [admin, second, secondAdmin, owner, other, third] = seeded.accounts as [
    AccountHandle,
    AccountHandle,
    AccountHandle,
    AccountHandle,
    AccountHandle,
    AccountHandle,
  ]
  const [seededPublished, seededFlagged, seededTakenDown] = seeded.laps as [
    { id: string },
    { id: string },
    { id: string },
  ]
  return {
    admin,
    second,
    secondAdmin,
    owner,
    other,
    third,
    publishedLap: seededPublished,
    flaggedLap: seededFlagged,
    takenDownLap: seededTakenDown,
  }
}
