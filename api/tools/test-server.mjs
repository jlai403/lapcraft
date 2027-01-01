import { createRequire } from 'node:module'

const require = createRequire(import.meta.url)
const { createTestHarness } = require('wrangler')

const trustedOrigins =
  process.env.LAPCRAFT_TEST_TRUSTED_ORIGINS ??
  'http://localhost:4321,http://127.0.0.1:4321,http://localhost:4173,http://127.0.0.1:4173'

const server = createTestHarness({
  root: new URL('..', import.meta.url).pathname,
  workers: [
    {
      configPath: './wrangler.test.jsonc',
      vars: {
        ENVIRONMENT: 'development',
        PASSKEYS_ENABLED: process.env.LAPCRAFT_TEST_PASSKEYS === '1' ? 'true' : 'false',
        BETTER_AUTH_SECRET: 'test-secret-long-enough-for-better-auth-32',
        BETTER_AUTH_URL: process.env.LAPCRAFT_TEST_AUTH_URL ?? 'http://localhost:8787',
        AUTH_TRUSTED_ORIGINS: trustedOrigins,
        AUTH_FROM_EMAIL: 'sign-in@lapcraft.jlai.ca',
        OTP_DELIVERY: 'log',
      },
    },
  ],
})

const { url } = await server.listen()
const worker = server.getWorker()
await worker.applyD1Migrations('DB')
process.stdout.write(`READY ${url.toString().replace(/\/$/, '')}\n`)

const stop = async () => {
  await server.close()
  process.exit(0)
}

process.on('SIGTERM', () => {
  void stop()
})
process.on('SIGINT', () => {
  void stop()
})
process.stdin.resume()
process.stdin.on('close', () => {
  void stop()
})
