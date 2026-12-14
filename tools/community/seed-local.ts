/**
 * Publishes the bundled seed laps into a local community, so the Community tab has
 * rows with replays to search, fetch and download.
 *
 * Local only. It writes two accounts and their sessions into local D1, because the
 * local API sends sign-in codes through Resend and nothing can read those. With a
 * session token in hand it drives the public API exactly as the app does: draft,
 * telemetry, publish, then the replay in parts.
 *
 * Usage: bun tools/community/seed-local.ts <seedDir> <apiBase> <d1Sqlite>
 */

import { Database } from 'bun:sqlite'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

type SeedLap = {
  dir: string
  id: string
  email: string
  driver: string
  country: string
}

const LAPS: SeedLap[] = [
  { dir: 'seed-suzuka-01', id: 'seed-community-01', email: 'seed.one@example.com', driver: 'seed_driver_one', country: 'GB' },
  { dir: 'seed-suzuka-02', id: 'seed-community-02', email: 'seed.two@example.com', driver: 'seed_driver_two', country: 'JP' },
]

const EVENT = {
  id: 'seed-time-trial-suzuka',
  kind: 'time-trial',
  label: 'Time Trial · Suzuka',
  startMs: null,
  endMs: null,
}

const [seedDir, apiBase, d1Path] = process.argv.slice(2)
if (seedDir === undefined || apiBase === undefined || d1Path === undefined) {
  console.error('usage: seed-local.ts <seedDir> <apiBase> <d1Sqlite>')
  process.exit(2)
}

const root = apiBase.replace(/\/$/, '')
const db = new Database(d1Path)

function randomId(): string {
  return crypto.randomUUID().replace(/-/g, '')
}

/** A local account and session, so the API sees a normal bearer token. */
function sessionFor(email: string): string {
  const now = new Date().toISOString()
  const expires = new Date(Date.now() + 30 * 24 * 60 * 60 * 1000).toISOString()
  const existing = db.query('select id from user where email = ?').get(email) as { id: string } | null
  const userId = existing?.id ?? randomId()

  if (existing === null) {
    db.run(
      'insert into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 1, ?, ?)',
      [userId, '', email, now, now],
    )
  }

  const token = randomId()
  db.run(
    'insert into session (id, expiresAt, token, createdAt, updatedAt, ipAddress, userAgent, userId) values (?, ?, ?, ?, ?, null, ?, ?)',
    [randomId(), expires, token, now, now, 'seed-local', userId],
  )
  return token
}

async function post(path: string, body: unknown, token: string): Promise<Response> {
  return fetch(root + path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
    body: JSON.stringify(body),
  })
}

async function putBinary(path: string, bytes: Uint8Array, token: string): Promise<Response> {
  return fetch(root + path, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/octet-stream', Authorization: `Bearer ${token}` },
    body: bytes,
  })
}

async function uploadClip(id: string, file: Uint8Array, token: string): Promise<number> {
  const started = await post(`/v1/laps/${id}/clip`, { bytes: file.byteLength }, token)
  if (!started.ok) throw new Error(`clip start failed: ${started.status} ${await started.text()}`)
  const ticket = (await started.json()) as { uploadId: string; partBytes: number }

  const parts: Array<{ partNumber: number; etag: string }> = []
  for (let index = 0, part = 1; index < file.byteLength; index += ticket.partBytes, part += 1) {
    const slice = file.subarray(index, Math.min(index + ticket.partBytes, file.byteLength))
    const response = await putBinary(
      `/v1/laps/${id}/clip/parts/${part}?uploadId=${encodeURIComponent(ticket.uploadId)}`,
      slice,
      token,
    )
    if (!response.ok) throw new Error(`clip part ${part} failed: ${response.status} ${await response.text()}`)
    const uploaded = (await response.json()) as { partNumber: number; etag: string }
    parts.push({ partNumber: uploaded.partNumber, etag: uploaded.etag })
  }

  const completed = await post(
    `/v1/laps/${id}/clip/complete`,
    { uploadId: ticket.uploadId, bytes: file.byteLength, parts },
    token,
  )
  if (!completed.ok) throw new Error(`clip complete failed: ${completed.status} ${await completed.text()}`)
  return ((await completed.json()) as { bytes: number }).bytes
}

async function publish(lap: SeedLap): Promise<void> {
  const token = sessionFor(lap.email)

  const existing = await fetch(`${root}/v1/laps/${lap.id}`, {
    headers: { Authorization: `Bearer ${token}` },
  })
  if (existing.ok) {
    console.log(`${lap.id} is already published, skipping`)
    return
  }

  const lapDir = join(seedDir, lap.dir)
  const record = JSON.parse(readFileSync(join(lapDir, 'lap.json'), 'utf8')) as Record<string, unknown>
  const telemetry = new Uint8Array(readFileSync(join(lapDir, 'lap.gt7lap')))
  const replay = new Uint8Array(readFileSync(join(lapDir, 'replay.mp4')))

  const drafted = await post(
    '/v1/laps',
    {
      id: lap.id,
      capturedAt: record.capturedAt,
      lapTimeMs: record.lapTimeMs,
      sampleRateHz: record.sampleRateHz ?? 60,
      trackId: record.trackId,
      trackLabel: record.trackLabel,
      carCode: record.carCode,
      carName: record.carName,
      driverPsnId: lap.driver,
      driverCountry: lap.country,
      tyre: null,
      tcs: null,
      brakeBalance: null,
      event: EVENT,
    },
    token,
  )
  if (drafted.status === 409) {
    console.log(`${lap.id} exists as a deleted lap; reset local D1 to reseed it`)
    return
  }
  if (!drafted.ok) throw new Error(`draft failed: ${drafted.status} ${await drafted.text()}`)

  const uploaded = await putBinary(
    `/v1/laps/${lap.id}/telemetry?startTickNanos=${record.startTickNanos}&endTickNanos=${record.endTickNanos}`,
    telemetry,
    token,
  )
  if (!uploaded.ok) throw new Error(`telemetry failed: ${uploaded.status} ${await uploaded.text()}`)

  const listed = await post(`/v1/laps/${lap.id}/publish`, { visibility: 'listed' }, token)
  if (!listed.ok) throw new Error(`publish failed: ${listed.status} ${await listed.text()}`)
  const published = (await listed.json()) as { visibility: string }

  const clipBytes = await uploadClip(lap.id, replay, token)
  console.log(
    `${lap.id} published ${published.visibility} for ${lap.email}: ${record.lapTimeMs} ms, ` +
      `replay ${(clipBytes / 1024 / 1024).toFixed(1)} MB`,
  )
}

for (const lap of LAPS) {
  await publish(lap)
}
db.close()
console.log('done. Sign in with any account and open the Community tab.')
