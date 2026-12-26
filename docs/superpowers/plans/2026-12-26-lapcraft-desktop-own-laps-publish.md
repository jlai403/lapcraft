# LapCraft Desktop Account-Scoped Published State and Background Publishing Plan

**Goal:** Port latest Android #125 and #127 behavior: `PublishedRef.accountId` and lap schema v4, account-scoped published state, own-laps list/reconcile/restore, and persistent background publish jobs with auto-publish.

**Spec:** `docs/adr/0014-published-state-is-account-scoped.md`, `docs/specs/2026-12-11-community-architecture.md`, Android `android/community/src/.../own`, `android/core/.../LapStore.kt`, `android/app/src/main/kotlin/.../app/publish`.

## Global Constraints

- No comments in new code; sentence-case copy, no em dashes or curly quotes.
- No Android production changes; add shared conformance fixtures where Android schema/API contracts change.
- Lap schema writes v4, reads v2 to v4. Published state is account-scoped; library itself stays device-local across sign-in/out/switch.
- Legacy refs without account id bind only when server id appears in matching own-laps response. Never clear missing refs.
- Yours is server-backed `GET /v1/me/laps`; Download restores own lap as captured with published ref and account id, idempotent.
- FetchClip accepts fetched laps or active published ref for signed-in account.
- Background publish jobs persist before network, resume on app start, keep account id and reserved server id, serial foreground service equivalent, leaving screen does not cancel; Cancel only affects job. Auto-publish is local off-by-default, prompted once after first successful manual publish, queues only new captured laps and replays saved for published captured laps, never existing laps/edits; turning off cancels automatic jobs only.
- Rust fmt/clippy/workspace tests and Android gates.

## Tasks

### Task 1: Schema v4, account identity, own-laps API/reconcile/restore and account-scoped UI

Modify `lapcraft-formats` record/PublishedRef/account_id v4 read v2..4; storage `LapSummary` published_here/elsewhere helpers, write_restored; community API `GET /v1/me/laps` pagination ownPublished DTOs and FetchClip/restored/download rules; app account resolver/backfill via `/v1/me` with unauthorized clearing and Unavailable retry; UI badges/actions/Yours server-backed Download/restore, legacy reconcile, account display/PSN, Edit/Player/Upload/Unpublish gating. Add tests and conformance fixture update.

### Task 2: Persistent background publish jobs and auto-publish

Add durable publish job store and runtime in app/platform-compatible storage, serial job runner that resumes at startup, persists reserved server id/account id, handles publish/telemetry conflicts against server, uploads replay parts with resume/retry, progress/cancel; background operation survives screen changes and app window close (process-owned), auto-publish trigger after first successful manual publish setting prompt, queue new captured laps/replays only when enabled and owner account active, cancel auto jobs on disable. UI indicators and tests.

### Task 3: Docs, fixtures, acceptance checklist and gates

Update implementation notes, parity plan, conformance fixtures/README and the unchecked Android #125/#127 reference-machine checklist in `desktop/acceptance/own-laps-publish.md` for M5 Pro and Linux T2. Run full gates.
