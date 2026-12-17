import { attachClip, type Lap } from '../domain/community/lap'
import { checkClipHead } from '../domain/community/clip'
import { clipKey, type ClipPart } from '../domain/community/ports'
import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'
import { isoNow, ownedLap, save, visibleLap } from './load'
import type { Deps } from './ports'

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
  deps: Deps,
  lapId: string,
  accountId: AccountId,
): Promise<Result<Lap, Refusal>> {
  const owned = await ownedLap(deps, lapId, accountId)
  if (!owned.ok) return owned
  if (owned.value.state !== 'published') {
    return err({ code: 'conflict', current: owned.value.state })
  }
  return owned
}

export async function beginClipUpload(
  deps: Deps,
  input: { accountId: AccountId; lapId: string; bytes: number },
): Promise<Result<ClipTicket, Refusal>> {
  const owned = await publishedOwned(deps, input.lapId, input.accountId)
  if (!owned.ok) return owned

  if (input.bytes <= 0 || input.bytes > deps.policy.maxClipBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'bytes', code: 'out_of_range' }] })
  }

  const stored = await deps.lapRepository.sumClipBytes(input.accountId)
  const replacing = owned.value.clip?.bytes ?? 0
  if (stored - replacing + input.bytes > deps.policy.maxAccountClipBytes) {
    return err({ code: 'quota_exceeded' })
  }

  const upload = await deps.clipStore.begin(clipKey(input.lapId))
  return ok({
    uploadId: upload.uploadId,
    partBytes: deps.policy.clipPartBytes,
    maxBytes: deps.policy.maxClipBytes,
  })
}

export async function completeClipUpload(
  deps: Deps,
  input: {
    accountId: AccountId
    lapId: string
    uploadId: string
    parts: ClipPart[]
    bytes: number
  },
): Promise<Result<ClipReceipt, Refusal>> {
  const owned = await publishedOwned(deps, input.lapId, input.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  if (input.parts.length === 0) {
    return err({ code: 'invalid_request', fields: [{ field: 'parts', code: 'empty' }] })
  }

  const key = clipKey(input.lapId)

  const upload = await deps.clipStore.resume(key, input.uploadId)
  const object = await upload.complete(input.parts)

  const head = await deps.clipStore.head(key, deps.policy.clipHeadBytes)
  if (head === null) {
    await deps.clipStore.delete(key)
    return err({ code: 'not_found' })
  }

  const checked = checkClipHead(head, object.bytes, deps.policy)
  if (!checked.ok) {
    await deps.clipStore.delete(key)
    return checked
  }

  const stored = await deps.lapRepository.sumClipBytes(input.accountId)
  const replacing = lap.clip?.bytes ?? 0
  if (stored - replacing + object.bytes > deps.policy.maxAccountClipBytes) {
    await deps.clipStore.delete(key)
    return err({ code: 'quota_exceeded' })
  }

  const attached = attachClip(lap, { key, bytes: object.bytes }, isoNow(deps))
  if (!attached.ok) {
    await deps.clipStore.delete(key)
    return attached
  }

  const saved = await save(deps, attached.value, lap.state)
  if (!saved.ok) {
    await deps.clipStore.delete(key)
    return saved
  }

  return ok({ bytes: object.bytes })
}

export async function openClip(
  deps: Deps,
  input: { viewerId: AccountId; lapId: string },
): Promise<Result<ClipStream, Refusal>> {
  const visible = await visibleLap(deps, input.lapId, input.viewerId)
  if (!visible.ok) return visible
  if (visible.value.clip === null) return err({ code: 'not_found' })

  const object = await deps.clipStore.stream(visible.value.clip.key)
  if (object === null) return err({ code: 'not_found' })
  return ok(object)
}

export async function putClipPart(
  deps: Deps,
  input: { accountId: AccountId; lapId: string; uploadId: string; partNumber: number; bytes: Uint8Array },
): Promise<Result<ClipPart, Refusal>> {
  const owned = await publishedOwned(deps, input.lapId, input.accountId)
  if (!owned.ok) return owned

  if (input.partNumber < 1 || input.bytes.byteLength === 0 || input.bytes.byteLength > deps.policy.clipPartBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'part', code: 'out_of_range' }] })
  }

  const upload = await deps.clipStore.resume(clipKey(input.lapId), input.uploadId)
  return ok(await upload.putPart(input.partNumber, input.bytes))
}
