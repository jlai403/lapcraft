import type { AccountId } from '../core/account'
import type { AccountProfile } from './profile'
import type { AccountSettings } from './settings'

export type AccountRepository = {
  /** Null when the account has never set a PSN ID. */
  profile(accountId: AccountId): Promise<AccountProfile | null>
  /** A null PSN removes the stored profile. */
  saveProfile(accountId: AccountId, psn: string | null, nowIso: string): Promise<void>
  settings(accountId: AccountId): Promise<AccountSettings>
  /** Upserts only the supplied keys; every other setting is untouched. */
  saveSettings(accountId: AccountId, values: AccountSettings, nowIso: string): Promise<void>
}
