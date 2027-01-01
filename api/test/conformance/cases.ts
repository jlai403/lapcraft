import type { ConformanceCase } from './types'

const boardLap = {
  id: 'lap-rival',
  lapTimeMs: 95_842,
  trackId: 'suzuka',
  trackLabel: 'Suzuka Circuit',
  carName: 'Dallara SF23',
  driverPsnId: 'Rival_One',
  driverCountry: 'JP',
  capturedAt: '2026-12-11T20:00:00.000Z',
  publishedAt: '2026-12-11T20:00:00.000Z',
  event: null,
  hasClip: true,
}

export const conformanceCases: readonly ConformanceCase[] = [
  {
    id: 'profile-settings-board-fetch-clip',
    actors: {
      owner: {
        id: 'acct-owner',
        email: 'owner@example.com',
        psn: 'Owner_One',
        sessionToken: 'token-owner',
      },
      rival: {
        id: 'acct-rival',
        email: 'rival@example.com',
        psn: 'Rival_One',
        sessionToken: 'token-rival',
      },
    },
    laps: {
      rivalLap: {
        id: 'lap-rival',
        owner: 'rival',
        state: 'published',
        checked: 'ok',
        lapTimeMs: 95_842,
        trackId: 'suzuka',
        trackLabel: 'Suzuka Circuit',
        carCode: 3529,
        carName: 'Dallara SF23',
        driverPsnId: 'Rival_One',
        driverCountry: 'JP',
        capturedAt: '2026-12-11T20:00:00.000Z',
        telemetry: { bytes: 'gt7lap-telemetry', sampleCount: 12 },
        clip: { bytes: 'replay-bytes' },
      },
    },
    steps: [
      {
        as: 'owner',
        call: 'me',
        expect: {
          ok: {
            id: 'acct-owner',
            email: 'owner@example.com',
            psn: 'Owner_One',
          },
        },
      },
      {
        as: 'owner',
        call: 'setPsn',
        args: { psn: 'Owner_New' },
        expect: {
          ok: {
            id: 'acct-owner',
            email: 'owner@example.com',
            psn: 'Owner_New',
          },
        },
      },
      {
        as: 'owner',
        call: 'putSettings',
        args: { settings: { imperial_units: 'true' } },
        expect: {
          ok: { imperial_units: 'true' },
        },
      },
      {
        as: 'owner',
        call: 'settings',
        expect: {
          ok: { imperial_units: 'true' },
        },
      },
      {
        as: 'owner',
        call: 'browse',
        args: { q: 'suzuka', sort: 'fastest' },
        expect: {
          ok: {
            laps: [boardLap],
            next: null,
          },
        },
      },
      {
        as: 'rival',
        call: 'ownLaps',
        expect: {
          ok: {
            laps: [boardLap],
            next: null,
          },
        },
      },
      {
        as: 'owner',
        call: 'fetch',
        args: { lap: 'rivalLap' },
        expect: {
          ok: {
            id: 'lap-rival',
            trackLabel: 'Suzuka Circuit',
            driverPsnId: 'Rival_One',
            origin: 'fetched',
            telemetry: 'gt7lap-telemetry',
          },
        },
      },
      {
        as: 'owner',
        call: 'downloadClip',
        args: { lap: 'rivalLap' },
        expect: { ok: 12 },
      },
      {
        as: 'owner',
        call: 'setPsn',
        args: { psn: 'ThisPsnNameIsWayTooLongForTheServer' },
        expect: { refused: { code: 'invalid_request' } },
      },
    ],
  },
  {
    id: 'email-code-sign-in',
    actors: {
      otp: {
        id: 'acct-otp',
        email: 'otp@example.com',
        psn: 'Otp_Driver',
      },
    },
    laps: {},
    steps: [
      {
        as: 'otp',
        call: 'emailCodeSignIn',
        args: { email: 'otp@example.com' },
        expect: { ok: true },
      },
      {
        as: 'otp',
        call: 'me',
        expect: {
          ok: {
            id: 'acct-otp',
            email: 'otp@example.com',
            psn: 'Otp_Driver',
          },
        },
      },
    ],
  },
]
