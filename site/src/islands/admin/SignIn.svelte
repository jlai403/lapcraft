<script lang="ts">
  import { onMount } from 'svelte'
  import { authClient, passkeysEnabled } from '../../lib/admin/auth'

  interface Props {
    onSignedIn: () => void
  }

  let { onSignedIn }: Props = $props()

  let email = $state('')
  let code = $state('')
  let step = $state<'email' | 'code'>('email')
  let sending = $state(false)
  let verifying = $state(false)
  let passkeyBusy = $state(false)
  let passkeysAvailable = $state(false)
  let error = $state('')
  let notice = $state('')

  function errorCodeOf(value: unknown): string {
    if (typeof value !== 'object' || value === null || !('code' in value)) return ''
    const codeValue = (value as { code?: unknown }).code
    return typeof codeValue === 'string' ? codeValue : ''
  }

  onMount(() => {
    let active = true
    void passkeysEnabled().then((available) => {
      if (active) passkeysAvailable = available
    })
    return () => {
      active = false
    }
  })

  async function requestCode(): Promise<void> {
    error = ''
    notice = ''
    const target = email.trim()
    if (target.length === 0) {
      error = 'Enter your email address.'
      return
    }
    sending = true
    try {
      const result = await authClient.emailOtp.sendVerificationOtp({ email: target, type: 'sign-in' })
      if (result.error) {
        error = 'Could not send the code. Check the email address and try again.'
        return
      }
      step = 'code'
      notice = 'Code sent. Check your email.'
    } catch {
      error = 'Could not send the code. Check the email address and try again.'
    } finally {
      sending = false
    }
  }

  async function verifyCode(): Promise<void> {
    error = ''
    const target = email.trim()
    const otp = code.trim()
    if (otp.length === 0) {
      error = 'Enter the code from your email.'
      return
    }
    verifying = true
    try {
      const result = await authClient.signIn.emailOtp({ email: target, otp })
      if (result.error) {
        const codeValue = errorCodeOf(result.error)
        error =
          codeValue === 'INVALID_OTP' || codeValue === 'OTP_EXPIRED'
            ? 'The code is wrong or has expired.'
            : 'Could not sign in. Try again.'
        return
      }
      onSignedIn()
    } catch {
      error = 'Could not sign in. Try again.'
    } finally {
      verifying = false
    }
  }

  async function signInWithPasskey(): Promise<void> {
    error = ''
    passkeyBusy = true
    try {
      const result = await authClient.signIn.passkey()
      if (result.error) {
        const codeValue = errorCodeOf(result.error)
        error = codeValue === 'AUTH_CANCELLED' ? 'Passkey sign in was cancelled.' : 'Passkey sign in did not finish.'
        return
      }
      onSignedIn()
    } catch {
      error = 'Passkey sign in did not finish.'
    } finally {
      passkeyBusy = false
    }
  }

  function changeEmail(): void {
    step = 'email'
    code = ''
    error = ''
    notice = ''
  }
</script>

<section class="paper-card sign-in-card" aria-labelledby="sign-in-title">
  <p class="admin-kicker">Admin console</p>
  <h2 id="sign-in-title">Sign in</h2>
  <p class="sign-in-lede">Use the email on your admin account. We send a six digit code.</p>

  {#if step === 'email'}
    <form
      class="sign-in-form"
      onsubmit={(event) => {
        event.preventDefault()
        void requestCode()
      }}
    >
      <div class="paper-field">
        <label class="paper-label" for="sign-in-email">Email</label>
        <input
          id="sign-in-email"
          class="paper-input"
          name="email"
          type="email"
          autocomplete="email"
          placeholder="name@example.com"
          bind:value={email}
          required
        />
      </div>
      <button class="paper-btn primary" type="submit" disabled={sending}>
        {sending ? 'Sending code...' : 'Send code'}
      </button>
    </form>
  {:else}
    <p class="paper-notice" role="status">{notice}</p>
    <form
      class="sign-in-form"
      onsubmit={(event) => {
        event.preventDefault()
        void verifyCode()
      }}
    >
      <div class="paper-field">
        <label class="paper-label" for="sign-in-code">Verification code</label>
        <input
          id="sign-in-code"
          class="paper-input"
          name="code"
          inputmode="numeric"
          autocomplete="one-time-code"
          maxlength="6"
          bind:value={code}
          required
        />
      </div>
      <button class="paper-btn primary" type="submit" disabled={verifying}>
        {verifying ? 'Signing in...' : 'Sign in'}
      </button>
      <button class="paper-btn ghost" type="button" onclick={changeEmail} disabled={verifying}>
        Use a different email
      </button>
    </form>
  {/if}

  {#if error}
    <p class="paper-error" role="alert">{error}</p>
  {/if}

  {#if passkeysAvailable}
    <div class="sign-in-divider"><span>or</span></div>
    <button
      class="paper-btn"
      type="button"
      onclick={() => void signInWithPasskey()}
      disabled={passkeyBusy}
    >
      {passkeyBusy ? 'Waiting for passkey...' : 'Sign in with a passkey'}
    </button>
  {/if}
</section>
