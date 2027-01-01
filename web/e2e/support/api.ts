import { spawn, type ChildProcess } from 'node:child_process'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'
import { test as base, expect, type Page, type Route } from '@playwright/test'

type AccountInput = {
  id?: string
  email: string
  name?: string
  psn?: string | null
  admin?: boolean
  adminGrantedAt?: string
  adminGrantedBy?: string | null
  suspended?: boolean | { reason?: string; at?: string; by?: string | null }
  createdAt?: string
  updatedAt?: string
  lastLoginAt?: string | null
  sessionToken?: string
  emailVerified?: boolean
}

export type AccountHandle = {
  id: string
  email: string
  psn: string | null
  token: string | null
}

type TelemetryInput = {
  bytes?: string
  byteLength?: number
  sampleCount?: number
  rateHz?: number
}

type ClipInput = {
  bytes?: string
  byteLength?: number
}

type EventInput = {
  id: string
  kind: 'daily' | 'time-trial' | 'championship'
  label: string
  startMs: number | null
  endMs: number | null
}

type LapInput = {
  id?: string
  ownerId: string
  state?: string
  checked?: 'ok' | 'flagged' | 'pending'
  checkReason?: string
  checkDetail?: string
  lapTimeMs?: number
  spanMs?: number
  sampleRateHz?: number
  trackId?: string
  trackLabel?: string
  carCode?: number
  carName?: string
  driverPsnId?: string | null
  driverCountry?: string | null
  capturedAt?: string
  tyre?: string | null
  tcs?: number | null
  brakeBalance?: number | null
  event?: EventInput | null
  telemetry?: TelemetryInput | null
  clip?: ClipInput | null
  createdAt?: string
  publishedAt?: string | null
  deletedAt?: string | null
  updatedAt?: string
}

type AuditInput = {
  id?: string
  type: string
  at?: string
  lapId?: string | null
  accountId?: string | null
  actorAccountId?: string | null
  detail?: { reason?: string; note?: string } | null
}

type FetchInput = {
  accountId: string
  lapId: string
  fetchedAt?: string
}

export type RecordedRequest = {
  method: string
  pathname: string
  search: string
  body: unknown
}

type FaultRule = {
  method?: string
  path: string | RegExp
  when?: (url: URL) => boolean
  status?: number
  body?: unknown
  headers?: Record<string, string>
  hold?: Promise<void>
}

type TestState = {
  requests: RecordedRequest[]
  faults: FaultRule[]
  apiUrl: string
}

const API_ORIGIN = (process.env.PUBLIC_API_URL ?? 'http://localhost:8787').replace(/\/+$/, '')
const API_ROUTE = /^https:\/\/(api|preview\.api)\.lapcraft\.jlai\.ca\/|^http:\/\/(localhost|127\.0\.0\.1):8787\//

async function startServer(): Promise<{ url: string; stop: () => Promise<void> }> {
  const serverPath = fileURLToPath(new URL('../../../api/tools/test-server.mjs', import.meta.url))
  const child: ChildProcess = spawn(process.env.LAPCRAFT_NODE ?? 'node', [serverPath], {
    stdio: ['pipe', 'pipe', 'pipe'],
  })
  let stderr = ''
  child.stderr?.on('data', (chunk: Buffer) => {
    stderr += chunk.toString()
  })
  const lines = createInterface({ input: child.stdout! })
  const url = await new Promise<string>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`test api did not start: ${stderr}`)), 90_000)
    lines.on('line', (line) => {
      if (!line.startsWith('READY ')) return
      clearTimeout(timer)
      resolve(line.slice('READY '.length).trim())
    })
    child.once('exit', (code) => {
      clearTimeout(timer)
      reject(new Error(`test api exited ${code}: ${stderr}`))
    })
  })
  return {
    url,
    async stop() {
      if (child.exitCode !== null) return
      child.kill('SIGTERM')
      await new Promise<void>((resolve) => {
        const timer = setTimeout(() => {
          child.kill('SIGKILL')
          resolve()
        }, 5_000)
        child.once('exit', () => {
          clearTimeout(timer)
          resolve()
        })
      })
    },
  }
}

