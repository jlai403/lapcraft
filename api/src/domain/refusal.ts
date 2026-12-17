export type FieldIssue = {
  field: string
  code: string
}

export type Refusal =
  | { code: 'unauthorized' }
  | { code: 'not_found' }
  | { code: 'invalid_request'; fields: FieldIssue[] }
  | { code: 'rate_limited'; retryAfterSec: number }
