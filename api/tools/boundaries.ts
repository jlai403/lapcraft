import { posix } from 'node:path'

export type Layer = 'main' | 'http' | 'application' | 'domain' | 'persistence' | 'config'

const LAYERS: readonly Layer[] = ['main', 'http', 'application', 'domain', 'persistence', 'config']

const ALLOWED: Record<Layer, ReadonlySet<Layer>> = {
  domain: new Set<Layer>(['domain']),
  application: new Set<Layer>(['application', 'domain', 'config']),
  persistence: new Set<Layer>(['persistence', 'domain', 'config']),
  http: new Set<Layer>(['http', 'application', 'domain', 'config']),
  config: new Set<Layer>(['config', 'domain']),
  main: new Set<Layer>(LAYERS),
}

export type SourceFile = {
  path: string
  source: string
}

export type Violation = {
  file: string
  from: Layer
  to: Layer | 'external' | 'outside src'
  specifier: string
}

const FROM = /\b(?:import|export)\b[^'"\n]*?\bfrom\s*['"]([^'"]+)['"]/g
const DYNAMIC = /\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)/g

export function layerOf(path: string): Layer | null {
  const marker = path.indexOf('/src/')
  const rest = marker === -1 && path.startsWith('src/') ? path.slice(4) : path.slice(marker + 5)
  const head = rest.split('/')[0]
  return LAYERS.find((layer) => layer === head) ?? null
}

function specifiers(source: string): string[] {
  const found: string[] = []
  for (const pattern of [FROM, DYNAMIC]) {
    for (const match of source.matchAll(pattern)) {
      const specifier = match[1]
      if (specifier !== undefined) found.push(specifier)
    }
  }
  return found
}

export function findViolations(files: readonly SourceFile[]): Violation[] {
  const violations: Violation[] = []

  for (const file of files) {
    if (file.path.endsWith('.test.ts')) continue

    const from = layerOf(file.path)
    if (from === null) continue

    for (const specifier of specifiers(file.source)) {
      if (!specifier.startsWith('.')) {
        if (from === 'domain') {
          violations.push({ file: file.path, from, to: 'external', specifier })
        }
        continue
      }

      const target = posix.normalize(posix.join(posix.dirname(file.path), specifier))
      const insideSrc = target.includes('/src/') || target.startsWith('src/')
      const to = insideSrc ? layerOf(target) : null
      if (to === null) {
        violations.push({ file: file.path, from, to: 'outside src', specifier })
        continue
      }
      if (!ALLOWED[from].has(to)) {
        violations.push({ file: file.path, from, to, specifier })
      }
    }
  }

  return violations
}
