export type OtpEmailContent = {
  subject: string
  text: string
  html: string
}

const FONT_SANS = "'Geist Sans', -apple-system, BlinkMacSystemFont, 'Segoe UI', Arial, sans-serif"
const FONT_MONO = "'Geist Mono', ui-monospace, 'SFMono-Regular', Consolas, monospace"

export function renderOtpEmail(otp: string): OtpEmailContent {
  const subject = 'Your LapCraft sign in code'
  const text = [
    `Your LapCraft sign in code is ${otp}.`,
    'It expires in 5 minutes.',
    'If you did not ask for it, ignore this email.',
  ].join('\n')

  const html = `<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta name="color-scheme" content="dark" />
    <meta name="supported-color-schemes" content="dark" />
    <title>${subject}</title>
  </head>
  <body style="margin:0;padding:0;background-color:#0d1114;color:#f8fafc;font-family:${FONT_SANS};">
    <div style="display:none;max-height:0;overflow:hidden;opacity:0;mso-hide:all;">Your LapCraft sign in code expires in 5 minutes.</div>
    <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;background-color:#0d1114;">
      <tr>
        <td align="center" style="padding:32px 16px;">
          <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:520px;">
            <tr>
              <td style="padding:0 4px 18px 4px;">
                <table role="presentation" cellpadding="0" cellspacing="0" border="0">
                  <tr>
                    <td valign="middle" style="padding-right:10px;">
                      <img src="https://lapcraft.jlai.ca/icon-128.png" width="28" height="28" alt="LapCraft" style="display:block;width:28px;height:28px;border:0;border-radius:6px;" />
                    </td>
                    <td valign="middle" style="font-family:${FONT_SANS};font-size:18px;line-height:24px;font-weight:700;color:#f8fafc;">
                      LapCraft
                    </td>
                  </tr>
                </table>
              </td>
            </tr>
            <tr>
              <td style="background-color:#10161a;border:1px solid #1a2226;border-radius:12px;overflow:hidden;">
                <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;">
                  <tr>
                    <td width="33.33%" height="4" style="width:33.33%;height:4px;line-height:4px;font-size:0;background-color:#34d399;">&nbsp;</td>
                    <td width="33.33%" height="4" style="width:33.33%;height:4px;line-height:4px;font-size:0;background-color:#38bdf8;">&nbsp;</td>
                    <td width="33.34%" height="4" style="width:33.34%;height:4px;line-height:4px;font-size:0;background-color:#fbbf24;">&nbsp;</td>
                  </tr>
                  <tr>
                    <td style="padding:32px 28px 30px 28px;">
                      <p style="margin:0 0 10px;font-family:${FONT_MONO};font-size:11px;line-height:16px;font-weight:600;letter-spacing:0.18em;text-transform:uppercase;color:#94a3b8;">
                        Sign in code
                      </p>
                      <h1 style="margin:0 0 10px;font-family:${FONT_SANS};font-size:25px;line-height:30px;font-weight:900;letter-spacing:-0.02em;color:#f8fafc;">
                        Your sign in code
                      </h1>
                      <p style="margin:0 0 24px;font-family:${FONT_SANS};font-size:15px;line-height:24px;color:#94a3b8;">
                        Enter this code to sign in to LapCraft. It expires in 5 minutes.
                      </p>
                      <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;">
                        <tr>
                          <td align="center" style="background-color:#0a0e10;border:1px solid #2c3944;border-radius:12px;padding:18px 12px 18px 20px;">
                            <span style="font-family:${FONT_MONO};font-size:34px;line-height:40px;font-weight:600;letter-spacing:8px;color:#34d399;">${otp}</span>
                          </td>
                        </tr>
                      </table>
                      <p style="margin:24px 0 0;font-family:${FONT_SANS};font-size:12px;line-height:18px;color:#64748b;">
                        If you did not ask for it, ignore this email.
                      </p>
                    </td>
                  </tr>
                </table>
              </td>
            </tr>
          </table>
        </td>
      </tr>
    </table>
  </body>
</html>`

  return { subject, text, html }
}
