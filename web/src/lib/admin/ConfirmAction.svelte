<script lang="ts">
  import { onMount } from 'svelte'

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
  let dialogElement = $state<HTMLFormElement | null>(null)
  const uid = $props.id()
  const titleId = `${uid}-title`
  const fieldId = `${uid}-field`
  const trimmed = $derived(value.trim())
  const blocked = $derived(busy || (fieldRequired && trimmed.length === 0))

  function submit(): void {
    if (blocked) return
    onConfirm(value)
  }

  const FOCUSABLE =
    'a[href], button:not([disabled]), textarea:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])'

  function focusableElements(): HTMLElement[] {
    if (dialogElement === null) return []
    return [...dialogElement.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
      (element) => !element.hasAttribute('hidden'),
    )
  }

  function focusInitial(): void {
    const field = dialogElement?.querySelector<HTMLElement>('textarea, input, select')
    const target = field ?? focusableElements()[0] ?? dialogElement
    target?.focus()
  }

  onMount(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null
    focusInitial()
    return () => {
      if (previous !== null && document.contains(previous)) previous.focus()
    }
  })

  function handleKey(event: KeyboardEvent): void {
    if (event.key === 'Escape' && !busy) {
      onCancel()
      return
    }
    if (event.key !== 'Tab') return
    const items = focusableElements()
    if (items.length === 0) {
      event.preventDefault()
      dialogElement?.focus()
      return
    }
    const first = items[0]
    const last = items[items.length - 1]
    if (first === undefined || last === undefined) return
    const active = document.activeElement
    const inside = active instanceof Node && dialogElement?.contains(active) === true
    if (event.shiftKey) {
      if (!inside || active === first) {
        event.preventDefault()
        last.focus()
      }
    } else if (!inside || active === last) {
      event.preventDefault()
      first.focus()
    }
  }
</script>

<svelte:window onkeydown={handleKey} />

<div class="paper-dialog-backdrop">
  <form
    bind:this={dialogElement}
    class="paper-dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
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
