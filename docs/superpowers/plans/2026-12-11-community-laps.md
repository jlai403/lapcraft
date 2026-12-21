# Community Laps Implementation Plan

**Status:** Planning record. Design settled 2026-12-11. The Phase 1 path runs end to end: the API publishes and fetches a real lap against local D1 and R2, and the Android debug build signs in, publishes, and fetches by id from Settings → Community. The board, auto publish, and the in-sheet publish action are next.

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a driver publish a lap to a community of signed-in accounts, and fetch someone else's lap to compare against, without changing anything for an install that never signs in.

**Architecture:** A Hono Worker at `api.lapcraft.jlai.ca` with Better Auth on the same D1 database that holds laps, and R2 for bytes. Layered `http` / `application` / `domain` / `persistence`, with dependency direction enforced in CI. The domain is a pure functional DDD: `Lap` is one aggregate with valid-by-construction value objects and pure transitions returning `Result<Lap, Refusal>`. Reads for display bypass the aggregate through dedicated queries. A new `app.lapcraft.jlai.ca` serves a signed-in reader from the existing site Worker. Android gains a pure-JVM `:community` module and a `Community` scope in the library.

**Tech Stack:** Cloudflare Workers, Hono, Better Auth, D1, R2, TypeScript 7, Vitest with `@cloudflare/vitest-plugin`, Astro + Svelte 5, Kotlin + Compose.

**Spec:** `docs/specs/2026-11-10-lapcraft.md`, `docs/specs/2026-12-11-community-architecture.md`, `DESIGN.md`, `GLOSSARY.md`, `AGENTS.md`, `docs/adr/0009` and `docs/adr/0010`.

## Global Constraints

- Telemetry-only. No screen capture, MediaProjection, phone audio, Remote Play, or burned-in overlays.
- `.gt7lap` stays v2. No new sample field, no codec change.
- Upload normalises time: `timeNanos -= startTickNanos`, `startTickNanos = 0`, `endTickNanos = span_ms * 1e6`. A published lap is device-independent.
- The community is account-gated. No public lap pages, no anonymous read, no indexing.
- Nothing leaves the device unless the driver publishes, or auto publish is on and the Owner drove the lap.
- A fetched lap is a library lap: read-only, never auto published, excluded from `LibraryArchive` export.
- The server never trusts client metadata. Telemetry is validated on publish; clips at container level only.
- Unpublish deletes from the server and retires the id. A re-publish mints a new one.
- Writes are conditional SQL with row-count checks. No transactions, no optimistic version column.
- `Clock` and `IdGen` are ports. The domain never calls `Date.now()` or `crypto.randomUUID()`.
- Layer imports follow the rules in the Architecture section and are checked in CI.
- Copy is sentence case, plain words, no em dashes, no curly quotes.
- Secrets live in `wrangler secret` and GitHub environments, never in the repo.
- Checks before merge:

