import { betterAuth } from 'better-auth'
import { DatabaseSync } from 'node:sqlite'
import { authOptions } from './src/main/auth'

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
