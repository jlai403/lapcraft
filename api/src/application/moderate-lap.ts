import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import {
  restore as applyRestore,
  takeDown as applyTakeDown,
  type Lap,
} from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { moderationNote, moderationReason } from './moderation-text'
import { appendAudit } from './record-audit'
import { saveLap } from './save-lap'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type ModerateLapServices = Pick<RequestServices, 'lapRepository' | 'clock' | 'auditLog' | 'idGenerator'>


export async function takeDownLap(
  services: ModerateLapServices,
  input: { adminId: AccountId; lapId: string; reason: string },
): Promise<Result<Lap, Refusal>> {
  const reason = moderationReason(input.reason)
  if (!reason.ok) return reason

  const lap = await services.lapRepository.findById(input.lapId)
  if (lap === null) return err({ code: 'not_found' })

  const next = applyTakeDown(lap, isoNow(services))
  if (!next.ok) return next

  const saved = await saveLap(services, next.value, 'published')
  if (!saved.ok) return saved

  await appendAudit(services, {
    lapId: saved.value.id,
    accountId: saved.value.ownerId,
    actorAccountId: input.adminId,
    type: 'taken_down',
    detail: { reason: reason.value },
  })
  return saved
}

export async function restoreLap(
  services: ModerateLapServices,
  input: { adminId: AccountId; lapId: string; note?: string },
): Promise<Result<Lap, Refusal>> {
  const note = moderationNote(input.note)
  if (!note.ok) return note

  const lap = await services.lapRepository.findById(input.lapId)
  if (lap === null) return err({ code: 'not_found' })

  const next = applyRestore(lap, isoNow(services))
  if (!next.ok) return next

  const saved = await saveLap(services, next.value, 'taken_down')
  if (!saved.ok) return saved

  await appendAudit(services, {
    lapId: saved.value.id,
    accountId: saved.value.ownerId,
    actorAccountId: input.adminId,
    type: 'restored',
    detail: note.value === undefined ? null : { note: note.value },
  })
  return saved
}
