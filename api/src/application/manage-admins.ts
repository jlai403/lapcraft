import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'
import { appendAudit } from './record-audit'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type ManageAdminsServices = Pick<RequestServices, 'adminRepository' | 'clock' | 'auditLog' | 'idGenerator'>

export async function grantAdmin(
  services: ManageAdminsServices,
  input: { adminId: AccountId; email: string },
): Promise<Result<{ accountId: AccountId; newlyGranted: boolean }, Refusal>> {
  const email = input.email.trim().toLowerCase()
  if (email.length === 0) {
    return err({ code: 'invalid_request', fields: [{ field: 'email', code: 'required' }] })
  }

  const accountId = await services.adminRepository.findAccountByEmail(email)
  if (accountId === null) return err({ code: 'not_found' })

  const newlyGranted = await services.adminRepository.grantAdmin(accountId, isoNow(services), input.adminId)
  if (newlyGranted) {
    await appendAudit(services, {
      lapId: null,
      accountId,
      actorAccountId: input.adminId,
      type: 'admin_granted',
      detail: null,
    })
  }
  return ok({ accountId, newlyGranted })
}

export async function revokeAdmin(
  services: ManageAdminsServices,
  input: { adminId: AccountId; accountId: AccountId },
): Promise<Result<null, Refusal>> {
  if (!(await services.adminRepository.isAdmin(input.accountId))) {
    return err({ code: 'not_found' })
  }

  const suspended = await services.adminRepository.isSuspended(input.accountId)
  if (!suspended && (await services.adminRepository.activeAdminCount()) <= 1) {
    return err({ code: 'last_admin' })
  }

  await services.adminRepository.revokeAdmin(input.accountId)
  await appendAudit(services, {
    lapId: null,
    accountId: input.accountId,
    actorAccountId: input.adminId,
    type: 'admin_revoked',
    detail: null,
  })
  return ok(null)
}
