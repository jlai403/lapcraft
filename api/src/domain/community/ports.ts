import type { Lap } from './lap'

export type LapRepository = {
  findById(id: string): Promise<Lap | null>
  /** False when the id is already taken. */
  insert(lap: Lap): Promise<boolean>
  /** Conditional on the state the caller read. False means someone else moved it first. */
  update(lap: Lap, expectedState: string): Promise<boolean>
}

export type ObjectStore = {
  put(key: string, bytes: Uint8Array): Promise<{ sha256: string; bytes: number }>
  get(key: string): Promise<{ bytes: Uint8Array; sha256: string } | null>
  delete(key: string): Promise<void>
}

export function telemetryKey(lapId: string): string {
  return `laps/${lapId}/telemetry.gt7lap`
}
