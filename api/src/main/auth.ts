import { betterAuth, type BetterAuthOptions } from 'better-auth'
import { bearer } from 'better-auth/plugins/bearer'
import { emailOTP } from 'better-auth/plugins/email-otp'
import { passkey } from '@better-auth/passkey'
import type { Env } from '../config/env'
import { createOtpSender, type OtpMessage } from '../persistence/resend/email'

const SITE_ORIGINS = ['https://lapcraft.jlai.ca', 'https://app.lapcraft.jlai.ca']

/** The web app runs on localhost in development; staging and production do not. */
export function trustedOrigins(environment: Env['Bindings']['ENVIRONMENT']): string[] {
  return environment === 'production' ? [...SITE_ORIGINS] : [...SITE_ORIGINS, 'http://localhost:4321']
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
        ? [passkey({ rpID: 'lapcraft.jlai.ca', rpName: 'LapCraft', origin: SITE_ORIGINS })]
        : []),
    ],
  }
}

/** A fresh instance per request: bindings only exist inside one. */
export function createAuth(
  bindings: Env['Bindings'],
  sendOtp: (message: OtpMessage) => Promise<void> = createOtpSender(bindings),
) {
  if (bindings.ENVIRONMENT === 'production' && bindings.BETTER_AUTH_SECRET.length < 32) {
    throw new Error('BETTER_AUTH_SECRET must be at least 32 characters in production')
  }

  return betterAuth({
    ...authOptions({
      secret: bindings.BETTER_AUTH_SECRET,
      baseURL: bindings.BETTER_AUTH_URL,
      passkeys: bindings.PASSKEYS_ENABLED === 'true',
      trustedOrigins: trustedOrigins(bindings.ENVIRONMENT),
      sendOtp,
    }),
    database: bindings.DB,
  })
}
