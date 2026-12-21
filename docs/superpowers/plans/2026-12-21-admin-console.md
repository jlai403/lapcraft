# Community Admin Console Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a signed-in admin console at `/admin` on `app.lapcraft.jlai.ca` for managing community laps, accounts, admins, and the audit log, backed by `/v1/admin/*`.

**Architecture:** The API Worker adds a `moderation` domain context, an `account_admin` table, an `account_suspension` table, a widened append-only `audit_log`, and admin routes guarded by a server-side admin check. A reversible `taken_down` lap state and suspension visibility rules sit in the existing community paths and queries. The site Worker serves a static Astro page with one Svelte island using hash routes, cross-origin credentialed cookies, and the shared Better Auth sign-in. Reports stay deferred.

**Tech Stack:** TypeScript, Hono, D1, R2, Better Auth (email OTP and passkey), Zod, Vitest with `@cloudflare/vitest-plugin`, Astro + Svelte 5, Playwright.

**Spec:** `docs/specs/2026-12-11-community-architecture.md` (amended in Task 1) plus the settled decisions recorded in Task 1's ADR.

## Global Constraints

- Telemetry-only community: no screen capture, no public lap pages, no anonymous read.
- Better Auth owns `user`, `session`, `account`, `passkey`, `verification`; do not add a second login system.
- Admin routes live under `/v1/admin/*`; non-admins get `not_found` (404), signed-out callers get `unauthorized` (401).
- Never store email or PSN in `audit_log`; `detail` is JSON containing only optional `reason` and `note`.
- Audit rows are append-only: no update or delete route, and no foreign keys that erase them.
- New refusal codes: `account_suspended` (403), `last_admin` (409), `cannot_suspend_self` (409).
- Takedown keeps telemetry and clip bytes; suspension keeps all rows and bytes; owner unpublish still removes bytes and tombstones the lap.
- UI copy is sentence case, plain words, no em dashes or curly quotes. Admin pages are `noindex`, absent from site nav and sitemap, and carry no marketing chrome or analytics.
- Admin UI is desktop-first tables that collapse to cards on a phone, with a warm paper-print visual style (paper stock tones, subtle grain, letterpress-like rules, ink-weight type, flat screen-printed accents).
- Layer rule: `domain` imports only itself; `application` imports domain and ports; `persistence` imports domain only; `http` imports application only; `main` wires everything.

## Review Focus

- A suspended account holding a still-valid bearer or cookie token calls any `/v1/*` route: expect `account_suspended` (403), and the old token stays dead after unsuspension because sessions are deleted.
- Concurrent or repeated moderation transitions (owner unpublish racing an admin takedown, revoking while another admin suspends, revoking the last active admin when the only other admin is suspended): expect `conflict` or `last_admin`, never two winners or zero active admins.
- Every read path for a taken-down lap or a suspended owner's lap (board, owner metadata, owner telemetry, clip, another account): expect `not_found`, while admin routes still serve metadata, telemetry and clip.
- Hostile or malformed admin input (blank or overlong reason, unknown state filter, bad cursor, SQL LIKE `%`/`_`, missing account, non-admin probing): expect `invalid_request` or `not_found`, no 500 and no wildcard search leak.
- Account erasure after moderation: audit rows and admin detail queries still load with plain account ids and null emails, and no PSN or email leaks from the log.

---

### Task 1: Record decisions, vocabulary and spec

**Files:**
- Modify: `GLOSSARY.md`
- Create: `docs/adr/0012-moderation-is-reversible.md`
- Modify: `docs/specs/2026-12-11-community-architecture.md`
- Modify: `docs/specs/2026-11-10-lapcraft.md`
- Modify: `docs/superpowers/plans/2026-12-11-community-laps.md`

**Interfaces:**
- Consumes: nothing.
- Produces: canonical terms **Admin**, **Admin console**, **Take down**, **Restore**, **Suspend**, **Audit log**, and the record that `relisted` becomes `restored` and `lap_audit` becomes `audit_log`.

- [ ] **Step 1: Add the glossary entries.** Add under Community, preserving the existing format and `_Avoid_` lines: Admin (avoid moderator, staff, superuser), Admin console (avoid dashboard, back office), Take down (avoid hide, shadowban, delete), Restore (avoid relist, re-publish), Suspend (avoid ban, disable), Audit log (avoid history, activity feed). Note "moderation queue" is reserved for the deferred reports feature.
- [ ] **Step 2: Write ADR 0012.** Title: `Moderation is reversible and audited in one log`. Record: takedown moves a published lap to non-terminal `taken_down`, hides it everywhere, keeps bytes, and restores it; suspension blocks all API use, revokes sessions, hides the account's published laps, keeps bytes, and blocks erasure until lifted; `account_admin` stores roles and one append-only `audit_log` records lap, account and admin changes without email or PSN. Include considered options (delete bytes on takedown; keep laps visible on suspension; separate account audit table) and consequences.
- [ ] **Step 3: Amend the specs.** In `docs/specs/2026-12-11-community-architecture.md`, update the state list, transitions, schema (`audit_log`, `account_admin`, `account_suspension`), HTTP table with `/v1/admin/*`, refusal table with the three new codes, and the Deferred section to say reports and the reports queue wait, while the admin console is implemented by this plan. In `docs/specs/2026-11-10-lapcraft.md`, replace the stale line saying a failed validation publishes as unlisted with the current rule: a lap that fails validation is refused, stays local, and publishing is always listed.
- [ ] **Step 4: Update the old community plan.** Mark the deferred admin item as moved to `2026-12-21-admin-console.md` and tick the `publishLap`/`unpublishLap` audit item with a pointer to this plan.
- [ ] **Step 5: Commit.**

```bash
git add GLOSSARY.md docs/adr/0012-moderation-is-reversible.md docs/specs/2026-12-11-community-architecture.md docs/specs/2026-11-10-lapcraft.md docs/superpowers/plans/2026-12-11-community-laps.md
git commit -m "docs: record reversible moderation model and admin vocabulary"
```

---

### Task 2: Lap takedown state, transitions and refusal codes

