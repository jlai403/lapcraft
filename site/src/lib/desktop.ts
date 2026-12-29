export function initDesktop(): void {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  const flow = document.querySelector<HTMLElement>('.desktop-flow')
  const steps = Array.from(document.querySelectorAll<HTMLElement>('[data-desktop-step]'))
  const shots = Array.from(document.querySelectorAll<HTMLElement>('[data-desktop-shot]'))
  const stage = document.querySelector<HTMLElement>('[data-desktop-stage]')
  if (!flow || !steps.length || !shots.length || !stage) return

  const showInline = (): void => {
    steps.forEach((step) => {
      step.classList.add('active')
      const media = step.querySelector<HTMLElement>('[data-desktop-inline]')
      if (media) media.hidden = false
    })
    stage.hidden = true
  }

  if (reduced) {
    showInline()
    return
  }

  let active = -1
  const activate = (index: number): void => {
    if (index === active) return
    active = index
    steps.forEach((step, i) => step.classList.toggle('active', i === index))
    shots.forEach((shot, i) => shot.classList.toggle('active', i === index))
  }

  const update = (): void => {
    const rect = flow.getBoundingClientRect()
    const viewport = window.innerHeight
    const span = rect.height + viewport
    const progress = span > 0 ? Math.max(0, Math.min(1, (viewport - rect.top) / span)) : 0.5
    const shift = (0.5 - progress) * 24
    stage.style.setProperty('--shift', `${shift.toFixed(2)}px`)

    const stageBottom = Math.max(0, Math.min(stage.getBoundingClientRect().bottom, viewport))
    const target = stageBottom + (viewport - stageBottom) * 0.3
    let best = 0
    let bestDistance = Number.POSITIVE_INFINITY
    steps.forEach((step, index) => {
      const bounds = step.getBoundingClientRect()
      const distance =
        bounds.top <= target && bounds.bottom >= target
          ? 0
          : Math.min(Math.abs(bounds.top - target), Math.abs(bounds.bottom - target))
      if (distance < bestDistance) {
        bestDistance = distance
        best = index
      }
    })
    activate(best)
  }

  let ticking = false
  const onScroll = (): void => {
    if (ticking) return
    ticking = true
    requestAnimationFrame(() => {
      ticking = false
      update()
    })
  }

  window.addEventListener('scroll', onScroll, { passive: true })
  window.addEventListener('resize', onScroll)
  update()
}
