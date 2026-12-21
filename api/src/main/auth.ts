import { APIError, betterAuth, type BetterAuthOptions } from 'better-auth'
import { bearer } from 'better-auth/plugins/bearer'
import { emailOTP } from 'better-auth/plugins/email-otp'
import { passkey } from '@better-auth/passkey'
import type { Env } from '../config/env'
import { accountId } from '../domain/core/account'
import type { Auth } from '../http/auth'
import { d1AdminRepository } from '../persistence/d1/admin-repository'
import {
  createOtpSender,
  resolveOtpDelivery,
  type OtpDelivery,
  type OtpMessage,
} from '../persistence/resend/email'

type AuthBindings = Pick<
  Env['Bindings'],
  | 'ENVIRONMENT'
  | 'BETTER_AUTH_SECRET'
  | 'BETTER_AUTH_URL'
  | 'AUTH_TRUSTED_ORIGINS'
  | 'PASSKEYS_ENABLED'
  | 'OTP_DELIVERY'
  | 'RESEND_API_KEY'
  | 'AUTH_FROM_EMAIL'
>

export type CrossSubDomainCookies = { enabled: true; domain: string } | { enabled: false }

export type AuthConfig = {
  secret: string
  baseURL: string
  passkeys: boolean
  trustedOrigins: string[]
  otp: OtpDelivery
  crossSubDomainCookies: CrossSubDomainCookies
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

function resolveCrossSubDomainCookies(bindings: AuthBindings): CrossSubDomainCookies {
  if (bindings.ENVIRONMENT !== 'production') return { enabled: false }
  const host = new URL(bindings.BETTER_AUTH_URL).hostname
  if (host !== 'api.lapcraft.jlai.ca') return { enabled: false }
  return { enabled: true, domain: '.lapcraft.jlai.ca' }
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
    crossSubDomainCookies: resolveCrossSubDomainCookies(bindings),
  }
}

type Options = {
  secret: string
  baseURL: string
  passkeys: boolean
  trustedOrigins: string[]
  sendOtp: (message: OtpMessage) => Promise<void>
  crossSubDomainCookies?: CrossSubDomainCookies
  isSuspended?: (userId: string) => Promise<boolean>
}

export function authOptions(options: Options): BetterAuthOptions {
  const isSuspended = options.isSuspended
  const crossSubDomainCookies = options.crossSubDomainCookies ?? { enabled: false }
  return {
    appName: 'LapCraft',
    secret: options.secret,
    baseURL: options.baseURL,
    trustedOrigins: options.trustedOrigins,
    emailAndPassword: { enabled: false },
    // Per-isolate; Cloudflare rules on the API host are the real ceiling.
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
      crossSubDomainCookies,
      // Cloudflare sets cf-connecting-ip; Better Auth buckets all clients together without it.
      ipAddress: { ipAddressHeaders: ['cf-connecting-ip'] },
    },
    ...(isSuspended === undefined
      ? {}
      : {
          databaseHooks: {
            session: {
              create: {
                before: async (session) => {
                  if (await isSuspended(session.userId)) {
                    throw APIError.from('FORBIDDEN', {
                      message: 'Account suspended',
                      code: 'ACCOUNT_SUSPENDED',
                    })
                  }
                },
              },
            },
          },
        }),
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

export function createAuth(
  bindings: Env['Bindings'],
  sendOtp?: (message: OtpMessage) => Promise<void>,
): Auth {
  const config = resolveAuthConfig(bindings)
  const adminRepository = d1AdminRepository(bindings.DB)
  const instance = betterAuth({
    ...authOptions({
      secret: config.secret,
      baseURL: config.baseURL,
      passkeys: config.passkeys,
      trustedOrigins: config.trustedOrigins,
      sendOtp: sendOtp ?? createOtpSender(config.otp),
      crossSubDomainCookies: config.crossSubDomainCookies,
      isSuspended: async (userId) => {
        const id = accountId(userId)
        return id !== null && adminRepository.isSuspended(id)
      },
    }),
    database: bindings.DB,
  })

  return {
    async accountFor(headers) {
      const session = await instance.api.getSession({ headers })
      if (session === null) return null
      const id = accountId(session.user.id)
      if (id === null) return null
      return { id, email: session.user.email }
    },
    async handle(request) {
      return instance.handler(request)
    },
  }
}
