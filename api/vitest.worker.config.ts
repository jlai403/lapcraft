import { readFileSync } from 'node:fs'
import { cloudflareTest, readD1Migrations } from '@cloudflare/vitest-plugin'
import { defineConfig } from 'vitest/config'

const migrations = await readD1Migrations('./src/persistence/d1/migrations')
const lapBase64 = readFileSync('./test/fixtures/suzuka.gt7lap').toString('base64')

export default defineConfig({
  plugins: [
    cloudflareTest({
      wrangler: { configPath: './wrangler.jsonc' },
      miniflare: {
        bindings: {
          ENVIRONMENT: 'development',
          PASSKEYS_ENABLED: 'false',
          BETTER_AUTH_SECRET: 'test-secret-long-enough-for-better-auth-32',
          BETTER_AUTH_URL: 'http://localhost:8787',
          AUTH_TRUSTED_ORIGINS: 'https://app.lapcraft.jlai.ca,http://localhost:4321',
          AUTH_FROM_EMAIL: 'sign-in@lapcraft.jlai.ca',
          OTP_DELIVERY: 'log',
          TEST_MIGRATIONS: migrations,
          TEST_LAP_B64: lapBase64,
        },
      },
    }),
  ],
  test: {
    include: ['test/worker/**/*.test.ts'],
    testTimeout: 30_000,
    hookTimeout: 60_000,
  },
})
