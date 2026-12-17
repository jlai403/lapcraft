import type { FieldIssue } from '../refusal'

export type AccountProfile = {
  psn: string | null
}

export const MAX_PSN_LENGTH = 32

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
