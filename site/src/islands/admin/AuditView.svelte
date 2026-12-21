<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminApi, AdminAuditQuery, AuditEntryDto, AuditType } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { AUDIT_TYPES, auditTypeLabel, formatDateTime } from '../../lib/admin/format'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
  }

  type AppliedFilters = {
    type: '' | AuditType
    actor: string
    account: string
  }

  let { api }: Props = $props()

  let type = $state<'' | AuditType>('')
  let actor = $state('')
  let account = $state('')
  let applied = $state<AppliedFilters>({ type: '', actor: '', account: '' })
  let entries = $state<AuditEntryDto[]>([])
  let next = $state<string | null>(null)
  let loading = $state(true)
  let loadingMore = $state(false)
  let error = $state('')
  let requestGeneration = 0

  function errorMessage(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'invalid_request') return 'Check the filter values and try again.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not load the audit log. Try again.'
  }

  async function loadWith(filters: AppliedFilters, cursor: string | undefined, append: boolean): Promise<void> {
    const generation = ++requestGeneration
    if (append) loadingMore = true
    else loading = true
    error = ''
    try {
      const query: AdminAuditQuery = {
        type: filters.type || undefined,
        actor: filters.actor || undefined,
        account: filters.account || undefined,
        cursor,
      }
      const page = await api.audit(query)
      if (generation !== requestGeneration) return
      entries = append ? [...entries, ...page.entries] : page.entries
      next = page.next
    } catch (caught) {
      if (generation !== requestGeneration) return
      error = errorMessage(caught)
      if (!append) {
        entries = []
        next = null
      }
    } finally {
      if (generation === requestGeneration) {
        loading = false
        loadingMore = false
      }
    }
  }

  function submitFilters(event: SubmitEvent): void {
    event.preventDefault()
    applied = { type, actor: actor.trim(), account: account.trim() }
    void loadWith(applied, undefined, false)
  }

  function loadMore(): void {
    if (next === null || loadingMore) return
    void loadWith(applied, next, true)
  }

  onMount(() => {
    void loadWith(applied, undefined, false)
  })
</script>

<section class="paper-card admin-section" aria-labelledby="audit-title">
  <p class="admin-kicker">History</p>
  <h2 id="audit-title" class="admin-section-title">Audit log</h2>
  <p class="admin-section-lede">Review moderation and access changes.</p>
</section>

<section class="paper-card admin-section" aria-label="Audit log entries">
  <form class="paper-filter-bar" aria-label="Audit filters" onsubmit={submitFilters}>
    <label class="paper-field">
      <span class="paper-label">Type</span>
      <select class="paper-select" bind:value={type}>
        <option value="">All types</option>
        {#each AUDIT_TYPES as option (option)}
          <option value={option}>{auditTypeLabel(option)}</option>
        {/each}
      </select>
    </label>
    <label class="paper-field">
      <span class="paper-label">Actor id</span>
      <input class="paper-input" type="text" bind:value={actor} autocomplete="off" />
    </label>
    <label class="paper-field">
      <span class="paper-label">Account id</span>
      <input class="paper-input" type="text" bind:value={account} autocomplete="off" />
    </label>
    <button type="submit" class="paper-btn primary" disabled={loading}>Apply filters</button>
  </form>

  <hr class="paper-rule" />

  {#if loading && entries.length === 0}
    <p class="paper-loading" role="status">Loading audit entries...</p>
  {:else if error && entries.length === 0}
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void loadWith(applied, undefined, false)}>
        Try again
      </button>
    </div>
  {:else if entries.length === 0}
    <p class="paper-empty">No audit entries match these filters.</p>
  {:else}
    {#if error}
      <p class="paper-error" role="alert">{error}</p>
    {/if}
    <div class="paper-table-wrap">
      <table class="paper-table">
        <thead>
          <tr>
            <th scope="col">When</th>
            <th scope="col">Event</th>
            <th scope="col">Actor</th>
            <th scope="col">Account</th>
            <th scope="col">Lap</th>
            <th scope="col">Detail</th>
          </tr>
        </thead>
        <tbody>
          {#each entries as entry (entry.id)}
            <tr>
              <td data-label="When">
                <time datetime={entry.at}>{formatDateTime(entry.at)}</time>
              </td>
              <td data-label="Event">
                <PaperBadge label={auditTypeLabel(entry.type)} />
              </td>
              <td data-label="Actor">
                {#if entry.actorAccountId}
                  <a
                    class="paper-link"
                    href={`#/accounts/${encodeURIComponent(entry.actorAccountId)}`}
                  >
                    {entry.actorEmail ?? entry.actorAccountId}
                  </a>
                {:else if entry.actorEmail}
                  {entry.actorEmail}
                {:else}
                  System
                {/if}
              </td>
              <td data-label="Account">
                {#if entry.accountId}
                  <a class="paper-link" href={`#/accounts/${encodeURIComponent(entry.accountId)}`}>
                    {entry.accountEmail ?? entry.accountId}
                  </a>
                {:else if entry.accountEmail}
                  {entry.accountEmail}
                {:else}
                  None
                {/if}
              </td>
              <td data-label="Lap">
                {#if entry.lapId}
                  <a class="paper-link" href={`#/laps/${encodeURIComponent(entry.lapId)}`}>
                    {entry.lapId}
                  </a>
                {:else}
                  None
                {/if}
              </td>
              <td data-label="Detail">
                {#if entry.detail?.reason || entry.detail?.note}
                  {#if entry.detail?.reason}
                    <p class="paper-hint">Reason: {entry.detail.reason}</p>
                  {/if}
                  {#if entry.detail?.note}
                    <p class="paper-hint">Note: {entry.detail.note}</p>
                  {/if}
                {:else}
                  <span class="paper-muted">None</span>
                {/if}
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
