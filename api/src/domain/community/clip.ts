import type { Policy } from '../policy'
import { err, ok, type Result } from '../core/result'
import type { Refusal } from '../refusal'

const FTYP = 'ftyp'

/**
 * Container level only. The head must open with an MP4 `ftyp` box and the declared
 * size must sit inside the policy. Codec and duration checks are deliberately absent:
 * a moov box may sit at the end of the file, and refusing a valid capture is worse
 * than accepting a clip the player will not open.
 */
export function checkClipHead(head: Uint8Array, bytes: number, policy: Policy): Result<null, Refusal> {
  if (bytes <= 0 || bytes > policy.maxClipBytes) {
    return err({ code: 'invalid_request', fields: [{ field: 'bytes', code: 'out_of_range' }] })
  }
  if (head.byteLength < 12) return err({ code: 'bad_clip', reason: 'bad_container' })

  const view = new DataView(head.buffer, head.byteOffset, head.byteLength)
  const boxBytes = view.getUint32(0)
  if (boxBytes < 8 || boxBytes > head.byteLength) return err({ code: 'bad_clip', reason: 'bad_container' })

  const type = String.fromCharCode(head[4] as number, head[5] as number, head[6] as number, head[7] as number)
  if (type !== FTYP) return err({ code: 'bad_clip', reason: 'bad_container' })

  return ok(null)
}
