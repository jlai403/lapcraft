import type { RequestServices } from '../application/ports'
import type { Env } from '../config/env'
import type { Auth } from './auth'

export type AppEnv = {
  Bindings: Env['Bindings']
  Variables: Env['Variables'] & {
    services: RequestServices
    auth: Auth
  }
}
