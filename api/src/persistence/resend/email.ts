import type { Env } from '../../config/env'

export type OtpMessage = {
  email: string
  otp: string
}

type Bindings = Pick<Env['Bindings'], 'ENVIRONMENT' | 'RESEND_API_KEY' | 'AUTH_FROM_EMAIL'>

/**
 * Sends the sign-in code through Resend. With no key, staging and local runs log it
 * instead, so the flow is usable before email is configured. Production fails loudly:
 * a missing key must never silently drop a sign-in.
 */
export function createOtpSender(bindings: Bindings): (message: OtpMessage) => Promise<void> {
  return async ({ email, otp }) => {
    const key = bindings.RESEND_API_KEY
    if (key === undefined) {
      if (bindings.ENVIRONMENT === 'production') {
        throw new Error('RESEND_API_KEY is not set')
      }
      console.log(`[otp] ${email} ${otp}`)
      return
    }

    const response = await fetch('https://api.resend.com/emails', {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${key}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({
        from: bindings.AUTH_FROM_EMAIL,
        to: email,
        subject: 'Your LapCraft sign in code',
        text: [
          `Your LapCraft sign in code is ${otp}.`,
          'It expires in 5 minutes.',
          'If you did not ask for it, ignore this email.',
        ].join('\n'),
      }),
    })

    if (!response.ok) {
      throw new Error(`resend rejected the message with ${response.status}`)
    }
  }
}
