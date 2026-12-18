import type { AccountId } from '../core/account'
import type { Lap } from './lap'

export type LapRepository = {
  findById(id: string): Promise<Lap | null>
  insert(lap: Lap): Promise<boolean>
  update(lap: Lap, expectedState: string): Promise<boolean>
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

export type ClipStore = {
  begin(key: string): Promise<ClipUpload>
  resume(key: string, uploadId: string): Promise<ClipUpload>
  head(key: string, bytes: number): Promise<Uint8Array | null>
  stream(key: string): Promise<{ body: ReadableStream; bytes: number } | null>
  delete(key: string): Promise<void>
}

export function telemetryKey(ownerId: AccountId, lapId: string): string {
  return `accounts/${ownerId}/laps/${lapId}/telemetry.gt7lap`
}

export function clipKey(ownerId: AccountId, lapId: string): string {
  return `accounts/${ownerId}/laps/${lapId}/clip.mp4`
}
