# Published state is account-scoped

Status: accepted

The library is device-local and stays the same no matter who is signed in. Signing in, signing out or switching accounts never adds, removes or hides a lap on the device, including fetched laps. Published state belongs to the signed-in Account, not to the device.

`PublishedRef` carries the `accountId` that published the lap. Only the matching account sees the `Published` pill, the Yours entry, `Unpublish` and `Upload replay` for that lap. A lap published by another account stays in the library, shows `Published by another account`, and cannot be published by the current account. It has no Publish or Unpublish action until its owning account signs back in.

Yours is a server-backed list of the signed-in account's published laps. It is not derived from the local library, so deleting a local copy leaves the lap in Yours with `Download`. Downloading an own published lap restores it as a captured lap with its published reference and the owning account, so it is editable, included in library exports again, and can be unpublished. A local delete never unpublishes: unpublishing deletes the server lap and retires its id.

Legacy references written before this decision have no account id. Reconcile binds such a reference to the signed-in account only when its server id appears in that account's own list. References owned by another account are untouched, and references missing from the own list are retained because a taken-down lap is omitted from the list while its owner still needs the Unpublish path. `LapRecord` schema v4 adds `published.accountId`; v2 and v3 records still read and upgrade to v4 on write.

## Considered options

**Local-only Yours.** Rejected: deleting the local copy would make a published lap unreachable even though it is still on the server.

**Clear references missing from the own list.** Rejected: a taken-down lap is absent from the list, so clearing it would drop the owner's Unpublish path and let the lap be published again as a second server lap.

**Per-account local libraries.** Rejected: it breaks local-first use and hides fetched laps when the account changes.

## Consequences

- `PublishedRef` gains `accountId`, and `LapRecord` schema v4 adds `published.accountId`. Readers keep accepting v2 and v3.
- Library rows, actions, Yours and replay upload all derive published state from the signed-in account id.
- `LapSummary` distinguishes `publishedHere` from `publishedElsewhere`. A lap published by another account keeps only `Edit`.
- Yours loads from `GET /v1/me/laps` and shows `Upload replay` and `Unpublish` for a local matching lap, or `Download` when there is no local copy.
- `Download` restores an owned captured lap and opens it. Repeating it is idempotent and an existing local copy with a different local id is opened, not duplicated.
- Local remove and Unpublish stay separate. The delete confirmation for a published lap explains that the community copy stays published.
- FetchClip accepts fetched laps or an active published reference for the signed-in account, so an own restored lap without a local clip can download its replay while an unpublished captured lap cannot.
