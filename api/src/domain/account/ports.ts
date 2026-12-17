import type { AccountId } from '../core/account'
import type { AccountProfile } from './profile'
import type { AccountSettings } from './settings'

export type AccountRepository = {
  profile(accountId: AccountId): Promise<AccountProfile | null>
  saveProfile(accountId: AccountId, psn: string | null, nowIso: string): Promise<void>
  settings(accountId: AccountId): Promise<AccountSettings>
  saveSettings(accountId: AccountId, values: AccountSettings, nowIso: string): Promise<void>
}
