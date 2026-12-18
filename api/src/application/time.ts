import type { RequestServices } from './ports'

type ClockSource = Pick<RequestServices, 'clock'>

export function isoNow(services: ClockSource): string {
  return new Date(services.clock.nowMs()).toISOString()
}