async function postJson<T>(url: string, path: string, body: unknown): Promise<T> {
  const response = await fetch(new URL(path, url), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  const text = await response.text()
  if (!response.ok) throw new Error(`${path} failed: ${response.status} ${text}`)
  return JSON.parse(text) as T
}

async function getJson<T>(url: string, path: string): Promise<T> {
  const response = await fetch(new URL(path, url))
  const text = await response.text()
  if (!response.ok) throw new Error(`${path} failed: ${response.status} ${text}`)
  return JSON.parse(text) as T
}

export class AccountBuilder {
  private input: Partial<AccountInput> & { email?: string } = {}

  constructor(private readonly url: string) {}

  id(value: string): this {
    this.input.id = value
    return this
  }

  email(value: string): this {
    this.input.email = value
    return this
  }

  psn(value: string | null): this {
    this.input.psn = value
    return this
  }

  admin(value = true): this {
    this.input.admin = value
    return this
  }

  adminGrantedAt(value: string): this {
    this.input.adminGrantedAt = value
    return this
  }

  adminGrantedBy(value: string | null): this {
    this.input.adminGrantedBy = value
    return this
  }

  suspended(value: boolean | { reason?: string; at?: string; by?: string | null }): this {
    this.input.suspended = value
    return this
  }

  createdAt(value: string): this {
    this.input.createdAt = value
    return this
  }

  lastLoginAt(value: string | null): this {
    this.input.lastLoginAt = value
    return this
  }

  sessionToken(value: string): this {
    this.input.sessionToken = value
    return this
  }

  async create(): Promise<AccountHandle> {
    return postJson(this.url, '/__test/accounts', this.toInput())
  }

  toInput(): AccountInput {
    if (this.input.email === undefined) throw new Error('account builder needs an email')
    return this.input as AccountInput
  }
}

export class LapBuilder {
  private input: Partial<LapInput> & { ownerId?: string } = {}

  constructor(private readonly url: string) {}

  id(value: string): this {
    this.input.id = value
    return this
  }

  owner(account: AccountHandle | string): this {
    this.input.ownerId = typeof account === 'string' ? account : account.id
    return this
  }

  state(value: string): this {
    this.input.state = value
    return this
  }

  checked(value: 'ok' | 'flagged' | 'pending'): this {
    this.input.checked = value
    return this
  }

  flagged(reason: string, detail: string): this {
    this.input.checked = 'flagged'
    this.input.checkReason = reason
    this.input.checkDetail = detail
    return this
  }

  time(lapTimeMs: number): this {
    this.input.lapTimeMs = lapTimeMs
    return this
  }

  span(spanMs: number): this {
    this.input.spanMs = spanMs
    return this
  }

  setup(tyre: string | null, tcs: number | null, brakeBalance: number | null): this {
    this.input.tyre = tyre
    this.input.tcs = tcs
    this.input.brakeBalance = brakeBalance
    return this
  }

  track(label: string, id = 'suzuka'): this {
    this.input.trackLabel = label
    this.input.trackId = id
    return this
  }

  car(name: string, code = 3529): this {
    this.input.carName = name
    this.input.carCode = code
    return this
  }

  driver(psn: string | null, country: string | null = null): this {
    this.input.driverPsnId = psn
    this.input.driverCountry = country
    return this
  }

  telemetry(content: string | number, sampleCount = 8074): this {
    if (typeof content === 'number') {
      this.input.telemetry = { byteLength: content, sampleCount }
    } else {
      this.input.telemetry = { bytes: content, sampleCount }
    }
    return this
  }

  clip(content: string | number): this {
    if (typeof content === 'number') {
      this.input.clip = { byteLength: content }
    } else {
      this.input.clip = { bytes: content }
    }
    return this
  }

  capturedAt(value: string): this {
    this.input.capturedAt = value
    return this
  }

  createdAt(value: string): this {
    this.input.createdAt = value
    return this
  }

  publishedAt(value: string | null): this {
    this.input.publishedAt = value
    return this
  }

  updatedAt(value: string): this {
    this.input.updatedAt = value
    return this
  }

  deletedAt(value: string | null): this {
    this.input.deletedAt = value
    return this
  }

  event(event: EventInput | null): this {
    this.input.event = event
    return this
  }

  async create(): Promise<{ id: string; ownerId: string; state: string }> {
    return postJson(this.url, '/__test/laps', this.toInput())
  }

  toInput(): LapInput {
    if (this.input.ownerId === undefined) throw new Error('lap builder needs an owner')
    return this.input as LapInput
  }
}

export class AuditBuilder {
  private input: Partial<AuditInput> = {}

  constructor(private readonly url: string) {}

  id(value: string): this {
    this.input.id = value
    return this
  }

  type(value: string): this {
    this.input.type = value
    return this
  }

  at(value: string): this {
    this.input.at = value
    return this
  }

  lap(id: string | null): this {
    this.input.lapId = id
    return this
  }

  account(id: string | null): this {
    this.input.accountId = id
    return this
  }

  actor(id: string | null): this {
    this.input.actorAccountId = id
    return this
  }

  detail(detail: { reason?: string; note?: string } | null): this {
    this.input.detail = detail
    return this
  }

  async create(): Promise<{ id: string }> {
    return postJson(this.url, '/__test/audits', this.toInput())
  }

  toInput(): AuditInput {
    if (this.input.type === undefined) throw new Error('audit builder needs a type')
    return this.input as AuditInput
  }
}

export class Fixtures {
  constructor(
    readonly url: string,
    private readonly state?: TestState,
  ) {}

  account(): AccountBuilder {
    return new AccountBuilder(this.url)
  }

  lap(): LapBuilder {
    return new LapBuilder(this.url)
  }

  publishedLap(): LapBuilder {
    return new LapBuilder(this.url).state('published').checked('ok')
  }

  auditEntry(): AuditBuilder {
    return new AuditBuilder(this.url)
  }

  async fetchRecord(account: AccountHandle | string, lap: { id: string } | string, at?: string): Promise<void> {
    await postJson(this.url, '/__test/fetches', {
      accountId: typeof account === 'string' ? account : account.id,
      lapId: typeof lap === 'string' ? lap : lap.id,
      fetchedAt: at,
    })
  }

  async seed(batch: {
    accounts?: AccountBuilder[]
    laps?: LapBuilder[]
    audits?: AuditBuilder[]
    fetches?: Array<{ account: AccountHandle | string; lap: { id: string } | string; at?: string }>
  }): Promise<{
    accounts: AccountHandle[]
    laps: Array<{ id: string; ownerId: string; state: string }>
    audits: Array<{ id: string }>
  }> {
    return postJson(this.url, '/__test/seed', {
      accounts: (batch.accounts ?? []).map((builder) => builder.toInput()),
      laps: (batch.laps ?? []).map((builder) => builder.toInput()),
      audits: (batch.audits ?? []).map((builder) => builder.toInput()),
      fetches: (batch.fetches ?? []).map((entry) => ({
        accountId: typeof entry.account === 'string' ? entry.account : entry.account.id,
        lapId: typeof entry.lap === 'string' ? entry.lap : entry.lap.id,
        fetchedAt: entry.at,
      })),
    })
  }

  async config(values: { passkeys?: boolean }): Promise<void> {
    await postJson(this.url, '/__test/config', values)
  }

  async otp(email: string): Promise<string> {
    const result = await getJson<{ otp: string | null }>(
      this.url,
      `/__test/otp?email=${encodeURIComponent(email)}`,
    )
    if (result.otp === null) throw new Error(`no OTP captured for ${email}`)
    return result.otp
  }

  async signIn(page: Page, email: string): Promise<void> {
    const send = await fetch(new URL('/api/auth/email-otp/send-verification-otp', this.url), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Origin: 'http://localhost:4321' },
      body: JSON.stringify({ email, type: 'sign-in' }),
    })
    if (!send.ok) throw new Error(`send OTP failed: ${send.status} ${await send.text()}`)
    const otp = await this.otp(email)
    await page.goto('/admin')
    await page.evaluate(
      async ({ origin, email, otp }) => {
        const response = await fetch(`${origin}/api/auth/sign-in/email-otp`, {
          method: 'POST',
          credentials: 'include',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ email, otp }),
        })
        if (!response.ok) throw new Error(`sign in failed: ${response.status}`)
      },
      { origin: API_ORIGIN, email, otp },
    )
    await page.reload()
    await page.locator('.admin-email').waitFor({ state: 'visible' })
  }
}

