import { readdirSync, readFileSync } from 'node:fs'
import { dirname, join, relative, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { findViolations, type SourceFile } from './boundaries'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')

function sources(dir: string): SourceFile[] {
  const files: SourceFile[] = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      files.push(...sources(path))
    } else if (entry.name.endsWith('.ts')) {
      files.push({
        path: relative(root, path).split(sep).join('/'),
        source: readFileSync(path, 'utf8'),
      })
    }
  }
  return files
}

const violations = findViolations(sources(join(root, 'src')))

if (violations.length > 0) {
  for (const violation of violations) {
    console.error(`${violation.file}: ${violation.from} -> ${violation.to} (${violation.specifier})`)
  }
  console.error(`\n${violations.length} layer violation(s).`)
  process.exit(1)
}

console.log('Layer imports are clean.')
