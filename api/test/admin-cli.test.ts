import { describe, expect, it } from 'vitest'
import { auditSql, grantAdminSql, parseAdminCommand, revokeAdminSql } from '../tools/admin'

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

describe('grantAdminSql', () => {
  it('inserts without overwriting an existing grant and returns the new row', () => {
    const sql = grantAdminSql('account-1', '2026-12-21T10:00:00.000Z')

    expect(sql).toContain('insert or ignore into account_admin')
    expect(sql).toContain("values ('account-1', '2026-12-21T10:00:00.000Z', null)")
    expect(sql).toContain('returning account_id')
    expect(sql).not.toContain('do update')
  })

  it('escapes quotes in the account id', () => {
    expect(grantAdminSql("account-'1", '2026-12-21T10:00:00.000Z')).toContain("'account-''1'")
  })
})

describe('revokeAdminSql', () => {
  it('deletes only when the target is suspended or another active admin exists', () => {
    const sql = revokeAdminSql('account-1')

    expect(sql).toContain('delete from account_admin where account_id = \'account-1\'')
    expect(sql).toContain('exists (select 1 from account_suspension s where s.account_id = \'account-1\')')
    expect(sql).toContain('other.account_id <> \'account-1\'')
    expect(sql).toContain('not exists (select 1 from account_suspension s where s.account_id = other.account_id)')
    expect(sql).toContain('returning account_id')
  })

  it('escapes quotes in the account id', () => {
    expect(revokeAdminSql("account-'1")).toContain("'account-''1'")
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
