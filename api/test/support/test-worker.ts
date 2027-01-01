import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'
import { conformanceCases } from '../conformance/cases'
import { startConformanceCase } from '../conformance/session'
import {
  createAccount,
  createAudit,
  createFetch,
  createLap,
  resetFixtures,
  type AccountInput,
  type AuditInput,
  type FetchInput,
  type FixtureBindings,
  type LapInput,
} from './fixtures'

const otps = new Map<string, string>()
let passkeysOverride: string | null = null

const app = createApp({
  sendOtp: async (message) => {
    otps.set(message.email.trim().toLowerCase(), message.otp)
  },
  rateLimit: false,
})

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' },
  })
}

async function bodyOf<T>(request: Request): Promise<T> {
  return (await request.json()) as T
}

async function control(request: Request, env: Env['Bindings'], url: URL): Promise<Response | null> {
  if (!url.pathname.startsWith('/__test/')) return null
  const bindings = env as unknown as FixtureBindings
  if (url.pathname === '/__test/health') return json({ ok: true })
  if (url.pathname === '/__test/reset' && request.method === 'POST') {
    await resetFixtures(bindings)
    otps.clear()
    passkeysOverride = null
    return json({ ok: true })
  }
  if (url.pathname === '/__test/config' && request.method === 'POST') {
    const config = await bodyOf<{ passkeys?: boolean }>(request)
    passkeysOverride = config.passkeys === undefined ? null : config.passkeys ? 'true' : 'false'
    return json({ ok: true })
  }
  if (url.pathname === '/__test/accounts' && request.method === 'POST') {
    return json(await createAccount(bindings, await bodyOf<AccountInput>(request)))
  }
  if (url.pathname === '/__test/seed' && request.method === 'POST') {
    const batch = await bodyOf<{
      accounts?: AccountInput[]
      laps?: LapInput[]
      audits?: AuditInput[]
      fetches?: FetchInput[]
    }>(request)
    const accounts = []
    for (const input of batch.accounts ?? []) accounts.push(await createAccount(bindings, input))
    const laps = []
    for (const input of batch.laps ?? []) laps.push(await createLap(bindings, input))
    const audits = []
    for (const input of batch.audits ?? []) audits.push(await createAudit(bindings, input))
    for (const input of batch.fetches ?? []) await createFetch(bindings, input)
    return json({ accounts, laps, audits })
  }
  if (url.pathname === '/__test/laps' && request.method === 'POST') {
    return json(await createLap(bindings, await bodyOf<LapInput>(request)))
  }
  if (url.pathname === '/__test/audits' && request.method === 'POST') {
    return json(await createAudit(bindings, await bodyOf<AuditInput>(request)))
  }
  if (url.pathname === '/__test/fetches' && request.method === 'POST') {
    await createFetch(bindings, await bodyOf<FetchInput>(request))
    return json({ ok: true })
  }
  if (url.pathname === '/__test/otp' && request.method === 'GET') {
    const email = (url.searchParams.get('email') ?? '').trim().toLowerCase()
    return json({ otp: otps.get(email) ?? null })
  }
  if (url.pathname === '/__test/conformance' && request.method === 'GET') {
    return json({ cases: conformanceCases })
  }
  if (url.pathname === '/__test/conformance/start' && request.method === 'POST') {
    const { id } = await bodyOf<{ id?: unknown }>(request)
    if (typeof id !== 'string' || !conformanceCases.some((entry) => entry.id === id)) {
      return json({ code: 'not_found' }, 404)
    }
    return json(await startConformanceCase(bindings, id))
  }
  return json({ code: 'not_found' }, 404)
}

export default {
  async fetch(request: Request, env: Env['Bindings']): Promise<Response> {
    const url = new URL(request.url)
    const controlled = await control(request, env, url)
    if (controlled !== null) return controlled
    const effectiveEnv =
      passkeysOverride === null
        ? env
        : new Proxy(env, {
            get(target, property) {
              if (property === 'PASSKEYS_ENABLED') return passkeysOverride
              return Reflect.get(target, property)
            },
          })
    return app.fetch(request, effectiveEnv)
  },
}
