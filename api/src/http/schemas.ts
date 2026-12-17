import { z } from 'zod'
import type { FieldIssue } from '../domain/refusal'

export const psnSchema = z.object({
  psn: z.string().nullable(),
})

export const settingsSchema = z.object({
  settings: z.record(z.string(), z.string()),
})

export function fieldIssues(error: z.ZodError): FieldIssue[] {
  return error.issues.map((issue) => ({
    field: issue.path.map((part) => String(part)).join('.') || 'body',
    code: issue.code,
  }))
}
