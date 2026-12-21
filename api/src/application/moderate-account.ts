import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'
import { moderationNote, moderationReason } from './moderate-lap'
import { appendAudit } from './record-audit'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type ModerateAccountServices = Pick<RequestServices, 'adminRepository' | 'clock' | 'auditLog' | 'idGenerator'>

export async function suspendAccount(
  services: ModerateAccountServices,
  input: { adminId: AccountId; accountId: AccountId; reason: string },
): Promise<Result<null, Refusal>> {
  const reason = moderationReason(input.reason)
  if (!reason.ok) return reason

  if (!(await services.adminRepository.accountExists(input.accountId))) {
    return err({ code: 'not_found' })
  }
  if (input.accountId === input.adminId) return err({ code: 'cannot_suspend_self' })
  if (await services.adminRepository.isSuspended(input.accountId)) return ok(null)

  await services.adminRepository.suspend(input.accountId, reason.value, isoNow(services), input.adminId)
  await services.adminRepository.revokeSessions(input.accountId)
  await appendAudit(services, {
    lapId: null,
    accountId: input.accountId,
    actorAccountId: input.adminId,
    type: 'suspended',
    detail: { reason: reason.value },
  })
  return ok(null)
}

export async function unsuspendAccount(
  services: ModerateAccountServices,
  input: { adminId: AccountId; accountId: AccountId; note?: string },
): Promise<Result<null, Refusal>> {
  const note = moderationNote(input.note)
  if (!note.ok) return note

  if (!(await services.adminRepository.accountExists(input.accountId))) {
    return err({ code: 'not_found' })
  }
  if (!(await services.adminRepository.isSuspended(input.accountId))) return ok(null)

  await services.adminRepository.unsuspend(input.accountId)
  await appendAudit(services, {
    lapId: null,
    accountId: input.accountId,
    actorAccountId: input.adminId,
    type: 'unsuspended',
    detail: note.value === undefined ? null : { note: note.value },
  })
  return ok(null)
}
