import type { AuditEntry } from '../domain/moderation/audit'
import type { RequestServices } from './ports'
import { isoNow } from './time'

export async function appendAudit(
  services: Pick<RequestServices, 'auditLog' | 'idGenerator' | 'clock'>,
  entry: Omit<AuditEntry, 'id' | 'at'>,
): Promise<void> {
  await services.auditLog.append({
    ...entry,
    id: services.idGenerator.newId(),
    at: isoNow(services),
  })
}
