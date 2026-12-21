import { afterEach, describe, expect, it, vi } from 'vitest'
import { createOtpSender } from '../src/persistence/resend/email'

describe('createOtpSender', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('sends branded mail with the LapCraft display name', async () => {
    let sentBody = ''
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, init?: RequestInit) => {
      sentBody = String(init?.body ?? '')
      return new Response('{}', { status: 200 })
    })
    vi.stubGlobal('fetch', fetchMock)

    const send = createOtpSender({ kind: 'resend', apiKey: 're_test', from: 'sign-in@lapcraft.jlai.ca' })
    await send({ email: 'driver@example.com', otp: '482913' })

    expect(fetchMock).toHaveBeenCalledOnce()
    const body = JSON.parse(sentBody) as Record<string, unknown>
    expect(body.from).toBe('LapCraft <sign-in@lapcraft.jlai.ca>')
    expect(body.to).toBe('driver@example.com')
    expect(body.subject).toBe('Your LapCraft sign in code')
    expect(body.text).toContain('482913')
    expect(body.html).toContain('482913')
  })
})
