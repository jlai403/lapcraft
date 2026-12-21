import { z } from 'zod'
import type { FieldIssue } from '../domain/refusal'

const eventSchema = z.object({
  id: z.string(),
  kind: z.enum(['daily', 'time-trial', 'championship']),
  label: z.string(),
  startMs: z.number().int().nullable(),
  endMs: z.number().int().nullable(),
})

export const draftSchema = z.object({
  id: z.string(),
  capturedAt: z.string(),
  lapTimeMs: z.number().int(),
  sampleRateHz: z.number().int(),
  trackId: z.string(),
  trackLabel: z.string(),
  carCode: z.number().int(),
  carName: z.string(),
  driverPsnId: z.string().nullable(),
  driverCountry: z.string().nullable().optional(),
  tyre: z.string().nullable(),
  tcs: z.number().int().nullable(),
  brakeBalance: z.number().int().nullable(),
  event: eventSchema.nullable(),
})

export const clipStartSchema = z.object({
  bytes: z.number().int().positive(),
})

export const clipCompleteSchema = z.object({
  uploadId: z.string().min(1),
  bytes: z.number().int().positive(),
  parts: z
    .array(z.object({ partNumber: z.number().int().min(1), etag: z.string().min(1) }))
    .min(1),
})

export const psnSchema = z.object({
  psn: z.string().nullable(),
})

export const settingsSchema = z.object({
  settings: z.record(z.string(), z.string()),
})

export const takeDownSchema = z.object({
  reason: z.string(),
})

export const noteSchema = z.object({
  note: z.string().optional(),
})

export const grantAdminSchema = z.object({
  email: z.string(),
})

export function fieldIssues(error: z.ZodError): FieldIssue[] {
  return error.issues.map((issue) => ({
    field: issue.path.map((part) => String(part)).join('.') || 'body',
    code: issue.code,
  }))
}
