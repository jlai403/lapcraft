import type { AccountId } from '../core/account'

export type BoardSort = 'fastest' | 'newest'

export type BoardKind = 'daily' | 'time-trial' | 'championship'

export const BOARD_KINDS: readonly BoardKind[] = ['daily', 'time-trial', 'championship']

export type BoardCursor = {
  sort: BoardSort
  key: string
  id: string
}

export type BoardQuery = {
  viewerId: AccountId
  q: string
  kind: BoardKind | null
  trackId: string | null
  carName: string | null
  sort: BoardSort
  after: BoardCursor | null
  limit: number
}

export type BoardEvent = {
  id: string
  kind: BoardKind
  label: string
  startMs: number | null
  endMs: number | null
}

export type BoardRow = {
  id: string
  lapTimeMs: number
  trackId: string
  trackLabel: string
  carName: string
  driverPsnId: string | null
  driverCountry: string | null
  capturedAt: string
  publishedAt: string | null
  event: BoardEvent | null
  hasClip: boolean
}

export type BoardPage = {
  rows: BoardRow[]
  next: BoardCursor | null
}

export type OwnLapCursor = {
  publishedAt: string
  id: string
}

export type OwnLapQuery = {
  ownerId: AccountId
  after: OwnLapCursor | null
  limit: number
}

export type OwnLapPage = {
  rows: BoardRow[]
  next: OwnLapCursor | null
}

export type CommunityQuery = {
  browse(query: BoardQuery): Promise<BoardPage>
  ownPublished(query: OwnLapQuery): Promise<OwnLapPage>
}
