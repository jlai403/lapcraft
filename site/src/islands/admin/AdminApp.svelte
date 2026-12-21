<script lang="ts">
  import { onMount } from 'svelte'
  import { authClient } from '../../lib/admin/auth'
  import { AdminApiError, apiBaseUrl, createAdminApi, type AdminApi } from '../../lib/admin/api'
  import AccountDetail from './AccountDetail.svelte'
  import AccountsView from './AccountsView.svelte'
  import AdminsView from './AdminsView.svelte'
  import AuditView from './AuditView.svelte'
  import Dashboard from './Dashboard.svelte'
  import LapDetail from './LapDetail.svelte'
  import LapsView from './LapsView.svelte'
  import PaperBadge from './PaperBadge.svelte'
  import SignIn from './SignIn.svelte'

  type Route =
    | { name: 'overview' | 'laps' | 'accounts' | 'admins' | 'audit' | 'not-found' }
    | { name: 'lap' | 'account'; id: string }

  type Access = 'signed-out' | 'checking' | 'granted' | 'denied' | 'suspended' | 'error'

  const api: AdminApi = createAdminApi(apiBaseUrl())

  let route = $state<Route>({ name: 'overview' })
  let checking = $state(true)
  let signedIn = $state(false)
  let sessionEmail = $state('')
  let access = $state<Access>('signed-out')
  let loadError = $state('')
  let signOutError = $state('')
  let bootError = $state('')
  let signingOut = $state(false)

  const showNav = $derived(signedIn && access === 'granted' && !checking)

  function decodeSegment(value: string): string {
    try {
      return decodeURIComponent(value)
    } catch {
      return value
    }
  }

  function parseHash(hash: string): Route {
    const raw = hash.replace(/^#/, '') || '/'
    const path = raw.split('?')[0] ?? '/'
    const segments = path
      .split('/')
      .filter((part) => part.length > 0)
      .map(decodeSegment)
    const first = segments[0]
    const second = segments[1]
    if (segments.length === 0) return { name: 'overview' }
    if (segments.length === 1) {
      if (first === 'laps') return { name: 'laps' }
      if (first === 'accounts') return { name: 'accounts' }
      if (first === 'admins') return { name: 'admins' }
      if (first === 'audit') return { name: 'audit' }
      return { name: 'not-found' }
    }
    if (segments.length === 2 && second) {
      if (first === 'laps') return { name: 'lap', id: second }
      if (first === 'accounts') return { name: 'account', id: second }
    }
    return { name: 'not-found' }
  }

  function syncRoute(): void {
    route = parseHash(window.location.hash)
  }

  function sessionOf(data: unknown): { email: string } | null {
    if (typeof data !== 'object' || data === null) return null
    const user = (data as { user?: unknown }).user
    if (typeof user !== 'object' || user === null) return null
    const email = (user as { email?: unknown }).email
    if (typeof email !== 'string') return null
    return { email }
  }

  async function checkAccess(): Promise<void> {
    checking = true
    loadError = ''
    try {
      await api.overview()
      access = 'granted'
    } catch (error) {
      if (error instanceof AdminApiError && (error.status === 404 || error.code === 'not_found')) {
        access = 'denied'
        return
      }
      if (error instanceof AdminApiError && (error.status === 401 || error.code === 'unauthorized')) {
        signedIn = false
        sessionEmail = ''
        access = 'signed-out'
        return
      }
      if (error instanceof AdminApiError && (error.status === 403 || error.code === 'account_suspended')) {
        access = 'suspended'
        return
      }
      access = 'error'
      loadError = 'Could not load the admin overview. Try again.'
    } finally {
      checking = false
    }
  }

  async function loadSession(): Promise<void> {
    checking = true
    bootError = ''
    loadError = ''
    signOutError = ''
    try {
      const result = await authClient.getSession()
      if (result.error) throw result.error
      const session = sessionOf(result.data)
      if (session === null) {
        signedIn = false
        sessionEmail = ''
        access = 'signed-out'
        return
      }
      signedIn = true
      sessionEmail = session.email
      await checkAccess()
    } catch {
      signedIn = false
      sessionEmail = ''
      access = 'signed-out'
      bootError = 'Could not check your session. Try again.'
    } finally {
      checking = false
    }
  }

  async function signOut(): Promise<void> {
    signingOut = true
    signOutError = ''
    try {
      const result = await authClient.signOut()
      if (result.error) {
        signOutError = 'Could not sign out. Try again.'
        return
      }
      signedIn = false
      sessionEmail = ''
      access = 'signed-out'
      loadError = ''
      bootError = ''
      checking = false
    } catch {
      signOutError = 'Could not sign out. Try again.'
    } finally {
      signingOut = false
    }
  }

  function handleSignedIn(): void {
    void loadSession()
  }

  onMount(() => {
    syncRoute()
    const onHashChange = (): void => syncRoute()
    window.addEventListener('hashchange', onHashChange)
    void loadSession()
    return () => window.removeEventListener('hashchange', onHashChange)
  })
</script>

<div class="admin-shell">
  <header class="admin-masthead">
    <div class="admin-wrap admin-masthead-inner">
      <div class="admin-brand">
        <p class="admin-kicker">Community console</p>
        <h1 class="admin-wordmark">LapCraft Admin</h1>
      </div>
      {#if signedIn}
        <div class="admin-account">
          {#if access === 'granted'}
            <PaperBadge label="Admin" tone="admin" />
          {/if}
          <span class="admin-email">{sessionEmail}</span>
          <button
            type="button"
            class="paper-btn ghost small"
            onclick={() => void signOut()}
            disabled={signingOut}
          >
            {signingOut ? 'Signing out...' : 'Sign out'}
          </button>
        </div>
      {/if}
    </div>
    {#if showNav}
      <nav class="admin-nav" aria-label="Admin sections">
        <div class="admin-wrap admin-nav-inner">
          <a href="#/" aria-current={route.name === 'overview' ? 'page' : undefined}>Overview</a>
          <a
            href="#/laps"
            aria-current={route.name === 'laps' || route.name === 'lap' ? 'page' : undefined}
          >
            Laps
          </a>
          <a
            href="#/accounts"
            aria-current={route.name === 'accounts' || route.name === 'account' ? 'page' : undefined}
          >
            Accounts
          </a>
          <a href="#/admins" aria-current={route.name === 'admins' ? 'page' : undefined}>Admins</a>
          <a href="#/audit" aria-current={route.name === 'audit' ? 'page' : undefined}>Audit log</a>
        </div>
      </nav>
    {/if}
  </header>

  <main class="admin-main">
    <div class="admin-wrap">
      {#if signOutError}
        <p class="paper-error" role="alert">{signOutError}</p>
      {/if}
      {#if checking}
        <p class="paper-loading" role="status">Checking your session...</p>
      {:else if bootError}
        <section class="paper-card admin-section">
          <p class="paper-error" role="alert">{bootError}</p>
          <div class="paper-actions">
            <button type="button" class="paper-btn" onclick={() => void loadSession()}>Try again</button>
          </div>
        </section>
      {:else if !signedIn}
        <SignIn onSignedIn={handleSignedIn} />
      {:else if access === 'denied'}
        <section class="paper-card admin-section" aria-labelledby="no-access-title">
          <p class="admin-kicker">Admin console</p>
          <h2 id="no-access-title" class="admin-section-title">No access</h2>
          <p class="admin-section-lede">This account does not have access.</p>
        </section>
      {:else if access === 'suspended'}
        <section class="paper-card admin-section" aria-labelledby="suspended-title">
          <p class="admin-kicker">Admin console</p>
          <h2 id="suspended-title" class="admin-section-title">Account suspended</h2>
          <p class="admin-section-lede">This account is suspended.</p>
          <div class="paper-actions">
            <button
              type="button"
              class="paper-btn primary"
              onclick={() => void signOut()}
              disabled={signingOut}
            >
              {signingOut ? 'Signing out...' : 'Sign out'}
            </button>
          </div>
        </section>
      {:else if access === 'error'}
        <section class="paper-card admin-section">
          <p class="paper-error" role="alert">{loadError}</p>
          <div class="paper-actions">
            <button type="button" class="paper-btn" onclick={() => void checkAccess()}>Try again</button>
          </div>
        </section>
      {:else if access === 'granted'}
        {#if route.name === 'overview'}
          <Dashboard {api} />
        {:else if route.name === 'laps'}
          <LapsView {api} />
        {:else if route.name === 'lap'}
          {#key route.id}
            <LapDetail {api} lapId={route.id} />
          {/key}
        {:else if route.name === 'accounts'}
          <AccountsView {api} />
        {:else if route.name === 'account'}
          {#key route.id}
            <AccountDetail {api} accountId={route.id} />
          {/key}
        {:else if route.name === 'admins'}
          <AdminsView {api} />
        {:else if route.name === 'audit'}
          <AuditView {api} />
        {:else}
          <section class="paper-card admin-section">
            <h2 class="admin-section-title">Page not found</h2>
            <p class="admin-section-lede">That admin page does not exist.</p>
            <p><a class="paper-link" href="#/">Back to overview</a></p>
          </section>
        {/if}
      {/if}
    </div>
  </main>
</div>
