import type { AccountId } from '../domain/core/account'

/** Bindings and per-request values every Worker entry point sees. */
export type Env = {
  Bindings: {
    DB: D1Database
    OBJECTS: R2Bucket
    ENVIRONMENT: 'development' | 'staging' | 'production'
    /** Staging runs with passkeys off: a shared RP ID would mix staging and production entries. */
    PASSKEYS_ENABLED: 'true' | 'false'
    BETTER_AUTH_SECRET: string
    BETTER_AUTH_URL: string
    AUTH_FROM_EMAIL: string
    /** Absent locally: the OTP is logged instead of sent. */
    RESEND_API_KEY?: string
  }
  Variables: {
    account?: {
      id: AccountId
      email: string
    }
  }
}
