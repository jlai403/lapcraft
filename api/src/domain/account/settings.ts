import type { FieldIssue } from '../refusal'

/** Preferences that follow the account. Values are short strings the client encodes. */
export type AccountSettings = Record<string, string>

export const MAX_SETTING_KEYS = 64
export const MAX_SETTING_KEY_LENGTH = 48
export const MAX_SETTING_VALUE_LENGTH = 256
export const MAX_SETTING_BYTES = 16 * 1024

const KEY = /^[a-z][a-z0-9_.]*$/

/** Every reason a settings map cannot be stored, keyed by the offending field. */
export function settingsIssues(settings: AccountSettings): FieldIssue[] {
  const entries = Object.entries(settings)
  const issues: FieldIssue[] = []

  if (entries.length > MAX_SETTING_KEYS) {
    issues.push({ field: 'settings', code: 'too_many' })
  }

  let bytes = 0
  for (const [key, value] of entries) {
    if (key.length > MAX_SETTING_KEY_LENGTH || !KEY.test(key)) {
      issues.push({ field: key, code: 'invalid_key' })
    }
    if (value.length > MAX_SETTING_VALUE_LENGTH) {
      issues.push({ field: key, code: 'too_long' })
    }
    bytes += key.length + value.length
  }

  // UTF-8 can use up to three bytes for a UTF-16 code unit; the bound is only a guard.
  if (bytes * 3 > MAX_SETTING_BYTES) {
    issues.push({ field: 'settings', code: 'too_large' })
  }

  return issues
}
