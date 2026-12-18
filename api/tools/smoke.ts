import { readFileSync } from 'node:fs'

declare const prompt: (message?: string) => string | null

const base = process.env.API_URL ?? 'http://localhost:8787'
const email = process.env.EMAIL ?? prompt('Email: ') ?? ''
let otp = process.env.OTP ?? ''

const START_TICK = 92_341_166_266_699
const END_TICK = 92_437_097_348_309
const LAP_TIME = 95_842

const bytes = new Uint8Array(readFileSync('test/fixtures/suzuka.gt7lap'))

function fail(step: string, status: number, body: string): never {
  console.error(`\n${step} failed: ${status}\n${body}`)
  process.exit(1)
}

async function request(path: string, init: RequestInit = {}, token?: string): Promise<Response> {
  const headers = new Headers(init.headers)
  if (token !== undefined) headers.set('Authorization', `Bearer ${token}`)
  return fetch(base + path, { ...init, headers })
}

async function expectOk(step: string, response: Response): Promise<Response> {
  if (!response.ok) fail(step, response.status, await response.text())
  return response
}

const health = await fetch(`${base}/v1/health`).catch(() => null)
if (health === null || !health.ok) {
  console.error(`No API at ${base}. Start it with:`)
  console.error('  cd api && bun run env:check && bun run db:migrate && bun run dev')
  process.exit(1)
}

if (otp === '') {
  const sent = await request('/api/auth/email-otp/send-verification-otp', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ email, type: 'sign-in' }),
  })
  await expectOk('send code', sent)
  console.log(`Code sent to ${email}. The dev server prints it as [otp], or check your inbox.`)
  otp = prompt('Code: ') ?? ''
}

const signedIn = await request('/api/auth/sign-in/email-otp', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ email, otp }),
})
await expectOk('sign in', signedIn)
const token = signedIn.headers.get('set-auth-token')
if (token === null) fail('sign in', signedIn.status, 'no set-auth-token header')
console.log('Signed in.')

const id = `lap-${crypto.randomUUID()}`
const created = await request(
  '/v1/laps',
  {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      id,
      capturedAt: new Date().toISOString(),
      lapTimeMs: LAP_TIME,
      sampleRateHz: 60,
      trackId: '6e378b',
      trackLabel: 'Suzuka Circuit',
      carCode: 3529,
      carName: 'Dallara SF23 Super Formula / Toyota 23',
      driverPsnId: 'smoke_driver',
      tyre: 'RS',
      tcs: 0,
      brakeBalance: 0,
      event: null,
    }),
  },
  token,
)
await expectOk('create draft', created)
console.log(`Draft ${id}.`)

const uploaded = await request(
  `/v1/laps/${id}/telemetry?startTickNanos=${START_TICK}&endTickNanos=${END_TICK}`,
  { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: bytes },
  token,
)
const upload = (await (await expectOk('upload telemetry', uploaded)).json()) as {
  check: { status: string; reason?: string }
  spanMs: number
  sampleCount: number
}
console.log(`Uploaded ${upload.sampleCount} samples over ${upload.spanMs} ms. Check: ${upload.check.status}.`)

const publishedResponse = await request(
  `/v1/laps/${id}/publish`,
  { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ visibility: 'listed' }) },
  token,
)
const published = (await (await expectOk('publish', publishedResponse)).json()) as {
  visibility: string
  telemetry: { sha256: string; bytes: number }
}
console.log(`Published ${published.visibility}, ${published.telemetry.bytes} bytes, sha ${published.telemetry.sha256}.`)

const fetched = await expectOk('fetch metadata', await request(`/v1/laps/${id}`, {}, token))
const lap = (await fetched.json()) as { driverPsnId: string; check: { status: string } }
console.log(`Fetched metadata: driver ${lap.driverPsnId}, check ${lap.check.status}.`)

const telemetry = await expectOk('fetch telemetry', await request(`/v1/laps/${id}/telemetry`, {}, token))
const returned = new Uint8Array(await telemetry.arrayBuffer())
if (telemetry.headers.get('ETag') !== `"${published.telemetry.sha256}"`) {
  fail('fetch telemetry', telemetry.status, 'ETag does not match the published sha256')
}
if (returned.byteLength !== published.telemetry.bytes) {
  fail('fetch telemetry', telemetry.status, 'byte length does not match the published size')
}
console.log(`Fetched telemetry: ${returned.byteLength} bytes, ETag matches.`)

if (process.env.DELETE === '1') {
  await expectOk('delete', await request(`/v1/laps/${id}`, { method: 'DELETE' }, token))
  console.log('Deleted the lap.')
}

console.log(`\nLap id: ${id}`)
console.log(`Try: curl -H "Authorization: Bearer $TOKEN" ${base}/v1/laps/${id}`)
