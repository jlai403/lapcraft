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

/** Start a multipart upload. The caller keeps the upload id and sends the parts. */
export async function beginClipUpload(
  deps: Deps,
  command: { accountId: AccountId; lapId: string; bytes: number },
): Promise<Result<ClipTicket, Refusal>> {
  const owned = await publishedOwned(deps, command.lapId, command.accountId)
  if (!owned.ok) return owned

  if (command.bytes <= 0 || command.bytes > deps.policy.maxClipBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'bytes', code: 'out_of_range' }] })
  }

  const stored = await deps.laps.sumClipBytes(command.accountId)
  const replacing = owned.value.clip?.bytes ?? 0
  if (stored - replacing + command.bytes > deps.policy.maxAccountClipBytes) {
    return err({ code: 'quota_exceeded' })
  }

  const upload = await deps.clips.begin(clipKey(command.lapId))
  return ok({
    uploadId: upload.uploadId,
    partBytes: deps.policy.clipPartBytes,
    maxBytes: deps.policy.maxClipBytes,
  })
}

/** Assemble the parts, check the container, then attach the clip to the published lap. */
export async function completeClipUpload(
  deps: Deps,
  command: {
    accountId: AccountId
    lapId: string
    uploadId: string
    parts: ClipPart[]
    bytes: number
  },
): Promise<Result<ClipReceipt, Refusal>> {
  const owned = await publishedOwned(deps, command.lapId, command.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  if (command.parts.length === 0) {
    return err({ code: 'invalid_request', fields: [{ field: 'parts', code: 'empty' }] })
  }

  const key = clipKey(command.lapId)

  // The parts are invisible until they are assembled, so the container check runs
  // on the finished object and a refusal deletes it.
  const upload = await deps.clips.resume(key, command.uploadId)
  const object = await upload.complete(command.parts)

  const head = await deps.clips.head(key, deps.policy.clipHeadBytes)
  if (head === null) {
    await deps.clips.delete(key)
    return err({ code: 'not_found' })
  }

  const checked = checkClipHead(head, object.bytes, deps.policy)
  if (!checked.ok) {
    await deps.clips.delete(key)
    return checked
  }

  const stored = await deps.laps.sumClipBytes(command.accountId)
  const replacing = lap.clip?.bytes ?? 0
  if (stored - replacing + object.bytes > deps.policy.maxAccountClipBytes) {
    await deps.clips.delete(key)
    return err({ code: 'quota_exceeded' })
  }

  const attached = attachClip(lap, { key, bytes: object.bytes }, isoNow(deps))
  if (!attached.ok) {
    await deps.clips.delete(key)
    return attached
  }

  const saved = await save(deps, attached.value, lap.state)
  if (!saved.ok) {
    await deps.clips.delete(key)
    return saved
  }

  return ok({ bytes: object.bytes })
}

/** Stream a clip back to the owner or any signed-in account. The player downloads it, never plays from the server. */
export async function openClip(
  deps: Deps,
  command: { viewerId: AccountId; lapId: string },
): Promise<Result<ClipStream, Refusal>> {
  const visible = await visibleLap(deps, command.lapId, command.viewerId)
  if (!visible.ok) return visible
  if (visible.value.clip === null) return err({ code: 'not_found' })

  const object = await deps.clips.stream(visible.value.clip.key)
  if (object === null) return err({ code: 'not_found' })
  return ok(object)
}

/** One part of an upload. Ownership is checked before the bytes are handed to R2. */
export async function putClipPart(
  deps: Deps,
  command: { accountId: AccountId; lapId: string; uploadId: string; partNumber: number; bytes: Uint8Array },
): Promise<Result<ClipPart, Refusal>> {
  const owned = await publishedOwned(deps, command.lapId, command.accountId)
  if (!owned.ok) return owned

  if (command.partNumber < 1 || command.bytes.byteLength === 0 || command.bytes.byteLength > deps.policy.clipPartBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'part', code: 'out_of_range' }] })
  }

  const upload = await deps.clips.resume(clipKey(command.lapId), command.uploadId)
  return ok(await upload.putPart(command.partNumber, command.bytes))
}
