<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminApi, AdminRowDto } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { formatDateTime } from '../../lib/admin/format'
  import ConfirmAction from './ConfirmAction.svelte'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
  }

  let { api }: Props = $props()

  let admins = $state<AdminRowDto[]>([])
  let loading = $state(true)
  let error = $state('')
  let grantEmail = $state('')
  let formError = $state('')
  let grantTarget = $state('')
  let revokeTarget = $state<AdminRowDto | null>(null)
  let busy = $state(false)
  let actionError = $state('')
  let notice = $state('')

  function loadErrorFor(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not load admins. Try again.'
  }

  function grantErrorFor(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'invalid_request') return 'Check the email address and try again.'
      if (caught.code === 'not_found') return 'No account matches that email address.'
      if (caught.code === 'conflict') return 'The admin list changed on the server. Try again.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not grant admin access. Try again.'
  }

  function revokeErrorFor(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'last_admin') return 'The last active admin cannot be removed.'
      if (caught.code === 'not_found') return 'This admin grant no longer exists.'
      if (caught.code === 'invalid_request') return 'Check the request and try again.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not revoke admin access. Try again.'
  }

  async function loadAdmins(): Promise<void> {
    loading = true
    error = ''
    try {
      admins = await api.admins()
    } catch (caught) {
      admins = []
      error = loadErrorFor(caught)
    } finally {
      loading = false
    }
  }

  function submitGrant(event: SubmitEvent): void {
    event.preventDefault()
    formError = ''
    const email = grantEmail.trim()
    if (email.length === 0) {
      formError = 'Enter an email address.'
      return
    }
    notice = ''
    actionError = ''
    revokeTarget = null
    grantTarget = email
  }

  function openRevoke(admin: AdminRowDto): void {
    notice = ''
    actionError = ''
    formError = ''
    grantTarget = ''
    revokeTarget = admin
  }

  function closeAction(): void {
    if (busy) return
    grantTarget = ''
    revokeTarget = null
    actionError = ''
  }

  async function confirmGrant(): Promise<void> {
    if (grantTarget.length === 0) return
    const email = grantTarget
    busy = true
    actionError = ''
    try {
      await api.grantAdmin({ email })
      grantTarget = ''
      grantEmail = ''
      notice = 'Admin access granted.'
      await loadAdmins()
    } catch (caught) {
      actionError = grantErrorFor(caught)
    } finally {
      busy = false
    }
  }

  async function confirmRevoke(): Promise<void> {
    if (revokeTarget === null) return
    const accountId = revokeTarget.accountId
    busy = true
    actionError = ''
    try {
      await api.revokeAdmin(accountId)
      revokeTarget = null
      notice = 'Admin access revoked.'
      await loadAdmins()
    } catch (caught) {
      actionError = revokeErrorFor(caught)
      if (caught instanceof AdminApiError && caught.code === 'last_admin') await loadAdmins()
    } finally {
      busy = false
    }
  }

  onMount(() => {
    void loadAdmins()
  })
</script>

<section class="paper-card admin-section" aria-labelledby="admins-title">
  <p class="admin-kicker">Access</p>
  <h2 id="admins-title" class="admin-section-title">Admins</h2>
  <p class="admin-section-lede">Grant and revoke admin access.</p>
  {#if notice}
    <p class="paper-notice" role="status">{notice}</p>
  {/if}
</section>

<section class="paper-card admin-section" aria-labelledby="grant-admin-title">
  <header class="paper-card-head">
    <h3 id="grant-admin-title" class="paper-card-title">Grant admin access</h3>
  </header>
  <form class="paper-filter-bar" aria-label="Grant admin access" novalidate onsubmit={submitGrant}>
    <label class="paper-field">
      <span class="paper-label">Email</span>
      <input
        class="paper-input"
        type="email"
        bind:value={grantEmail}
        placeholder="name@example.com"
        autocomplete="email"
      />
    </label>
    <button type="submit" class="paper-btn primary" disabled={loading}>Grant admin</button>
  </form>
  {#if formError}
    <p class="paper-error" role="alert">{formError}</p>
  {/if}
</section>

<section class="paper-card admin-section" aria-label="Admin list">
  {#if loading && admins.length === 0}
    <p class="paper-loading" role="status">Loading admins...</p>
  {:else if error && admins.length === 0}
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void loadAdmins()}>Try again</button>
    </div>
  {:else if admins.length === 0}
    <p class="paper-empty">No admins yet.</p>
  {:else}
    {#if error}
      <p class="paper-error" role="alert">{error}</p>
    {/if}
    <div class="paper-table-wrap">
      <table class="paper-table">
        <thead>
          <tr>
            <th scope="col">Account</th>
            <th scope="col">Email</th>
            <th scope="col">Granted</th>
            <th scope="col">Granted by</th>
            <th scope="col">Status</th>
            <th scope="col">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each admins as admin (admin.accountId)}
            <tr>
              <td data-label="Account">
                <a
                  class="paper-link paper-mono"
                  href={`#/accounts/${encodeURIComponent(admin.accountId)}`}
                >
                  {admin.accountId}
                </a>
              </td>
              <td data-label="Email">{admin.email ?? 'None'}</td>
              <td data-label="Granted">{formatDateTime(admin.grantedAt)}</td>
              <td data-label="Granted by">
                {#if admin.grantedById}
                  <a
                    class="paper-link"
                    href={`#/accounts/${encodeURIComponent(admin.grantedById)}`}
                  >
                    {admin.grantedByEmail ?? admin.grantedById}
                  </a>
                {:else if admin.grantedByEmail}
                  {admin.grantedByEmail}
                {:else}
                  System
                {/if}
              </td>
              <td data-label="Status">
                <PaperBadge label={admin.suspended ? 'Suspended' : 'Active'} />
              </td>
              <td data-label="Actions">
                <button type="button" class="paper-btn danger small" onclick={() => openRevoke(admin)}>
                  Revoke
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

{#if grantTarget}
  <ConfirmAction
    title="Grant admin access"
    description={`Give ${grantTarget} access to the admin console.`}
    confirmLabel="Grant admin"
    variant="primary"
    busy={busy}
    error={actionError}
    onConfirm={() => void confirmGrant()}
    onCancel={closeAction}
  />
{:else if revokeTarget}
  <ConfirmAction
    title="Revoke admin access"
    description={`Remove admin access from ${revokeTarget.email ?? revokeTarget.accountId}?`}
    confirmLabel="Revoke"
    busy={busy}
    error={actionError}
    onConfirm={() => void confirmRevoke()}
    onCancel={closeAction}
  />
{/if}
