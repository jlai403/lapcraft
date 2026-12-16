import type { AccountId } from '../domain/core/account'

/** Bindings and per-request values every Worker entry point sees. */
export type Env = {
  Bindings: {
    DB: D1Database
    OBJECTS: R2Bucket
    ENVIRONMENT: 'development' | 'preview' | 'production'
    /** Preview runs with passkeys off: a shared RP ID would mix preview and production entries. */
    PASSKEYS_ENABLED: 'true' | 'false'
    BETTER_AUTH_SECRET: string
    BETTER_AUTH_URL: string
    /** Comma-separated browser origins allowed to call auth, including localhost only in development. */
    AUTH_TRUSTED_ORIGINS: string
    AUTH_FROM_EMAIL: string
    OTP_DELIVERY: 'resend' | 'log'
    /** Required when OTP_DELIVERY is resend. */
    RESEND_API_KEY?: string
  }
  Variables: {
    account?: {
      id: AccountId
      email: string
    }
  }
}
