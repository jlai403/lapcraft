<script lang="ts">
  import { onMount } from 'svelte'
  import type { AdminAccountDetailDto, AdminApi, LapState } from '../../lib/admin/api'
  import { AdminApiError } from '../../lib/admin/api'
  import { auditTypeLabel, formatDateTime } from '../../lib/admin/format'
  import ConfirmAction from './ConfirmAction.svelte'
  import PaperBadge from './PaperBadge.svelte'

  interface Props {
    api: AdminApi
    accountId: string
  }

  type Action = 'suspend' | 'unsuspend'

  const STATE_LABELS: Record<LapState, string> = {
    draft: 'Draft',
    stored: 'Stored',
    published: 'Published',
    taken_down: 'Taken down',
    deleted: 'Deleted',
  }

  let { api, accountId }: Props = $props()

  let detail = $state<AdminAccountDetailDto | null>(null)
  let loading = $state(true)
  let error = $state('')
  let action = $state<Action | null>(null)
  let busy = $state(false)
  let actionError = $state('')
  let notice = $state('')

  function formatLapTime(ms: number): string {
    const total = Math.max(0, Math.round(ms))
    const minutes = Math.floor(total / 60000)
    const seconds = Math.floor((total % 60000) / 1000)
    const millis = total % 1000
    return `${minutes}:${String(seconds).padStart(2, '0')}.${String(millis).padStart(3, '0')}`
  }

  function errorFor(caught: unknown): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'not_found') return 'This account could not be found.'
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not load the account. Try again.'
  }

  function mutationErrorFor(caught: unknown, field: 'reason' | 'note'): string {
    if (caught instanceof AdminApiError) {
      if (caught.code === 'cannot_suspend_self') return 'You cannot suspend your own account.'
      if (caught.code === 'conflict') return 'The account changed on the server. Reload and try again.'
      if (caught.code === 'not_found') return 'This account could not be found.'
      if (caught.code === 'invalid_request') return `Check the ${field} and try again.`
      if (caught.code === 'unauthorized') return 'Your session ended. Sign in again.'
      if (caught.code === 'network') return 'Could not reach the admin API. Try again.'
    }
    return 'Could not update this account. Try again.'
  }

  async function load(): Promise<void> {
    loading = true
    error = ''
    try {
      detail = await api.account(accountId)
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
    notice = ''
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
      if (current === 'suspend') {
        await api.suspend(detail.id, { reason: value.trim() })
        notice = 'Account suspended.'
      } else {
        const note = value.trim()
        await api.unsuspend(detail.id, note.length > 0 ? { note } : {})
        notice = 'Account unsuspended.'
      }
      action = null
      await load()
    } catch (caught) {
      actionError = mutationErrorFor(caught, current === 'suspend' ? 'reason' : 'note')
    } finally {
      busy = false
    }
  }

  onMount(() => {
    void load()
  })
</script>

