import { betterAuth } from 'better-auth'
import { DatabaseSync } from 'node:sqlite'
import { authOptions } from './src/main/auth'

/**
 * Schema generation only. `bunx auth@latest generate --config auth.config.ts` reads
 * this, so the options are the same ones the Worker runs. The in-memory database is
 * never connected to anything.
 */
export const auth = betterAuth({
  ...authOptions({
    secret: 'schema-generation-only-secret-32-characters',
    baseURL: 'http://localhost:8787',
    passkeys: true,
    trustedOrigins: ['http://localhost:4321'],
    sendOtp: async () => {},
  }),
  database: new DatabaseSync(':memory:'),
})
