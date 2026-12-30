# Desktop Published State Owner Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give account-scoped published state one owner in `lapcraft-storage` for typed capabilities, local transitions, legacy binding, restore and retirement, then migrate app and UI callers to it.

**Architecture:** Add a `published` module in `lapcraft-storage` with typed account-scoped state, capabilities, denials and local transitions. `LapSummary` carries the typed state; raw published refs and storage writes stay inside the module. App workflows keep network calls and translate typed denials to `CommunityError`; UI renders typed status and actions without deriving ownership from `PublishedRef`.

**Tech Stack:** Rust workspace under `desktop/`, `lapcraft-storage`, `lapcraft-formats`, `lapcraft-community`, `lapcraft-app`, `lapcraft-ui`.

**Spec:** ADR 0014 `docs/adr/0014-published-state-is-account-scoped.md`, `GLOSSARY.md`, and the decisions in this plan.

## Global Constraints

- Desktop only. Do not modify Android production code; update shared conformance fixtures only if tests require it, and prefer no fixture changes.
- No data migration. Keep lap schema v4 writes, v2 to v4 reads, `retired-published.json`, `publish-jobs.json` and archive formats unchanged.
- No comments in new or edited code. Run the `no-comments` diff check before each commit.
- Preserve ADR 0014 behavior: library stays device-local across sign-in/sign-out/account switches; only matching account sees `Published`, `Unpublish` and `Upload replay`; other or unbound legacy refs show `Published by another account`; signed out hides the publishing pill but keeps delete warning and blocks publish/unpublish; legacy refs bind only when listed in `GET /v1/me/laps` and missing refs stay; unpublish deletes server lap and retires id; local delete never unpublishes; restore is idempotent.
- Keep metadata validation, track/driver publish checks, owner PSN auto-publish checks, and unrelated fetched-lap rules for edit/export/reencode out of the published-state module.
- Revalidate at local completion: app workflows check the typed capability before the request and local transitions revalidate account and current ref before writing. A stale account switch or changed ref must not apply.
- Network calls stay in app workflows. Store typed denials in storage; app workflows translate them once to `CommunityError`.
- Use sentence case, plain words, no em dashes or curly quotes in docs/UI copy.

## Review Focus

- Signed out with a local published ref: no published pill in library/player, delete still warns, publish and unpublish capabilities deny with `SignedOut`, `FetchReplay` denies with `SignedOut`.
- Legacy ref without `account_id` while signed in: visible as `PublishedElsewhere`, can bind during reconcile only when its server id appears in own laps, missing refs stay, other-account refs stay untouched.
- Fetched lap with a local published ref: no published pill, delete warning retained, replay fetch allowed when signed in, publish/unpublish/upload replay denied `FetchedReadOnly`.
- Account switch or local ref change during a network request: local completion returns a typed denial and writes nothing; app returns forbidden/conflict and UI keeps old refs and shows no success.
- Retired published id: reused by publish, fetch, restore or recorded publish is refused with `PublishedIdRetired`; clearing publish retires the id and persists across reopen.

---

### Task 1: Add published-state module and local transitions

**Files:**
- Create: `desktop/crates/lapcraft-storage/src/published.rs`
- Modify: `desktop/crates/lapcraft-storage/src/lib.rs`
- Modify: `desktop/crates/lapcraft-storage/src/store.rs`
- Test: `desktop/crates/lapcraft-storage/tests/published.rs`

