/** A field the client sent that the use case could not accept. */
export type FieldIssue = {
  field: string
  code: string
}

/**
 * Every expected failure. Use cases return `Result<T, Refusal>` and never throw,
 * so a thrown error is always a 500.
 */
export type Refusal =
  | { code: 'unauthorized' }
  | { code: 'not_found' }
  | { code: 'invalid_request'; fields: FieldIssue[] }
  | { code: 'rate_limited'; retryAfterSec: number }
