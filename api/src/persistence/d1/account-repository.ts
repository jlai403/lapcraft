import type { AccountRepository } from '../../domain/account/ports'
import type { AccountSettings } from '../../domain/account/settings'

type ProfileRow = { psn: string }
type SettingRow = { setting_key: string; setting_value: string }

export function d1AccountRepository(db: D1Database): AccountRepository {
  return {
    async profile(accountId) {
      const row = await db
        .prepare('select psn from account_profile where user_id = ?')
        .bind(accountId)
        .first<ProfileRow>()
      return row === null ? null : { psn: row.psn }
    },

    async saveProfile(accountId, psn, nowIso) {
      if (psn === null) {
        await db.prepare('delete from account_profile where user_id = ?').bind(accountId).run()
        return
      }
      await db
        .prepare(
          `insert into account_profile (user_id, psn, psn_key, updated_at) values (?, ?, ?, ?)
           on conflict(user_id) do update set psn = excluded.psn,
             psn_key = excluded.psn_key, updated_at = excluded.updated_at`,
        )
        .bind(accountId, psn, psn.toLowerCase(), nowIso)
        .run()
    },

    async settings(accountId) {
      const { results } = await db
        .prepare('select setting_key, setting_value from account_setting where account_id = ?')
        .bind(accountId)
        .all<SettingRow>()

      const settings: AccountSettings = {}
      for (const row of results ?? []) settings[row.setting_key] = row.setting_value
      return settings
    },

    async saveSettings(accountId, values, nowIso) {
      const entries = Object.entries(values)
      if (entries.length === 0) return

      const statement = db.prepare(
        `insert into account_setting (account_id, setting_key, setting_value, updated_at)
         values (?, ?, ?, ?)
         on conflict(account_id, setting_key) do update set
           setting_value = excluded.setting_value, updated_at = excluded.updated_at`,
      )
      await db.batch(entries.map(([key, value]) => statement.bind(accountId, key, value, nowIso)))
    },
  }
}