**Interfaces:**
- Consumes: `LapStore`, `LapError`, `LapRecord`, `LapOrigin`, `PublishedRef`, `LapSummary` from existing storage/formats code.
- Produces:
  - `PublishedStatus { NotPublished, PublishedHere, PublishedElsewhere, PublishedSignedOut }`
  - `PublishedAction { Publish, Unpublish, UploadReplay, FetchReplay }`
  - `PublishedDenial { SignedOut, MissingLap, FetchedReadOnly, AlreadyPublished, PublishedByAnotherAccount, NotPublished, PublishedIdRetired, InvalidPublishedId }`
  - `PublishedError { Denied(PublishedDenial), Lap(LapError) }` with `denial(&self) -> Option<PublishedDenial>`, `Display`, `Error`, `From<LapError>`
  - `PublishedOwnLap { pub id: String, pub published_at: Option<String> }`
  - `PublishedState` with `status() -> PublishedStatus`, `has_published_ref() -> bool`, `is_published_here() -> bool`, `is_published_elsewhere() -> bool`, `can(PublishedAction) -> bool`, `denial(PublishedAction) -> Option<PublishedDenial>`, `Default` (NotPublished, signed out, nothing allowed)
  - `LapStore` methods:
    - `published_state(&self, lap_id: &str, account_id: Option<&str>) -> Option<PublishedState>`
    - `active_published_id(&self, lap_id: &str, account_id: &str) -> Option<String>`
    - `stored_published_id(&self, lap_id: &str) -> Option<String>`
    - `find_own_local(&self, server_id: &str, account_id: &str) -> Option<String>`
    - `fetch_lap(&self, id: &str, record: &LapRecord, telemetry: &[u8]) -> Result<bool, PublishedError>`
    - `restore_own_lap(&self, server_id: &str, fetched: &LapRecord, telemetry: &[u8], account_id: &str) -> Result<bool, PublishedError>`
    - `record_published(&self, lap_id: &str, account_id: &str, server_id: &str, published_at: Option<&str>) -> Result<LapRecord, PublishedError>`
    - `complete_unpublish(&self, lap_id: &str, account_id: &str, server_id: &str) -> Result<LapRecord, PublishedError>`
    - `reconcile_own_laps(&self, account_id: &str, own_laps: &[PublishedOwnLap]) -> usize`
  - `LapSummary` gains `#[serde(skip)] pub published_state: PublishedState`; existing fields remain for Tasks 1 to 3 and are removed in Task 4.

- [ ] **Step 1: Write failing module tests** in `desktop/crates/lapcraft-storage/tests/published.rs` covering:
  - `summaries_report_account_scoped_published_states`: captured ref for same account is `PublishedHere`; other account and unbound legacy are `PublishedElsewhere`; signed out is `PublishedSignedOut`; fetched with ref is `NotPublished` with `has_published_ref()` true.
  - `capabilities_follow_account_published_and_fetched_state`: exact `can` and `denial` for `Publish`, `Unpublish`, `UploadReplay` and `FetchReplay` in own, other, legacy, signed-out, unpublished and fetched cases.
  - `fetch_lap_writes_fetched_lap_and_rejects_retired_ids`: writes origin `Fetched`, schema v4, telemetry, idempotent false when existing; retired id and retired published ref return `PublishedIdRetired`.
  - `restore_own_lap_writes_captured_lap_and_is_idempotent`: builds captured schema v4 record with `PublishedRef { id, published_at, account_id: Some(account) }`; repeated write returns false; `find_own_local` finds it by server id and account only.
  - `record_published_sets_account_and_rejects_stale_results`: sets ref account and published time; same id/account is idempotent; other account or existing different ref returns `AlreadyPublished`/`PublishedByAnotherAccount`; retired target returns `PublishedIdRetired`; existing ref stays unchanged on denial.
  - `complete_unpublish_clears_ref_retires_id_and_revalidates`: wrong account, wrong id or missing ref denied without writing; success clears ref, retires id and persists across reopen.
  - `reconcile_own_laps_binds_only_listed_refs`: binds listed legacy refs to account and updates published time; keeps other-account refs and missing refs untouched; skips fetched and unpublished laps.
  - `published_transitions_preserve_record_and_retired_file_shapes`: `lap.json` keeps schema v4 and existing JSON key shape; retired list remains JSON string array.

- [ ] **Step 2: Run tests to verify failure**

Run: `cd desktop && cargo test -p lapcraft-storage --test published`
Expected: compile failure for missing module/types/methods.

- [ ] **Step 3: Implement `published.rs` and summary integration**

