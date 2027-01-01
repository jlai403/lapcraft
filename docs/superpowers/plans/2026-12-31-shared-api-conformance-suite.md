# Shared API Conformance Suite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the API test harness the single source of truth for client-server behavior, so Kotlin and Rust run the same cases against their real community clients.

**Architecture:** TypeScript defines typed cases and fixture setup in the API repository. The test Worker exposes the cases and starts a case by resetting fixtures and seeding accounts and laps. Kotlin and Rust each have one generic runner, a small HTTP harness, and an action mapper that calls their real `HttpCommunityApi`, normalizes results to JSON, and compares them with the shared expectation.

**Tech Stack:** Miniflare/D1/R2, Hono test Worker, TypeScript, JUnit/Kotlin coroutines/kotlinx.serialization, Rust test binaries/serde_json/ureq.

**Spec:** Conversation design decision, 2026-12-31. Shared UI cases are out of scope for this plan.

## Global Constraints

- Production API routes and behavior do not change. Conformance endpoints exist only in `api/test/support/test-worker.ts`.
- Shared cases are data only. No conditionals, loops or custom assertion language.
- Client-local publish, storage, job and UI behavior stays in language-specific tests.
- Shared observations use canonical fields, integer counters and error codes, never display strings.
- Tests must fail when behavior regresses. Runners assert the case list is non-empty and unknown actions panic or throw.
- No code comments unless allowed by `no-comments`.

## Review Focus

- An empty or filtered case list must not make the Kotlin or Rust runner pass.
- Starting a case must reset D1 and R2 so one case cannot leak fixtures into the next.
- Lap handle references must resolve to seeded lap IDs rather than hard-coded IDs.
- OTP sign-in must update the actor token so a later `me` step uses the new session.
- Unknown conformance actions must fail loudly instead of being skipped.

---

### Task 1: Define the API-owned conformance cases and test routes

**Files:**
- Create: `api/test/conformance/types.ts`
- Create: `api/test/conformance/cases.ts`
- Create: `api/test/conformance/session.ts`
- Modify: `api/test/support/test-worker.ts`
- Test: `api/test/worker/conformance.test.ts`

**Interfaces:**
- Consumes: `AccountInput`, `AccountHandle`, `LapInput`, `LapHandle`, `FixtureBindings`, `resetFixtures`, `createAccount`, `createLap` from `api/test/support/fixtures.ts`.
- Produces:

```ts
export type ConformanceLapInput = Omit<LapInput, 'ownerId'> & { owner: string }

export type ConformanceStep = {
  as: string
  call: string
  args?: Record<string, unknown>
  expect: unknown
}

export type ConformanceCase = {
  id: string
  actors: Record<string, AccountInput>
  laps: Record<string, ConformanceLapInput>
  steps: readonly ConformanceStep[]
}

export type ConformanceStart = {
  actors: Record<string, AccountHandle>
  laps: Record<string, LapHandle>
}

export const conformanceCases: readonly ConformanceCase[]

export async function startConformanceCase(
  bindings: FixtureBindings,
  id: string,
): Promise<ConformanceStart>
```

Routes:
- `GET /__test/conformance` returns `{ cases: conformanceCases }`.
- `POST /__test/conformance/start` accepts `{ id }` and returns `ConformanceStart`.
- Unknown case IDs return `404 { code: 'not_found' }`.

Initial cases:
- `profile-settings-board-fetch-clip` covering `me`, `setPsn`, `putSettings`, `settings`, `browse`, `ownLaps`, `fetch`, `downloadClip`, and a refused invalid PSN step returning `{ refused: { code: 'invalid_request' } }`.
- `email-code-sign-in` covering `emailCodeSignIn` followed by `me`.

- [ ] **Step 1: Write failing Worker tests**

In `api/test/worker/conformance.test.ts`, import `testWorker` and `env`. Test:
- `GET /__test/conformance` returns at least the two case IDs and every case has steps.
- Starting `profile-settings-board-fetch-clip` returns owner and rival actors with tokens and a lap whose `ownerId` equals the rival actor ID.
- Seeding an extra account, then starting a case, leaves only the case actors in D1.
- Starting an unknown case returns 404.

- [ ] **Step 2: Run the test to verify it fails**

```sh
cd api && bunx vitest run --config vitest.worker.config.ts test/worker/conformance.test.ts
```

Expected: fail because the route and module do not exist.

- [ ] **Step 3: Implement the conformance types, cases and session setup**

Implement `startConformanceCase` by calling `resetFixtures`, creating actors in key order through `createAccount`, resolving each lap's `owner` handle to `actors[owner].id`, and creating laps through `createLap`.

- [ ] **Step 4: Wire the routes into `test-worker.ts`**

