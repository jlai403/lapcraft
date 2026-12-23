import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'

const MAX_TEXT_LENGTH = 500

export function moderationReason(raw: string): Result<string, Refusal> {
  const value = raw.trim()
  if (value.length === 0) {
    return err({ code: 'invalid_request', fields: [{ field: 'reason', code: 'required' }] })
  }
  if (value.length > MAX_TEXT_LENGTH) {
    return err({ code: 'invalid_request', fields: [{ field: 'reason', code: 'too_long' }] })
  }
  return ok(value)
}

export function moderationNote(raw: string | undefined): Result<string | undefined, Refusal> {
  if (raw === undefined) return ok(undefined)
  const value = raw.trim()
  if (value.length > MAX_TEXT_LENGTH) {
    return err({ code: 'invalid_request', fields: [{ field: 'note', code: 'too_long' }] })
  }
  return ok(value.length === 0 ? undefined : value)
}