Create `PublishedState::from_record(record: &LapRecord, account_id: Option<&str>) -> PublishedState` internally (or equivalent pure helper) with:
- Fetched origin never sets `PublishedHere` or `PublishedElsewhere`; `NotPublished`, `has_published_ref` from ref presence; capabilities deny publish/unpublish/upload with `FetchedReadOnly`, allow `FetchReplay` only when signed in and ref present.
- Captured origin with no ref: `NotPublished`; signed in allows `Publish`; signed out denies actions with `SignedOut`.
- Captured origin with ref matching signed-in non-empty account: `PublishedHere`; allows `Unpublish`, `UploadReplay`, `FetchReplay`; denies `Publish` with `AlreadyPublished`.
- Captured origin with ref not matching signed-in account, or unbound legacy ref: `PublishedElsewhere`; denies `Publish`/`Unpublish`/`UploadReplay`/`FetchReplay` with `PublishedByAnotherAccount` (signed in).
- Captured origin with ref while signed out: `PublishedSignedOut`; hides pill through status, retains `has_published_ref()`, denies actions with `SignedOut`/`PublishedByAnotherAccount` consistently as above.
- `PublishedAction::FetchReplay` allows signed-in captured own published and signed-in fetched lap with ref; otherwise typed denial.
- Local transitions perform own schema v4 validation, telemetry header validation, retired-id checks, idempotent existing-lap writes and atomic writes via storage helpers. `record_published` and `complete_unpublish` revalidate current ref/account and never overwrite a stale state. `restore_own_lap` requires non-empty account, valid server id, not retired; builds captured schema v4 record from fetched record and ref.
- Re-export new types from `lapcraft-storage/src/lib.rs`.
- Compute `LapSummary.published_state` in `summary_with_account` with `account_id`; keep existing fields until Task 4. Add `Default` for `PublishedState` and serde skip for the new field.
- Leave existing public raw methods in place until Task 4; new module owns new transitions.

- [ ] **Step 4: Run storage tests**

Run: `cd desktop && cargo test -p lapcraft-storage`
Expected: all storage tests pass including new `published` suite.

- [ ] **Step 5: Format and commit**

Run: `cd desktop && cargo fmt --all && cargo test -p lapcraft-storage`
Commit: `feat(desktop): add published state module and transitions`

---

### Task 2: Migrate app workflows and community publish protocol

**Files:**
- Modify: `desktop/crates/lapcraft-community/src/publish.rs`
- Modify: `desktop/crates/lapcraft-app/src/community.rs`
- Modify: `desktop/crates/lapcraft-app/src/publish.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Modify minimal call sites in `desktop/crates/lapcraft-ui/src/app/community_ui.rs` for changed app function signatures (`confirm_unpublish_lap`, `download_own_lap`)
- Test: `desktop/crates/lapcraft-community/tests/publish_fetch_links_sync.rs`
- Test: `desktop/crates/lapcraft-app/tests/community_store.rs`
- Test: `desktop/crates/lapcraft-app/tests/publish.rs`

**Interfaces:**
- Consumes: Task 1 types and `LapStore` transitions.
- Produces:
  - `lapcraft-community::publish_lap` no longer checks `record.origin == LapOrigin::Fetched` or `record.published.is_some()`; keeps record validation and non-empty telemetry.
  - `lapcraft-app/src/community.rs` function signatures:
    - `fetch_lap_to_library_cancelable` unchanged externally, uses `store.fetch_lap`
    - `fetch_clip(api, store, lap_id, account_id: Option<&str>, resume, on_progress)` unchanged externally, checks `store.published_state` capability and uses `store.active_published_id`/`store.stored_published_id`
    - `reconcile_published_refs(store, account_id, own_laps: &[BoardLap]) -> usize` maps rows to `PublishedOwnLap` and calls `reconcile_own_laps`
    - `restore_own_lap(api, store, session: &CommunitySession, server_id, account_id) -> Result<String, CommunityError>`
    - `unpublish_lap(api, store, session: &CommunitySession, lap_id, account_id: &str) -> Result<UnpublishReport, CommunityError>`
    - `ReconcilePublishedRefs` and `RestoreOwnLap` structs removed; remove exports from `lapcraft-app/src/lib.rs`
  - Shared denial translation in app: `PublishedDenial::FetchedReadOnly | PublishedByAnotherAccount | SignedOut` to `CommunityError::Refused { code: "forbidden" }`; `NotPublished | AlreadyPublished | PublishedIdRetired` to conflict; `MissingLap` to failed missing-lap message; invalid id to failed message. Preserve existing per-function messages/codes where already asserted.
- [ ] **Step 1: Write failing app/community tests**:
  - In `lapcraft-app/tests/community_store.rs`: `restore_and_unpublish_require_matching_account_and_active_session` (wrong account or cleared session refused before local write; local ref untouched; server not called for wrong capability); `account_switch_during_unpublish_and_restore_leaves_local_state_untouched` (fake API hook clears/switches session while request is in flight; completion does not clear ref or write restored lap); `fetch_clip_requires_published_capability` for fetched signed in allowed, own active allowed, other account denied forbidden, signed out denied.
  - In `lapcraft-app/tests/publish.rs`: `account_switch_during_publish_does_not_record_local_ref` (gate server publish response, clear/switch session before release, local lap stays unpublished and job reports failure); `auto_publish_replay_uses_active_account_capability`.
  - In `lapcraft-community/tests/publish_fetch_links_sync.rs`: remove local fetched/already-published rejection tests from `publish_lap`; keep tests that server status conflict recovery and validation still work.
- [ ] **Step 2: Run tests to verify failure**

Run: `cd desktop && cargo test -p lapcraft-app --test community_store --test publish && cargo test -p lapcraft-community --test publish_fetch_links_sync`
Expected: compile/test failures for new signatures and missing behavior.

- [ ] **Step 3: Implement app and community migrations**
  - `community.rs`: remove wrappers; use module transitions/lookups; check session account matches captured account before network and again before local completion; map `PublishedError` once; `restore_own_lap` no longer builds `LapRecord` in app; module builds it.
  - `publish.rs`: replace `record.published`/origin checks in `auto_publish_lap_eligible`, `auto_publish_replay_eligible`, `flow_publish`, `upload_replay_result`, replay server-id backfill and `auto_publish_lap_saved` with `published_state`, `active_published_id`, `stored_published_id`, `record_published` and typed denials; add session-account check before local completion and before replay upload; keep explicit progress/retry/cancel/outcome behavior and messages.
  - `community/publish.rs`: remove only local fetched/already-published eligibility checks; leave server conflict/status fallback and validation intact.
  - Update minimal UI call sites in `community_ui.rs` to pass `&self.community_session` clone and account id to changed app functions.
- [ ] **Step 4: Run focused tests**

Run: `cd desktop && cargo test -p lapcraft-community && cargo test -p lapcraft-app`
Expected: both packages pass; app tests include new revalidation and capability cases.

- [ ] **Step 5: Format and commit**

Run: `cd desktop && cargo fmt --all`
Commit: `refactor(desktop): route publish workflows through published state`

---

### Task 3: Migrate UI production surfaces to typed published state

**Files:**
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app/community_ui.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app/replay_ui.rs`