Add both `/__test/conformance` routes before the fallback 404. Do not touch `api/src/main/app.ts`.

- [ ] **Step 5: Run the focused Worker test**

```sh
cd api && bunx vitest run --config vitest.worker.config.ts test/worker/conformance.test.ts
```

Expected: pass.

- [ ] **Step 6: Commit**

```sh
git add api/test/conformance api/test/support/test-worker.ts api/test/worker/conformance.test.ts
git commit -m "test(api): add shared conformance cases and session routes"
```

---

### Task 2: Add the Kotlin conformance runner and action mapper

**Files:**
- Create: `android/community/src/test/kotlin/io/github/jlai403/lapcraft/community/support/ConformanceHarness.kt`
- Create: `android/community/src/test/kotlin/io/github/jlai403/lapcraft/community/support/ConformanceSession.kt`
- Create: `android/community/src/test/kotlin/io/github/jlai403/lapcraft/community/api/CommunityConformanceTest.kt`
- Modify: `android/community/src/test/kotlin/io/github/jlai403/lapcraft/community/api/CommunityApiIntegrationTest.kt`
- Delete: `android/community/src/test/kotlin/io/github/jlai403/lapcraft/community/support/TestApi.kt`

**Interfaces:**
- Consumes: `/__test/conformance`, `/__test/conformance/start`, `/__test/reset`, `/__test/otp`, `/__test/accounts` and the action vocabulary from Task 1.
- Produces:

```kotlin
@Serializable
data class ConformanceStep(
    @SerialName("as") val actor: String,
    val call: String,
    val args: JsonObject = JsonObject(emptyMap()),
    val expect: JsonElement,
)

@Serializable
data class ConformanceCase(val id: String, val steps: List<ConformanceStep>)

@Serializable
data class ConformanceActorHandle(
    val id: String,
    val email: String,
    val psn: String?,
    val token: String?,
)

@Serializable
data class ConformanceLapHandle(val id: String, val ownerId: String, val state: String)

@Serializable
data class ConformanceStart(
    val actors: Map<String, ConformanceActorHandle>,
    val laps: Map<String, ConformanceLapHandle>,
)

class ConformanceHarness(val baseUrl: String) {
    fun cases(): List<ConformanceCase>
    fun start(caseId: String): ConformanceStart
    fun otp(email: String): String
    fun reset()
    fun createAccount(input: JsonObject): ConformanceActorHandle
}

class ConformanceSession(
    private val baseUrl: String,
    private val harness: ConformanceHarness,
    private val start: ConformanceStart,
) {
    suspend fun execute(step: ConformanceStep): JsonElement
}
```

`ConformanceSession` creates one `HttpCommunityApi(baseUrl) { tokens[actor] }` per actor and updates the token map after `emailCodeSignIn`.

Action mappings: `me`, `setPsn`, `putSettings`, `settings`, `browse`, `ownLaps`, `fetch`, `downloadClip`, `emailCodeSignIn`. Normalize:
- `CommunityOutcome.Ok` becomes `{ "ok": ... }`.
- `CommunityOutcome.Refused` becomes `{ "refused": { "code": ... } }`.
- `CommunityOutcome.Failed` becomes `{ "failed": true }`.

- [ ] **Step 1: Write the failing generic runner test**

`CommunityConformanceTest` fetches cases through `ConformanceHarness`, asserts the case list is non-empty, starts each case, executes every step, and asserts `step.expect == actual` with the case ID, step index and action name in the failure message.

- [ ] **Step 2: Run it against the harness to verify it fails**

```sh
./tools/with-test-api.sh bash -c 'cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :community:test --tests "*CommunityConformanceTest"'
```

Expected: fail because the harness and session do not exist.

- [ ] **Step 3: Implement the harness and session**

Use `HttpURLConnection` and `kotlinx.serialization.json`. Resolve lap handle arguments through `start.laps.getValue(handle).id`. Throw `IllegalArgumentException("unsupported conformance action ...")` for unknown actions.

- [ ] **Step 4: Preserve the local publish integration test**

Keep `publishes a local lap through the real api` in `CommunityApiIntegrationTest.kt`. Replace its fixture builder calls with `ConformanceHarness.reset()` and `createAccount(...)`. Remove the profile and email-code tests now covered by shared cases.

Delete `TestApi.kt` and its `AccountBuilder` and `LapBuilder`.

- [ ] **Step 5: Run the Kotlin community tests**

```sh
./tools/with-test-api.sh bash -c 'cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :community:test --tests "*CommunityConformanceTest" --tests "*CommunityApiIntegrationTest"'
```

Expected: pass and at least one conformance case executes.

- [ ] **Step 6: Commit**

