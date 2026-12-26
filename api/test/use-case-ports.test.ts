import { describe, expect, it } from 'vitest'
import { getAccountProfile } from '../src/application/account'
import { browseCommunity } from '../src/application/browse-community'
import { beginClipUpload, openClip } from '../src/application/clip'
import { createLap } from '../src/application/create-lap'
import { getLapTelemetry } from '../src/application/get-lap'
import { listOwnLaps } from '../src/application/own-laps'
import { publishLap } from '../src/application/publish-lap'
import { storeTelemetry } from '../src/application/store-telemetry'
import { unpublishLap } from '../src/application/unpublish-lap'
import type { RequestServices } from '../src/application/ports'
import { DEFAULT_POLICY } from '../src/config/limits'
import type { Lap } from '../src/domain/community/lap'
import type { AccountId } from '../src/domain/core/account'

const accountId = 'account-1' as AccountId
const clock = { nowMs: () => 0 }

const telemetry = {
  key: 'accounts/account-1/laps/lap-1/telemetry.gt7lap',
  sha256: 'abc',
  bytes: 2,
  sampleCount: 2,
  spanMs: 90_000,
  rateHz: 60,
}

function fakeLap(overrides: Partial<Lap> = {}): Lap {
  return {
    id: 'lap-1',
    ownerId: accountId,
    state: 'draft',
    check: { status: 'pending' },
    lapTimeMs: 90_000,
    spanMs: 90_000,
    sampleRateHz: 60,
    track: { id: 'suzuka', label: 'Suzuka' },
    carCode: 1,
    carName: 'Car',
    driver: { psn: 'Driver', key: 'driver' },
    driverCountry: 'CA',
    capturedAt: '2026-12-17T00:00:00.000Z',
    tyre: null,
    tcs: null,
    brakeBalance: null,
    event: null,
    telemetry: null,
    clip: null,
    createdAt: '2026-12-17T00:00:00.000Z',
    publishedAt: null,
    deletedAt: null,
    updatedAt: '2026-12-17T00:00:00.000Z',
    ...overrides,
  }
}

function fakeLapRepository(
  overrides: Partial<RequestServices['lapRepository']> = {},
): RequestServices['lapRepository'] {
  return {
    findById: async () => null,
    insert: async () => false,
    update: async () => false,
    sumClipBytes: async () => 0,
    ...overrides,
  }
}

function fakeObjectStore(
  overrides: Partial<RequestServices['objectStore']> = {},
): RequestServices['objectStore'] {
  return {
    put: async () => ({ sha256: 'put', bytes: 0 }),
    get: async () => null,
    delete: async () => {},
    ...overrides,
  }
}

function fakeClipStore(
  overrides: Partial<RequestServices['clipStore']> = {},
): RequestServices['clipStore'] {
  const upload = {
    uploadId: 'upload-1',
    putPart: async (partNumber: number) => ({ partNumber, etag: 'etag' }),
    complete: async () => ({ bytes: 0 }),
    abort: async () => {},
  }
  return {
    begin: async () => upload,
    resume: async () => upload,
    head: async () => null,
    stream: async () => null,
    delete: async () => {},
    ...overrides,
  }
}

function fakeAdminRepository(
  overrides: Partial<RequestServices['adminRepository']> = {},
): RequestServices['adminRepository'] {
  return {
    isAdmin: async () => false,
    isSuspended: async () => false,
    suspension: async () => null,
    findAccountByEmail: async () => null,
    accountExists: async () => false,
    activeAdminCount: async () => 0,
    grantAdmin: async () => false,
    revokeAdmin: async () => 'not_admin',
    suspend: async () => 'missing',
    unsuspend: async () => 'missing',
    revokeSessions: async () => {},
    ...overrides,
  }
}

const auditLog: RequestServices['auditLog'] = { append: async () => {} }
const idGenerator: RequestServices['idGenerator'] = { newId: () => 'generated-id' }

