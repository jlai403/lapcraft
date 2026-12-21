<script lang="ts">
  type BadgeTone = 'published' | 'taken-down' | 'suspended' | 'admin' | 'flagged' | 'pending' | 'ok' | 'neutral'

  interface Props {
    label: string
    tone?: BadgeTone
  }

  let { label, tone }: Props = $props()

  function toneFor(value: string): BadgeTone {
    const key = value.trim().toLowerCase()
    if (key === 'published') return 'published'
    if (key === 'taken down') return 'taken-down'
    if (key === 'suspended') return 'suspended'
    if (key === 'admin') return 'admin'
    if (key === 'flagged') return 'flagged'
    if (key === 'pending') return 'pending'
    if (key === 'ok') return 'ok'
    return 'neutral'
  }

  const resolved = $derived(tone ?? toneFor(label))
</script>

<span class="paper-stamp {resolved}">{label}</span>
