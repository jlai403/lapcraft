import { createAuthClient } from 'better-auth/client'
import { emailOTPClient } from 'better-auth/client/plugins'
import { passkeyClient } from '@better-auth/passkey/client'
import { apiBaseUrl } from './api'

export const authClient = createAuthClient({
  baseURL: apiBaseUrl(),
  plugins: [emailOTPClient(), passkeyClient()],
})

export async function passkeysEnabled(fetchImpl: typeof fetch = fetch): Promise<boolean> {
  try {
    const response = await fetchImpl(`${apiBaseUrl()}/v1/auth/config`, {
      credentials: 'include',
    })
    if (!response.ok) return false
    const body: unknown = await response.json()
    if (typeof body !== 'object' || body === null) return false
    return (body as { passkeys?: unknown }).passkeys === true
  } catch {
    return false
  }
}
