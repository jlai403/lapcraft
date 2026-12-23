import type { AccountId } from '../domain/core/account'

export type Env = {
  Bindings: {
    DB: D1Database
    OBJECTS: R2Bucket
    ASSETS: Fetcher
    ENVIRONMENT: 'development' | 'preview' | 'production'
    PASSKEYS_ENABLED: 'true' | 'false'
    BETTER_AUTH_SECRET: string
    BETTER_AUTH_URL: string
    AUTH_TRUSTED_ORIGINS: string
    AUTH_FROM_EMAIL: string
    OTP_DELIVERY: 'resend' | 'log'
    RESEND_API_KEY?: string
  }
  Variables: {
    account?: {
      id: AccountId
      email: string
    }
  }
}
