import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'
import { moderationNote, moderationReason } from './moderation-text'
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

  if (input.accountId === input.adminId) return err({ code: 'cannot_suspend_self' })

  const outcome = await services.adminRepository.suspend(
    input.accountId,
    reason.value,
    isoNow(services),
    input.adminId,
  )
  if (outcome === 'missing') return err({ code: 'not_found' })
  if (outcome === 'last_admin') return err({ code: 'last_admin' })
  if (outcome === 'unchanged') return ok(null)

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

  const outcome = await services.adminRepository.unsuspend(input.accountId)
  if (outcome === 'missing') return err({ code: 'not_found' })
  if (outcome === 'unsuspended') {
    await appendAudit(services, {
      lapId: null,
      accountId: input.accountId,
      actorAccountId: input.adminId,
      type: 'unsuspended',
      detail: note.value === undefined ? null : { note: note.value },
    })
  }
  return ok(null)
}