```sh
git add android/community/src/test
git commit -m "test(community): run shared API conformance cases from Kotlin"
```

---

### Task 3: Add the Rust conformance runner and action mapper

**Files:**
- Create: `desktop/crates/lapcraft-app/tests/support/mod.rs`
- Create: `desktop/crates/lapcraft-app/tests/support/conformance.rs`
- Create: `desktop/crates/lapcraft-app/tests/community_conformance.rs`
- Delete: `desktop/crates/lapcraft-app/tests/community_real_api.rs`

**Interfaces:**
- Consumes: Task 1 routes and action vocabulary.
- Produces:

```rust
pub fn conformance_base_url() -> Option<String>
pub fn temp_file_path(name: &str) -> PathBuf

pub struct ConformanceHarness {
    base: String,
    agent: ureq::Agent,
}

impl ConformanceHarness {
    pub fn new(base: String) -> Self;
    pub fn cases(&self) -> Vec<ConformanceCase>;
    pub fn start(&self, case_id: &str) -> ConformanceStart;
    pub fn otp(&self, email: &str) -> String;
    pub fn reset(&self);
    pub fn create_account(&self, input: Value) -> AccountHandle;
}

pub struct ConformanceSession {
    base: String,
    harness: ConformanceHarness,
    start: ConformanceStart,
}
```

`ConformanceHarness` deserializes the case envelope using `serde_json::Value` or small serde structs. `ConformanceSession::execute(&self, step: &ConformanceStep) -> Value` maps the same action names to the Rust client and returns the same normalized observation shapes as Kotlin.

Use `CommunityError::code()` to map refusals:
- `Some(code)` becomes `{ "refused": { "code": code } }`.
- `None` becomes `{ "failed": true }`.

Use `Arc<Mutex<Option<String>>>` token cells so `emailCodeSignIn` updates the token later used by `HttpCommunityApi`.

- [ ] **Step 1: Write the failing Rust runner test**

`community_conformance.rs` calls `conformance_base_url()`, returns when `LAPCRAFT_TEST_API_URL` is absent, asserts the cases list is non-empty, starts every case, executes every step, and compares `step.expect` with the actual JSON using `assert_eq!`.

- [ ] **Step 2: Run it to verify it fails**

```sh
./tools/with-test-api.sh cargo test --manifest-path desktop/Cargo.toml -p lapcraft-app --test community_conformance
```

Expected: fail because the conformance support module does not exist.

- [ ] **Step 3: Implement the harness, session and action mappings**

Mirror the Kotlin actions: `me`, `setPsn`, `settings`, `putSettings`, `browse`, `ownLaps`, `fetch`, `downloadClip`, `emailCodeSignIn`. Return normalized JSON objects with the same field names and omit language-specific messages. Unknown actions panic with the action name.

- [ ] **Step 4: Delete the old duplicate integration test**

Delete `community_real_api.rs` after the new conformance test covers its profile, settings, board, own-laps, fetch, clip and email-code assertions.

- [ ] **Step 5: Run the Rust conformance test**

```sh
./tools/with-test-api.sh cargo test --manifest-path desktop/Cargo.toml -p lapcraft-app --test community_conformance
```

Expected: pass.

- [ ] **Step 6: Commit**

```sh
git add desktop/crates/lapcraft-app/tests
git commit -m "test(desktop): run shared API conformance cases from Rust"
```

---

### Task 4: Document the suite and run full verification

**Files:**
- Modify: `docs/dev/implementation-notes.md`
- Modify: `AGENTS.md` only if a command or navigation pointer changes

- [ ] **Step 1: Update implementation notes**

Document that `api/test/conformance/cases.ts` owns client-server cases, `/__test/conformance` serves them, `/__test/conformance/start` resets and seeds fixtures, and Kotlin and Rust use action mappers around their real clients. Keep local publish tests and future UI drivers described as platform-specific.

- [ ] **Step 2: Run the API checks**

```sh
cd api
bun run typecheck
bun run test
```

Expected: pass.

- [ ] **Step 3: Run the Kotlin checks through the harness**

```sh
./tools/with-test-api.sh bash -c 'cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :community:test'
```

Expected: pass, including the shared conformance cases and the local publish test.

- [ ] **Step 4: Run the desktop checks through the harness**

```sh
./tools/with-test-api.sh cargo test --manifest-path desktop/Cargo.toml -p lapcraft-app --test community_conformance
```

Expected: pass.

- [ ] **Step 5: Run the repository pre-push gate**

```sh
./tools/check.sh --all
```

Expected: pass.

- [ ] **Step 6: Commit**

```sh
git add docs/dev/implementation-notes.md AGENTS.md
git commit -m "docs: describe shared API conformance suite"
```