**Files:**
- Modify: `api/src/domain/community/state.ts`
- Modify: `api/src/domain/community/lap.ts`
- Modify: `api/src/domain/refusal.ts`
- Modify: `api/src/http/problem.ts`
- Test: `api/src/domain/community/lap.test.ts`
- Test: `api/test/problem.test.ts`

**Interfaces:**
- Consumes: existing `Lap`, `Result<Lap, Refusal>`, `problem`.
- Produces:
  - `LapState = 'draft' | 'stored' | 'published' | 'taken_down' | 'deleted'`
  - `takeDown(lap: Lap, nowIso: string): Result<Lap, Refusal>`
  - `restore(lap: Lap, nowIso: string): Result<Lap, Refusal>`
  - `Refusal` gains `{ code: 'account_suspended' } | { code: 'last_admin' } | { code: 'cannot_suspend_self' }`

- [ ] **Step 1: Write failing domain tests.** Add tests asserting: `takeDown` moves `published` to `taken_down` and updates `updatedAt`; `takeDown` on `draft`, `stored`, `taken_down` and `deleted` returns `conflict` with that state; `restore` moves `taken_down` to `published` and keeps `publishedAt`; `restore` on any other state returns `conflict`; `publish` on `taken_down` returns `conflict` with `taken_down`; `deleteLap` on `taken_down` returns `deleted`; `attachClip` on `taken_down` returns `conflict`; `updateFacts` on `taken_down` returns `conflict`.
- [ ] **Step 2: Run the failing tests.**

Run: `cd api && bunx vitest run src/domain/community/lap.test.ts`
Expected: FAIL because `takeDown`/`restore` are not exported and `taken_down` is not in `LapState`.

- [ ] **Step 3: Implement the state and transitions.** In `state.ts` add `taken_down`. In `lap.ts`: `takeDown` requires `state === 'published'` else `err({ code: 'conflict', current: lap.state })`, returns `{ ...lap, state: 'taken_down', updatedAt: nowIso }`; `restore` requires `state === 'taken_down'`, returns `{ ...lap, state: 'published', updatedAt: nowIso }`; `publish` adds `taken_down` to its refusal guard; `updateFacts` refuses `taken_down`; `deleteLap` and `attachClip` already behave correctly once state is added.
- [ ] **Step 4: Add refusal codes and problem mapping.** Extend `Refusal`; add STATUS entries `account_suspended: 403`, `last_admin: 409`, `cannot_suspend_self: 409`; add TITLE entries in sentence case: `Account suspended`, `Last admin`, `Cannot suspend yourself`. Extend `api/test/problem.test.ts` with status and code assertions for all three.
- [ ] **Step 5: Run tests and typecheck.**

Run: `cd api && bunx vitest run src/domain/community/lap.test.ts test/problem.test.ts && bun run typecheck`
Expected: PASS.

- [ ] **Step 6: Commit.**

```bash
git add api/src/domain/community/state.ts api/src/domain/community/lap.ts api/src/domain/refusal.ts api/src/http/problem.ts api/src/domain/community/lap.test.ts api/test/problem.test.ts
git commit -m "feat(api): add reversible lap takedown state"
```

---

### Task 3: Moderation schema, D1 repositories and audit helper

**Files:**
- Create: `api/src/persistence/d1/migrations/0005_moderation.sql`
- Create: `api/src/domain/moderation/audit.ts`
- Create: `api/src/domain/moderation/queries.ts`
- Create: `api/src/domain/moderation/ports.ts`
- Create: `api/src/persistence/d1/admin-repository.ts`
- Create: `api/src/application/record-audit.ts`
- Modify: `api/src/application/ports.ts`
- Modify: `api/src/main/services.ts`
- Test: `api/test/worker/moderation.test.ts`

**Interfaces:**
- Consumes: `AccountId`, `Clock`, `IdGen`, `RequestServices`.
- Produces:
  - `AuditType = 'published' | 'unpublished' | 'flagged' | 'taken_down' | 'restored' | 'reported' | 'suspended' | 'unsuspended' | 'admin_granted' | 'admin_revoked'`
  - `AuditDetail = { reason?: string; note?: string }`
  - `AuditEntry = { id: string; lapId: string | null; accountId: AccountId | null; actorAccountId: AccountId | null; type: AuditType; detail: AuditDetail | null; at: string }`
  - `Suspension = { accountId: AccountId; reason: string; suspendedAt: string; suspendedById: AccountId | null }`
  - `AdminRepository` with `isAdmin`, `isSuspended`, `suspension`, `findAccountByEmail`, `accountExists`, `activeAdminCount`, `grantAdmin`, `revokeAdmin`, `suspend`, `unsuspend`, `revokeSessions`
  - `AuditLog = { append(entry: AuditEntry): Promise<void> }`
  - `AdminQueries` port and all admin read row types in `domain/moderation/queries.ts` (the DTO shapes are listed in Task 6)
  - `RequestServices` gains `adminRepository: AdminRepository`, `auditLog: AuditLog`, `adminQueries: AdminQueries`
  - `appendAudit(services: Pick<RequestServices, 'auditLog' | 'idGenerator' | 'clock'>, entry: Omit<AuditEntry, 'id' | 'at'>): Promise<void>`

