import type { Refusal } from '../domain/refusal'

/** A refusal, or the one shape that is never expected. */
export type Problem = Refusal | { code: 'internal' }

const STATUS: Record<Problem['code'], number> = {
  unauthorized: 401,
  not_found: 404,
  invalid_request: 400,
  bad_telemetry: 422,
  bad_clip: 422,
  quota_exceeded: 409,
  track_required_for_listing: 422,
  driver_required_for_listing: 422,
  not_checked: 409,
  conflict: 409,
  not_entitled: 402,
  rate_limited: 429,
  internal: 500,
}

const TITLE: Record<Problem['code'], string> = {
  unauthorized: 'Sign in required',
  not_found: 'Not found',
  invalid_request: 'Invalid request',
  bad_telemetry: 'Telemetry was rejected',
  bad_clip: 'Clip was rejected',
  quota_exceeded: 'Storage is full',
  track_required_for_listing: 'Track required',
  driver_required_for_listing: 'Driver required',
  not_checked: 'Lap has not been checked',
  conflict: 'Lap state changed',
  not_entitled: 'Not entitled',
  rate_limited: 'Too many requests',
  internal: 'Internal error',
}

const TYPE_BASE = 'https://lapcraft.jlai.ca/problems/'

/**
 * Builds an RFC 9457 problem response. The app reads `code` and nothing else, so
 * `detail` never carries anything the caller may not see.
 */
export function problem(input: Problem): Response {
  const { code } = input
  const body: Record<string, unknown> = {
    type: TYPE_BASE + code,
    title: TITLE[code],
    status: STATUS[code],
    code,
  }

  if ('fields' in input) body.fields = input.fields
  if ('reason' in input) body.reason = input.reason
  if ('current' in input) body.current = input.current
  if ('action' in input) body.action = input.action
  if ('retryAfterSec' in input) body.retryAfterSec = input.retryAfterSec

  const headers: Record<string, string> = {
    'Content-Type': 'application/problem+json',
    'Cache-Control': 'no-store',
  }
  if (code === 'rate_limited') headers['Retry-After'] = String(input.retryAfterSec)

  return new Response(JSON.stringify(body), { status: STATUS[code], headers })
}