```sh
cd api && bun run typecheck && bun run lint:boundaries && bun run test
cd site && bun run verify
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :community:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

## Vocabulary

| Term | Means | Avoid |
|---|---|---|
| Account | The signed-in identity that publishes and fetches. | user, profile |
| Owner | Unchanged: the driver using this install. | account |
| Publish | Sending a lap to the community. | upload, share, sync |
| Published lap | A lap stored on the community server. | cloud lap, shared lap |
| Unpublish | Removing a published lap from the server, permanently. | delete |
| Fetch | Bringing a published lap onto this device as a reference. | download, import |
| Community | Published laps belonging to signed-in accounts. | cloud, network |
| Library | The laps on this device, captured or fetched. | my laps |

Backup keeps its existing meaning: the library archive zip.

## Layer rules

```
domain        imports nothing but itself
application   imports domain + ports, never persistence
persistence   implements ports, imports domain, never application
http          imports application, never persistence
main          imports everything
```

## Review Focus

- A lap with no clip publishes, fetches and compares on the Telemetry tab.
- A lap with an unidentified track refuses to publish and stays local.
- A failed check leaves the lap `Stored`, refused on publish with the reason shown.
- Unpublish deletes the bytes, tombstones the row, and the old link 404s after a re-publish.
- A lost conditional update returns `conflict` and the app refetches state.
- A fetched lap shows no publish and no edit action anywhere.
- `DELETE /v1/me` removes tombstones and R2 prefixes.
- A signed-out install behaves exactly as today, with no new prompts.
- An app one version behind an additive API change still works.

---

## Phase 0: Vocabulary and decisions

### Task 0: Write the terms down

**Files:** `GLOSSARY.md`, `docs/adr/0009-telemetry-is-free-the-cap-is-the-product.md`, `docs/adr/0010-a-fetched-lap-is-a-library-lap.md`, `AGENTS.md`, `docs/specs/2026-11-10-lapcraft.md`.

- [x] Add the vocabulary to `GLOSSARY.md`, and record in `AGENTS.md` that `core/` in the API means a shared kernel, not DDD's core domain, and that Owner keeps its meaning.
- [x] ADR 0009: publishing, listing, comparing and video are free; the paid lever is a cap on holding laps; a cap never deletes existing laps.
- [x] ADR 0010: a fetched lap is an ordinary library lap, read-only and excluded from export.
- [x] `AGENTS.md` records the community as a deliberate departure from "no accounts or cloud calls", plus the new modules, commands and deployment targets.
- [x] Spec gains a Community section: publish, unpublish, fetch, scope, listing gates, account gating.

---

## Phase 1: Publish and fetch by link

### Task 1: API scaffold and layer enforcement

**Files:** create `api/package.json`, `api/tsconfig.json`, `api/wrangler.jsonc`, `api/src/main/app.ts`, `api/src/config/env.ts`, `api/src/http/problem.ts`, `api/src/domain/core/refusal.ts`, `api/src/domain/community/state.ts`, `api/tools/boundaries.ts`, `api/tools/check-boundaries.ts`, `api/test/*.test.ts`, `.github/workflows/api.yml`.

- [x] Hono app with `/v1/health`, a typed `Env`, and bindings `DB` and `OBJECTS`.
- [x] `problem.ts` maps `Refusal` to `application/problem+json` with the status table from the architecture record.
- [x] A repo-local boundary checker (`api/tools/boundaries.ts`, run by `bun run lint:boundaries`) encodes the five import rules, with tests proving each violation is caught. A dependency was unnecessary: the rules are about path segments, which resolve exactly.
- [x] Workflow: PR runs typecheck, boundary lint and tests, no deploy.
- [x] Verify: `cd api && bun run typecheck && bun run lint:boundaries && bun run test`.
- [x] `container.ts` moves to Task 3, where the first adapter is actually wired. `wrangler deploy --dry-run` passes for both the default and staging environments.

### Task 2: Shared kernel

**Files:** `api/src/domain/core/result.ts`, `api/src/domain/core/ids.ts`, `api/src/domain/core/clock.ts`, `api/src/domain/core/account.ts`, `api/src/domain/refusal.ts`, `api/src/config/limits.ts`.

- [x] `Result<T, E>` with `ok` / `err`, no exceptions for expected outcomes.
- [x] `Refusal` union with the codes from the architecture record. Landed with the problem mapper in Task 1, so the frozen codes exist once.
- [x] `Clock` and `IdGen` port types.
- [x] `Policy` type carrying thresholds, injected rather than imported. Defaults follow the app: 54,000 samples, 10 s to 30 min laps, 60 Hz, 32-byte header with 76/79-byte samples.
- [x] Verify: unit tests for `Result` mapping and policy defaults.

### Task 3: Better Auth

**Files:** `api/src/main/auth.ts`, `api/auth.schema.ts`, `api/src/http/auth.ts`, `api/src/persistence/resend/email.ts`, `api/src/persistence/d1/migrations/0001_auth.sql`, `api/vitest.worker.config.ts`, `api/test/worker/auth.test.ts`, `api/.env.schema`, `api/wrangler.jsonc`.

- [x] `betterAuth` with `emailOTP`, `bearer`, and `passkey` configured (`rpID: "lapcraft.jlai.ca"`), D1 adapter, `trustedOrigins` for both site origins, rate limiting on. OTPs are hashed at rest; passkeys are conditional on `PASSKEYS_ENABLED`, which is off on staging.
- [x] Generate and apply the auth migration. Generated from the same options the Worker runs (`auth.schema.ts`); applied to local D1 by the Worker test.
- [x] `requireAccount` middleware accepting a cookie or a bearer token; every route except `/v1/health` uses it. The `/v1` prefix is private by default, so a new route cannot be exposed by accident.
- [x] Email delivery: Resend when `RESEND_API_KEY` is set; logs the code on staging and local, fails loudly in production without a key.
- [x] Varlock owns the API environment: `api/.env.schema` declares every value with types and sensitivity, the 1Password plugin resolves `RESEND_API_KEY` from `op://lapcraft/resend api/api_key` through a service account token (`OP_TOKEN`, internal) in `api/.env.local`, `varlock-wrangler dev` injects validated values, and `bun run env:check` runs in CI with a placeholder key so the vault is not needed there.
- [x] Verify: local D1 signs in with a captured OTP, `GET /v1/me` returns the account, and an unissued token is refused. Covered by `test/worker/auth.test.ts`.
- [ ] Android: bearer token in Keystore-wrapped prefs, cleared on sign out. Moved to Task 11, where the `TokenProvider` port and its first caller exist; the store has no purpose before the client does.

### Task 4: Lap aggregate

**Files:** `api/src/domain/community/lap.ts`, `api/src/domain/community/values.ts`, `api/src/domain/community/state.ts`, `api/src/domain/policy.ts`.

- [x] Value objects with smart constructors: `LapTime`, `LapSpan`, `TrackRef`, `DriverName`, `EventRef`, `TelemetryRef`, `CheckVerdict`. `TrackRef`, `DriverName`, `EventRef`, `TelemetryRef` and `CheckVerdict` are values; lap time and span are range-checked in `draftLap` rather than branded.
- [x] `Lap` type plus constructors that reject invalid combinations at compile or construction time.
- [x] Transitions `storeTelemetry`, `publish`, `setVisibility`, `updateFacts`, `deleteLap`, plus `tombstone`, each returning `Result<Lap, Refusal>`.
- [x] Invariant tests: listed requires track, driver and `Ok`; publish requires telemetry; `updateFacts` demotes listed when the gate fails; `delete` is terminal.
- [x] Verify: `bunx vitest run src/domain` (18 aggregate tests).

### Task 5: Telemetry validation

**Files:** `api/src/domain/community/validate.ts`, `api/src/domain/community/validate.test.ts`, `api/test/fixtures/suzuka.gt7lap`.

- [x] Header and length rules ported from `LapTelemetryCodec.validateHeader`, including the v1/v2 distinction.
- [x] Sample count against span and rate; monotonic `timeNanos`; `currentLapTimeMs` monotonic and terminal within 100 ms. The seed capture records a zero timer column, so the timer cases are covered by synthesised timers on the real lap.
- [x] Position-integral distance against speed-integral distance; closure radius; track distance window.
- [x] Each failure returns its own code; every threshold comes from `Policy`.
- [x] Fixtures: one real lap, plus mutated copies for each failure.
- [x] Verify: `bunx vitest run src/domain/community/validate.test.ts` (12 tests).

### Task 6: Persistence

**Files:** `api/src/persistence/d1/migrations/0002_laps.sql`, `api/src/persistence/d1/row.ts`, `api/src/persistence/d1/lap-repository.ts`, `api/src/persistence/d1/community-queries.ts`, `api/src/persistence/r2/object-store.ts`.

- [x] Tables `laps`, `fetches`, `reports`, `lap_audit`, with the partial indexes from the architecture record.
- [x] `row.ts` is the only place snake_case columns are read.
- [x] `LapRepository.findById` / `insert` / `update` with conditional updates returning an affected-row count. `insert or ignore` makes a duplicate id a conflict, not a constraint error.
- [ ] `CommunityQueries.byId` / `byOwner` returning `LapDto` directly; no aggregate hydration. Not needed until the board in Phase 2; `GET` by id currently hydrates through the repository, which is correct for a write-shaped read.
- [x] `ObjectStore.put` / `get` / `delete` with ETag equals sha256.
- [x] Verify: `bun run test` against local D1 and R2, including a lost conditional update returning a zero count.

### Task 7: Application use cases

**Files:** `api/src/application/ports.ts`, `api/src/application/load.ts`, `api/src/application/create-lap.ts`, `api/src/application/store-telemetry.ts`, `api/src/application/publish-lap.ts`, `api/src/application/unpublish-lap.ts`, `api/src/application/get-lap.ts`, `api/src/application/set-visibility.ts`, `api/src/application/fetch-lap.ts`, `api/src/application/test/fakes.ts`.

- [x] Ports: `LapRepository`, `ObjectStore`, `Clock`, `IdGen`, `Policy`. `CommunityQueries` and `Entitlements` arrive with the board and the cap.
- [x] `createLap`, `storeTelemetry` (validate, normalise, store, save), `publishLap`, `unpublishLap` (mark, delete bytes, tombstone), `getLap`, `getLapTelemetry`.
- [x] `publishLap` and `unpublishLap` append `audit_log` (was `lap_audit`), implemented by `docs/superpowers/plans/2026-12-21-admin-console.md`.
- [ ] `setVisibility`, `fetchLap` (idempotent through `fetches`).
- [ ] In-memory fakes; the sequences are currently covered end to end against local D1 and R2 instead.
- [x] Verify: `bun run test` (the Worker suite exercises every use case through the routes).

### Task 8: HTTP routes

**Files:** `api/src/http/routes/laps.ts`, `api/src/http/routes/me.ts`, `api/src/http/dto.ts`, `api/src/http/problem.ts`, `api/src/http/schemas.ts`.

- [x] `POST /v1/laps`, `PUT /v1/laps/{id}/telemetry`, `POST /v1/laps/{id}/publish`, `DELETE /v1/laps/{id}`. The visibility route arrives with the board.
- [x] `GET /v1/laps/{id}`, `GET /v1/laps/{id}/telemetry` with ETag and immutable cache.
- [x] `GET /v1/me`.
- [x] `dto.ts` maps domain to wire with no internal fields. The client maps explicitly, so no `LapRecord` serial names leak into the API.
- [x] Route tests assert status and `code` only (`test/worker/laps.test.ts`).
- [x] Verify: `bun run test`.

### Task 9: Deletion sweep

**Files:** `api/src/main/cron.ts`, `api/wrangler.jsonc`.

- [ ] Cron trigger handles `state='deleted' and telemetry_key is not null` and `state='draft'` older than 24 h.
- [ ] Idempotent, bounded per run, logs a count.
- [ ] Verify: a unit test on the selection query, and one manual sweep against staging.

### Task 10: Deploy

**Files:** `.github/workflows/api.yml`, `site/wrangler.jsonc`, `api/wrangler.jsonc`.

- [ ] `lapcraft-api` on `api.lapcraft.jlai.ca`, `workers_dev: false`; preview at `preview.api.lapcraft.jlai.ca` with passkeys off.
- [ ] D1 and R2 for prod and staging; GitHub environment `api` with its own scoped Cloudflare token and secrets.
- [ ] Merge to main deploys staging; production is `workflow_dispatch` taking a sha; migrations run before the code deploy.
- [ ] CI rejects destructive SQL unless the migration opts in with an explicit marker.
- [ ] Verify: staging round trip through the API; a dispatch to prod with a known sha.

### Task 11: `:community` module

**Files:** `android/community/build.gradle.kts`, `.../api/CommunityApi.kt`, `.../api/HttpCommunityApi.kt`, `.../api/Dto.kt`, `.../publish/PublishLap.kt`, `.../fetch/FetchLap.kt`, `.../links/PublishLink.kt`, `android/app/src/main/kotlin/.../account/AccountTokenStore.kt`, `android/settings.gradle.kts`.

- [x] Module depends on `:core` only, no Android, no Compose.
- [x] `CommunityApi` interface and an `HttpURLConnection` implementation using kotlinx.serialization. The token is a `() -> String?` supplied by the app.
- [x] Bearer token kept in Keystore-wrapped prefs and cleared on sign out (`AccountTokenStore`). Device verification is pending because no device is attached.
- [x] DTO mapping to and from `LapRecord`; the server normalises time, so a fetched record starts at tick zero.
- [x] `PublishLap` and `FetchLap` use cases taking `LapStore`, `LapId` and the API.
- [x] Tests on the JVM against a fake `CommunityApi`.
- [x] Verify: `:community:test` (8 tests).

### Task 12: Published state in the model

**Files:** `core/src/main/kotlin/.../session/LapRecord.kt`, `.../session/LapSummary.kt`, `core/src/test/kotlin/.../session/LapActionsTest.kt`.

- [x] `schemaVersion = 3`, `published: PublishedRef?`; readers accept v2.
- [x] `LapOrigin` on the record: `Captured` or `Fetched`.
- [x] `LapSummary.actions: Set<LapAction>` derived from origin and published state.
- [x] Tests: a fetched lap yields no `Publish` and no `Edit`; an own lap yields both; a fetched lap is absent from an archive export.
- [x] Verify: `:core:test`.

### Task 13: Publish in the app

**Files:** `app/src/main/kotlin/.../ui/CommunityScreen.kt`, `.../settings/SettingsStore.kt`, `.../ui/CommunityScreen.kt`, `app/src/test/kotlin/.../PublishFlowTest.kt`.

- [x] `Publish` action gated on `LapAction.Publish`; a gate refusal shows the reason and leaves the lap local. Unlisted was removed on 2026-12-14.
- [x] `Unpublish` and local delete are separate actions (`Unpublish` is on the Community screen; delete stays in the row menu).
- [ ] `Auto publish` setting, off with no default, prompted once after the first manual publish, Owner-driven laps only.
- [x] Failure copy keyed on the server `code`.
- [ ] The publish action belongs in the edit sheet; the first pass lives on the Community screen. Auto-publish tests wait for that move.
- [ ] Verify: a device run; the JVM suites cover the use cases.

### Task 13b: Account, PSN, and settings sync

**Files:** `api/src/domain/account/*`, `api/src/application/account.ts`, `api/src/persistence/d1/account-repository.ts`, `api/src/http/routes/me.ts`, `api/src/persistence/d1/migrations/0003_account.sql`, `api/test/worker/account.test.ts`, `community/src/main/kotlin/.../api/AccountDto.kt`, `.../CommunityApi.kt`, `.../HttpCommunityApi.kt`, `app/src/main/kotlin/.../ui/DriverProfileSection.kt`, `.../ui/SettingsScreen.kt`, `.../ui/CommunityScreen.kt`, `.../ui/App.kt`, `.../account/SettingsSync.kt`, `.../settings/SettingsStore.kt`, `app/src/test/kotlin/.../ui/SettingsScreenTest.kt`, `.../account/SettingsSyncTest.kt`, `community/src/test/kotlin/.../api/HttpCommunityApiTest.kt`.

- [x] The Account card merges sign-in and the PSN ID, keeps saved drivers and the GridStats key behind a `Drivers and ratings` disclosure, and folds the capture toggle into the Capture card.
- [x] `GET /v1/me` returns `{ id, email, psn }`; `PUT /v1/me` sets or clears it. Sign-in adopts the account PSN as the default driver; an account without one takes the device PSN; saves push best-effort; sign out keeps the local driver.
- [x] Settings sync covers units, haptics, HUD, playback speed, chart window, the replay defaults, open edit after capture, event tags, and library grouping. The first sync adopts the account copy and pushes only non-default local values; later changes push one key each. On by default when signed in, off per device.
- [x] Verify: `bun run test`, `:community:test`, `:app:testDebugUnitTest`, `:app:lintDebug`, `:app:assembleDebug`.

### Task 14: Fetch and the library

**Files:** `app/src/main/kotlin/.../ui/LibraryScreen.kt`, `core/src/main/kotlin/.../session/LibraryArchive.kt`, `site/src/pages/l/[id].astro`.

- [x] Fetch materialises a normal lap directory with `lap.json` and `lap.gt7lap`, no clip, origin `Fetched`.
- [x] A `Fetched` badge on the row; no publish or edit actions.
- [x] `LibraryArchive` skips fetched laps, with a test.
- [ ] `https://lapcraft.jlai.ca/l/<id>` is a static hand-off page with the App Link and a store link, not a lap view.
- [x] A fetch of a deleted lap shows `That lap is not available.` (the `not_found` code).
- [x] Verify: `:core:test :community:test :app:testDebugUnitTest`.

### Task 15: Compare against a fetched lap

**Files:** `app/src/main/kotlin/.../ui/LapCompareScreen.kt`, `app/src/test/kotlin/.../LapCompareScreenTest.kt`.

- [ ] A clip-less reference keeps the Video tab in its locked state.
- [ ] `canCompareWith` unchanged; scope is track plus event.
- [ ] Tests: local primary against a fetched reference with no clip.
- [ ] Verify: `:app:testDebugUnitTest --tests '*LapCompareScreenTest'`.

### Task 16: End-to-end

**Files:** `tools/community/e2e.sh`.

- [ ] Sign in, publish a known fixture lap, fetch it from a second account, assert the bytes and sha256 match.
- [ ] Unpublish, then assert the link 404s and the object is gone from R2.
- [ ] Verify: run against staging, not production.

---

## Phase 2: The board

### Task 17: Board query and route

**Files:** `api/src/domain/community/board.ts`, `api/src/domain/community/ports.ts`, `api/src/persistence/d1/community-query.ts`, `api/src/application/browse-community.ts`, `api/src/http/routes/community.ts`, `api/test/worker/community.test.ts`.

- [x] `GET /v1/community/laps` returns listed, published laps, never the caller's own, newest or fastest first.
- [x] Filters: `q` matches track, car, driver PSN and event label; `kind` is daily, time-trial or championship; `track` and `car` are exact.
- [x] Keyset pagination on `(lap_time_ms, id)` or `(published_at, id)` with an opaque cursor bound to its sort.
- [x] Each row carries id, track, car, driver PSN, lap time, captured and published dates, event fields and whether a clip exists.
- [x] Tests: own laps excluded, unpublished and deleted rows excluded, each filter, cursor paging under both sorts, refusal on a malformed cursor.

### Task 18: The Community tab

**Files:** `app/src/main/kotlin/.../ui/App.kt`, `.../ui/CommunityScreen.kt`, `.../ui/AccountDialogs.kt`, `.../ui/EditLapSheet.kt`, `.../ui/LapEditHost.kt`, `.../ui/SettingsScreen.kt`, `community/src/main/kotlin/.../api/BoardDto.kt`, `community/src/main/kotlin/.../api/CommunityApi.kt`, `app/src/test/kotlin/.../CommunityScreenTest.kt`.

- [x] The bottom bar is `Library · Community · Record · Settings`, with a vendored `groups` glyph.
- [x] Signed out, the tab shows one line and a `Sign in` that opens the shared account dialog.
- [x] The feed is search-first with the library's kind tabs and fastest or newest sort, grouped by event, paged with `Load more`.
- [x] Tapping a row fetches the telemetry and opens `LapPlayerScreen`; the `Compare with` picker is unchanged.
- [x] `Publish` moves to the lap's edit sheet; the tab's `Published · N` sheet offers `Unpublish` and a replay retry.
- [x] `CommunityScreen`'s login, fetch-by-id and copy-id paths are deleted, along with the Settings `Publish and fetch` row.
- [x] Tests: signed-out state, search resets the page, a tap fetches then opens, own laps absent.
- [x] Verify: `:community:test`, `:app:testDebugUnitTest`, `:app:lintDebug`, `:app:assembleDebug`.

---

## Phase 3: Web reader

### Task 19: App shell and auth

**Files:** `site/src/pages/app.astro`, `site/src/islands/App.svelte`, `site/public/_headers`, `api/wrangler.jsonc`.

- [ ] `app.lapcraft.jlai.ca` serves a SPA with `/app/*` falling back to one shell.
- [ ] Passkey and email OTP sign-in; browse; lap page; account page.
- [ ] CORS with credentials and `crossSubDomainCookies` on `lapcraft.jlai.ca`.
- [ ] CSP gains `connect-src` for the API host.

### Task 20: Server-computed comparison

**Files:** `api/src/domain/community/align.ts`, `api/src/test/fixtures/align-conformance.json`, `tools/community/export-align-fixture.sh`.

- [ ] Port `TrackProgress.align` semantics, including the 2.5 m path and monotone projection.
- [ ] Export a conformance fixture from the Kotlin core; assert the TS result against it in CI.
- [ ] `GET /v1/laps/{id}/compare?with=` returns the series the reader renders.

---

## Phase 4: Clips

### Task 21: Container validation and clip routes

**Files:** `api/src/domain/community/mp4.ts`, `api/src/http/routes/clips.ts`, `api/src/persistence/r2/object-store.ts`.

- [x] Parse the `ftyp` box and the size ceiling; codec and duration checks are deferred.
- [ ] Parse MP4 boxes: one video track, HEVC or H.264, duration within 1 s of the span, plausible dimensions.
- [x] `POST /v1/laps/{id}/clip`, parts, complete, and `GET /v1/laps/{id}/clip`, byte ceiling from `Policy`.

### Task 22: Clip compare

**Files:** `app/community/.../fetch/FetchClip.kt`, `app/src/main/kotlin/.../ui/LapCompareScreen.kt`.

- [x] Fetch into `laps/<id>/replay.mp4` and play from disk; never stream.
- [x] Video tab unlocks when the reference clip is present.

---

## Phase 5: Billing and the cap

Blocked on the deferred cap decision. The ledger is not switched on before then.

### Task 23: Entitlement ledger

**Files:** `api/src/domain/billing/entitlement.ts`, `api/src/db/migrations/0003_billing.sql`, `api/src/http/routes/billing.ts`.

- [ ] `entitlements` and `billing_events` with unique provider ids for replay protection.
- [ ] `GET /v1/me` returns tier, limits and purchase routes; `remaining` stays `null` until the cap ships.
- [ ] Enforcement at the resource: clip upload and clip fetch return `not_entitled` unless entitled.

### Task 24: Stripe

**Files:** `api/src/http/routes/billing.ts`, `site/src/pages/account.astro`.

- [ ] Hosted Checkout and Customer Portal; `client_reference_id` bound to the account id.
- [ ] Webhooks: `invoice.paid`, `invoice.payment_failed`, `customer.subscription.deleted`, `charge.refunded`.

### Task 25: Play Billing

**Files:** `api/src/domain/billing/play.ts`, `app/src/main/kotlin/.../billing/PlayBilling.kt`.

- [ ] Verify with `purchases.subscriptionsv2.get`, acknowledge server-side within three days, bind `obfuscatedAccountId`.
- [ ] RTDN through Pub/Sub for renewals, grace, expiry and revocation.

### Task 26: The cap

- [ ] `fetch` becomes capped per the chosen mechanic (meter or shelf) and stays idempotent per `(account, lap)`.
- [ ] `GET /v1/me` returns a number instead of `null`; the shelf UI appears without a new APK.
- [ ] The `not_entitled` path in the compare screen names the fix and links to the shelf.

## Deferred with no task

- Comparison scope for network references: track plus car instead of track plus event.
- Clip ceilings and retention.
- Passkeys on Android: needs `assetlinks.json` and a native WebAuthn origin spike.
- Admin surface for `lap_audit` and reports: moved to `docs/superpowers/plans/2026-12-21-admin-console.md`, where the admin console is implemented and reports stay deferred.
