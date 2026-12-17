import type { Env } from '../../config/env'

export type OtpMessage = {
  email: string
  otp: string
}

type OtpBindings = Pick<Env['Bindings'], 'OTP_DELIVERY' | 'RESEND_API_KEY' | 'AUTH_FROM_EMAIL'>

export type OtpDelivery =
  | { kind: 'log' }
  | { kind: 'resend'; apiKey: string; from: string }

export function resolveOtpDelivery(bindings: OtpBindings): OtpDelivery {
  if (bindings.OTP_DELIVERY === 'log') return { kind: 'log' }
  if (bindings.OTP_DELIVERY !== 'resend') {
    throw new Error(`Unknown OTP_DELIVERY: ${String(bindings.OTP_DELIVERY)}`)
  }
  const apiKey = bindings.RESEND_API_KEY
  if (apiKey === undefined || apiKey.length === 0) {
    throw new Error('RESEND_API_KEY is required when OTP_DELIVERY=resend')
  }
  return { kind: 'resend', apiKey, from: bindings.AUTH_FROM_EMAIL }
}

export function createOtpSender(delivery: OtpDelivery): (message: OtpMessage) => Promise<void> {
  return async ({ email, otp }) => {
    if (delivery.kind === 'log') {
      console.log(`[otp] ${email} ${otp}`)
      return
    }

    const response = await fetch('https://api.resend.com/emails', {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${delivery.apiKey}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({
        from: delivery.from,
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
