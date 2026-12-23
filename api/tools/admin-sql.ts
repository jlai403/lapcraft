export type AdminAuditType = 'admin_granted' | 'admin_revoked'

function sqlLiteral(value: string): string {
  return `'${value.replaceAll("'", "''")}'`
}

export function auditSql(targetId: string, type: AdminAuditType, now: string): string {
  const id = crypto.randomUUID()
  return `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at) values (${sqlLiteral(id)}, null, ${sqlLiteral(targetId)}, null, ${sqlLiteral(type)}, null, ${sqlLiteral(now)});`
}

export function grantAdminSql(targetId: string, now: string): string {
  const id = sqlLiteral(targetId)
  return `insert or ignore into account_admin (account_id, granted_at, granted_by) values (${id}, ${sqlLiteral(now)}, null) returning account_id;`
}

export function revokeAdminSql(targetId: string): string {
  const id = sqlLiteral(targetId)
  return `delete from account_admin where account_id = ${id} and (exists (select 1 from account_suspension s where s.account_id = ${id}) or exists (select 1 from account_admin other where other.account_id <> ${id} and not exists (select 1 from account_suspension s where s.account_id = other.account_id))) returning account_id;`
}
