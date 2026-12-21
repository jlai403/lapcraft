# Moderation is reversible and audited in one log

Status: accepted

Moderation hides content without destroying it. A takedown moves a published lap to the non-terminal `taken_down` state. Every community and owner read path returns `not_found`, the lap keeps its telemetry and clip bytes, and an admin restore returns it to `published` with its original `published_at`. The owner can still unpublish a taken-down lap, which deletes its bytes and tombstones the row as before. A takedown on any other state, a restore on a lap that is not taken down, and publish or metadata updates on a taken-down lap are `conflict`.

Suspension blocks an account from every `/v1/*` route except the anonymous `/v1/health`, revokes its sessions so old tokens stay dead, and hides its published laps from the board and from every other account while keeping all rows and bytes. Erasure is blocked until the suspension is lifted. Admin routes live under `/v1/admin/*`; a signed-in non-admin gets `not_found` (404) and a signed-out caller gets `unauthorized` (401). Mutations that would leave the community without an active admin return `last_admin` (409), and an admin cannot suspend their own account (`cannot_suspend_self`, 409).

Roles live in `account_admin`. Suspensions live in `account_suspension`. One append-only `audit_log` records lap, account and admin changes, including publishes, unpublishes, flagged checks, takedowns, restores, suspensions, unsuspensions and admin grants and revocations. It replaces `lap_audit`, and `relisted` becomes `restored`. Audit rows have no foreign keys that erase them and no update or delete route. `detail` is JSON holding only an optional `reason` and `note`, never an email or PSN. Reads join the account by id for an email and return null after erasure.

## Considered options

**Delete bytes on takedown.** Rejected: a takedown may be reversed, and owner unpublish already covers permanent removal. Keeping the bytes also lets an admin review the telemetry and clip that was reported.

**Keep a suspended account's laps visible.** Rejected: suspension is a moderation action against the account, and leaving its laps on the board would let a suspended account keep receiving fetches. Hiding them at read time keeps the rows and bytes intact for a lift or an erasure request.

**A separate audit table for account and admin changes.** Rejected: one append-only log gives the console one timeline, one cursor and one erasure rule, and avoids a second place for actor and target ids to drift.

## Consequences

- `LapState` gains `taken_down` between `published` and `deleted`. It is not terminal, and `publish` and `updateFacts` refuse it with `conflict`.
- The board query excludes taken-down laps by state and suspended owners by a suspension check. Direct metadata, telemetry and clip reads return `not_found` for both, including for the owner, while admin reads still serve them.
- `account_admin` holds the role and grant metadata, not a second login system. Better Auth stays the only identity store.
- `account_suspension` holds the reason, timestamp and acting admin, and session revocation is part of the suspension transition.
- `audit_log` is wider than `lap_audit` and records `restored` instead of `relisted`. Audit reads keep plain account ids and null emails after an account is erased.
- Reports and the moderation queue remain deferred.
