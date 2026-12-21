<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminApi, AdminLapSummaryDto, AdminLapsQuery, LapState } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { formatDateTime } from '../../lib/admin/format'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
  }

  type StateFilter = '' | LapState
  type AppliedFilters = { q: string; state: StateFilter }

  const STATE_OPTIONS: readonly { value: LapState; label: string }[] = [
    { value: 'published', label: 'Published' },
    { value: 'taken_down', label: 'Taken down' },
    { value: 'stored', label: 'Stored' },
    { value: 'draft', label: 'Draft' },
    { value: 'deleted', label: 'Deleted' },
  ]

  const STATE_LABELS: Record<LapState, string> = {
    draft: 'Draft',
    stored: 'Stored',
    published: 'Published',
    taken_down: 'Taken down',
    deleted: 'Deleted',
  }

  const CHECK_LABELS = { ok: 'Ok', flagged: 'Flagged', pending: 'Pending' } as const

  let { api }: Props = $props()

  let q = $state('')
  let state = $state<StateFilter>('')
  let applied = $state<AppliedFilters>({ q: '', state: '' })
  let laps = $state<AdminLapSummaryDto[]>([])
  let next = $state<string | null>(null)
  let loading = $state(true)
  let loadingMore = $state(false)
  let error = $state('')

  function errorMessage(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'invalid_request') return 'Check the search values and try again.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not load laps. Try again.'
  }

  function formatLapTime(ms: number): string {
    const total = Math.max(0, Math.round(ms))
    const minutes = Math.floor(total / 60000)
    const seconds = Math.floor((total % 60000) / 1000)
    const millis = total % 1000
    return `${minutes}:${String(seconds).padStart(2, '0')}.${String(millis).padStart(3, '0')}`
  }

  async function loadWith(filters: AppliedFilters, cursor: string | undefined, append: boolean): Promise<void> {
    if (append) loadingMore = true
    else loading = true
    error = ''
    try {
      const query: AdminLapsQuery = {
        q: filters.q || undefined,
        state: filters.state || undefined,
        cursor,
      }
      const page = await api.laps(query)
      laps = append ? [...laps, ...page.laps] : page.laps
      next = page.next
    } catch (caught) {
      error = errorMessage(caught)
      if (!append) {
        laps = []
        next = null
      }
    } finally {
      loading = false
      loadingMore = false
    }
  }

  function submitFilters(event: SubmitEvent): void {
    event.preventDefault()
    applied = { q: q.trim(), state }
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

<section class="paper-card admin-section" aria-labelledby="laps-title">
  <p class="admin-kicker">Moderation</p>
  <h2 id="laps-title" class="admin-section-title">Laps</h2>
  <p class="admin-section-lede">Search and review published laps.</p>
</section>

<section class="paper-card admin-section" aria-label="Lap results">
  <form class="paper-filter-bar" aria-label="Lap filters" onsubmit={submitFilters}>
    <label class="paper-field">
      <span class="paper-label">Search</span>
      <input
        class="paper-input"
        type="search"
        bind:value={q}
        placeholder="Lap id, track, car, driver or owner"
        autocomplete="off"
      />
    </label>
    <label class="paper-field">
      <span class="paper-label">State</span>
      <select class="paper-select" bind:value={state}>
        <option value="">All states</option>
        {#each STATE_OPTIONS as option (option.value)}
          <option value={option.value}>{option.label}</option>
        {/each}
      </select>
    </label>
    <button type="submit" class="paper-btn primary" disabled={loading}>Search</button>
  </form>

  <hr class="paper-rule" />

  {#if loading && laps.length === 0}
    <p class="paper-loading" role="status">Loading laps...</p>
  {:else if error && laps.length === 0}
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void loadWith(applied, undefined, false)}>
        Try again
      </button>
    </div>
  {:else if laps.length === 0}
    <p class="paper-empty">No laps match these filters.</p>
  {:else}
    {#if error}
      <p class="paper-error" role="alert">{error}</p>
    {/if}
    <div class="paper-table-wrap">
      <table class="paper-table">
        <thead>
          <tr>
            <th scope="col">Lap</th>
            <th scope="col">State</th>
            <th scope="col">Check</th>
            <th scope="col">Track</th>
            <th scope="col">Car</th>
            <th scope="col">Driver</th>
            <th scope="col">Owner</th>
            <th scope="col">Published</th>
          </tr>
        </thead>
        <tbody>
          {#each laps as lap (lap.id)}
            <tr>
              <td data-label="Lap">
                <a class="paper-link paper-mono" href={`#/laps/${encodeURIComponent(lap.id)}`}>{lap.id}</a>
                <p class="paper-hint">{formatLapTime(lap.lapTimeMs)}</p>
              </td>
              <td data-label="State">
                <PaperBadge label={STATE_LABELS[lap.state]} />
              </td>
              <td data-label="Check">
                <PaperBadge label={CHECK_LABELS[lap.checked]} />
              </td>
              <td data-label="Track">{lap.trackLabel}</td>
              <td data-label="Car">{lap.carName}</td>
              <td data-label="Driver">{lap.driverPsnId ?? 'None'}</td>
              <td data-label="Owner">
                <a class="paper-link" href={`#/accounts/${encodeURIComponent(lap.ownerId)}`}>
                  {lap.ownerEmail ?? lap.ownerId}
                </a>
              </td>
              <td data-label="Published">
                {lap.publishedAt ? formatDateTime(lap.publishedAt) : 'Not published'}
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
