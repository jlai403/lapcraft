import { env } from 'cloudflare:test'
import { describe, expect, it } from 'vitest'
import type { Env } from '../../src/config/env'
import { createApp } from '../../src/main/app'

const bindings = env as unknown as Env['Bindings']
const app = createApp()
const trustedOrigin = 'https://app.lapcraft.jlai.ca'

describe('cors', () => {
  it('answers preflight from a trusted origin with credentials', async () => {
    const response = await app.request(
      '/v1/admin/overview',
      {
        method: 'OPTIONS',
        headers: {
          Origin: trustedOrigin,
          'Access-Control-Request-Method': 'GET',
          'Access-Control-Request-Headers': 'content-type, authorization',
        },
      },
      bindings,
    )

    expect(response.status).toBe(204)
    expect(response.headers.get('Access-Control-Allow-Origin')).toBe(trustedOrigin)
    expect(response.headers.get('Access-Control-Allow-Credentials')).toBe('true')
    expect(response.headers.get('Vary')).toContain('Origin')
    expect(response.headers.get('Access-Control-Allow-Methods')).toContain('GET')
    expect(response.headers.get('Access-Control-Allow-Methods')).toContain('PATCH')
    expect(response.headers.get('Access-Control-Allow-Headers')).toContain('Content-Type')
    expect(response.headers.get('Access-Control-Allow-Headers')).toContain('Authorization')
  })

  it('answers preflight for auth endpoints', async () => {
    const response = await app.request(
      '/api/auth/sign-in/email-otp',
      {
        method: 'OPTIONS',
        headers: {
          Origin: trustedOrigin,
          'Access-Control-Request-Method': 'POST',
          'Access-Control-Request-Headers': 'content-type',
        },
      },
      bindings,
    )

    expect(response.status).toBe(204)
    expect(response.headers.get('Access-Control-Allow-Origin')).toBe(trustedOrigin)
    expect(response.headers.get('Access-Control-Allow-Credentials')).toBe('true')
  })

  it('adds cors headers to trusted origin responses', async () => {
    const response = await app.request('/v1/health', { headers: { Origin: trustedOrigin } }, bindings)

    expect(response.status).toBe(200)
    expect(response.headers.get('Access-Control-Allow-Origin')).toBe(trustedOrigin)
    expect(response.headers.get('Access-Control-Allow-Credentials')).toBe('true')
    expect(response.headers.get('Vary')).toContain('Origin')
  })

  it('omits cors headers for untrusted origins but still varies by origin', async () => {
    const response = await app.request('/v1/health', { headers: { Origin: 'https://evil.example' } }, bindings)

    expect(response.status).toBe(200)
    expect(response.headers.get('Access-Control-Allow-Origin')).toBeNull()
    expect(response.headers.get('Access-Control-Allow-Credentials')).toBeNull()
    expect(response.headers.get('Vary')).toContain('Origin')
  })

  it('varies by origin for requests without an origin header across api prefixes', async () => {
    const health = await app.request('/v1/health', {}, bindings)
    expect(health.status).toBe(200)
    expect(health.headers.get('Vary')).toContain('Origin')
    expect(health.headers.get('Access-Control-Allow-Origin')).toBeNull()

    const config = await app.request('/v1/auth/config', {}, bindings)
    expect(config.status).toBe(200)
    expect(config.headers.get('Vary')).toContain('Origin')

    const authPreflight = await app.request(
      '/api/auth/sign-in/email-otp',
      { method: 'OPTIONS', headers: { 'Access-Control-Request-Method': 'POST' } },
      bindings,
    )
    expect(authPreflight.status).toBe(403)
    expect(authPreflight.headers.get('Vary')).toContain('Origin')
  })

  it('rejects preflight from an unsupported origin', async () => {
    const response = await app.request(
      '/v1/admin/overview',
      {
        method: 'OPTIONS',
        headers: {
          Origin: 'https://evil.example',
          'Access-Control-Request-Method': 'GET',
        },
      },
      bindings,
    )

    expect(response.status).toBe(403)
    expect(response.headers.get('Access-Control-Allow-Origin')).toBeNull()
    expect(response.headers.get('Access-Control-Allow-Credentials')).toBeNull()
    expect(response.headers.get('Vary')).toContain('Origin')
  })

  it('does not trust the marketing origin', async () => {
    const marketingOrigin = 'https://lapcraft.jlai.ca'

    const preflight = await app.request(
      '/v1/admin/overview',
      {
        method: 'OPTIONS',
        headers: {
          Origin: marketingOrigin,
          'Access-Control-Request-Method': 'GET',
        },
      },
      bindings,
    )
    expect(preflight.status).toBe(403)
    expect(preflight.headers.get('Access-Control-Allow-Origin')).toBeNull()

    const health = await app.request('/v1/health', { headers: { Origin: marketingOrigin } }, bindings)
    expect(health.status).toBe(200)
    expect(health.headers.get('Access-Control-Allow-Origin')).toBeNull()
    expect(health.headers.get('Access-Control-Allow-Credentials')).toBeNull()
  })

  it('leaves health and auth config anonymous', async () => {
    const health = await app.request('/v1/health', {}, bindings)
    expect(health.status).toBe(200)

    const config = await app.request('/v1/auth/config', {}, bindings)
    expect(config.status).toBe(200)
    expect(config.headers.get('Cache-Control')).toBe('no-store')
    expect(await config.json()).toEqual({ passkeys: false })

    const passkeysOn = await app.request('/v1/auth/config', {}, { ...bindings, PASSKEYS_ENABLED: 'true' })
    expect(passkeysOn.status).toBe(200)
    expect(await passkeysOn.json()).toEqual({ passkeys: true })
  })
})
