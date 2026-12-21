import { describe, expect, it } from 'vitest'
import { renderOtpEmail } from '../src/persistence/resend/otp-email'

describe('renderOtpEmail', () => {
  it('renders the subject and plain text fallback', () => {
    const email = renderOtpEmail('482913')

    expect(email.subject).toBe('Your LapCraft sign in code')
    expect(email.text).toBe(
      [
        'Your LapCraft sign in code is 482913.',
        'It expires in 5 minutes.',
        'If you did not ask for it, ignore this email.',
      ].join('\n'),
    )
  })

  it('renders the branded html with the code and icon', () => {
    const html = renderOtpEmail('482913').html

    expect(html).toContain('482913')
    expect(html).toContain('Your LapCraft sign in code expires in 5 minutes.')
    expect(html).toContain('Enter this code to sign in to LapCraft. It expires in 5 minutes.')
    expect(html).toContain('If you did not ask for it, ignore this email.')
    expect(html).toContain('https://lapcraft.jlai.ca/icon-128.png')
    expect(html).toContain('background-color:#0d1114')
    expect(html).toContain('color:#34d399')
    expect([...html.matchAll(/(?:src|href)="([^"]+)"/g)].map((match) => match[1])).toEqual([
      'https://lapcraft.jlai.ca/icon-128.png',
    ])
  })
})
