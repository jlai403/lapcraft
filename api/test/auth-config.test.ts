import { describe, expect, it } from 'vitest'
import { resolveAuthConfig } from '../src/main/auth'

const bindings = {
  ENVIRONMENT: 'production' as const,
  BETTER_AUTH_SECRET: 'test-secret-at-least-32-characters-long',
  BETTER_AUTH_URL: 'https://api.lapcraft.jlai.ca',
  AUTH_TRUSTED_ORIGINS: 'https://lapcraft.jlai.ca, https://app.lapcraft.jlai.ca',
  PASSKEYS_ENABLED: 'true' as const,
  OTP_DELIVERY: 'resend' as const,
  RESEND_API_KEY: 're_test_key',
  AUTH_FROM_EMAIL: 'sign-in@lapcraft.jlai.ca',
}

describe('resolveAuthConfig', () => {
  it('reads origins and passkeys from explicit bindings', () => {
    const config = resolveAuthConfig(bindings)

    expect(config.secret).toBe(bindings.BETTER_AUTH_SECRET)
    expect(config.baseURL).toBe('https://api.lapcraft.jlai.ca')
    expect(config.passkeys).toBe(true)
    expect(config.trustedOrigins).toEqual(['https://lapcraft.jlai.ca', 'https://app.lapcraft.jlai.ca'])
    expect(config.otp).toEqual({ kind: 'resend', apiKey: 're_test_key', from: 'sign-in@lapcraft.jlai.ca' })
  })

  it('rejects a short secret in every environment', () => {
    expect(() => resolveAuthConfig({ ...bindings, BETTER_AUTH_SECRET: 'too-short' })).toThrow(
      'BETTER_AUTH_SECRET must be at least 32 characters',
    )
  })

  it('requires a Resend key when delivery is resend', () => {
    expect(() => resolveAuthConfig({ ...bindings, RESEND_API_KEY: undefined })).toThrow(
      'RESEND_API_KEY is required when OTP_DELIVERY=resend',
    )
  })

  it('allows log delivery without a Resend key', () => {
    const config = resolveAuthConfig({ ...bindings, OTP_DELIVERY: 'log', RESEND_API_KEY: undefined })

    expect(config.otp).toEqual({ kind: 'log' })
  })

  it('rejects empty and invalid origins', () => {
    expect(() => resolveAuthConfig({ ...bindings, AUTH_TRUSTED_ORIGINS: ' ' })).toThrow(
      'AUTH_TRUSTED_ORIGINS must list at least one origin',
    )
    expect(() => resolveAuthConfig({ ...bindings, AUTH_TRUSTED_ORIGINS: 'https://lapcraft.jlai.ca/path' })).toThrow(
      'AUTH_TRUSTED_ORIGINS contains a non-origin value: https://lapcraft.jlai.ca/path',
    )
  })

  it('enables cross-subdomain cookies only for the production API host', () => {
    const production = resolveAuthConfig({
      ...bindings,
      ENVIRONMENT: 'production',
      BETTER_AUTH_URL: 'https://api.lapcraft.jlai.ca',
    })
    expect(production.crossSubDomainCookies).toEqual({ enabled: true, domain: '.lapcraft.jlai.ca' })

    const local = resolveAuthConfig({
      ...bindings,
      ENVIRONMENT: 'development',
      BETTER_AUTH_URL: 'http://localhost:8787',
    })
    expect(local.crossSubDomainCookies).toEqual({ enabled: false })

    const preview = resolveAuthConfig({
      ...bindings,
      ENVIRONMENT: 'preview',
      BETTER_AUTH_URL: 'https://preview.api.lapcraft.jlai.ca',
    })
    expect(preview.crossSubDomainCookies).toEqual({ enabled: false })

    const productionLocalhost = resolveAuthConfig({
      ...bindings,
      ENVIRONMENT: 'production',
      BETTER_AUTH_URL: 'http://localhost:8787',
    })
    expect(productionLocalhost.crossSubDomainCookies).toEqual({ enabled: false })

    const previewProductionHost = resolveAuthConfig({
      ...bindings,
      ENVIRONMENT: 'preview',
      BETTER_AUTH_URL: 'https://api.lapcraft.jlai.ca',
    })
    expect(previewProductionHost.crossSubDomainCookies).toEqual({ enabled: false })
  })
})
