# LapCraft Desktop Community, Accounts and Settings Sync Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish parity rows `COM-1` to `COM-9`, `SET-7` and `SET-8`: account sign-in, secure session storage, community browse and search, publish, replay upload with resume and retry, Yours and Unpublish, fetch and replay download, community link handling, settings sync, and opt-in analytics.

**Architecture:** Add `lapcraft-community` as a pure Rust HTTP and contract crate depending on domain and formats only, matching Android `android/community` DTOs, endpoints and validation. `lapcraft-app` holds auth, publish, upload, fetch and settings sync use cases against a fakeable HTTP transport. `lapcraft-storage` stores fetched laps as read-only projections and stores community account email and sync flags in settings, never tokens. `lapcraft-platform` stores session tokens and the GridStats key through `SecretStore`. `lapcraft-ui` adds a Community screen, publish and fetch overlays, settings sync and analytics controls, and community links opened in the browser.

**Tech Stack:** Rust 2024, urllib-style HTTP through the existing `HttpTransport` port plus streaming upload/download transport, serde, GPUI 0.3.0, existing `SecretStore`.

**Spec:** `docs/specs/2026-12-11-community-architecture.md`, `docs/specs/2026-12-23-lapcraft-desktop-parity.md`, `docs/specs/2026-12-23-lapcraft-desktop.md`, Android `android/community` and `android/app/.../account`

## Global Constraints

- No comments in new code. Copy and docs use sentence case, plain words, no em dashes and no curly quotes.
- No Android production behavior changes. Android edits are limited to test-only conformance fixture writers and test resource wiring.
- Local-first: no community or analytics request before sign-in or consent and no background community polling.
- Session tokens stay in `SecretStore`; when secure storage is unavailable the session stays in memory and the user is told sign-in cannot be remembered. Tokens never enter settings, archives, logs, diagnostics, analytics or crash reports.
- Fetched laps are read-only library laps. They are excluded from archive export and cannot be published. Unpublish deletes the server lap and retires its id; local removal is separate.
- Analytics and crash capture use the same off-by-default revocable consent as Android, with no queued events before opt-in and the internal marker excluded from product reporting. Event payloads never include clips, telemetry contents, account email, PSN id, PS5 address or file paths.
- Every community action has a keyboard path and palette command. Single-key shortcuts do not fire in text fields.
- Rust gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, `cargo test --workspace --offline`.
- Android gate after test or resource changes: `:core:test`, `:community:test`, `:app:testDebugUnitTest`.

## Review Focus

1. Secure storage failure during sign-in: the session stays in memory only, the user is told it cannot be remembered, and no token text appears in settings or diagnostics.
2. Publish retry idempotency and ownership: retrying the same publish does not create a second lap; fetched and non-owned laps are rejected before upload; validation failure leaves local data untouched.
3. Upload and download interruption: partial replay uploads resume or retry from the recorded part offset, and a failed replay download leaves the fetched lap present with its replay locked.
4. Unpublish versus local removal: Unpublish deletes the server lap and retires its id; local removal only removes the library copy; neither rewrites local captured laps.
5. Settings sync allow list and exclusions: exact key set matches Android, excluded keys (PS5 address, consent, internal flag, developer tools, GridStats key, current setup state) never sync, first merge adopts server values on conflicts and failed pushes retry as dirty.
6. Analytics gate: before consent there is no queued or sent event, cancellation stops future sends, and internal marker suppresses product reporting.
7. Community link handling: supported links open in the browser with no anonymous API fetch; malformed or unsupported links show a notice and do nothing.

---

### Task 1: Community crate contracts and HTTP client

**Files:**
- Create: `desktop/crates/lapcraft-community/Cargo.toml`, `desktop/crates/lapcraft-community/src/lib.rs`, plus modules for `api`, `dto`, `auth`, `publish`, `upload`, `fetch`, `download`, `links`, `sync`
- Modify: `desktop/Cargo.toml`
- Test: `desktop/crates/lapcraft-community/tests/*.rs`