export class FaultController {
  constructor(private readonly state: TestState) {}

  respond(rule: Omit<FaultRule, 'hold'>): void {
    this.state.faults.push({ ...rule })
  }

  hold(rule: Omit<FaultRule, 'hold' | 'status' | 'body'>, hold: Promise<void>): void {
    this.state.faults.push({ ...rule, hold })
  }

  clear(): void {
    this.state.faults.length = 0
  }
}

function matchesRule(rule: FaultRule, method: string, url: URL): boolean {
  if (rule.method !== undefined && rule.method !== method) return false
  const pathMatches = typeof rule.path === 'string' ? rule.path === url.pathname : rule.path.test(url.pathname)
  if (!pathMatches) return false
  return rule.when === undefined || rule.when(url)
}

function corsHeaders(route: Route): Record<string, string> {
  const origin = route.request().headers()['origin'] ?? 'http://localhost:4321'
  return {
    'access-control-allow-origin': origin,
    'access-control-allow-credentials': 'true',
    vary: 'Origin',
  }
}

async function fulfillFault(route: Route, rule: FaultRule): Promise<void> {
  if (rule.status === undefined) return
  await route.fulfill({
    status: rule.status,
    headers: {
      ...corsHeaders(route),
      'content-type': 'application/json',
      ...rule.headers,
    },
    body: JSON.stringify(rule.body ?? {}),
  })
}

