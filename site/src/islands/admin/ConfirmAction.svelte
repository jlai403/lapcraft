<script lang="ts">
  interface Props {
    title: string
    description?: string
    confirmLabel: string
    cancelLabel?: string
    fieldLabel?: string
    fieldPlaceholder?: string
    fieldRequired?: boolean
    variant?: 'danger' | 'primary'
    busy?: boolean
    error?: string
    onConfirm: (value: string) => void
    onCancel: () => void
  }

  let {
    title,
    description = '',
    confirmLabel,
    cancelLabel = 'Cancel',
    fieldLabel = '',
    fieldPlaceholder = '',
    fieldRequired = false,
    variant = 'danger',
    busy = false,
    error = '',
    onConfirm,
    onCancel,
  }: Props = $props()

  let value = $state('')
  const uid = $props.id()
  const titleId = `${uid}-title`
  const fieldId = `${uid}-field`
  const trimmed = $derived(value.trim())
  const blocked = $derived(busy || (fieldRequired && trimmed.length === 0))

  function submit(): void {
    if (blocked) return
    onConfirm(value)
  }

  function handleKey(event: KeyboardEvent): void {
    if (event.key === 'Escape' && !busy) onCancel()
  }
</script>

<svelte:window onkeydown={handleKey} />

<div class="paper-dialog-backdrop">
  <form
    class="paper-dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    onsubmit={(event) => {
      event.preventDefault()
      submit()
    }}
  >
    <h2 id={titleId} class="paper-dialog-title">{title}</h2>
    {#if description}
      <p class="paper-hint">{description}</p>
    {/if}
    {#if fieldLabel}
      <div class="paper-field">
        <label class="paper-label" for={fieldId}>{fieldLabel}{#if fieldRequired} (required){/if}</label>
        <textarea
          id={fieldId}
          class="paper-textarea"
          rows="3"
          placeholder={fieldPlaceholder}
          bind:value
        ></textarea>
      </div>
    {/if}
    {#if error}
      <p class="paper-error" role="alert">{error}</p>
    {/if}
    <div class="paper-dialog-actions">
      <button type="button" class="paper-btn ghost" onclick={onCancel} disabled={busy}>{cancelLabel}</button>
      <button type="submit" class="paper-btn {variant}" disabled={blocked}>{busy ? 'Working...' : confirmLabel}</button>
    </div>
  </form>
</div>