**Interfaces:**
- Consumes: `docs/specs/2026-12-11-community-architecture.md` and Android `android/community` as the binding contract.
- Produces: DTOs and endpoint methods for auth request/verify/sign out, account me and PSN update, browse/search/filter/sort/pagination, publish (idempotent key), publish status, clip part upload with offset, clip completion, unpublish, fetch metadata, replay download, report action if exposed, and links. A `CommunityApi` trait with fake implementation plus `HttpCommunityApi` over the existing transport; streaming upload/download support through a transport trait with part reads and ranged fetches. Typed errors matching Android messages for unauthorized, suspended, unavailable, validation and not found.

- [ ] **Step 1: Read Android community contracts and add failing tests** for DTO JSON round trips, endpoint paths, headers, bearer use, error mapping, pagination, idempotent publish, clip part offsets/resume, unpublish, fetch, download ranges, and community link parsing.
- [ ] **Step 2: Implement crate and fake API tests.** No UI, storage or network adapter calls. Keep pure crate free of storage, UI and platform dependencies.
- [ ] **Step 3: Run fmt, clippy and crate tests; commit `feat(desktop): add community API crate`.

---

### Task 2: Session store, fetched laps, settings sync allow list and analytics gate

**Files:**
- Modify: `desktop/crates/lapcraft-storage/src/settings.rs`, `store.rs`, `archive.rs`
- Modify: `desktop/crates/lapcraft-app/src/secrets.rs`, `lib.rs`
- Create: `desktop/crates/lapcraft-app/src/community.rs`, `settings_sync.rs`, `analytics.rs`
- Test: `desktop/crates/lapcraft-app/tests/community_store.rs`, `settings_sync.rs`, `analytics.rs`, storage tests

**Interfaces:**
- Consumes: Task 1 API trait, existing `SecretStore`, `LapStore`, `Settings`, archive import/export.
- Produces:
  - Community session token port backed by `SecretStore` with memory-only fallback and explicit "cannot be remembered" state.
  - Settings fields `account_email: String` (non-secret display only), `sync_settings: bool` default true, `analytics_enabled: bool` existing, `analytics_prompt_shown: bool`, `analytics_internal: Option<bool>` existing.
  - Fetched lap import/update helpers storing read-only records and replay download staging without replacing captured laps; unpublish id retirement guard.
  - `sync_allowlist()` exact key set matching Android, excluded keys, dirty merge, adopt-on-conflict, debounced push after change.
  - Analytics gate with opt-in, revoke, internal exclusion and an injectable sender; no event before consent.
- Tests cover allow-list exact set fixture if added, exclusions, dirty retry, fetch read-only, archive exclusion, token unavailable fallback, analytics no pre-consent queue.

- [ ] **Step 1: Write failing tests** for token fallback and no secret leakage, fetched read-only projection and export exclusion, settings allow-list/exclusions/merge, analytics consent gate.
- [ ] **Step 2: Implement storage and app use cases; commit `feat(desktop): add community session and settings sync state`.

---

### Task 3: Community screen, publish, fetch, settings sync and analytics UI

