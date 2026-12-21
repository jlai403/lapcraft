<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminAccountSummaryDto, AdminAccountsQuery, AdminApi } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { formatDateTime } from '../../lib/admin/format'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
  }

  let { api }: Props = $props()

  let q = $state('')
  let appliedQ = $state('')
  let accounts = $state<AdminAccountSummaryDto[]>([])
  let next = $state<string | null>(null)
  let loading = $state(true)
  let loadingMore = $state(false)
  let error = $state('')
  let requestGeneration = 0

  function errorMessage(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'invalid_request') return 'Check the search value and try again.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not load accounts. Try again.'
  }

  async function loadWith(search: string, cursor: string | undefined, append: boolean): Promise<void> {
    const generation = ++requestGeneration
    if (append) loadingMore = true
    else loading = true
    error = ''
    try {
      const query: AdminAccountsQuery = { q: search || undefined, cursor }
      const page = await api.accounts(query)
      if (generation !== requestGeneration) return
      accounts = append ? [...accounts, ...page.accounts] : page.accounts
      next = page.next
    } catch (caught) {
      if (generation !== requestGeneration) return
      error = errorMessage(caught)
      if (!append) {
        accounts = []
        next = null
      }
    } finally {
      if (generation === requestGeneration) {
        loading = false
        loadingMore = false
      }
    }
  }

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault()
    appliedQ = q.trim()
    void loadWith(appliedQ, undefined, false)
  }

  function loadMore(): void {
    if (next === null || loadingMore) return
    void loadWith(appliedQ, next, true)
  }

  onMount(() => {
    void loadWith(appliedQ, undefined, false)
  })
</script>

<section class="paper-card admin-section" aria-labelledby="accounts-title">
  <p class="admin-kicker">Community</p>
  <h2 id="accounts-title" class="admin-section-title">Accounts</h2>
  <p class="admin-section-lede">Search accounts and review access.</p>
</section>

<section class="paper-card admin-section" aria-label="Account results">
  <form class="paper-filter-bar" aria-label="Account filters" onsubmit={submitSearch}>
    <label class="paper-field">
      <span class="paper-label">Search</span>
      <input
        class="paper-input"
        type="search"
        bind:value={q}
        placeholder="Account id, email or PSN"
        autocomplete="off"
      />
    </label>
    <button type="submit" class="paper-btn primary" disabled={loading}>Search</button>
  </form>

  <hr class="paper-rule" />

  {#if loading && accounts.length === 0}
    <p class="paper-loading" role="status">Loading accounts...</p>
  {:else if error && accounts.length === 0}
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void loadWith(appliedQ, undefined, false)}>
        Try again
      </button>
    </div>
  {:else if accounts.length === 0}
    <p class="paper-empty">{appliedQ ? 'No accounts match this search.' : 'No accounts yet.'}</p>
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
            <th scope="col">PSN</th>
            <th scope="col">Access</th>
            <th scope="col">Uploads</th>
            <th scope="col">Fetches</th>
            <th scope="col">Last login</th>
          </tr>
        </thead>
        <tbody>
          {#each accounts as account (account.id)}
            <tr>
              <td data-label="Account">
                <a class="paper-link paper-mono" href={`#/accounts/${encodeURIComponent(account.id)}`}>
                  {account.id}
                </a>
              </td>
              <td data-label="Email">{account.email ?? 'None'}</td>
              <td data-label="PSN">{account.psn ?? 'None'}</td>
              <td data-label="Access">
                <div class="paper-actions">
                  {#if account.isAdmin}
                    <PaperBadge label="Admin" />
                  {/if}
                  {#if account.suspended}
                    <PaperBadge label="Suspended" />
                  {/if}
                  {#if !account.isAdmin && !account.suspended}
                    <span class="paper-muted">Member</span>
                  {/if}
                </div>
              </td>
              <td data-label="Uploads">{account.uploads}</td>
              <td data-label="Fetches">{account.fetches}</td>
              <td data-label="Last login">
                {account.lastLoginAt ? formatDateTime(account.lastLoginAt) : 'Never'}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if next}
      <div class="paper-actions">
        <button type="button" class="paper-btn" onclick={loadMore} disabled={loadingMore}>
          {loadingMore ? 'Loading...' : 'Load more'}
        </button>
      </div>
    {/if}
  {/if}
</section>