function recordRequest(state: TestState, route: Route): void {
  const request = route.request()
  let body: unknown = null
  try {
    body = request.postDataJSON()
  } catch {
    body = request.postData() ?? null
  }
  const url = new URL(request.url())
  state.requests.push({
    method: request.method(),
    pathname: url.pathname,
    search: url.search,
    body,
  })
}

async function forward(route: Route, apiUrl: string): Promise<void> {
  const request = route.request()
  const source = new URL(request.url())
  const target = new URL(source.pathname + source.search, apiUrl)
  const headers = new Headers()
  for (const [name, value] of Object.entries(request.headers())) {
    const lower = name.toLowerCase()
    if (['host', 'content-length', 'connection', 'accept-encoding'].includes(lower)) continue
    headers.set(lower, value)
  }
  headers.set('accept-encoding', 'identity')
  const method = request.method()
  const response = await fetch(target, {
    method,
    headers,
    body: method === 'GET' || method === 'HEAD' ? undefined : request.postDataBuffer() ?? undefined,
    redirect: 'manual',
  })
  const body = Buffer.from(await response.arrayBuffer())
  const responseHeaders: Record<string, string> = {}
  response.headers.forEach((value, name) => {
    const lower = name.toLowerCase()
    if (['content-encoding', 'content-length', 'transfer-encoding'].includes(lower)) return
    responseHeaders[lower] = value
  })
  const cookies = response.headers.getSetCookie?.() ?? []
  if (cookies.length > 0) responseHeaders['set-cookie'] = cookies.join(', ')
  await route.fulfill({ status: response.status, headers: responseHeaders, body })
}

async function installProxy(page: Page, apiUrl: string, state: TestState): Promise<void> {
  await page.route(API_ROUTE, async (route) => {
    const request = route.request()
    const url = new URL(request.url())
    const method = request.method()
    const index = state.faults.findIndex((rule) => matchesRule(rule, method, url))
    if (index >= 0) {
      const rule = state.faults[index]!
      if (rule.hold === undefined) {
        state.faults.splice(index, 1)
        if (method !== 'OPTIONS') recordRequest(state, route)
        await fulfillFault(route, rule)
        return
      }
      state.faults.splice(index, 1)
      if (method !== 'OPTIONS') recordRequest(state, route)
      await rule.hold
      await forward(route, apiUrl)
      return
    }
    if (method !== 'OPTIONS') recordRequest(state, route)
    await forward(route, apiUrl)
  })
}

export const test = base.extend<
  {
    apiState: TestState
    fixtures: Fixtures
    requests: RecordedRequest[]
    faults: FaultController
    apiProxy: void
  },
  {
    apiServer: { url: string; stop: () => Promise<void> }
  }
>({
  apiServer: [
    async ({}, use) => {
      const server = await startServer()
      await use(server)
      await server.stop()
    },
    { scope: 'worker' },
  ],
  apiState: [
    async ({ apiServer }, use) => {
      const response = await fetch(new URL('/__test/reset', apiServer.url), { method: 'POST' })
      if (!response.ok) throw new Error(`reset failed: ${response.status}`)
      const state: TestState = { requests: [], faults: [], apiUrl: apiServer.url }
      await use(state)
    },
    { auto: true },
  ],
  fixtures: async ({ apiServer, apiState }, use) => {
    await use(new Fixtures(apiServer.url, apiState))
  },
  requests: async ({ apiState }, use) => {
    await use(apiState.requests)
  },
  faults: async ({ apiState }, use) => {
    await use(new FaultController(apiState))
  },
  apiProxy: [
    async ({ page, apiState }, use) => {
      await installProxy(page, apiState.apiUrl, apiState)
      await use()
    },
    { auto: true },
  ],
})

export { expect }