- [ ] **Step 1: Create the migration.** `0005_moderation.sql` creates `audit_log (id text primary key, lap_id text, account_id text, actor_account_id text, type text not null, detail text, at text not null)` with indexes on `(lap_id, at desc)`, `(account_id, at desc)` and `(at desc, id desc)`; copies any `lap_audit` rows mapping `account_id` to `account_id` and `actor = 'owner'` to `actor_account_id = account_id` (system actor maps to null), then drops `lap_audit`; creates `account_admin (account_id text primary key references "user" ("id") on delete cascade, granted_at text not null, granted_by text)` and `account_suspension (account_id text primary key references "user" ("id") on delete cascade, reason text not null, suspended_at text not null, suspended_by text)`. Add the CI destructive-SQL opt-in marker used by the repo's migration check if one exists; otherwise note in the migration comment why the copy-and-drop is safe on the empty table.
- [ ] **Step 2: Write failing worker tests.** In `moderation.test.ts` apply migrations and assert: tables exist with expected columns; `grantAdmin` inserts once and returns false on repeat; `activeAdminCount` excludes suspended admins; `suspend` upserts and `unsuspend` removes; `revokeSessions` deletes only that user's sessions; `audit_log` stores detail JSON and `appendAudit` uses the injected clock and id generator.
- [ ] **Step 3: Run the failing worker tests.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/moderation.test.ts`
Expected: FAIL because modules and tables are missing.

- [ ] **Step 4: Implement domain types and ports.** Put the audit types and `AuditLog` in `audit.ts`; put the `AdminQueries` read types and query shapes in `queries.ts`; put `Suspension`, `AdminRepository` and the `AdminQueries` interface in `ports.ts`. `AdminQueries` has `overview()`, `searchLaps(query)`, `lapDetail(id)`, `searchAccounts(query)`, `accountDetail(id)`, `listAdmins()` and `listAudit(query)`; Task 6 implements it.
- [ ] **Step 5: Implement D1 adapters and `appendAudit`.** `d1AdminRepository(db)` executes parameterised SQL only; `suspend` uses `on conflict(account_id) do update`; `revokeSessions` runs `delete from session where userId = ?`; `d1AuditLog(db)` inserts a row. Wire both in `main/services.ts`.
- [ ] **Step 6: Run the passing worker tests and typecheck.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/moderation.test.ts && bun run typecheck`
Expected: PASS.

- [ ] **Step 7: Commit.**

```bash
git add api/src/persistence/d1/migrations/0005_moderation.sql api/src/domain/moderation api/src/persistence/d1/admin-repository.ts api/src/application/record-audit.ts api/src/application/ports.ts api/src/main/services.ts api/test/worker/moderation.test.ts
git commit -m "feat(api): add moderation tables and repositories"
```

---

### Task 4: Suspension enforcement and audit emission in existing flows

**Files:**
- Modify: `api/src/http/auth.ts`
- Modify: `api/src/main/app.ts`
- Modify: `api/src/main/auth.ts`
- Modify: `api/src/application/load-lap.ts`
- Modify: `api/src/application/get-lap.ts`
- Modify: `api/src/application/clip.ts`
- Modify: `api/src/persistence/d1/community-query.ts`
- Modify: `api/src/application/publish-lap.ts`
- Modify: `api/src/application/unpublish-lap.ts`
- Modify: `api/src/application/store-telemetry.ts`
- Test: `api/test/worker/admin.test.ts`
- Test: `api/test/use-case-ports.test.ts`

**Interfaces:**
- Consumes: `AdminRepository`, `appendAudit`, `AuditType`.
- Produces: suspended accounts refused on all `/v1/*` except `/v1/health`; suspended owners' laps hidden from the board, `GET /v1/laps/:id`, telemetry, and clip; taken-down laps return `not_found` on all non-admin reads including the owner; publish, unpublish and flagged telemetry writes append audit rows; Better Auth session creation refused for suspended accounts.

