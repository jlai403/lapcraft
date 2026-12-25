import type { OwnLapCursor, OwnLapPage } from '../domain/community/board'
import type { AccountId } from '../domain/core/account'
import type { RequestServices } from './ports'

type OwnLapServices = Pick<RequestServices, 'communityQuery'>

export const OWN_LAPS_PAGE_SIZE = 30
export const OWN_LAPS_MAX_PAGE_SIZE = 50

export type ListOwnLapsInput = {
  accountId: AccountId
  after: OwnLapCursor | null
  limit?: number
}

export function listOwnLaps(services: OwnLapServices, input: ListOwnLapsInput): Promise<OwnLapPage> {
  const limit = Math.min(Math.max(input.limit ?? OWN_LAPS_PAGE_SIZE, 1), OWN_LAPS_MAX_PAGE_SIZE)
  return services.communityQuery.ownPublished({
    ownerId: input.accountId,
    after: input.after,
    limit,
  })
}
