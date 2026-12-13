/**
 * Publication state of a lap. `deleted` is terminal: a later publish mints a new id.
 *
 * Lives here rather than on the aggregate because a `conflict` refusal carries it.
 */
export type LapState = 'draft' | 'stored' | 'published' | 'deleted'
