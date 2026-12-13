import type { AccountId } from '../core/account'
import type { Lap } from './lap'

export type LapRepository = {
  findById(id: string): Promise<Lap | null>
  /** False when the id is already taken. */
  insert(lap: Lap): Promise<boolean>
  /** Conditional on the state the caller read. False means someone else moved it first. */
  update(lap: Lap, expectedState: string): Promise<boolean>
  /** Everything this account stores as clips, for the storage cap. */
  sumClipBytes(ownerId: AccountId): Promise<number>
}

export type ObjectStore = {
  put(key: string, bytes: Uint8Array): Promise<{ sha256: string; bytes: number }>
  get(key: string): Promise<{ bytes: Uint8Array; sha256: string } | null>
  delete(key: string): Promise<void>
}

export type ClipPart = {
  partNumber: number
  etag: string
}

export type ClipUpload = {
  uploadId: string
  putPart(partNumber: number, bytes: Uint8Array): Promise<ClipPart>
  complete(parts: ClipPart[]): Promise<{ bytes: number }>
  abort(): Promise<void>
}

/** Multipart clips. A lap clip is far past the zone's request body limit, so it is uploaded in parts. */
export type ClipStore = {
  begin(key: string): Promise<ClipUpload>
  resume(key: string, uploadId: string): Promise<ClipUpload>
  head(key: string, bytes: number): Promise<Uint8Array | null>
  stream(key: string): Promise<{ body: ReadableStream; bytes: number } | null>
  delete(key: string): Promise<void>
}

export function telemetryKey(lapId: string): string {
  return `laps/${lapId}/telemetry.gt7lap`
}

export function clipKey(lapId: string): string {
  return `laps/${lapId}/clip.mp4`
}
