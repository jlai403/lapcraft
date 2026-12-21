import { describe, expect, it } from 'vitest'
import { auditSql, parseAdminCommand, revokeGuard } from '../tools/admin'

describe('parseAdminCommand', () => {
  it('accepts grant and revoke for the default local target', () => {
    expect(parseAdminCommand(['grant', ' Admin@Example.com '])).toEqual({
      action: 'grant',
      email: 'admin@example.com',
      target: { database: 'lapcraft-prod', mode: 'local', env: null },
    })
    expect(parseAdminCommand(['revoke', 'admin@example.com'])).toEqual({
      action: 'revoke',
      email: 'admin@example.com',
      target: { database: 'lapcraft-prod', mode: 'local', env: null },
    })
  })

  it('accepts an explicit local target', () => {
    expect(parseAdminCommand(['grant', 'admin@example.com', '--local']).target).toEqual({
      database: 'lapcraft-prod',
      mode: 'local',
      env: null,
    })
  })

  it('accepts the preview target', () => {
    expect(parseAdminCommand(['revoke', 'admin@example.com', '--env', 'preview']).target).toEqual({
      database: 'lapcraft-preview',
      mode: 'remote',
      env: 'preview',
    })
  })

  it('accepts the production target', () => {
    expect(parseAdminCommand(['grant', 'admin@example.com', '--env', 'production']).target).toEqual({
      database: 'lapcraft-prod',
      mode: 'remote',
      env: null,
    })
  })

  it('rejects a missing email', () => {
    expect(() => parseAdminCommand(['grant'])).toThrow('Missing email.')
    expect(() => parseAdminCommand(['revoke', '--local'])).toThrow('Missing email.')
  })

  it('rejects an unknown command', () => {
    expect(() => parseAdminCommand(['promote', 'admin@example.com'])).toThrow(
      'Unknown command. Use grant or revoke.',
    )
  })

  it('rejects conflicting target flags', () => {
    expect(() =>
      parseAdminCommand(['grant', 'admin@example.com', '--local', '--env', 'preview']),
    ).toThrow('Choose one target: --local, --env preview or --env production.')
    expect(() =>
      parseAdminCommand([
        'revoke',
        'admin@example.com',
        '--env',
        'preview',
        '--env',
        'production',
      ]),
    ).toThrow('Choose one target: --local, --env preview or --env production.')
  })

  it('rejects an unknown environment or option', () => {
    expect(() => parseAdminCommand(['grant', 'admin@example.com', '--env', 'staging'])).toThrow(
      'Unknown environment. Use preview or production.',
    )
    expect(() => parseAdminCommand(['grant', 'admin@example.com', '--remote'])).toThrow(
      'Unknown option: --remote.',
    )
  })
})

describe('revokeGuard', () => {
  it('refuses when fewer than two active admins remain', () => {
    expect(revokeGuard(0)).toBe('last_admin')
    expect(revokeGuard(1)).toBe('last_admin')
  })

  it('allows when two or more active admins remain', () => {
    expect(revokeGuard(2)).toBeNull()
    expect(revokeGuard(3)).toBeNull()
  })
})

describe('auditSql', () => {
  it('builds an admin audit row without email or psn', () => {
    const sql = auditSql('account-1', 'admin_granted', '2026-12-21T10:00:00.000Z')

    expect(sql).toMatch(
      /^insert into audit_log \(id, lap_id, account_id, actor_account_id, type, detail, at\) values \('[0-9a-f-]{36}', null, 'account-1', null, 'admin_granted', null, '2026-12-21T10:00:00\.000Z'\);$/,
    )
    expect(sql).not.toContain('@')
    expect(sql).not.toContain('psn')
  })

  it('escapes quotes in the account id', () => {
    const sql = auditSql("account-'1", 'admin_revoked', '2026-12-21T10:00:00.000Z')

    expect(sql).toContain("'account-''1'")
    expect(sql).toContain("'admin_revoked'")
  })
})
