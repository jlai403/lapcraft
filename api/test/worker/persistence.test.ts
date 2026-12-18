import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, describe, expect, it } from 'vitest'
import { DEFAULT_POLICY } from '../../src/config/limits'
import type { Env } from '../../src/config/env'
import { accountId } from '../../src/domain/core/account'
import { draftLap, storeTelemetry } from '../../src/domain/community/lap'
import { toLap } from '../../src/persistence/d1/row'
import { d1LapRepository } from '../../src/persistence/d1/lap-repository'
import { r2ObjectStore } from '../../src/persistence/r2/object-store'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
}

const owner = accountId('user-persist')!
const now = '2026-12-12T00:00:00.000Z'

function lapInput(id: string) {
  return {
    id,
    capturedAt: '2026-12-11T20:00:00.000Z',
    lapTimeMs: 95_842,
    sampleRateHz: 60,
    trackId: '6e378b',
    trackLabel: 'Suzuka Circuit',
    carCode: 3529,
    carName: 'Dallara SF23',
    driverPsnId: 'Driver_One',
    tyre: 'RS',
    tcs: 2,
    brakeBalance: -1,
    event: null,
  }
}

describe('persistence', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    await bindings.DB.prepare(
      'insert or ignore into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 0, ?, ?)',
    )
      .bind(owner, 'Owner', 'persist@example.com', now, now)
      .run()
  })

  it('round-trips a lap through the row mapper', async () => {
    const laps = d1LapRepository(bindings.DB)
    const draft = draftLap(lapInput('lap-persist'), owner, now, DEFAULT_POLICY)
    if (!draft.ok) throw new Error(JSON.stringify(draft.error))

    expect(await laps.insert(draft.value)).toBe(true)
    expect(await laps.insert(draft.value)).toBe(false)

    const found = await laps.findById('lap-persist')
    expect(found).not.toBeNull()
    expect(found!.driver).toEqual({ psn: 'Driver_One', key: 'driver_one' })
    expect(found!.track).toEqual({ id: '6e378b', label: 'Suzuka Circuit' })
    expect(found!.tcs).toBe(2)
    expect(found!.brakeBalance).toBe(-1)
    expect(toLap(await rawRow('lap-persist'))).toEqual(found)
  })

  it('rejects an update based on a stale state', async () => {
    const laps = d1LapRepository(bindings.DB)
    const draft = draftLap(lapInput('lap-stale'), owner, now, DEFAULT_POLICY)
    if (!draft.ok) throw new Error(JSON.stringify(draft.error))
    await laps.insert(draft.value)

    const stored = storeTelemetry(
      draft.value,
      {
        key: 'accounts/user-persist/laps/lap-stale/telemetry.gt7lap',
        sha256: 'b'.repeat(64),
        bytes: 10,
        sampleCount: 100,
        spanMs: 95_931,
        rateHz: 60,
      },
      { status: 'ok' },
      now,
    )
    if (!stored.ok) throw new Error('expected stored')

    expect(await laps.update(stored.value, 'draft')).toBe(true)
    expect(await laps.update(stored.value, 'draft')).toBe(false)
  })

  it('stores bytes with the sha256 of what it wrote', async () => {
    const objects = r2ObjectStore(bindings.OBJECTS)
    const bytes = new Uint8Array([1, 2, 3, 4])

    const written = await objects.put('test/bytes', bytes)
    expect(written.bytes).toBe(4)
    expect(written.sha256).toHaveLength(64)

    const read = await objects.get('test/bytes')
    expect(read?.bytes).toEqual(bytes)
    expect(read?.sha256).toBe(written.sha256)

    await objects.delete('test/bytes')
    expect(await objects.get('test/bytes')).toBeNull()
  })

  async function rawRow(id: string) {
    const row = await bindings.DB.prepare('select * from laps where id = ?').bind(id).first()
    if (row === null) throw new Error('missing row')
    return row as never
  }
})
