<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminApi, AdminOverviewDto } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { auditTypeLabel, formatBytes, formatDateTime } from '../../lib/admin/format'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
  }

  let { api }: Props = $props()

  let data = $state<AdminOverviewDto | null>(null)
  let loading = $state(true)
  let error = $state('')

  async function load(): Promise<void> {
    loading = true
    error = ''
    try {
      data = await api.overview()
    } catch (caught) {
      error =
        caught instanceof AdminApiError && caught.code === 'network'
          ? 'Could not reach the admin API. Try again.'
          : 'Could not load the overview. Try again.'
    } finally {
      loading = false
    }
  }

  onMount(() => {
    void load()
  })

  const verdicts = $derived(
    data === null
      ? []
      : [
          { key: 'ok', label: 'Ok', value: data.checks.ok, tone: '' },
          { key: 'flagged', label: 'Flagged', value: data.checks.flagged, tone: 'flagged' },
          { key: 'pending', label: 'Pending', value: data.checks.pending, tone: 'pending' },
        ]
  )

  const checkTotal = $derived(verdicts.reduce((sum, row) => sum + row.value, 0))

  function barWidth(value: number): string {
    if (checkTotal <= 0) return '0%'
    return `${Math.round((value / checkTotal) * 100)}%`
  }
</script>

<section class="paper-card admin-section" aria-labelledby="overview-title">
  <p class="admin-kicker">Community</p>
  <h2 id="overview-title" class="admin-section-title">Overview</h2>
  <p class="admin-section-lede">Counts, storage totals and recent audit activity.</p>
</section>

{#if loading && data === null}
  <p class="paper-loading" role="status">Loading overview...</p>
{:else if error && data === null}
  <section class="paper-card admin-section">
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void load()}>Try again</button>
    </div>
  </section>
{:else if data}
  <section class="paper-card admin-section" aria-labelledby="ledger-title">
    <header class="paper-card-head">
      <h3 id="ledger-title" class="paper-card-title">Counts and storage</h3>
    </header>
    <div class="paper-ledger">
      <div class="paper-stat">
        <span class="paper-stat-value">{data.publishedLaps}</span>
        <span class="paper-stat-label">Published laps</span>
      </div>
      <div class="paper-stat">
        <span class="paper-stat-value">{data.takenDownLaps}</span>
        <span class="paper-stat-label">Taken down laps</span>
      </div>
      <div class="paper-stat">
        <span class="paper-stat-value">{data.accounts}</span>
        <span class="paper-stat-label">Accounts</span>
      </div>
      <div class="paper-stat">
        <span class="paper-stat-value">{data.suspendedAccounts}</span>
        <span class="paper-stat-label">Suspended accounts</span>
      </div>
      <div class="paper-stat">
        <span class="paper-stat-value">{data.admins}</span>
        <span class="paper-stat-label">Admins</span>
      </div>
      <div class="paper-stat">
        <span class="paper-stat-value">{formatBytes(data.telemetryBytes)}</span>
        <span class="paper-stat-label">Telemetry storage</span>
      </div>
      <div class="paper-stat">
        <span class="paper-stat-value">{formatBytes(data.clipBytes)}</span>
        <span class="paper-stat-label">Clip storage</span>
      </div>
    </div>
  </section>

  <section class="paper-card admin-section" aria-labelledby="checks-title">
    <header class="paper-card-head">
      <h3 id="checks-title" class="paper-card-title">Telemetry checks</h3>
    </header>
    <ul class="paper-list" aria-label="Telemetry check verdicts">
      {#each verdicts as row (row.key)}
        <li class="paper-list-item">
          <div class="paper-list-item-head">
            <span>{row.label}</span>
            <span class="paper-mono">{row.value}</span>
          </div>
          <div class="paper-meter">
            <div class="paper-meter-track">
              <div class="paper-meter-fill {row.tone}" style={`width: ${barWidth(row.value)}`}></div>
            </div>
          </div>
        </li>
      {/each}
    </ul>
  </section>

  <section class="paper-card admin-section" aria-labelledby="recent-audit-title">
    <header class="paper-card-head">
      <h3 id="recent-audit-title" class="paper-card-title">Recent audit activity</h3>
      <a class="paper-link" href="#/audit">View audit log</a>
    </header>
    {#if data.recentAudit.length === 0}
      <p class="paper-empty">No audit activity yet.</p>
    {:else}
      <ul class="paper-list">
        {#each data.recentAudit as entry (entry.id)}
          <li class="paper-list-item">
            <div class="paper-list-item-head">
              <PaperBadge label={auditTypeLabel(entry.type)} />
              <time class="paper-hint" datetime={entry.at}>{formatDateTime(entry.at)}</time>
            </div>
            <p class="paper-hint">
              Actor:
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
              {' · '}Account:
              {#if entry.accountId}
                <a class="paper-link" href={`#/accounts/${encodeURIComponent(entry.accountId)}`}>
                  {entry.accountEmail ?? entry.accountId}
                </a>
              {:else if entry.accountEmail}
                {entry.accountEmail}
              {:else}
                None
              {/if}
              {#if entry.lapId}
                {' · '}Lap:
                <a class="paper-link" href={`#/laps/${encodeURIComponent(entry.lapId)}`}>
                  {entry.lapId}
                </a>
              {/if}
            </p>
            {#if entry.detail?.reason || entry.detail?.note}
              <p class="paper-hint">
                {#if entry.detail?.reason}
                  <span>Reason: {entry.detail.reason}</span>
                {/if}
                {#if entry.detail?.reason && entry.detail?.note}{' · '}{/if}
                {#if entry.detail?.note}
                  <span>Note: {entry.detail.note}</span>
                {/if}
              </p>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}
