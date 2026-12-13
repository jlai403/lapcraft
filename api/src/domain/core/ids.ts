/** Identity minting, injected so tests get stable ids. Lap ids come from the client. */
export type IdGen = {
  newId(): string
}
