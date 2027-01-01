import type { AccountHandle, AccountInput, LapHandle, LapInput } from '../support/fixtures'

export type ConformanceLapInput = Omit<LapInput, 'ownerId'> & { owner: string }

export type ConformanceStep = {
  as: string
  call: string
  args?: Record<string, unknown>
  expect: unknown
}

export type ConformanceCase = {
  id: string
  actors: Record<string, AccountInput>
  laps: Record<string, ConformanceLapInput>
  steps: readonly ConformanceStep[]
}

export type ConformanceStart = {
  actors: Record<string, AccountHandle>
  laps: Record<string, LapHandle>
}
