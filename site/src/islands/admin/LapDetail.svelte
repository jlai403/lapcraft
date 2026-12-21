<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminApi, AdminLapDetailDto, LapState } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { auditTypeLabel, formatBytes, formatDateTime } from '../../lib/admin/format'
  import ConfirmAction from './ConfirmAction.svelte'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
    lapId: string
  }

  type Action = 'take-down' | 'restore'

  const STATE_LABELS: Record<LapState, string> = {
    draft: 'Draft',
    stored: 'Stored',
    published: 'Published',
    taken_down: 'Taken down',
    deleted: 'Deleted',
  }

  const CHECK_LABELS = { ok: 'Ok', flagged: 'Flagged', pending: 'Pending' } as const

  let { api, lapId }: Props = $props()

  let detail = $state<AdminLapDetailDto | null>(null)
  let loading = $state(true)
  let error = $state('')
  let action = $state<Action | null>(null)
  let busy = $state(false)
  let actionError = $state('')
  let notice = $state('')
  let clipLoaded = $state(false)

  function formatLapTime(ms: number): string {
    const total = Math.max(0, Math.round(ms))
    const minutes = Math.floor(total / 60000)
    const seconds = Math.floor((total % 60000) / 1000)
    const millis = total % 1000
    return `${minutes}:${String(seconds).padStart(2, '0')}.${String(millis).padStart(3, '0')}`
  }

  function errorFor(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'not_found') return 'This lap could not be found.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not load the lap detail. Try again.'
  }

  function mutationErrorFor(caught: unknown, field: 'reason' | 'note'): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'conflict') return 'The lap changed on the server. Reload and try again.'
      if (caught.code === 'not_found') return 'This lap no longer exists.'
      if (caught.code === 'invalid_request') return `Check the ${field} and try again.`
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not update this lap. Try again.'
  }

  async function load(): Promise<void> {
    loading = true
    error = ''
    try {
      detail = await api.lap(lapId)
    } catch (caught) {
      detail = null
      error = errorFor(caught)
    } finally {
      loading = false
    }
  }

  function openAction(next: Action): void {
    action = next
    actionError = ''
  }

  function closeAction(): void {
    if (busy) return
    action = null
    actionError = ''
  }

  async function confirmAction(value: string): Promise<void> {
    if (action === null || detail === null) return
    const current = action
    busy = true
    actionError = ''
    try {
      if (current === 'take-down') {
        await api.takeDown(detail.id, { reason: value.trim() })
        notice = 'Lap taken down.'
      } else {
        const note = value.trim()
        await api.restore(detail.id, note.length > 0 ? { note } : {})
        notice = 'Lap restored.'
      }
      action = null
      await load()
    } catch (caught) {
      actionError = mutationErrorFor(caught, current === 'take-down' ? 'reason' : 'note')
    } finally {
      busy = false
    }
  }

  onMount(() => {
    void load()
  })
</script>