describe('use case ports', () => {
  it('accepts only the account ports', async () => {
    const services: Pick<RequestServices, 'accountRepository' | 'clock'> = {
      accountRepository: {
        profile: async () => ({ psn: 'Driver' }),
        saveProfile: async () => {},
        settings: async () => ({}),
        saveSettings: async () => {},
      },
      clock,
    }

    await expect(getAccountProfile(services, accountId)).resolves.toEqual({ psn: 'Driver' })
  })

  it('accepts only the board ports', async () => {
    const services: Pick<RequestServices, 'communityQuery'> = {
      communityQuery: {
        browse: async () => ({ rows: [], next: null }),
        ownPublished: async () => ({ rows: [], next: null }),
      },
    }

    await expect(
      browseCommunity(services, {
        accountId,
        q: '',
        kind: null,
        trackId: null,
        carName: null,
        sort: 'fastest',
        after: null,
      }),
    ).resolves.toEqual({ rows: [], next: null })
  })

  it('accepts only the own laps ports', async () => {
    const services: Pick<RequestServices, 'communityQuery'> = {
      communityQuery: {
        browse: async () => ({ rows: [], next: null }),
        ownPublished: async () => ({ rows: [], next: null }),
      },
    }

    await expect(listOwnLaps(services, { accountId, after: null })).resolves.toEqual({
      rows: [],
      next: null,
    })
  })

  it('accepts only the create lap ports', async () => {
    const services: Pick<RequestServices, 'lapRepository' | 'policy' | 'clock'> = {
      lapRepository: fakeLapRepository({ insert: async () => true }),
      policy: DEFAULT_POLICY,
      clock,
    }

    await expect(
      createLap(services, {
        accountId,
        draft: {
          id: 'lap-1',
          capturedAt: '2026-12-17T00:00:00.000Z',
          lapTimeMs: 90_000,
          sampleRateHz: 60,
          trackId: 'suzuka',
          trackLabel: 'Suzuka',
          carCode: 1,
          carName: 'Car',
          driverPsnId: 'Driver',
          tyre: null,
          tcs: null,
          brakeBalance: null,
          event: null,
        },
      }),
    ).resolves.toEqual({ ok: true, value: { id: 'lap-1' } })
  })

  it('accepts only the lap read ports', async () => {
    const services: Pick<RequestServices, 'lapRepository' | 'objectStore' | 'adminRepository'> = {
      lapRepository: fakeLapRepository({
        findById: async () => fakeLap({ state: 'published', check: { status: 'ok' }, telemetry }),
      }),
      objectStore: fakeObjectStore({
        get: async () => ({ bytes: new Uint8Array([1, 2]), sha256: 'abc' }),
      }),
      adminRepository: fakeAdminRepository(),
    }

    await expect(getLapTelemetry(services, { viewerId: accountId, lapId: 'lap-1' })).resolves.toEqual({
      ok: true,
      value: { bytes: new Uint8Array([1, 2]), sha256: 'abc', key: telemetry.key },
    })
  })

  it('accepts only the clip ports', async () => {
    const services: Pick<RequestServices, 'lapRepository' | 'clipStore' | 'policy' | 'clock'> = {
      lapRepository: fakeLapRepository({
        findById: async () => fakeLap({ state: 'published', check: { status: 'ok' } }),
      }),
      clipStore: fakeClipStore(),
      policy: DEFAULT_POLICY,
      clock,
    }

    await expect(
      beginClipUpload(services, { accountId, lapId: 'lap-1', bytes: 1024 }),
    ).resolves.toEqual({
      ok: true,
      value: {
        uploadId: 'upload-1',
        partBytes: DEFAULT_POLICY.clipPartBytes,
        maxBytes: DEFAULT_POLICY.maxClipBytes,
      },
    })
  })

  it('accepts only the visible clip ports', async () => {
    const body = new ReadableStream()
    const services: Pick<RequestServices, 'lapRepository' | 'clipStore' | 'adminRepository'> = {
      lapRepository: fakeLapRepository({
        findById: async () =>
          fakeLap({
            state: 'published',
            check: { status: 'ok' },
            clip: { key: 'accounts/account-1/laps/lap-1/clip.mp4', bytes: 24 },
          }),
      }),
      clipStore: fakeClipStore({
        stream: async () => ({ body, bytes: 24 }),
      }),
      adminRepository: fakeAdminRepository(),
    }

    await expect(openClip(services, { viewerId: accountId, lapId: 'lap-1' })).resolves.toEqual({
      ok: true,
      value: { body, bytes: 24 },
    })
  })

  it('accepts only the publish ports', async () => {
    const services: Pick<RequestServices, 'lapRepository' | 'clock' | 'auditLog' | 'idGenerator'> = {
      lapRepository: fakeLapRepository({
        findById: async () => fakeLap({ state: 'stored', check: { status: 'ok' }, telemetry }),
        update: async () => true,
      }),
      clock,
      auditLog,
      idGenerator,
    }

    const result = await publishLap(services, { accountId, lapId: 'lap-1' })

    expect(result.ok).toBe(true)
    if (result.ok) {
      expect(result.value.state).toBe('published')
      expect(result.value.publishedAt).toBe('1970-01-01T00:00:00.000Z')
    }
  })

  it('accepts only the telemetry ports', async () => {
    const services: Pick<
      RequestServices,
      'lapRepository' | 'objectStore' | 'policy' | 'clock' | 'auditLog' | 'idGenerator'
    > = {
      lapRepository: fakeLapRepository(),
      objectStore: fakeObjectStore(),
      policy: DEFAULT_POLICY,
      clock,
      auditLog,
      idGenerator,
    }

    await expect(
      storeTelemetry(services, {
        accountId,
        lapId: 'missing',
        bytes: new Uint8Array([1]),
        startTickNanos: 0,
        endTickNanos: 0,
      }),
    ).resolves.toEqual({ ok: false, error: { code: 'not_found' } })
  })

  it('accepts only the unpublish ports', async () => {
    let deletedKey = ''
    const services: Pick<
      RequestServices,
      'lapRepository' | 'objectStore' | 'clipStore' | 'clock' | 'auditLog' | 'idGenerator'
    > = {
      lapRepository: fakeLapRepository({
        findById: async () => fakeLap({ state: 'published', check: { status: 'ok' }, telemetry }),
        update: async () => true,
      }),
      objectStore: fakeObjectStore({
        delete: async (key) => {
          deletedKey = key
        },
      }),
      clipStore: fakeClipStore(),
      clock,
      auditLog,
      idGenerator,
    }

    await expect(unpublishLap(services, { accountId, lapId: 'lap-1' })).resolves.toEqual({
      ok: true,
      value: null,
    })
    expect(deletedKey).toBe(telemetry.key)
  })
})
