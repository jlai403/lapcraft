/** Wall clock, injected so transitions are deterministic in tests. */
export type Clock = {
  /** Epoch milliseconds. Persistence formats it; the domain never touches `Date`. */
  nowMs(): number
}
