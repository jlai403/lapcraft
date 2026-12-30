# LapCraft Desktop Release, Updater and Desktop Polish Implementation Plan

**Goal:** Finish parity rows `SET-9`, `DESK-1` to `DESK-7`: build channels, signed update check and atomic install, first run, keyboard and palette pass, preview/stable isolation, approval copy, Windows compile, bundled acknowledgements and Linux package behavior.

**Architecture:** Add a compile-time `BuildChannel` and identity in `lapcraft-app`, an update manifest and verifier using ring Ed25519, download and install primitives in `lapcraft-platform` that never replace an app before verification, and update coordinator/UI in `lapcraft-app`/`lapcraft-ui` with fakeable feed and file operations. Packaging scripts and CI pass channel identities and update public keys; release docs and acknowledgements describe the actual build.

**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md` sections 3 and 4, parity matrix `SET-9` and `DESK-1` to `DESK-7`, `docs/specs/2026-12-23-lapcraft-desktop-m0.md` update spike requirements.

## Global Constraints

- No comments in new code. Copy and docs use sentence case, plain words, no em dashes and no curly quotes.
- No Android production behavior changes.
- Preview and stable are separate builds with compile-time channel, API base, update feed, bundle id, data directories and package names. A build never switches channel in Settings.
- Update checks are the only automatic network request and carry no lap data. On launch and at most every 24 hours, plus manual check. Failures non-blocking and quiet except manual checks.
- Only a newer version on the same channel is offered. Prompt shows version and release notes; install starts only after accept. Verify pinned EdDSA key, channel and version before install. Failed install leaves current app runnable; success relaunches.
- Package-managed installs (AUR) never replace their own files and tell the user updates come from the package manager.
- Analytics and crash reporting stay off until consent; first run never enables them or signs in.

## Review Focus

1. Cross-channel, downgrade, bad signature and truncated download must all be rejected and leave installed files untouched. Pinned by Task 1 and Task 2 tests.
2. Interrupted download or install must leave running app intact and never leave two partial valid bundles. Pinned by Task 2.
3. Channel isolation at build time: preview and stable paths, ids, feeds and titles never share. Pinned by Task 1.
4. AUR/package-managed update refusal never writes app files and names the package manager. Pinned by Task 2.
5. First run never enables analytics or signs in, and only asks for PS5 address when capture is needed. Pinned by Task 4.
6. Manual update check errors show; automatic failures stay quiet. Pinned by Task 3.

---

### Task 1: Build channel, identity and update manifest/verifier

**Files:**
- Create: `desktop/crates/lapcraft-app/src/build_channel.rs`, `desktop/crates/lapcraft-app/src/update.rs`
- Modify: `desktop/crates/lapcraft-app/Cargo.toml`, `src/lib.rs`
- Modify: `desktop/crates/lapcraft-storage/src/paths.rs`, `desktop/crates/lapcraft-ui/src/shell.rs`, `desktop/crates/lapcraft-ui/src/app.rs`, `desktop/crates/lapcraft/src/main.rs`
- Test: `desktop/crates/lapcraft-app/tests/update.rs`

**Interfaces:**
- `BuildChannel { Preview, Stable }` from `option_env!("LAPCRAFT_CHANNEL")`, default `Preview`.
- `BuildInfo { channel, app_id, app_name, data_dir_name, api_base, update_feed_url, version, build_number, public_key_b64 }`.
- `UpdateManifest { channel, version, build, url, notes, sha256 }` with signature over canonical fields.
- `verify_update_manifest(manifest, signature_b64, pinned_key_b64, current_channel, current_version) -> Result<VerifiedUpdate, UpdateError>` using `ring::signature::ED25519`. Reject cross-channel, not newer/downgrade, bad signature, malformed key/version.
- Paths/identity take `BuildChannel` rather than hardcoded preview.

### Task 2: Download and atomic install with rollback

**Files:**
- Create: `desktop/crates/lapcraft-platform/src/update_install.rs`, `desktop/crates/lapcraft-platform/src/update_feed.rs`
- Modify: `desktop/crates/lapcraft-platform/src/lib.rs`, `Cargo.toml`
- Test: `desktop/crates/lapcraft-platform/tests/update_install.rs`

**Interfaces:**
- `UpdateTransport` trait/HTTP fetch of feed and update asset using existing transport patterns, with size/SHA-256 verification and background progress/cancel callback.
- `InstallPlan` for macOS app bundle replacement and Linux AppImage self-replacement; external package-manager marker (`AUR`/no `APPIMAGE` env) returns `PackageManagerOwned` and never writes.
- `install_verified_update(plan, downloaded_path, ...) -> Result<InstallOutcome, InstallError>` stages sibling backup, atomically swaps, restores backup on any failure, relaunch command. Tests with temp files for success, failure rollback, package-managed refusal, bad hash/truncated file, interrupted swap.

### Task 3: Update coordinator and Settings/About prompt UI

**Files:**
- Modify: `desktop/crates/lapcraft-app/src/update.rs`, `desktop/crates/lapcraft-ui/src/app.rs`, `shell.rs`
- Modify: `desktop/crates/lapcraft-ui/src/input.rs` only if needed
- Test: `desktop/crates/lapcraft-ui/src/app.rs`

**Interfaces:**
- Coordinator checks at launch, at most every 24 hours, and on manual `CheckForUpdates`; records last check in settings; automatic failures quiet, manual errors shown; no request before explicit update check except configured feed check.
- Update prompt shows version and notes with Install and Later; progress, cancel, failure notice; install only on accept; relaunch after success. Disabled/unavailable state when public key/feed missing, naming build channel.
- Keyboard palette commands and help entries; Update row in About reflects channel.

### Task 4: First run, desktop polish, acknowledgements and package channels

**Files:**
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`, `desktop/scripts/package-macos.sh`, `.github/workflows/desktop-package.yml`, `.github/workflows/desktop.yml`, `docs/dev/implementation-notes.md`, `THIRD_PARTY_NOTICES.md`
- Create: `desktop/scripts/package-linux-appimage.sh` (or documented packaging command), `docs/dev/installing-builds.md` updates
- Test: app tests, script syntax checks, CI config review.

