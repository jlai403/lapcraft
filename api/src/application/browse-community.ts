import type { BoardCursor, BoardPage, BoardQuery, BoardSort } from '../domain/community/board'
import type { AccountId } from '../domain/core/account'
import type { RequestServices } from './ports'

type BoardServices = Pick<RequestServices, 'communityQuery'>

export const BOARD_PAGE_SIZE = 30
export const BOARD_MAX_PAGE_SIZE = 50
export const BOARD_QUERY_MAX_CHARS = 64

export type BoardInput = {
  accountId: AccountId
  q: string
  kind: BoardQuery['kind']
  trackId: string | null
  carName: string | null
  sort: BoardSort
  after: BoardCursor | null
  limit?: number
}

export function browseCommunity(services: BoardServices, input: BoardInput): Promise<BoardPage> {
  const limit = Math.min(Math.max(input.limit ?? BOARD_PAGE_SIZE, 1), BOARD_MAX_PAGE_SIZE)
  return services.communityQuery.browse({
    viewerId: input.accountId,
    q: input.q.trim().slice(0, BOARD_QUERY_MAX_CHARS),
    kind: input.kind,
    trackId: input.trackId,
    carName: input.carName,
    sort: input.sort,
    after: input.after,
    limit,
  })
}