**Interfaces:**
- Consumes: `LapSummary.published_state`, `PublishedStatus`, `PublishedAction`, `PublishedDenial`, `LapStore::published_state`, `active_published_id`, `stored_published_id`, `find_own_local`.
- Produces: all UI ownership/published decisions come from the typed view; old `LapSummary.published*` fields remain temporarily for existing tests only until Task 4.

- [ ] **Step 1: Write failing UI tests** in `desktop/crates/lapcraft-ui/src/app/community_tests.rs` or existing tests:
  - `published_state_visibility_matches_signed_in_other_and_signed_out` covering library/player pill and delete warning copy from typed states.
  - `other_account_published_lap_shows_actions_only_for_owner` covering edit/library/player publish/unpublish/upload actions disabled/absent correctly.
  - `yours_lookup_and_download_use_module_queries` covering Yours local match via `find_own_local` and download replay capability for fetched vs own published.
- [ ] **Step 2: Run tests to verify failure**

Run: `cd desktop && cargo test -p lapcraft-ui --lib -- published_state_visibility_matches_signed_in_other_and_signed_out`
Expected: compile/test failure because UI still reads old summary fields/raw refs.

- [ ] **Step 3: Implement UI migration**
  - `app.rs`: library rows and player badges use `summary.published_state.status()`; edit sheet status and publish button use `published_state.can(Publish)` and denials; delete confirmation uses `has_published_ref()`, `is_published_here()`, `is_published_elsewhere()`; preserve exact copy.
  - `community_ui.rs`: `yours_local_for` uses current account + `store.find_own_local` then finds summary; `request_publish_lap`, `publish_overlay_confirm`, `start_upload_replay`, `request_unpublish_lap`, `start_download_replay` use capabilities/denials and map denials to existing copy; `publish_issues` keeps only metadata/track/driver/validate checks; `poll_publish_jobs` canceled branch uses `published_state`/`has_published_ref()`; `start_download_replay` uses `published_state` and module server id lookup; `yours_row_status` stays job/local replay logic.
  - `replay_ui.rs`: player publish/upload/unpublish/download-replay conditions use `published_state` status/capabilities; no raw `record.published` or summary published fields.
  - Do not change unrelated fetched edit/export/reencode rules.