{#if loading && detail === null}
  <p class="paper-loading" role="status">Loading account...</p>
{:else if error && detail === null}
  <section class="paper-card admin-section">
    <p class="paper-error" role="alert">{error}</p>
    <div class="paper-actions">
      <button type="button" class="paper-btn" onclick={() => void load()}>Try again</button>
      <a class="paper-link" href="#/accounts">Back to accounts</a>
    </div>
  </section>
{:else if detail}
  <section class="paper-card admin-section" aria-labelledby="account-detail-title">
    <p class="admin-kicker">Community</p>
    <div class="paper-list-item-head">
      <h2 id="account-detail-title" class="admin-section-title">Account detail</h2>
    </div>
    <p class="paper-mono">{detail.id}</p>
    <div class="paper-actions">
      <a class="paper-link" href="#/accounts">Back to accounts</a>
      {#if detail.suspended}
        <button type="button" class="paper-btn primary" onclick={() => openAction('unsuspend')}>
          Unsuspend
        </button>
      {:else}
        <button type="button" class="paper-btn danger" onclick={() => openAction('suspend')}>
          Suspend
        </button>
      {/if}
    </div>
    {#if notice}
      <p class="paper-notice" role="status">{notice}</p>
    {/if}
  </section>

  <section class="paper-card admin-section" aria-labelledby="account-identity-title">
    <header class="paper-card-head">
      <h3 id="account-identity-title" class="paper-card-title">Account details</h3>
      <div class="paper-actions">
        {#if detail.isAdmin}
          <PaperBadge label="Admin" />
        {/if}
        {#if detail.suspended}
          <PaperBadge label="Suspended" />
        {/if}
      </div>
    </header>
    <dl class="paper-dl">
      <div>
        <dt>Account id</dt>
        <dd class="paper-mono">{detail.id}</dd>
      </div>
      <div>
        <dt>Email</dt>
        <dd>{detail.email ?? 'None'}</dd>
      </div>
      <div>
        <dt>PSN</dt>
        <dd>{detail.psn ?? 'None'}</dd>
      </div>
      <div>
        <dt>Access</dt>
        <dd>{detail.isAdmin ? 'Admin' : 'Member'}</dd>
      </div>
      <div>
        <dt>Created</dt>
        <dd>{formatDateTime(detail.createdAt)}</dd>
      </div>
      <div>
        <dt>Last login</dt>
        <dd>{detail.lastLoginAt ? formatDateTime(detail.lastLoginAt) : 'Never'}</dd>
      </div>
      <div>
        <dt>Uploads</dt>
        <dd>{detail.uploads}</dd>
      </div>
      <div>
        <dt>Fetches</dt>
        <dd>{detail.fetches}</dd>
      </div>
    </dl>
  </section>

  <section class="paper-card admin-section" aria-labelledby="account-suspension-title">
    <header class="paper-card-head">
      <h3 id="account-suspension-title" class="paper-card-title">Suspension</h3>
    </header>
    {#if detail.suspension}
      <dl class="paper-dl">
        <div>
          <dt>Reason</dt>
          <dd>{detail.suspension.reason}</dd>
        </div>
        <div>
          <dt>Suspended at</dt>
          <dd>{formatDateTime(detail.suspension.suspendedAt)}</dd>
        </div>
        <div>
          <dt>Suspended by</dt>
          <dd>
            {#if detail.suspension.suspendedById}
              <a
                class="paper-link"
                href={`#/accounts/${encodeURIComponent(detail.suspension.suspendedById)}`}
              >
                {detail.suspension.suspendedByEmail ?? detail.suspension.suspendedById}
              </a>
            {:else}
              {detail.suspension.suspendedByEmail ?? 'System'}
            {/if}
          </dd>
        </div>
      </dl>
    {:else}
      <p class="paper-empty">No active suspension.</p>
    {/if}
  </section>

  <section class="paper-card admin-section" aria-labelledby="account-laps-title">
    <header class="paper-card-head">
      <h3 id="account-laps-title" class="paper-card-title">Laps</h3>
    </header>
    {#if detail.laps.length === 0}
      <p class="paper-empty">No laps from this account.</p>
    {:else}
      <div class="paper-table-wrap">
        <table class="paper-table">
          <thead>
            <tr>
              <th scope="col">Lap</th>
              <th scope="col">State</th>
              <th scope="col">Track</th>
              <th scope="col">Car</th>
              <th scope="col">Lap time</th>
              <th scope="col">Published</th>
            </tr>
          </thead>
          <tbody>
            {#each detail.laps as lap (lap.id)}
              <tr>
                <td data-label="Lap">
                  <a class="paper-link paper-mono" href={`#/laps/${encodeURIComponent(lap.id)}`}>
                    {lap.id}
                  </a>
                </td>
                <td data-label="State">
                  <PaperBadge label={STATE_LABELS[lap.state]} />
                </td>
                <td data-label="Track">{lap.trackLabel}</td>
                <td data-label="Car">{lap.carName}</td>
                <td data-label="Lap time">{formatLapTime(lap.lapTimeMs)}</td>
                <td data-label="Published">
                  {lap.publishedAt ? formatDateTime(lap.publishedAt) : 'Not published'}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <section class="paper-card admin-section" aria-labelledby="account-audit-title">
    <header class="paper-card-head">
      <h3 id="account-audit-title" class="paper-card-title">Audit history</h3>
    </header>
    {#if detail.audit.length === 0}
      <p class="paper-empty">No audit entries for this account.</p>
    {:else}
      <ol class="paper-timeline">
        {#each detail.audit as entry (entry.id)}
          <li>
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
      </ol>
    {/if}
  </section>
{/if}

{#if action === 'suspend'}
  <ConfirmAction
    title="Suspend this account"
    description="The account cannot use the community API, its sessions are revoked and its laps are hidden."
    fieldLabel="Reason"
    fieldPlaceholder="Why this account is suspended"
    fieldRequired
    confirmLabel="Suspend"
    busy={busy}
    error={actionError}
    onConfirm={(value) => void confirmAction(value)}
    onCancel={closeAction}
  />
{:else if action === 'unsuspend'}
  <ConfirmAction
    title="Unsuspend this account"
    description="The account can use the community again."
    fieldLabel="Note"
    fieldPlaceholder="Optional note for the audit log"
    confirmLabel="Unsuspend"
    variant="primary"
    busy={busy}
    error={actionError}
    onConfirm={(value) => void confirmAction(value)}
    onCancel={closeAction}
  />
{/if}