**Files:**
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`, `shell.rs`, `app/replay_ui.rs`
- Create: `desktop/crates/lapcraft-ui/src/app/community_ui.rs` if app.rs grows unwieldy
- Test: `desktop/crates/lapcraft-ui` app tests

**Interfaces:**
- Consumes: Tasks 1-2 use cases and existing overlays, palette and background task patterns.
- Produces:
  - Sidebar Community screen with signed-out sign-in email/code fields, signed-in account email and PSN, sign out, and browse search-first by track/car/driver with kind filter, fastest/newest sort, Load more, retry and keyboard navigation matching Library grouping and row details.
  - Publish flow: two-step metadata and telemetry confirmation, gates for track id, assigned driver, validation, owner-only and no fetched laps, opt-in auto-publish, retry idempotency, replay upload progress/cancel/retry, published-without-clip state and Upload replay action.
  - Yours list with Upload replay and Unpublish confirmation distinguishing server deletion from local removal; fetched lap Video locked until Download replay completes, progress/cancel, local Remove, read-only badge, archive exclusion.
  - Signed-out, session expired, suspended and unavailable-server errors without losing local laps.
  - Settings: account sign in/out section, Settings sync toggle, Privacy analytics consent toggle and diagnostics copy update; internal marker exclusion.
  - Community links open in browser via `cx.open_url`; no anonymous API fetch.
  - Palette commands and shortcut help for all community actions; keyboard-only path; text-field shortcut isolation.
- Tests map to each flow using fake API and fake secret store, including upload/download failure states and no requests before sign-in/consent.

- [ ] **Step 1: Write failing UI tests** for sign-in, browse, publish, upload retry, unpublish vs remove, fetch/download, error states, settings sync toggle, analytics consent and links.
- [ ] **Step 2: Implement UI and wiring; run focused and workspace tests.**
- [ ] **Step 3: Commit `feat(desktop): add community and account screens`.

---

### Task 4: Docs, conformance and acceptance checklist

Reference-machine checklist (unchecked; run on the M5 Pro and Linux T2 before release):

- [ ] M5 Pro: sign in with the preview API seed account, confirm secure token persistence survives restart, then run the failure fallback with secure storage unavailable and confirm Retry saving sign-in saves it once storage recovers.
- [ ] M5 Pro: sign out clears the stored token and returns the Community screen to signed-out state without local lap changes.
- [ ] M5 Pro: browse, search, kind filter, sort and Load more against the preview API; change a filter while a request is in flight and confirm the latest query result wins.
- [ ] M5 Pro: publish a captured lap with telemetry confirmation, retry an in-flight publish, and cancel an in-flight fetch; confirm the cancelled fetch adds no lap.
- [ ] M5 Pro: replay upload resumes after interruption, and a fetched replay download can cancel and retry while the lap stays locked until complete.
- [ ] M5 Pro: Unpublish deletes the server lap, retires its id and keeps the local lap; local removal of a fetched lap leaves the server copy intact; local delete confirmation warns about a published server copy.
- [ ] M5 Pro: settings sync across two signed-in clients, including automatic dirty retry after a failed or disconnected sync; confirm excluded keys such as PS5 address, consent and API keys do not sync.
- [ ] M5 Pro: analytics and crash reporting send nothing before consent, send only the stable crash kind after consent, and stop after consent is revoked.
- [ ] Linux T2: repeat secure token persistence through Secret Service, failure fallback and Retry saving sign-in, and community link handling opening in the browser without anonymous API requests.

**Files:**
- Modify: `docs/dev/implementation-notes.md`, this plan, conformance README/manifest if fixtures added
- Test: full gates

**Interfaces:**
- Consumes: Tasks 1-3.

- [ ] **Step 1: Add implementation notes** covering crate layers, endpoints, secure token storage, fetched lap rules, settings sync allow list, analytics gate, UI flows and limitations.
- [ ] **Step 2: Add unchecked reference-machine checklist**: M5 Pro secure token persistence and failure fallback, sign-in and sign-out, browse and publish with preview API seed account, replay upload resume, fetch and download, unpublish versus local remove, settings sync across two clients, analytics consent on/off; Linux T2 repeats token Secret Service and links.
- [ ] **Step 3: Run Rust fmt/clippy/workspace tests and Android `:core:test :community:test :app:testDebugUnitTest`; commit `docs(desktop): document community and settings sync`.

---

## Later plan

`SET-9` updater channels, signed download verification and atomic install, `DESK-1` to `DESK-7` first run, keyboard pass, palette coverage, preview/stable isolation, Gatekeeper docs, Windows compile check, acknowledgements, Linux AppImage packaging and AUR behavior remain for the release plan.
