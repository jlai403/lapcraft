import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import { normalizePsn, type AccountProfile } from '../domain/account/profile'
import { settingsIssues, type AccountSettings } from '../domain/account/settings'
import type { Refusal } from '../domain/refusal'
import { isoNow } from './load'
import type { Deps } from './ports'

export async function getAccountProfile(deps: Deps, accountId: AccountId): Promise<AccountProfile> {
  return (await deps.accountRepository.profile(accountId)) ?? { psn: null }
}

export async function updateAccountProfile(
  deps: Deps,
  { accountId, psn }: { accountId: AccountId; psn: string | null },
): Promise<Result<AccountProfile, Refusal>> {
  const normalized = normalizePsn(psn)
  if (normalized.issue !== null) return err({ code: 'invalid_request', fields: [normalized.issue] })

  await deps.accountRepository.saveProfile(accountId, normalized.value, isoNow(deps))
  return ok({ psn: normalized.value })
}

export async function getAccountSettings(deps: Deps, accountId: AccountId): Promise<AccountSettings> {
  return deps.accountRepository.settings(accountId)
}

export async function updateAccountSettings(
  deps: Deps,
  { accountId, settings }: { accountId: AccountId; settings: AccountSettings },
): Promise<Result<AccountSettings, Refusal>> {
  const merged = { ...(await deps.accountRepository.settings(accountId)), ...settings }
  const issues = settingsIssues(merged)
  if (issues.length > 0) return err({ code: 'invalid_request', fields: issues })

  await deps.accountRepository.saveSettings(accountId, settings, isoNow(deps))
  return ok(merged)
}
