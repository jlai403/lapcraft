import type { FieldIssue } from '../refusal'

/** The driver identity carried by an account. `null` until the driver sets one. */
export type AccountProfile = {
  psn: string | null
}

export const MAX_PSN_LENGTH = 32

/**
 * Trims a PSN ID and validates it. Empty input clears the value. The rule matches
 * a lap's driver PSN, so the account and the lap cannot disagree on the limit.
 */
export function normalizePsn(
  raw: string | null | undefined,
): { value: string | null; issue: FieldIssue | null } {
  const trimmed = raw?.trim() ?? ''
  if (trimmed === '') return { value: null, issue: null }
  if (trimmed.length > MAX_PSN_LENGTH) return { value: null, issue: { field: 'psn', code: 'too_long' } }
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return { value: null, issue: { field: 'psn', code: 'invalid' } }
  return { value: trimmed, issue: null }
}
