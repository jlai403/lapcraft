import { execFile } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'

export type AdminAction = 'grant' | 'revoke'
export type AdminAuditType = 'admin_granted' | 'admin_revoked'
export type AdminTarget = {
  database: 'lapcraft-prod' | 'lapcraft-preview'
  mode: 'local' | 'remote'
  env: 'preview' | null
}
export type AdminCommand = {
  action: AdminAction
  email: string
  target: AdminTarget
}

const DEFAULT_TARGET: AdminTarget = { database: 'lapcraft-prod', mode: 'local', env: null }
const CONFLICT_MESSAGE = 'Choose one target: --local, --env preview or --env production.'
const API_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const execFileAsync = promisify(execFile)

export function parseAdminCommand(argv: readonly string[]): AdminCommand {
  const action = argv[0]
  if (action !== 'grant' && action !== 'revoke') {
    throw new Error('Unknown command. Use grant or revoke.')
  }

  let email: string | null = null
  let target: AdminTarget | null = null

  for (let index = 1; index < argv.length; index += 1) {
    const arg = argv[index]
    if (arg === undefined) continue

    if (arg === '--local') {
      target = selectTarget(target, { ...DEFAULT_TARGET })
      continue
    }

    if (arg === '--env') {
      const env = argv[index + 1]
      index += 1
      if (env === 'preview') {
        target = selectTarget(target, { database: 'lapcraft-preview', mode: 'remote', env: 'preview' })
        continue
      }
      if (env === 'production') {
        target = selectTarget(target, { database: 'lapcraft-prod', mode: 'remote', env: null })
        continue
      }
      throw new Error('Unknown environment. Use preview or production.')
    }

    if (arg.startsWith('--')) throw new Error(`Unknown option: ${arg}.`)
    if (email !== null) throw new Error('Expected one email.')
    email = arg.trim()
  }

  if (email === null || email === '') throw new Error('Missing email.')
  return { action, email: email.toLowerCase(), target: target ?? DEFAULT_TARGET }
}

function selectTarget(current: AdminTarget | null, next: AdminTarget): AdminTarget {
  if (current !== null) throw new Error(CONFLICT_MESSAGE)
  return next
}

export function revokeGuard(activeAdmins: number): 'last_admin' | null {
  return activeAdmins <= 1 ? 'last_admin' : null
}

function sqlLiteral(value: string): string {
  return `'${value.replaceAll("'", "''")}'`
}

export function auditSql(targetId: string, type: AdminAuditType, now: string): string {
  const id = randomUUID()
  return `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at) values (${sqlLiteral(id)}, null, ${sqlLiteral(targetId)}, null, ${sqlLiteral(type)}, null, ${sqlLiteral(now)});`
}

function wranglerArgs(target: AdminTarget, sql: string): string[] {
  const args = ['wrangler', 'd1', 'execute', target.database]
  args.push(target.mode === 'local' ? '--local' : '--remote')
  if (target.env !== null) args.push('--env', target.env)
  args.push('--command', sql, '--json')
  return args
}

function parseD1Rows(stdout: string): Record<string, unknown>[] {
  const parsed: unknown = JSON.parse(stdout.trim())
  if (!Array.isArray(parsed)) throw new Error('Unexpected wrangler output.')
  const first: unknown = parsed[0]
  if (typeof first !== 'object' || first === null) return []
  const results = (first as { results?: unknown }).results
  if (!Array.isArray(results)) return []
  return results.filter(
    (row): row is Record<string, unknown> => typeof row === 'object' && row !== null,
  )
}

async function executeSql(target: AdminTarget, sql: string): Promise<Record<string, unknown>[]> {
  const { stdout } = await execFileAsync('bunx', wranglerArgs(target, sql), {
    cwd: API_ROOT,
    maxBuffer: 10 * 1024 * 1024,
  })
  return parseD1Rows(stdout)
}

async function findAccountId(target: AdminTarget, email: string): Promise<string | null> {
  const rows = await executeSql(target, `select id from "user" where lower(trim(email)) = ${sqlLiteral(email)};`)
  const id = rows[0]?.id
  return typeof id === 'string' ? id : null
}

function numberField(row: Record<string, unknown> | undefined, field: string): number {
  const value = row?.[field]
  return typeof value === 'number' ? value : Number(value ?? 0)
}

function revokeStateSql(targetId: string): string {
  const id = sqlLiteral(targetId)
  return [
    'select',
    `exists(select 1 from account_admin where account_id = ${id}) as is_admin,`,
    `(select count(*) from account_admin a where not exists (select 1 from account_suspension s where s.account_id = a.account_id)) as active_admins,`,
    `exists(select 1 from account_admin a where a.account_id = ${id} and not exists (select 1 from account_suspension s where s.account_id = a.account_id)) as target_active;`,
  ].join(' ')
}

async function handleGrant(command: AdminCommand, targetId: string, now: string): Promise<number> {
  const id = sqlLiteral(targetId)
  await executeSql(
    command.target,
    `insert into account_admin (account_id, granted_at, granted_by) values (${id}, ${sqlLiteral(now)}, null) on conflict(account_id) do update set granted_at = excluded.granted_at, granted_by = excluded.granted_by;`,
  )
  await executeSql(command.target, auditSql(targetId, 'admin_granted', now))
  console.log(`Granted admin to ${command.email}.`)
  return 0
}

async function handleRevoke(command: AdminCommand, targetId: string, now: string): Promise<number> {
  const rows = await executeSql(command.target, revokeStateSql(targetId))
  const state = rows[0]

  if (numberField(state, 'is_admin') === 0) {
    console.error('That account is not an admin.')
    return 1
  }

  if (numberField(state, 'target_active') > 0 && revokeGuard(numberField(state, 'active_admins')) !== null) {
    console.error('Refused: last_admin.')
    return 1
  }

  await executeSql(command.target, `delete from account_admin where account_id = ${sqlLiteral(targetId)};`)
  await executeSql(command.target, auditSql(targetId, 'admin_revoked', now))
  console.log(`Revoked admin from ${command.email}.`)
  return 0
}

async function main(argv: readonly string[]): Promise<number> {
  const command = parseAdminCommand(argv)
  const targetId = await findAccountId(command.target, command.email)
  if (targetId === null) {
    console.error('No account for that email.')
    return 1
  }
  const now = new Date().toISOString()

  if (command.action === 'grant') return handleGrant(command, targetId, now)
  return handleRevoke(command, targetId, now)
}

const entry = process.argv[1]
const isMain = entry !== undefined && resolve(entry) === fileURLToPath(import.meta.url)

if (isMain) {
  try {
    process.exitCode = await main(process.argv.slice(2))
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error))
    process.exitCode = 1
  }
}
