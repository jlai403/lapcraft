import type { TelemetryRefusal } from '../refusal'

export type TrackRef = {
  id: string
  label: string
}

export type DriverName = {
  /** As the driver wrote it. */
  psn: string
  /** Case-folded identity for matching. */
  key: string
}

export type EventRef = {
  id: string
  kind: 'daily' | 'time-trial' | 'championship'
  label: string
  startMs: number | null
  endMs: number | null
}

export type CheckVerdict =
  | { status: 'pending' }
  | { status: 'ok' }
  | { status: 'flagged'; reason: TelemetryRefusal; detail: string }

export type TelemetryRef = {
  key: string
  sha256: string
  bytes: number
  sampleCount: number
  spanMs: number
  rateHz: number
}

export const TYRE_CODES = new Set(['CH', 'CM', 'CS', 'SH', 'SM', 'SS', 'RH', 'RM', 'RS', 'IM', 'W', 'D', 'SN'])

export const EVENT_KINDS = new Set(['daily', 'time-trial', 'championship'])

export const COUNTRY_CODE = /^[A-Z]{2}$/

export function driverCountry(raw: string | null | undefined): string | null {
  const code = (raw ?? '').trim().toUpperCase()
  return COUNTRY_CODE.test(code) ? code : null
}

/** PSN IDs are case-insensitive; everything else keeps the driver's casing. */
export function driverName(raw: string | null | undefined): DriverName | null {
  const psn = raw?.trim() ?? ''
  if (psn === '') return null
  return { psn, key: psn.toLowerCase() }
}

export function trackRef(id: string | null | undefined, label: string | null | undefined): TrackRef {
  return { id: (id ?? '').trim(), label: (label ?? '').trim() }
}

/** A lap id also names an R2 prefix, so it must be a single safe path segment. */
export function isLapId(value: string): boolean {
  return /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(value) && !value.includes('..')
}
