import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import { normalizePsn, type AccountProfile } from '../domain/account/profile'
import { settingsIssues, type AccountSettings } from '../domain/account/settings'
import type { Refusal } from '../domain/refusal'
import { isoNow } from './load'
import type { Deps } from './ports'

export async function accountProfile(deps: Deps, accountId: AccountId): Promise<AccountProfile> {
  return (await deps.account.profile(accountId)) ?? { psn: null }
}

export async function updateAccountProfile(
  deps: Deps,
  command: { accountId: AccountId; psn: string | null },
): Promise<Result<AccountProfile, Refusal>> {
  const normalized = normalizePsn(command.psn)
  if (normalized.issue !== null) return err({ code: 'invalid_request', fields: [normalized.issue] })

  await deps.account.saveProfile(command.accountId, normalized.value, isoNow(deps))
  return ok({ psn: normalized.value })
}

export async function accountSettings(deps: Deps, accountId: AccountId): Promise<AccountSettings> {
  return deps.account.settings(accountId)
}

/** Merges the patch, checks the merged set, then writes only the supplied keys. */
export async function updateAccountSettings(
  deps: Deps,
  command: { accountId: AccountId; settings: AccountSettings },
): Promise<Result<AccountSettings, Refusal>> {
  const merged = { ...(await deps.account.settings(command.accountId)), ...command.settings }
  const issues = settingsIssues(merged)
  if (issues.length > 0) return err({ code: 'invalid_request', fields: issues })

  await deps.account.saveSettings(command.accountId, command.settings, isoNow(deps))
  return ok(merged)
}