<section class="paper-card admin-section" aria-labelledby="lap-detail-title">
  <p class="admin-kicker">Moderation</p>
  <div class="paper-list-item-head">
    <h2 id="lap-detail-title" class="admin-section-title">Lap detail</h2>
    {#if detail}
      <div class="paper-actions">
        <PaperBadge label={STATE_LABELS[detail.state]} />
        <PaperBadge label={CHECK_LABELS[detail.check.status]} />
      </div>
    {/if}
  </div>
  <p class="paper-mono">{lapId}</p>
  {#if detail}
    <div class="paper-actions">
      <a class="paper-link" href="#/laps">Back to laps</a>
      {#if detail.state === 'published'}
        <button type="button" class="paper-btn danger" onclick={() => openAction('take-down')}>
          Take down
        </button>
      {:else if detail.state === 'taken_down'}
        <button type="button" class="paper-btn primary" onclick={() => openAction('restore')}>
          Restore
        </button>
      {/if}
    </div>
  {/if}
  {#if notice}
    <p class="paper-notice" role="status">{notice}</p>
  {/if}
</section>

{#if loading && detail === null}
  <p class="paper-loading" role="status">Loading lap detail...</p>
{:else if error && detail === null}
  <section class="paper-card admin-section">
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void load()}>Try again</button>
      <a class="paper-link" href="#/laps">Back to laps</a>
    </div>
  </section>
{:else if detail}
  <section class="paper-card admin-section" aria-labelledby="lap-facts-title">
    <header class="paper-card-head">
      <h3 id="lap-facts-title" class="paper-card-title">Lap and owner</h3>
    </header>
    <div class="paper-detail-grid">
      <dl class="paper-dl">
        <div>
          <dt>Lap time</dt>
          <dd class="paper-mono">{formatLapTime(detail.lapTimeMs)}</dd>
        </div>
        <div>
          <dt>Track</dt>
          <dd>{detail.trackLabel}</dd>
        </div>
        <div>
          <dt>Car</dt>
          <dd>{detail.carName}</dd>
        </div>
        <div>
          <dt>Driver</dt>
          <dd>
            {detail.driverPsnId ?? 'None'}
            {#if detail.driverCountry}
              <span class="paper-muted"> · {detail.driverCountry}</span>
            {/if}
          </dd>
        </div>
        <div>
          <dt>Owner</dt>
          <dd>
            <a class="paper-link" href={`#/accounts/${encodeURIComponent(detail.owner.id)}`}>
              {detail.ownerEmail ?? detail.owner.email ?? detail.owner.id}
            </a>
            {#if detail.owner.psn}
              <span class="paper-muted"> · {detail.owner.psn}</span>
            {/if}
            {#if detail.owner.suspended}
              <PaperBadge label="Suspended" />
            {/if}
          </dd>
        </div>
        <div>
          <dt>Published</dt>
          <dd>{detail.publishedAt ? formatDateTime(detail.publishedAt) : 'Not published'}</dd>
        </div>
      </dl>
      <dl class="paper-dl">
        <div>
          <dt>Captured</dt>
          <dd>{formatDateTime(detail.capturedAt)}</dd>
        </div>
        <div>
          <dt>Updated</dt>
          <dd>{formatDateTime(detail.updatedAt)}</dd>
        </div>
        <div>
          <dt>Deleted</dt>
          <dd>{detail.deletedAt ? formatDateTime(detail.deletedAt) : 'Not deleted'}</dd>
        </div>
        <div>
          <dt>Event</dt>
          <dd>{detail.event?.label ?? 'None'}</dd>
        </div>
        <div>
          <dt>Tyre and setup</dt>
          <dd>
            {detail.tyre ?? 'No tyre'}
            {' · '}TCS {detail.tcs === null ? 'None' : detail.tcs}
            {' · '}Brake balance {detail.brakeBalance === null ? 'None' : detail.brakeBalance}
          </dd>
        </div>
        <div>
          <dt>Sample data</dt>
          <dd>
            {detail.spanMs} ms span · {detail.sampleRateHz} Hz · car code {detail.carCode}
          </dd>
        </div>
      </dl>
    </div>
  </section>

  <section class="paper-card admin-section" aria-labelledby="lap-check-title">
    <header class="paper-card-head">
      <h3 id="lap-check-title" class="paper-card-title">Telemetry check</h3>
      <PaperBadge label={CHECK_LABELS[detail.check.status]} />
    </header>
    <dl class="paper-dl">
      <div>
        <dt>Status</dt>
        <dd>{CHECK_LABELS[detail.check.status]}</dd>
      </div>
      <div>
        <dt>Reason</dt>
        <dd class="paper-mono">{detail.check.reason ?? 'None'}</dd>
      </div>
      <div>
        <dt>Detail</dt>
        <dd>{detail.check.detail ?? 'None'}</dd>
      </div>
    </dl>
  </section>

  <section class="paper-card admin-section" aria-labelledby="lap-files-title">
    <header class="paper-card-head">
      <h3 id="lap-files-title" class="paper-card-title">Telemetry and clip</h3>
    </header>
    {#if detail.state === 'deleted'}
      <p class="paper-empty">This lap was deleted. Its telemetry and clip bytes were removed.</p>
    {:else}
      <div class="paper-detail-grid">
        <div>
          <h4 class="paper-card-title">Telemetry</h4>
          {#if detail.telemetry}
            <dl class="paper-dl">
              <div>
                <dt>Size</dt>
                <dd>{formatBytes(detail.telemetry.bytes)}</dd>
              </div>
              <div>
                <dt>Samples</dt>
                <dd class="paper-mono">{detail.telemetry.sampleCount}</dd>
              </div>
              <div>
                <dt>SHA-256</dt>
                <dd class="paper-mono">{detail.telemetry.sha256}</dd>
              </div>
            </dl>
            <div class="paper-actions">
              <a class="paper-btn" href={api.telemetryUrl(detail.id)} download>Download telemetry</a>
            </div>
          {:else}
            <p class="paper-muted">No telemetry stored.</p>
          {/if}
        </div>
        <div>
          <h4 class="paper-card-title">Clip</h4>
          {#if detail.clip}
            <p class="paper-hint">{formatBytes(detail.clip.bytes)}</p>
            {#if clipLoaded}
              <video class="paper-video" controls preload="metadata" src={api.clipUrl(detail.id)}></video>
            {:else}
              <div class="paper-actions">
                <button type="button" class="paper-btn" onclick={() => (clipLoaded = true)}>Load clip</button>
              </div>
            {/if}
          {:else}
            <p class="paper-muted">No clip stored.</p>
          {/if}
        </div>
      </div>
    {/if}
  </section>

  <section class="paper-card admin-section" aria-labelledby="lap-audit-title">
    <header class="paper-card-head">
      <h3 id="lap-audit-title" class="paper-card-title">Audit history</h3>
    </header>
    {#if detail.audit.length === 0}
      <p class="paper-empty">No audit entries for this lap.</p>
    {:else}
      <ol class="paper-timeline">
        {#each detail.audit as entry (entry.id)}
          <li>
            <div class="paper-list-item-head">
              <PaperBadge label={auditTypeLabel(entry.type)} />
              <time class="paper-hint" datetime={entry.at}>{formatDateTime(entry.at)}</time>
            </div>
            <p class="paper-hint">
              Actor: {entry.actorEmail ?? entry.actorAccountId ?? 'System'}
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
      </ol>
    {/if}
  </section>
{/if}

{#if action === 'take-down'}
  <ConfirmAction
    title="Take down this lap"
    description="The lap is hidden from community and owner reads. Telemetry and clip bytes stay stored."
    fieldLabel="Reason"
    fieldPlaceholder="Why this lap is hidden"
    fieldRequired
    confirmLabel="Take down"
    busy={busy}
    error={actionError}
    onConfirm={(value) => void confirmAction(value)}
    onCancel={closeAction}
  />
{:else if action === 'restore'}
  <ConfirmAction
    title="Restore this lap"
    description="The lap returns to the community and its owner."
    fieldLabel="Note"
    fieldPlaceholder="Optional note for the audit log"
    confirmLabel="Restore"
    variant="primary"
    busy={busy}
    error={actionError}
    onConfirm={(value) => void confirmAction(value)}
    onCancel={closeAction}
  />
{/if}