**Interfaces:**
- First run local-first intro explains laps stay local, no account required and no analytics without opt-in, with actions Open Record and Import backup; never signs in or enables analytics; PS5 address requested only when connecting.
- Preview/stable build args set `LAPCRAFT_CHANNEL`, app ids, data dirs, titles, package names and feed URLs consistently; build scripts accept channel and pinned update public key.
- Acknowledgements/data sources and GPL/FFmpeg crate notices bundled, accurate copy.
- Keyboard-only pass docs and palette coverage review; Windows CI compile check remains; Linux AppImage script packages and marks package-managed mode.

### Task 5: Final gates and acceptance checklist

Run Rust fmt/clippy/workspace tests and Android gates if touched; add unchecked M5 Pro and T2 acceptance checklist for signed updates, rollback, channel isolation, first run, AUR/AppImage and Windows compile. Document remaining reference-machine proof.

## Later gates

Actual release signing key, notarization optional, packaging hardware acceptance, public release uploads and website release entries remain release operations, not code parity.

## Reference-machine acceptance

- [ ] M5 Pro: configure a real release update public key, run an older preview build, check manually, confirm the prompt, verified download, staged macOS bundle swap and relaunch.
- [ ] M5 Pro: reject wrong channel, older version, bad signature, truncated download and tampered staged bundle with the installed app untouched.
- [ ] M5 Pro: interrupt install between swap steps, relaunch, and confirm startup recovery restores a launchable app.
- [ ] M5 Pro: confirm 24-hour automatic checks, quiet automatic failures, visible manual failures, prompt lock during download and install, and unavailable state without a configured key.
- [ ] M5 Pro and Linux T2: first run never signs in, enables analytics, sets a PS5 address or starts capture; every keyboard and palette path completes it.
- [ ] Linux T2: AppImage self-replacement and relaunch, AUR/package-manager refusal without writes, bundled dependency closure load, and portal behavior.
- [ ] CI: preview and stable package workflows build matching channel identities and binary markers; Windows stays compile-clean.
