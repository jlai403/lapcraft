import type { Deps } from './ports'

export function isoNow(deps: Deps): string {
  return new Date(deps.clock.nowMs()).toISOString()
}