- [ ] **Step 4: Run UI tests**

Run: `cd desktop && cargo test -p lapcraft-ui --lib`
Expected: existing UI tests plus new typed-state tests pass.

- [ ] **Step 5: Format and commit**

Run: `cd desktop && cargo fmt --all`
Commit: `refactor(desktop): use typed published state in UI`

---

### Task 4: Remove transitional APIs, migrate tests, update docs

**Files:**
- Modify: `desktop/crates/lapcraft-storage/src/{store.rs,published.rs,lib.rs}`
- Modify: `desktop/crates/lapcraft-formats/src/record.rs`
- Test: `desktop/crates/lapcraft-storage/tests/{store.rs,published.rs}`
- Test: `desktop/crates/lapcraft-formats/tests/{conformance.rs,formats.rs}`
- Modify tests: `desktop/crates/lapcraft-app/tests/{app.rs,community_store.rs,publish.rs,replay.rs}`
- Modify tests: `desktop/crates/lapcraft-ui/src/app/community_tests.rs`, `desktop/crates/lapcraft-ui/src/app.rs` test module
- Modify: `GLOSSARY.md`, `docs/dev/implementation-notes.md`

**Interfaces:**
- Consumes: all typed state/transitions from Tasks 1 to 3.
- Produces: final API with no raw published-state write or predicate methods:
  - Remove `LapSummary.published`, `published_here`, `published_elsewhere` fields and legacy methods.
  - Remove public `LapStore::{write_fetched, write_restored, mark_published, retire_published_id}`; keep only typed transitions and read queries.
  - Remove `PublishedRef::is_active_for` from `lapcraft-formats`; keep `PublishedRef` serialized shape unchanged.
  - Raw write helpers stay private inside `published.rs`; `PublishedRef` fields are not read outside `lapcraft-storage` for production decisions (tests may construct fixtures).

- [ ] **Step 1: Remove transitional APIs and update compile errors**
  - Delete old summary fields/methods and raw write methods; move all write behavior into private helpers in `published.rs`.
  - Update app/UI tests and struct literals to use `PublishedState::default()` or module transitions; replace `mark_published`/`write_fetched`/`write_restored`/`retire_published_id` test setup with `record_published`, `fetch_lap`, `restore_own_lap`, `complete_unpublish`; replace `PublishedRef::is_active_for` assertions in formats tests with storage typed-state tests.
  - Remove any remaining production reads of raw `published` fields in all crates (verify with `rg`); only `lapcraft-storage/src/published.rs` and serialized format/archive/conformance code may touch them.
- [ ] **Step 2: Add missing regression tests if cleanup uncovers gaps**
  - Ensure signed-out/legacy/other-account/fetched/retired and revalidation tests still live on module interface; keep UI tests for copy/actions.
  - Ensure community crate publish tests assert server protocol and validation only.
- [ ] **Step 3: Update docs**
  - Add `Published state` to `GLOSSARY.md`: account-scoped local state and capabilities for a lap, distinct from a Published lap on the server; avoid implementation details.
  - Add a concise implementation note in `docs/dev/implementation-notes.md` describing the storage module ownership, typed capabilities, transitions and remaining app/UI responsibilities. Keep sentence case, plain words, no em dashes.
- [ ] **Step 4: Run full verification**

Run: `cd desktop && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --offline -- -D warnings && cargo test --workspace --offline`
Expected: formatting clean, clippy 0 warnings, all workspace tests pass.

- [ ] **Step 5: Check comments and commit**

Run no-comments diff check; confirm only allowed comments/directives.
Commit: `refactor(desktop): finish published state ownership`

---

## Final Verification

Run: `cd desktop && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --offline -- -D warnings && cargo test --workspace --offline`
Expected: all pass.

Check shared conformance fixtures/hashes are unchanged unless intentional; run `git diff --stat` and ensure no Android production changes.
