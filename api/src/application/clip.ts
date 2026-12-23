import { attachClip, type Lap } from '../domain/community/lap'
import { checkClipHead } from '../domain/community/clip'
import { clipKey, type ClipPart } from '../domain/community/ports'
import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'
import { loadOwnedLap, loadVisibleLap } from './load-lap'
import { saveLap } from './save-lap'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type ClipServices = Pick<RequestServices, 'lapRepository' | 'clipStore' | 'policy' | 'clock'>
type VisibleClipServices = Pick<RequestServices, 'lapRepository' | 'clipStore' | 'adminRepository'>

export type ClipTicket = {
  uploadId: string
  partBytes: number
  maxBytes: number
}

export type ClipReceipt = {
  bytes: number
}

export type ClipStream = {
  body: ReadableStream
  bytes: number
}

async function publishedOwned(
  services: ClipServices,
  lapId: string,
  accountId: AccountId,
): Promise<Result<Lap, Refusal>> {
  const owned = await loadOwnedLap(services, lapId, accountId)
  if (!owned.ok) return owned
  if (owned.value.state !== 'published') {
    return err({ code: 'conflict', current: owned.value.state })
  }
  return owned
}

export async function beginClipUpload(
  services: ClipServices,
  input: { accountId: AccountId; lapId: string; bytes: number },
): Promise<Result<ClipTicket, Refusal>> {
  const owned = await publishedOwned(services, input.lapId, input.accountId)
  if (!owned.ok) return owned

  if (input.bytes <= 0 || input.bytes > services.policy.maxClipBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'bytes', code: 'out_of_range' }] })
  }

  const stored = await services.lapRepository.sumClipBytes(input.accountId)
  const replacing = owned.value.clip?.bytes ?? 0
  if (stored - replacing + input.bytes > services.policy.maxAccountClipBytes) {
    return err({ code: 'quota_exceeded' })
  }

  const upload = await services.clipStore.begin(clipKey(owned.value.ownerId, input.lapId))
  return ok({
    uploadId: upload.uploadId,
    partBytes: services.policy.clipPartBytes,
    maxBytes: services.policy.maxClipBytes,
  })
}

export async function completeClipUpload(
  services: ClipServices,
  input: {
    accountId: AccountId
    lapId: string
    uploadId: string
    parts: ClipPart[]
    bytes: number
  },
): Promise<Result<ClipReceipt, Refusal>> {
  const owned = await publishedOwned(services, input.lapId, input.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  if (input.parts.length === 0) {
    return err({ code: 'invalid_request', fields: [{ field: 'parts', code: 'empty' }] })
  }

  const key = clipKey(lap.ownerId, input.lapId)

  const upload = await services.clipStore.resume(key, input.uploadId)
  const object = await upload.complete(input.parts)

  const head = await services.clipStore.head(key, services.policy.clipHeadBytes)
  if (head === null) {
    await services.clipStore.delete(key)
    return err({ code: 'not_found' })
  }

  const checked = checkClipHead(head, object.bytes, services.policy)
  if (!checked.ok) {
    await services.clipStore.delete(key)
    return checked
  }

  const stored = await services.lapRepository.sumClipBytes(input.accountId)
  const replacing = lap.clip?.bytes ?? 0
  if (stored - replacing + object.bytes > services.policy.maxAccountClipBytes) {
    await services.clipStore.delete(key)
    return err({ code: 'quota_exceeded' })
  }

  const attached = attachClip(lap, { key, bytes: object.bytes }, isoNow(services))
  if (!attached.ok) {
    await services.clipStore.delete(key)
    return attached
  }

  const saved = await saveLap(services, attached.value, lap.state)
  if (!saved.ok) {
    await services.clipStore.delete(key)
    return saved
  }

  return ok({ bytes: object.bytes })
}

export async function openClip(
  services: VisibleClipServices,
  input: { viewerId: AccountId; lapId: string },
): Promise<Result<ClipStream, Refusal>> {
  const visible = await loadVisibleLap(services, input.lapId, input.viewerId)
  if (!visible.ok) return visible
  if (visible.value.clip === null) return err({ code: 'not_found' })

  const object = await services.clipStore.stream(visible.value.clip.key)
  if (object === null) return err({ code: 'not_found' })
  return ok(object)
}

export async function putClipPart(
  services: ClipServices,
  input: { accountId: AccountId; lapId: string; uploadId: string; partNumber: number; bytes: Uint8Array },
): Promise<Result<ClipPart, Refusal>> {
  const owned = await publishedOwned(services, input.lapId, input.accountId)
  if (!owned.ok) return owned

  if (input.partNumber < 1 || input.bytes.byteLength === 0 || input.bytes.byteLength > services.policy.clipPartBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'part', code: 'out_of_range' }] })
  }

  const upload = await services.clipStore.resume(clipKey(owned.value.ownerId, input.lapId), input.uploadId)
  return ok(await upload.putPart(input.partNumber, input.bytes))
}
