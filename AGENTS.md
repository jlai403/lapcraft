# AGENTS.md for LapCraft

Android app for GT7 telemetry-only lap review. Kotlin + Jetpack Compose, `minSdk 29`,
`targetSdk 36`, package `io.github.jlai403.lapcraft`.

## Comments

Load the `no-comments` skill before writing or editing code, before pushing, and during every code review. It is the authority on comments in this repo.

## Commands

Full check before merging:

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :community:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

Focused unit tests:

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :app:testDebugUnitTest --tests '*LapPlayerScreenTest'
```

Shared Blood core (pure packages consumed by platform adapters):

```sh
cd blood && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood check && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood lint && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood test
./blood/jni/build.sh host /tmp/lapcraft-blood-host
```

Site (Astro + Svelte marketing Worker):

```sh
cd site
bun install --frozen-lockfile
bun run verify
bun run dev
cd ..
./tools/site-assets.sh
./tools/site-assets.sh --check
```

Web app (SvelteKit static SPA served by the API Worker):

```sh
cd web
bun install --frozen-lockfile
bun run verify
bun run test
bun run dev
```

API (Hono Worker on D1 and R2):

```sh
cd api
bun run env:check        # validate .env.schema against .env.local
bun run db:migrate       # apply migrations to local D1
bun run dev              # varlock-wrangler dev: validated env, local D1 and R2
bun run smoke            # publish and fetch the Suzuka fixture against the local API
bun run test:server      # Miniflare API harness with fresh D1 and R2 plus /__test fixtures
../tools/community/seed-local.sh --yes  # publish the two seed laps, with replays, as two accounts
bun run admin -- grant <email> [--local | --env preview | --env production]  # bootstrap an admin in D1
bun run admin -- revoke <email> [--local | --env preview | --env production]
bun run typecheck
bun run lint:boundaries  # import-direction rules
bun run test             # unit tests, then the Worker tests on local D1 and R2
```

Bare `bun test` runs Bun's own runner and skips the scripts; use `bun run test`.

Integration tests against the local API harness:

```sh
cd api && bun install --frozen-lockfile
cd ..
./tools/with-test-api.sh bash -c 'cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :community:test'
./tools/with-test-api.sh cargo test --manifest-path desktop/Cargo.toml -p lapcraft-app --test community_conformance
```

Wait on CI with `gh pr checks <n> --watch --interval 30` or `gh run watch <id> --exit-status`; do not poll with `sleep`.

## Pre-push checks

Install the tracked hook once per clone, then run the checks manually when needed:

```sh
git config core.hooksPath .githooks
./tools/check.sh --all
```

The hook runs `tools/check.sh` for the commits being pushed and selects the relevant stack gates.

## Pull requests

- UI changes must include screenshots of every new or changed screen, overlay or dialog in the PR description.

## Modules

- `:core` holds pure Kotlin domain logic: samples, sessions, playback clock, clip trim math, track identification, and the HUD timer reader. No Android UI.
- `blood/` is the shared Blood workspace with `hud` and `telemetry` packages, pinned to Blood 0.0.28. Desktop Linux x86-64 and Android arm64 delegate telemetry protocol, crypto, packet parsing, lap detection, capture state, stats, and HUD reading and sync to it through thin ABI adapters. The UDP collector remains platform-owned for now. Android packages `arm64-v8a` only.
- `:app` holds Compose UI, the capture service, replay import and playback, settings, and the updater.
- `:community` holds the community client as pure JVM: API, DTO mapping, account profile and settings calls, publish and fetch use cases, link parsing. No Android, no Compose.
- `api/` is the Cloudflare Worker serving the API and the built `web/` assets; its layers, schema and deployment are in `docs/specs/2026-12-11-community-architecture.md`.
- `web/` is the SvelteKit static SPA for the browser web app and admin console, built with Vite and served by the API Worker.
- `site/` is the Astro + Svelte marketing site on a Cloudflare Worker.

## Tests

- Tests must be able to fail. Never assert with an always-true expression such as `assertTrue(x || true)`.
- A test that expects rejection, `null`, or an error must assert it explicitly. Do not put assertions inside `if (result != null)` or similar guards that make the test pass vacuously.
- Do not add tests that only invoke code and pass if nothing panics; assert the observable outcome.

## Non-negotiables

- Telemetry-only: no screen capture, MediaProjection, phone audio, Remote Play, or burned-in overlays.
- Local-first: no account and no network calls by default; publishing a lap is the only way lap data leaves the device.
- The community is account-gated with no public lap pages or indexing. Fetched laps are read-only library laps; publishing, unpublishing and fetched-lap capabilities come from `LapSummary.actions`.
- Unpublish deletes the lap from the server and retires its id; `Remove from this device` is local only.
- Vocabulary is `Account`, `Publish`, `Published lap`, `Unpublish`, `Fetch`, `Community`. `Sync` means aligning a clip to its lap; `backup` is the library archive zip; `Sync settings` copies account preferences only. See `GLOSSARY.md`.
- UI copy and docs use sentence case and plain words: no em dashes, curly quotes or benefit framing.

## Where to read more

| Topic | Read |
|---|---|
| Visual, screens, components, copy and tone | `DESIGN.md` |
| Vocabulary | `GLOSSARY.md` |
| Product and functional spec | `docs/specs/2026-11-10-lapcraft.md` |
| Community API, schema, deploy and environments | `docs/specs/2026-12-11-community-architecture.md` |
| Decisions and rationale | `docs/adr/` |
| Code-level mechanics: replay/sync, HUD reader, events, compare, build/tests, seed laps, release | `docs/dev/implementation-notes.md` |
| Installing builds and the debug package | `docs/dev/installing-builds.md` |
| Stacked pull requests | `docs/dev/stacked-prs.md` |
| Domain model review log | `docs/domain-model-review.md` |
| Demo video capture kit | `tools/demo/README.md` and the `device-capture` skill |
