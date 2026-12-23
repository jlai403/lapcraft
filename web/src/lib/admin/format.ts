import type { AuditType } from './api'

const BYTE_UNITS = ['KiB', 'MiB', 'GiB', 'TiB']

const AUDIT_TYPE_LABELS: Record<AuditType, string> = {
  published: 'Published',
  unpublished: 'Unpublished',
  flagged: 'Flagged',
  taken_down: 'Taken down',
  restored: 'Restored',
  reported: 'Reported',
  suspended: 'Suspended',
  unsuspended: 'Unsuspended',
  admin_granted: 'Admin granted',
  admin_revoked: 'Admin revoked',
}

export const AUDIT_TYPES: readonly AuditType[] = [
  'published',
  'unpublished',
  'flagged',
  'taken_down',
  'restored',
  'reported',
  'suspended',
  'unsuspended',
  'admin_granted',
  'admin_revoked',
]

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  if (bytes < 1024) return `${Math.round(bytes)} B`
  let value = bytes / 1024
  let unitIndex = 0
  while (value >= 1024 && unitIndex < BYTE_UNITS.length - 1) {
    value /= 1024
    unitIndex += 1
  }
  const rounded = value.toFixed(1).replace(/\.0$/, '')
  return `${rounded} ${BYTE_UNITS[unitIndex]}`
}

export function formatDateTime(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' })
}

export function auditTypeLabel(type: AuditType): string {
  return AUDIT_TYPE_LABELS[type]
}

export function formatLapTime(ms: number): string {
  const total = Math.max(0, Math.round(ms))
  const minutes = Math.floor(total / 60000)
  const seconds = Math.floor((total % 60000) / 1000)
  const millis = total % 1000
  return `${minutes}:${String(seconds).padStart(2, '0')}.${String(millis).padStart(3, '0')}`
}
