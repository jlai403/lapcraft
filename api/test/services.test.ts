import { describe, expect, it } from 'vitest'
import type { Env } from '../src/config/env'
import { DEFAULT_POLICY } from '../src/config/limits'
import { createRequestServices } from '../src/main/services'

const bindings = { DB: {} as D1Database, OBJECTS: {} as R2Bucket } as Env['Bindings']

describe('createRequestServices', () => {
  it('builds every explicit request port', () => {
    const services = createRequestServices(bindings)

    expect(Object.keys(services).sort()).toEqual([
      'accountRepository',
      'adminQueries',
      'adminRepository',
      'auditLog',
      'clipStore',
      'clock',
      'communityQuery',
      'idGenerator',
      'lapRepository',
      'objectStore',
      'policy',
    ])
    expect(services.policy).toBe(DEFAULT_POLICY)
    expect(typeof services.clock.nowMs).toBe('function')
  })
})
