import { betterAuth, type BetterAuthOptions } from 'better-auth'
import { bearer } from 'better-auth/plugins/bearer'
import { emailOTP } from 'better-auth/plugins/email-otp'
import { passkey } from '@better-auth/passkey'
import type { Env } from '../config/env'
import {
  createOtpSender,
  resolveOtpDelivery,
  type OtpDelivery,
  type OtpMessage,
} from '../persistence/resend/email'

type AuthBindings = Pick<
  Env['Bindings'],
  | 'BETTER_AUTH_SECRET'
  | 'BETTER_AUTH_URL'
  | 'AUTH_TRUSTED_ORIGINS'
  | 'PASSKEYS_ENABLED'
  | 'OTP_DELIVERY'
  | 'RESEND_API_KEY'
  | 'AUTH_FROM_EMAIL'
>

export type AuthConfig = {
  secret: string
  baseURL: string
  passkeys: boolean
  trustedOrigins: string[]
  otp: OtpDelivery
}

export function parseTrustedOrigins(raw: string): string[] {
  const origins = raw
    .split(',')
    .map((origin) => origin.trim())
    .filter((origin) => origin.length > 0)
  if (origins.length === 0) {
    throw new Error('AUTH_TRUSTED_ORIGINS must list at least one origin')
  }
  for (const origin of origins) {
    let url: URL
    try {
      url = new URL(origin)
    } catch {
      throw new Error(`AUTH_TRUSTED_ORIGINS contains an invalid origin: ${origin}`)
    }
    if (url.origin !== origin) {
      throw new Error(`AUTH_TRUSTED_ORIGINS contains a non-origin value: ${origin}`)
    }
  }
  return origins
}

export function resolveAuthConfig(bindings: AuthBindings): AuthConfig {
  if (bindings.BETTER_AUTH_SECRET.length < 32) {
    throw new Error('BETTER_AUTH_SECRET must be at least 32 characters')
  }
  return {
    secret: bindings.BETTER_AUTH_SECRET,
    baseURL: bindings.BETTER_AUTH_URL,
    passkeys: bindings.PASSKEYS_ENABLED === 'true',
    trustedOrigins: parseTrustedOrigins(bindings.AUTH_TRUSTED_ORIGINS),
    otp: resolveOtpDelivery(bindings),
  }
}

type Options = {
  secret: string
  baseURL: string
  passkeys: boolean
  trustedOrigins: string[]
  sendOtp: (message: OtpMessage) => Promise<void>
}

/**
 * Shared by the Worker and the schema generator, so the migration can never miss a
 * table a plugin needs.
 */
export function authOptions(options: Options): BetterAuthOptions {
  return {
    appName: 'LapCraft',
    secret: options.secret,
    baseURL: options.baseURL,
    trustedOrigins: options.trustedOrigins,
    // No passwords. Email OTP on both clients; passkeys are the web default and
    // arrive on Android later.
    emailAndPassword: { enabled: false },
    // Per-isolate, so the Cloudflare rules on the API host are the real ceiling.
    // These stop one client from hammering the OTP endpoints.
    rateLimit: {
      enabled: true,
      window: 60,
      max: 60,
      customRules: {
        '/email-otp/send-verification-otp': { window: 60, max: 3 },
        '/sign-in/email-otp': { window: 60, max: 10 },
      },
    },
    session: {
      expiresIn: 60 * 60 * 24 * 30,
      updateAge: 60 * 60 * 24,
    },
    advanced: {
      // Cloudflare sets this on every request; without it Better Auth buckets
      // every client together when it cannot see an address.
      ipAddress: { ipAddressHeaders: ['cf-connecting-ip'] },
    },
    plugins: [
      bearer(),
      emailOTP({
        otpLength: 6,
        expiresIn: 300,
        storeOTP: 'hashed',
        sendVerificationOTP: async ({ email, otp }) => options.sendOtp({ email, otp }),
      }),
      ...(options.passkeys
        ? [passkey({ rpID: 'lapcraft.jlai.ca', rpName: 'LapCraft', origin: options.trustedOrigins })]
        : []),
    ],
  }
}

/** A fresh instance per request: bindings only exist inside one. */
export function createAuth(
  bindings: Env['Bindings'],
  sendOtp?: (message: OtpMessage) => Promise<void>,
) {
  const config = resolveAuthConfig(bindings)
  return betterAuth({
    ...authOptions({
      secret: config.secret,
      baseURL: config.baseURL,
      passkeys: config.passkeys,
      trustedOrigins: config.trustedOrigins,
      sendOtp: sendOtp ?? createOtpSender(config.otp),
    }),
    database: bindings.DB,
  })
}
