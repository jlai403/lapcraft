import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import { normalizePsn, type AccountProfile } from '../domain/account/profile'
import { settingsIssues, type AccountSettings } from '../domain/account/settings'
import type { Refusal } from '../domain/refusal'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type AccountServices = Pick<RequestServices, 'accountRepository' | 'clock'>

export async function getAccountProfile(services: AccountServices, accountId: AccountId): Promise<AccountProfile> {
  return (await services.accountRepository.profile(accountId)) ?? { psn: null }
}

export async function updateAccountProfile(
  services: AccountServices,
  { accountId, psn }: { accountId: AccountId; psn: string | null },
): Promise<Result<AccountProfile, Refusal>> {
  const normalized = normalizePsn(psn)
  if (normalized.issue !== null) return err({ code: 'invalid_request', fields: [normalized.issue] })

  await services.accountRepository.saveProfile(accountId, normalized.value, isoNow(services))
  return ok({ psn: normalized.value })
}

export async function getAccountSettings(services: AccountServices, accountId: AccountId): Promise<AccountSettings> {
  return services.accountRepository.settings(accountId)
}

export async function updateAccountSettings(
  services: AccountServices,
  { accountId, settings }: { accountId: AccountId; settings: AccountSettings },
): Promise<Result<AccountSettings, Refusal>> {
  const merged = { ...(await services.accountRepository.settings(accountId)), ...settings }
  const issues = settingsIssues(merged)
  if (issues.length > 0) return err({ code: 'invalid_request', fields: issues })

  await services.accountRepository.saveSettings(accountId, settings, isoNow(services))
  return ok(merged)
}
