import { readdirSync, readFileSync } from 'node:fs'
import { dirname, join, relative, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { findViolations, type SourceFile } from '../tools/boundaries'

function file(path: string, ...specifiers: string[]): SourceFile {
  const imports = specifiers
    .map((specifier) => `import { x } from '${specifier}'`)
    .join('\n')
  return { path, source: imports }
}

function codes(files: SourceFile[]): string[] {
  return findViolations(files).map((v) => `${v.from}->${v.to}`)
}

describe('findViolations', () => {
  it('lets http use application and domain', () => {
    expect(codes([file('api/src/http/route.ts', '../application/x', '../domain/core/refusal')])).toEqual([])
  })

  it('stops http from reaching persistence', () => {
    expect(codes([file('api/src/http/route.ts', '../persistence/d1/lap-repository')])).toEqual([
      'http->persistence',
    ])
  })

  it('stops application from reaching persistence', () => {
    expect(codes([file('api/src/application/publish.ts', '../persistence/r2/object-store')])).toEqual([
      'application->persistence',
    ])
  })

  it('stops persistence from reaching application', () => {
    expect(codes([file('api/src/persistence/d1/lap.ts', '../../application/ports')])).toEqual([
      'persistence->application',
    ])
  })

  it('keeps domain free of packages, config and other layers', () => {
    expect(
      codes([
        file(
          'api/src/domain/community/lap.ts',
          'hono',
          '../core/refusal',
          '../../application/ports',
          '../../config/limits',
        ),
      ]),
    ).toEqual(['domain->external', 'domain->application', 'domain->config'])
  })

  it('lets main import every layer', () => {
    expect(
      codes([
        file(
          'api/src/main/app.ts',
          '../http/problem',
          '../application/publish',
          '../persistence/d1/lap-repository',
          '../config/env',
          '../domain/core/refusal',
        ),
      ]),
    ).toEqual([])
  })

  it('catches dynamic imports and re-exports', () => {
    expect(
      findViolations([
        { path: 'api/src/http/a.ts', source: "await import('../persistence/x')" },
        { path: 'api/src/http/b.ts', source: "export { x } from '../persistence/y'" },
      ]),
    ).toHaveLength(2)
  })

  it('does not police test files', () => {
    expect(codes([file('api/src/http/route.test.ts', '../persistence/d1/lap-repository', 'vitest')])).toEqual([])
  })

  it('rejects imports that leave src', () => {
    expect(codes([file('api/src/config/env.ts', '../../tools/boundaries')])).toEqual(['config->outside src'])
  })

  it('passes on this repository', () => {
    const apiRoot = join(dirname(fileURLToPath(import.meta.url)), '..')

    const collect = (dir: string): SourceFile[] =>
      readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const path = join(dir, entry.name)
        if (entry.isDirectory()) return collect(path)
        if (!entry.name.endsWith('.ts')) return []
        return [
          {
            path: relative(join(apiRoot, '..'), path).split(sep).join('/'),
            source: readFileSync(path, 'utf8'),
          },
        ]
      })

    expect(findViolations(collect(join(apiRoot, 'src')))).toEqual([])
  })
})
