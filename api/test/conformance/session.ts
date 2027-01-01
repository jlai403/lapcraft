import { createAccount, createLap, resetFixtures, type FixtureBindings } from '../support/fixtures'
import { conformanceCases } from './cases'
import type { ConformanceStart } from './types'

export async function startConformanceCase(bindings: FixtureBindings, id: string): Promise<ConformanceStart> {
  const conformanceCase = conformanceCases.find((entry) => entry.id === id)
  if (conformanceCase === undefined) throw new Error(`unknown conformance case: ${id}`)

  await resetFixtures(bindings)

  const actors: ConformanceStart['actors'] = {}
  for (const [key, input] of Object.entries(conformanceCase.actors)) {
    actors[key] = await createAccount(bindings, input)
  }

  const laps: ConformanceStart['laps'] = {}
  for (const [key, input] of Object.entries(conformanceCase.laps)) {
    const { owner, ...lapInput } = input
    const actor = actors[owner]
    if (actor === undefined) throw new Error(`unknown conformance actor: ${owner}`)
    laps[key] = await createLap(bindings, { ...lapInput, ownerId: actor.id })
  }

  return { actors, laps }
}