- [ ] **Step 1: Write failing worker tests.** Add to `api/test/worker/admin.test.ts` (shared helpers: sign in with OTP, bootstrap an admin by inserting `account_admin` for the user's id, publish the fixture lap):
  - a non-admin calling `/v1/admin/overview` gets 404 `not_found`; signed-out gets 401 `unauthorized`
  - suspending an account (via D1 insert in this task) makes that account's existing bearer token get 403 `account_suspended` on `GET /v1/me` and `GET /v1/laps/:id`, while `/v1/health` stays 200
  - another viewer's board page omits the suspended owner's published lap, and direct metadata/telemetry/clip reads get 404
  - attempting OTP sign-in for a suspended email returns a non-200 response
  - a published lap published by the owner produces an `audit_log` row `published` with actor and account ids; unpublish adds `unpublished`; a mutated lap fixture that checks flagged adds `flagged` with the telemetry refusal reason
- [ ] **Step 2: Run the failing tests.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/admin.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement middleware and visibility rules.** Change `requireAccount(auth, adminRepository)` to return `problem({ code: 'account_suspended' })` when `isSuspended(account.id)`. Pass `c.get('services').adminRepository` in `app.ts`. In `loadVisibleLap`, require `adminRepository`; return `not_found` when `lap.state === 'taken_down'`, or when the lap is not owned by the viewer and its owner is suspended. Update `getLap`, `getLapTelemetry`, `openClip` and their service picks. In `community-query.ts`, add `not exists (select 1 from account_suspension s where s.account_id = l.owner_id)` to the board WHERE clause (published state already excludes `taken_down`).
- [ ] **Step 4: Block sign-in for suspended users.** Add an optional `isSuspended?: (userId: string) => Promise<boolean>` option to `authOptions`; when present, register a Better Auth `databaseHooks.session.create.before` hook that throws a forbidden `APIError` with message `Account suspended`. In `createAuth`, pass a checker querying `account_suspension` for the session's `userId`. Keep `auth.schema.ts` and `auth-config.test.ts` compatible (no schema change).
- [ ] **Step 5: Emit audit rows in existing use cases.** Add `auditLog`, `idGenerator` to the service picks in `publishLap`, `unpublishLap`, `storeTelemetry`. On success append `published` (actor owner, account owner), `unpublished` (actor owner, account owner, detail null; record this for every owner delete including draft cleanup), and `flagged` (actor null, account owner, detail `{ reason: check.reason }`) only when the verdict is flagged. Update fakes in `use-case-ports.test.ts` with minimal `auditLog` and `idGenerator` fakes.
- [ ] **Step 6: Run focused tests and typecheck.**

Run: `cd api && bunx vitest run test/use-case-ports.test.ts && bunx vitest run --config vitest.worker.config.ts test/worker/admin.test.ts && bun run typecheck`
Expected: PASS.

- [ ] **Step 7: Commit.**

```bash
git add api/src/http/auth.ts api/src/main/app.ts api/src/main/auth.ts api/src/application/load-lap.ts api/src/application/get-lap.ts api/src/application/clip.ts api/src/persistence/d1/community-query.ts api/src/application/publish-lap.ts api/src/application/unpublish-lap.ts api/src/application/store-telemetry.ts api/test/worker/admin.test.ts api/test/use-case-ports.test.ts
git commit -m "feat(api): enforce suspension and audit existing lap flows"
```

---

### Task 5: Admin mutation use cases, middleware and routes

**Files:**
- Create: `api/src/application/moderate-lap.ts`
- Create: `api/src/application/moderate-account.ts`
- Create: `api/src/application/manage-admins.ts`
- Create: `api/src/http/routes/admin.ts`
- Modify: `api/src/http/schemas.ts`
- Modify: `api/src/main/app.ts`
- Modify: `api/src/domain/moderation/ports.ts`
- Test: `api/test/worker/admin.test.ts`

**Interfaces:**
- Consumes: Task 2 transitions, Task 3 repositories, Task 4 suspension checks.
- Produces:
  - `takeDownLap(services, { adminId: AccountId; lapId: string; reason: string }): Promise<Result<Lap, Refusal>>`
  - `restoreLap(services, { adminId: AccountId; lapId: string; note?: string }): Promise<Result<Lap, Refusal>>`
  - `suspendAccount(services, { adminId: AccountId; accountId: AccountId; reason: string }): Promise<Result<null, Refusal>>`
  - `unsuspendAccount(services, { adminId: AccountId; accountId: AccountId; note?: string }): Promise<Result<null, Refusal>>`
  - `grantAdmin(services, { adminId: AccountId; email: string }): Promise<Result<{ accountId: AccountId; newlyGranted: boolean }, Refusal>>`
  - `revokeAdmin(services, { adminId: AccountId; accountId: AccountId }): Promise<Result<null, Refusal>>`
  - Routes: `POST /v1/admin/laps/:id/take-down`, `POST /v1/admin/laps/:id/restore`, `POST /v1/admin/accounts/:id/suspend`, `POST /v1/admin/accounts/:id/unsuspend`, `POST /v1/admin/admins`, `DELETE /v1/admin/admins/:accountId`
  - Mutation responses: `200 { ok: true }` for every POST, `204` for revoke; the site refetches the detail or list after success
  - `requireAdmin(adminRepository): MiddlewareHandler<AppEnv>`

- [ ] **Step 1: Write failing worker tests.** Extend `admin.test.ts`:
  - `takeDownLap` via `POST` changes state to `taken_down`, makes board/direct reads 404 for viewer and owner, leaves owner `DELETE /v1/laps/:id` working, refuses owner `POST /v1/laps/:id/publish` and clip start with `conflict current='taken_down'`, and admin restore returns it to `published`; audit has `taken_down` and `restored` with reason/note and admin actor
  - takedown on a stored/draft/deleted lap returns `conflict` with current state; takedown second time returns `conflict`
  - suspend requires non-empty reason and max 500 chars; self-suspend returns 409 `cannot_suspend_self`; suspend deletes the target's sessions; suspended target's next request gets 403; unsuspend restores board visibility and old token stays 401/403; suspending an unknown account is 404
  - grant by email adds `account_admin`, repeated grant succeeds without duplicate audit; unknown email 404; grant to suspended account succeeds; revoking last active admin returns 409 `last_admin`; with a second active admin self-revoke succeeds; a suspended second admin does not count as active; revoking an unknown/non-admin id returns 404
  - successful mutations return `200 { ok: true }` and revoke returns `204`; the console refetches detail
- [ ] **Step 2: Run the failing tests.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/admin.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement use cases.** Validate `reason` required trimmed 1..500 chars and `note` optional trimmed max 500; invalid values return `invalid_request` with field issues. `takeDownLap` loads by id without owner check (`lapRepository.findById`, missing -> `not_found`), applies `takeDown`, saves with `saveLap(services, next, 'published')`, appends `taken_down` audit with `{ reason }`, actor admin, target owner account id. `restoreLap` saves expected `taken_down`, appends `restored` `{ note }`. `suspendAccount` checks `accountExists` (404), `accountId === adminId` (409 `cannot_suspend_self`), if already suspended return ok without new audit; otherwise `suspend`, `revokeSessions`, append `suspended` `{ reason }`. `unsuspendAccount` checks account exists, if not suspended return ok, else `unsuspend` and append `unsuspended` `{ note }`. `grantAdmin` normalises email lower/trim, finds account (404 if none), calls `grantAdmin`; when newly true appends `admin_granted` with `detail: null`. `revokeAdmin` checks account is admin (404 if not), if target is active (`isSuspended` false) and `activeAdminCount() <= 1` return `last_admin`; calls `revokeAdmin` and appends `admin_revoked`.
- [ ] **Step 4: Implement `requireAdmin` and mount routes.** `requireAdmin` returns 404 `not_found` when `!isAdmin`. Validate JSON bodies with Zod schemas in `schemas.ts` (`takeDownSchema { reason: z.string() }`, `noteSchema { note: z.string().optional() }`, `grantAdminSchema { email: z.string() }`). Routes return `Cache-Control: no-store` and `problem(error)` on failures; mutations return `{ ok: true }` or 204 for revoke, with console refetching detail (this avoids duplicating read DTOs before Task 6). Mount `/v1/admin` in `app.ts`. Admin JSON DTOs live in `api/src/http/admin-dto.ts`, created in Task 6.
- [ ] **Step 5: Run tests and typecheck.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/admin.test.ts && bun run typecheck`
Expected: PASS.

- [ ] **Step 6: Commit.**

```bash
git add api/src/application/moderate-lap.ts api/src/application/moderate-account.ts api/src/application/manage-admins.ts api/src/http/routes/admin.ts api/src/http/schemas.ts api/src/main/app.ts api/src/domain/moderation/ports.ts api/test/worker/admin.test.ts
git commit -m "feat(api): add admin moderation use cases and routes"
```

---

### Task 6: Admin read queries and endpoints

**Files:**
- Create: `api/src/persistence/d1/admin-queries.ts`
- Create: `api/src/application/admin-queries.ts`
- Create: `api/src/http/admin-dto.ts`
- Modify: `api/src/http/routes/admin.ts`
- Modify: `api/src/main/services.ts`
- Test: `api/test/worker/admin.test.ts`

**Interfaces:**
- Consumes: `AdminQueries` port, `AdminRepository`, `lapDto`, `problem`.
- Produces:
  - `GET /v1/admin/overview` -> `AdminOverviewDto`
  - `GET /v1/admin/laps?q=&state=&cursor=&limit=` -> `{ laps: AdminLapSummaryDto[]; next: string | null }`
  - `GET /v1/admin/laps/:id` -> `AdminLapDetailDto` (404 unknown)
  - `GET /v1/admin/laps/:id/telemetry` -> bytes with `application/octet-stream`, ETag, `Cache-Control: no-store` (404 when tombstoned/missing)
  - `GET /v1/admin/laps/:id/clip` -> bytes with `video/mp4`, `Cache-Control: no-store` (404 when absent)
  - `GET /v1/admin/accounts?q=&cursor=&limit=` -> `{ accounts: AdminAccountSummaryDto[]; next: string | null }`
  - `GET /v1/admin/accounts/:id` -> `AdminAccountDetailDto` (404 unknown)
  - `GET /v1/admin/admins` -> `{ admins: AdminRowDto[] }`
  - `GET /v1/admin/audit?type=&actor=&account=&lap=&cursor=&limit=` -> `{ entries: AuditEntryDto[]; next: string | null }`
  - `AdminOverviewDto = { publishedLaps, takenDownLaps, accounts, suspendedAccounts, admins, telemetryBytes, clipBytes, checks: { ok, flagged, pending }, recentAudit: AuditEntryDto[] }`
  - `AdminLapSummaryDto = { id, state, lapTimeMs, trackId, trackLabel, carName, driverPsnId, ownerId, ownerEmail, checked, hasClip, publishedAt, createdAt }`
  - `AdminLapDetailDto = AdminLapSummaryDto & { spanMs, sampleRateHz, carCode, driverCountry, capturedAt, tyre, tcs, brakeBalance, event, check: { status, reason, detail }, telemetry: { sha256, bytes, sampleCount } | null, clip: { bytes } | null, updatedAt, deletedAt, owner: { id, email, psn, suspended }, audit: AuditEntryDto[] }`
  - `AdminAccountSummaryDto = { id, email, psn, isAdmin, suspended, createdAt, lastLoginAt, uploads, fetches }`
  - `AdminAccountDetailDto = AdminAccountSummaryDto & { suspension: { reason, suspendedAt, suspendedById, suspendedByEmail } | null, laps: AdminLapSummaryDto[], audit: AuditEntryDto[] }`
  - `AdminRowDto = { accountId, email, grantedAt, grantedById, grantedByEmail, suspended }`
  - `AuditEntryDto = { id, type, at, lapId, accountId, actorAccountId, actorEmail, accountEmail, detail: { reason?: string; note?: string } | null }`
  - `AdminQuery` types: `{ q: string; state: LapState | null; after: { at: string; id: string } | null; limit: number }`, same shape for accounts/audit; `q` trimmed to 64 chars; `limit` default 25 max 50; cursors encoded `<at>~<id>` and rejected with `invalid_request` when malformed or containing bad ids.
- [ ] **Step 1: Write failing worker tests.** Seed two accounts, published/taken-down/deleted/draft laps, clip bytes, and an audit trail. Assert:
  - overview counts and sums match seeded rows, verdict buckets include flagged/pending/ok, recentAudit is newest 10
  - lap search matches by lap id, owner email, driver PSN and track id case-insensitively; filters by each state; missing filters include all states; pagination returns non-overlapping pages under `(created_at desc, id desc)`; `%` and `_` in `q` match literally; bad cursor/state/limit returns 400 `invalid_request`
  - lap detail returns owner, check detail, telemetry and clip metadata, audit newest first; admin telemetry bytes equal the fixture; clip serves bytes; deleted tombstone detail loads with null telemetry/clip and bytes routes 404; unknown id 404
  - account search matches email, PSN and id; account detail returns lastLoginAt from latest session `createdAt`, uploads counts non-draft laps including taken_down/deleted, fetches counts `fetches` rows, suspension info with actor email, laps and audit; suspended account detail shows reason; unknown id 404
  - admins list returns grant metadata with email; audit list filters by type, actor id, target account id and lap id, paginates by `(at desc, id desc)`, and after deleting an account returns `accountEmail: null` while rows remain and contain no email or PSN in `detail`
- [ ] **Step 2: Run the failing tests.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/admin.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement the D1 queries and mapping.** `admin-queries.ts` returns rows straight from SQL (never hydrates `Lap`), using joins to `user`, `account_profile`, `account_admin`, `account_suspension`, `fetches`, `session`; escape LIKE wildcards with `escape '\'`; use keyset WHERE clauses matching the sort; parse `detail` JSON defensively (invalid/null -> null). Audit email joins are left joins so deleted accounts give null.
- [ ] **Step 4: Implement application read functions and HTTP routes.** `application/admin-queries.ts` trims/validates query inputs and delegates to `adminQueries`; routes validate params/query with existing helpers, map DTOs in `admin-dto.ts`, set `Cache-Control: no-store`, and return `problem` on errors. Telemetry/clip admin routes load the lap by id through `lapRepository` regardless of state, then `objectStore.get`/`clipStore.stream`; missing object or lap returns `not_found`; do not audit reads.
- [ ] **Step 5: Run tests and typecheck.**

Run: `cd api && bunx vitest run --config vitest.worker.config.ts test/worker/admin.test.ts && bun run lint:boundaries && bun run typecheck`
Expected: PASS.

- [ ] **Step 6: Commit.**

```bash
git add api/src/persistence/d1/admin-queries.ts api/src/application/admin-queries.ts api/src/http/routes/admin.ts api/src/http/admin-dto.ts api/src/main/services.ts api/test/worker/admin.test.ts
git commit -m "feat(api): add admin read queries and endpoints"
```

---

### Task 7: Cross-origin sign-in configuration

**Files:**
- Create: `api/src/http/cors.ts`
- Modify: `api/src/main/app.ts`
- Modify: `api/src/main/auth.ts`
- Modify: `api/src/config/env.ts`
- Test: `api/test/auth-config.test.ts`
- Test: `api/test/worker/cors.test.ts`

**Interfaces:**
- Consumes: `AUTH_TRUSTED_ORIGINS`, `ENVIRONMENT`, `PASSKEYS_ENABLED`, `createAuth`.
- Produces: CORS with credentials for trusted origins on `/v1/*` and `/api/auth/*`; anonymous `GET /v1/auth/config` returning `{ passkeys: boolean }` with `Cache-Control: no-store`; `crossSubDomainCookies` enabled only in production (`BETTER_AUTH_URL` host `api.lapcraft.jlai.ca`) with domain `.lapcraft.jlai.ca`; non-production keeps host-only cookies.

- [ ] **Step 1: Write failing tests.** In `auth-config.test.ts` assert `resolveAuthConfig` returns `crossSubDomainCookies: { enabled: true, domain: '.lapcraft.jlai.ca' }` for production base URL and `{ enabled: false }` for `http://localhost:8787` and `https://preview.api.lapcraft.jlai.ca`. In worker `cors.test.ts` assert an `OPTIONS /v1/admin/overview` request with `Origin: https://app.lapcraft.jlai.ca` gets 204, `Access-Control-Allow-Origin: https://app.lapcraft.jlai.ca`, `Access-Control-Allow-Credentials: true`, `Vary: Origin`, and allowed methods/headers; an untrusted origin gets no allow-origin header; `GET /v1/health` and `GET /v1/auth/config` still work signed out and `/v1/auth/config` reflects `PASSKEYS_ENABLED`; unsupported origins on preflight are rejected.
- [ ] **Step 2: Run failing tests.**

Run: `cd api && bunx vitest run test/auth-config.test.ts && bunx vitest run --config vitest.worker.config.ts test/worker/cors.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement CORS middleware, auth config endpoint and cookie config.** `cors(origins: string[]): MiddlewareHandler` handles `OPTIONS` with 204, sets headers only for exact trusted origins on every response, and leaves requests untouched otherwise. Apply globally before auth middleware on `/v1/*` and `/api/auth/*`. In `app.ts` allow `/v1/auth/config` through the anonymous list beside `/v1/health` and serve `{ passkeys: c.env.PASSKEYS_ENABLED === 'true' }` with `Cache-Control: no-store`. Add `crossSubDomainCookies` to resolved config and pass it into `authOptions` under `advanced`; the suspension hook from Task 4 stays.
- [ ] **Step 4: Run tests and typecheck.**

Run: `cd api && bunx vitest run test/auth-config.test.ts && bunx vitest run --config vitest.worker.config.ts test/worker/cors.test.ts && bun run typecheck`
Expected: PASS.

- [ ] **Step 5: Commit.**

```bash
git add api/src/http/cors.ts api/src/main/app.ts api/src/main/auth.ts api/src/config/env.ts api/test/auth-config.test.ts api/test/worker/cors.test.ts
git commit -m "feat(api): allow trusted site origins with credentials"
```

---

### Task 8: Operator admin CLI

**Files:**
- Create: `api/tools/admin.ts`
- Create: `api/test/admin-cli.test.ts`
- Modify: `api/package.json`

**Interfaces:**
- Consumes: `wrangler d1 execute` via the existing pinned dev dependency; D1 tables from Task 3.
- Produces: `bun run admin -- grant <email> [--local | --env preview | --env production]` and `bun run admin -- revoke <email> [--local | --env preview | --env production]`; script package entry `"admin": "bun tools/admin.ts"`.

- [ ] **Step 1: Write failing unit tests.** In `admin-cli.test.ts` test pure exported helpers: `parseAdminCommand(argv)` accepts the four argument shapes and rejects missing email, unknown command, conflicting env flags; `revokeGuard(activeAdmins)` refuses 0 or 1 with `last_admin` semantics and allows 2+; `auditSql(targetId, type, now)` produces parameterised expected rows without email/PSN.
- [ ] **Step 2: Run failing tests.**

Run: `cd api && bunx vitest run test/admin-cli.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement the CLI.** Use `node:child_process` to run `bunx wrangler d1 execute` with top-level await; choose database `lapcraft-prod` for `--local` / default or `lapcraft-preview` for `--env preview`, pass `--remote` for non-local and `--env preview` for preview; query the account by lowercased email (missing -> exit 1 with `No account for that email.`), insert/delete `account_admin` and append `admin_granted`/`admin_revoked` audit rows with `actor_account_id` null and detail null. For revoke, count active admins and refuse when the target is the last active admin. Print a single sentence-case result line. Keep `api/package.json` script.
- [ ] **Step 4: Run tests and typecheck.**

Run: `cd api && bunx vitest run test/admin-cli.test.ts && bun run typecheck`
Expected: PASS.

- [ ] **Step 5: Commit.**

```bash
git add api/tools/admin.ts api/test/admin-cli.test.ts api/package.json
git commit -m "feat(api): add operator admin grant and revoke CLI"
```

---

### Task 9: Site admin shell, paper styles, auth client and sign-in

**Files:**
- Create: `site/src/pages/admin.astro`
- Create: `site/src/layouts/Admin.astro`
- Create: `site/src/styles/admin.css`
- Create: `site/src/lib/admin/api.ts`
- Create: `site/src/lib/admin/auth.ts`
- Create: `site/src/islands/admin/AdminApp.svelte`
- Create: `site/src/islands/admin/SignIn.svelte`
- Create: `site/src/islands/admin/ConfirmAction.svelte`
- Create: `site/src/islands/admin/PaperBadge.svelte`
- Modify: `site/.env.example`
- Modify: `site/astro.config.mjs`
- Modify: `site/public/robots.txt`
- Modify: `site/package.json`
- Modify: `.github/workflows/site.yml`
- Test: `site/e2e/admin.spec.ts`

**Interfaces:**
- Consumes: API `/api/auth/*`, `/v1/auth/config`, `/v1/admin/*`, `PUBLIC_API_URL` (default `https://api.lapcraft.jlai.ca`; local `.env` uses `http://localhost:8787`).
- Produces: `createAdminApi(baseUrl: string, fetchImpl?: typeof fetch)` with `overview`, `laps`, `lap`, `takeDown`, `restore`, `accounts`, `account`, `suspend`, `unsuspend`, `admins`, `grantAdmin`, `revokeAdmin`, `audit`, `telemetryUrl(lapId)`, `clipUrl(lapId)`; all fetch calls use `credentials: 'include'` and throw `AdminApiError { code, status }`; `site/src/lib/admin/auth.ts` exports a Better Auth browser client using `better-auth/client` and `@better-auth/passkey/client` (add dependencies to `site/package.json` with `bun add`) and a `passkeysEnabled()` helper that reads `GET /v1/auth/config`.

- [ ] **Step 1: Add dependencies and config.** Add `better-auth` and `@better-auth/passkey` to site dependencies; add `PUBLIC_API_URL` to `.env.example`; in `astro.config.mjs` exclude `/admin` from the sitemap; add `Disallow: /admin` to `robots.txt`; in `.github/workflows/site.yml` pass `PUBLIC_API_URL: ${{ vars.PUBLIC_API_URL || 'https://api.lapcraft.jlai.ca' }}` to build.
- [ ] **Step 2: Write failing Playwright tests.** `site/e2e/admin.spec.ts` mocks auth, `/v1/auth/config` (default `{ passkeys: false }`), and admin API routes with `page.route`:
  - `/admin` with null session shows the sign-in form and no site nav/footer
  - email OTP sends to `/api/auth/email-otp/send-verification-otp` with `{ email, type: 'sign-in' }` and verifies with `/api/auth/sign-in/email-otp`; mocked signed-in session then calls `/v1/admin/overview`
  - signed-in non-admin (overview 404) sees `This account does not have access.` and a sign out action
  - page has `<meta name="robots" content="noindex, nofollow">` and a visible paper-styled shell with the `LapCraft Admin` heading
  - mobile viewport has no horizontal overflow
- [ ] **Step 3: Run failing Playwright test.**

Run: `cd site && bun install && bun run build && bunx playwright test e2e/admin.spec.ts --project=desktop`
Expected: FAIL because `/admin` does not exist.

- [ ] **Step 4: Build the admin shell and styles.** `Admin.astro` is a minimal document with no Nav/Footer/Analytics, fonts, `admin.css`, `noindex`, title `Admin · LapCraft`. `admin.css` defines the paper-print tokens and components: warm paper background with subtle CSS grain, ink text, letterpress-like double rules, stamp badges for states (`Published`, `Taken down`, `Suspended`, `Admin`), flat screen-print accents, responsive table-to-card rules below 720px, focus-visible outlines, and reduced-motion handling. `AdminApp.svelte` manages hash routes `#/`, `#/laps`, `#/laps/:id`, `#/accounts`, `#/accounts/:id`, `#/admins`, `#/audit`, checks session on mount, renders `SignIn` when signed out, renders no-access state when overview returns 404, and renders section placeholders that Tasks 10-12 replace. `SignIn.svelte` has email code request/verify and a passkey button that renders only when `/v1/auth/config` returns `{ passkeys: true }`; copy is sentence case.
- [ ] **Step 5: Run check, build and Playwright.**

Run: `cd site && bun run check && bun run build && bunx playwright test e2e/admin.spec.ts`
Expected: PASS.

- [ ] **Step 6: Commit.**

```bash
git add site/src/pages/admin.astro site/src/layouts/Admin.astro site/src/styles/admin.css site/src/lib/admin site/src/islands/admin site/.env.example site/astro.config.mjs site/public/robots.txt site/package.json site/bun.lock .github/workflows/site.yml site/e2e/admin.spec.ts
git commit -m "feat(site): add admin shell, paper styles and sign in"
```

---

### Task 10: Dashboard and audit log views

**Files:**
- Create: `site/src/islands/admin/Dashboard.svelte`
- Create: `site/src/islands/admin/AuditView.svelte`
- Modify: `site/src/islands/admin/AdminApp.svelte`
- Modify: `site/e2e/admin.spec.ts`

**Interfaces:**
- Consumes: `AdminApi.overview()`, `AdminApi.audit(query)`, `AdminApiError`, `/v1/admin/overview`, `/v1/admin/audit` DTOs from Task 6.
- Produces: dashboard landing and filterable audit screen.

- [ ] **Step 1: Write failing Playwright tests.** Mock overview with counts `published 12`, `takenDown 2`, `accounts 40`, `suspended 1`, `admins 3`, byte totals, verdict buckets `ok 30`, `flagged 4`, `pending 6`, and two recent audit rows. Assert each figure and recent event appears; audit screen sends `type`, `actor`, and `account` query params on filter submit, renders rows with actor/account email or plain id when null, and shows detail reason/note when present.
- [ ] **Step 2: Run failing tests.**

Run: `cd site && bun run build && bunx playwright test e2e/admin.spec.ts --project=desktop`
Expected: FAIL.

- [ ] **Step 3: Implement `Dashboard.svelte` and `AuditView.svelte`.** Dashboard renders a paper ledger of counts, byte totals formatted with the existing size helper if reusable (otherwise a local `formatBytes` in `site/src/lib/admin/format.ts`), verdict bars/rows, and the recent audit list linking lap/account ids to their hash routes when present. Audit view has a type select, actor and account id inputs, a load more control using the cursor, and empty/error states in sentence case.
- [ ] **Step 4: Run tests.**

Run: `cd site && bun run check && bun run build && bunx playwright test e2e/admin.spec.ts`
Expected: PASS.

- [ ] **Step 5: Commit.**

```bash
git add site/src/islands/admin/Dashboard.svelte site/src/islands/admin/AuditView.svelte site/src/islands/admin/AdminApp.svelte site/src/lib/admin/format.ts site/e2e/admin.spec.ts
git commit -m "feat(site): add admin dashboard and audit log"
```

---

### Task 11: Laps search, detail and moderation actions

**Files:**
- Create: `site/src/islands/admin/LapsView.svelte`
- Create: `site/src/islands/admin/LapDetail.svelte`
- Modify: `site/src/islands/admin/AdminApp.svelte`
- Modify: `site/e2e/admin.spec.ts`

**Interfaces:**
- Consumes: `AdminApi.laps`, `lap`, `takeDown`, `restore`, `telemetryUrl`, `clipUrl`; DTOs from Task 6.
- Produces: lap search with state filter and load more, lap detail with telemetry download, clip player, audit timeline, and confirm-dialog takedown/restore.

- [ ] **Step 1: Write failing Playwright tests.** Assert lap search sends `q`, `state`, `cursor` and renders rows/badges; opening a row routes to `#/laps/:id` and shows owner email, check detail, clip `<video>`, and telemetry link; take down opens `ConfirmAction`, submit disabled until reason is non-empty, POSTs `{ reason }` to `/v1/admin/laps/:id/take-down`, refreshes detail and shows `Taken down` stamp; restore accepts optional note; conflict/error codes display sentence-case messages; deleted tombstone hides bytes actions and player.
- [ ] **Step 2: Run failing tests.**

Run: `cd site && bun run build && bunx playwright test e2e/admin.spec.ts --project=desktop`
Expected: FAIL.

- [ ] **Step 3: Implement the two views.** Use `ConfirmAction.svelte` for both actions with required/optional field variants and inline error mapping by `AdminApiError.code` (`conflict`, `not_found`, `invalid_request`); refresh the detail after a successful mutation; make the clip player lazily load `clipUrl` and the telemetry link point at `telemetryUrl` with `download`; keep tables stacked on mobile.
- [ ] **Step 4: Run tests.**

Run: `cd site && bun run check && bun run build && bunx playwright test e2e/admin.spec.ts`
Expected: PASS.

- [ ] **Step 5: Commit.**

```bash
git add site/src/islands/admin/LapsView.svelte site/src/islands/admin/LapDetail.svelte site/src/islands/admin/AdminApp.svelte site/e2e/admin.spec.ts
git commit -m "feat(site): add admin lap moderation views"
```

---

### Task 12: Accounts and admins views

**Files:**
- Create: `site/src/islands/admin/AccountsView.svelte`
- Create: `site/src/islands/admin/AccountDetail.svelte`
- Create: `site/src/islands/admin/AdminsView.svelte`
- Modify: `site/src/islands/admin/AdminApp.svelte`
- Modify: `site/e2e/admin.spec.ts`

**Interfaces:**
- Consumes: `AdminApi.accounts`, `account`, `suspend`, `unsuspend`, `admins`, `grantAdmin`, `revokeAdmin`; DTOs from Task 6.
- Produces: account search/detail with suspend/unsuspend confirmation, admin list with grant/revoke confirmation and last-admin error display.

- [ ] **Step 1: Write failing Playwright tests.** Assert account search and detail show identity, last login, upload/fetch counts, suspension reason/actor, laps and audit; suspend requires reason and POSTs `{ reason }`; unsuspend takes optional note; response 409 `cannot_suspend_self` shows `You cannot suspend your own account.`; admins view lists admins with granted metadata, grant by email POSTs `/v1/admin/admins`, revoke confirms and DELETEs, 409 `last_admin` shows `The last active admin cannot be removed.` and refreshes list.
- [ ] **Step 2: Run failing tests.**

Run: `cd site && bun run build && bunx playwright test e2e/admin.spec.ts --project=desktop`
Expected: FAIL.

- [ ] **Step 3: Implement the views.** Reuse `ConfirmAction`, `PaperBadge`, and formatting helpers; after mutation refetch detail/list; link account ids and lap ids to their hash routes; keep errors in sentence case and accessible via `role="alert"`.
- [ ] **Step 4: Run tests.**

Run: `cd site && bun run check && bun run build && bunx playwright test e2e/admin.spec.ts`
Expected: PASS.

- [ ] **Step 5: Commit.**

```bash
git add site/src/islands/admin/AccountsView.svelte site/src/islands/admin/AccountDetail.svelte site/src/islands/admin/AdminsView.svelte site/src/islands/admin/AdminApp.svelte site/e2e/admin.spec.ts
git commit -m "feat(site): add admin account and admin management views"
```

---

### Task 13: Implementation notes and full verification

**Files:**
- Modify: `docs/dev/implementation-notes.md`
- Modify: `AGENTS.md` (only if commands or navigation change)
- Modify: `api/test/worker/admin.test.ts` (missing edge tests identified below)
- Modify: `site/e2e/admin.spec.ts` (mobile overflow if not covered)

**Interfaces:**
- Consumes: all earlier tasks.
- Produces: both suites green, docs updated, no stale deferred-admin note.

- [ ] **Step 1: Fill remaining review-focus tests.** Confirm `admin.test.ts` has explicit tests for: old suspended token rejected after unsuspend; owner unpublish racing takedown conflict (simulate by calling take-down route with an already deleted lap); suspended second admin not counted for last-admin guard; every suspended/taken-down read path hidden; non-admin probing each admin route shape returns 404; malformed reason/cursor/state returns 400; LIKE wildcards; account erasure leaves audit rows and detail queries return null emails. Add any missing test now.
- [ ] **Step 2: Update implementation notes.** Add an admin console section to `docs/dev/implementation-notes.md`: routes/pages, how admin bootstrap CLI is run for local/preview/prod, the paper styling convention, cross-origin cookie rule (production only `.lapcraft.jlai.ca`), and that reports remain deferred. Update `AGENTS.md` only if a new command worth listing (such as `bun run admin -- grant`) belongs there.
- [ ] **Step 3: Run the full API suite.**

Run: `cd api && bun run typecheck && bun run env:check && bun run lint:boundaries && bun run test`
Expected: PASS (with CI placeholder env as in the workflow if `.env.local` is absent).

- [ ] **Step 4: Run the full site suite.**

Run: `cd site && bun run verify && bun run test`
Expected: PASS.

- [ ] **Step 5: Run the Android smoke check for the additive API change.**

Run: `cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :community:test :app:testDebugUnitTest`
Expected: PASS (no Android code changes expected).

- [ ] **Step 6: Commit.**

```bash
git add docs/dev/implementation-notes.md AGENTS.md api/test/worker/admin.test.ts site/e2e/admin.spec.ts
git commit -m "docs: record admin console operations and extend verification"
```
