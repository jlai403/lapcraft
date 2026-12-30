# LapCraft Desktop Identity, Events and Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Finish desktop parity for `LIB-7`, `LIB-8`, `SET-1` to `SET-5` and the non-update parts of `SET-6`: driver profile book, GridStats key storage, event tags and feeds, complete settings, and their library, edit and capture integration.

**Architecture:** Shared event and profile rules land in `lapcraft-domain` and `lapcraft-formats` with fixtures generated from Android into `conformance/`. `lapcraft-storage` owns the event cache, profile book and archive profile exchange. `lapcraft-app` owns HTTP adapters and use cases against fake transports. `lapcraft-ui` renders complete settings and wires owner driver, event tags, event groups and suggestions into existing screens. The GridStats API key goes through a `SecretStore` port implemented by `lapcraft-platform` with the OS credential store and a session-only memory fallback.

**Tech Stack:** Rust 2024, GPUI 0.3.0, serde, time, ureq 2, keyring 3, Kotlin and JUnit for conformance writers.

**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md`, `docs/specs/2026-12-23-lapcraft-desktop-parity.md`, `docs/superpowers/plans/2026-12-24-lapcraft-desktop-library-completion.md`

## Global Constraints

- Every new source file has no comments. UI copy and docs use sentence case, plain words, no em dashes, no curly quotes and no benefit framing.
- No Android app behavior changes. Android edits are test-only fixture writers, test resources and shared fixtures under `conformance/`.
- Shared conformance fixtures stay public-safe: no real PSN IDs, account emails, tokens or private data. Use synthetic values such as `driver_test`, `example_player` and `JP`.
- Local-first: the app makes no event or GridStats request before an explicit refresh action or while the Event tags setting is enabled. Toggling Event tags on follows Android and allows the stale refresh.
- The GridStats API key never enters settings files, lap records, archives, diagnostics, logs or analytics. If the OS credential store is unavailable, keep the key in memory for the session and tell the user it is not remembered. Never fall back to plaintext.
- Keep changes inside `desktop/`, `conformance/`, Android test files, Android test resource config and docs. Do not modify Android production code.
- Rust gate before commit: `cd desktop && cargo fmt --all --check && CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets --offline -- -D warnings`.
- Test gate before commit: `cd desktop && CARGO_INCREMENTAL=0 cargo test --workspace --offline`.
- Android gate after test or resource changes: run `:core:test` and `:app:testDebugUnitTest`.
- Keyboard rules: every new setting and action has a palette command. Single-key shortcuts use the `Shell && !TextInput` context. Text fields are tab stops only while their surface is visible.
- `SET-9` update checks, `SET-10` Hide from Dock, `CAP-6`, `CAP-7`, `RS-1` drag and drop and open-with, and the macOS menu bar belong to the follow-up platform plan. The About update row in this plan shows channel and build identity only and must not issue a network request.

## Review Focus

1. Secret storage failure: a failing OS credential store must still let the user refresh profiles with a session-only key, must report that the key is not remembered, and must leave no key material on disk. Pinned by the failing `SecretStore` test in Task 6 and the settings tests in Task 9.
2. Refresh failure and corrupt cache: a failed CDN or GridStats request, malformed body or corrupt `events.json` must preserve the old cached events and lap tags instead of clearing them. Pinned by Task 3, Task 5 and Task 8 tests.
3. Archive profiles: a malformed `profiles.json`, invalid profile entry, or profile with missing rating fields must not fail lap import, must skip invalid entries and must preserve existing local DR/SR and fetch stamp. Pinned by Task 5 tests.
4. Ambiguous event matching and timeline edges: ties and single-signal matches must not auto-tag, Daily windows roll at Monday 07:00 UTC, and old-week tags are repaired or lapsed without changing manual tags. Pinned by Task 1, Task 2 and Task 8 conformance tests.
5. Profile removal and owner change: changing the owner only affects future captures, and removing a cached profile never rewrites lap PSN IDs or media. Pinned by Task 7 and Task 10 tests.

---

### Task 1: Event tag model and date, status and repair rules

**Files:**
- Create: `desktop/crates/lapcraft-domain/src/events.rs`
- Modify: `desktop/crates/lapcraft-domain/src/lib.rs`
- Modify: `desktop/crates/lapcraft-domain/Cargo.toml` (add `time = { version = "0.3", features = ["parsing"] }`)
- Modify: `desktop/crates/lapcraft-formats/src/record.rs` (remove `EventKind`, `EventTag`, `normalize_label`; re-export from domain)
- Modify: `desktop/crates/lapcraft-formats/src/lib.rs` (keep existing `EventKind` and `EventTag` exports through the record re-export)
- Create: `conformance/events/tags.json`
- Modify: `conformance/manifest.json`, `conformance/README.md`
- Create: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/events/EventTagsConformanceWriteTest.kt`
- Test: `desktop/crates/lapcraft-domain/tests/events_tags_conformance.rs`

**Interfaces:**
- Consumes: Android `core/events/EventKind.kt`, `EventTag.kt`, `EventDates.kt`, `EventStatus.kt`, `EventRepair.kt` as the behavior source.
- Produces:
  - In `lapcraft_domain::events`: `EventKind`, `EventTag`, `EventStatus { Upcoming, Current, Lapsed, Unknown }`, `CachedEvent`, `normalize_label(value: &str) -> String`.
  - `EventTag::match_key(&self) -> String`, `normalized_daily(&self) -> EventTag`, `status(&self, now_ms: i64, cache_ids: &BTreeSet<String>) -> EventStatus`, `repaired_from(&self, events: &[CachedEvent], created_at_ms: i64) -> Option<EventTag>`.
  - `sport_mode_week_start(date: time::Date) -> i64`, `sport_mode_week_end(start_ms: i64) -> i64`, `iso_week_of(epoch_ms: i64) -> u8`, `start_of_iso_week(epoch_ms: i64) -> i64`, `week_start_label(epoch_ms: i64) -> String`, `event_range_label(start_ms: i64, end_ms: i64, offset_seconds: i32) -> String`.

- [x] **Step 1: Write the Android fixture writer test**

The test encodes deterministic cases and checks the checked-in fixture when `LAPCRAFT_WRITE_CONFORMANCE` is unset. With the environment variable set to the repository `conformance` directory it writes `events/tags.json`.

Cases must cover:
- `matchKey` for feed id and `manual-` ids with punctuation and spaces, including labels that normalize alike (`Daily Race A!`, `daily-race-a`).
- `normalizedDaily` for a Daily tag with Monday 00:00 UTC start, a fixture id ending in `2026-11-16 00:00:00` and null start, an already normalized Monday 07:00 start, a non-Monday legacy start that stays unchanged, a Time Trial tag that stays unchanged, and a Daily fixture rollover case (`2026-11-23 00:00:00` to `2026-11-30 06:59:59`).
- `status` before, inside and after windows; auto tag present and absent from cache ids; manual tag with no window.
- `isoWeekOf`, `weekStartLabel`, `startOfIsoWeek` and `eventRangeLabel` with UTC offset `0` and `+32400` around a month and year boundary.
- `repairedFrom` matching series and round inside the capture window, ambiguous two-match result returning null, manual tag returning null, and already cached id returning null.

- [x] **Step 2: Run the Android writer test to generate the fixture**

Run: `cd android && LAPCRAFT_WRITE_CONFORMANCE=../conformance ./gradlew :core:test --tests '*EventTagsConformanceWriteTest'`
Expected: PASS and `conformance/events/tags.json` exists.

Add the fixture entry to `conformance/manifest.json` with area `events` and its SHA-256, and add it to the writer list in `conformance/README.md`.

- [x] **Step 3: Write the failing Rust conformance test**

The test reads `events/tags.json` from `lapcraft_conformance` and asserts every case through the interfaces above. Include a compile-time use of `lapcraft_formats::EventTag` so the formats re-export is covered.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-domain --offline --test events_tags_conformance`
Expected: FAIL because the events module does not exist.

- [x] **Step 4: Implement the event model and rules**

Move `EventKind`, `EventTag` and `normalize_label` from `lapcraft-formats/src/record.rs` into `lapcraft-domain/src/events.rs` with the same serde names. Add `CachedEvent` with serde camelCase and defaults matching Android's `CachedEvent`. Use `time::Date`, `time::Weekday` and manual ISO week arithmetic so the crate needs no locale database. Monday 07:00 UTC start, `end = start + 7 days - 1 s`, Monday 00:00 legacy normalization and Monday 07:00 rollover must match the Android fixture exactly. `week_start_label` formats the Monday as `Week of <Mon> <day>` with English month abbreviations `Jan`, `Feb`, `Mar`, `Apr`, `May`, `Jun`, `Jul`, `Aug`, `Sep`, `Oct`, `Nov`, `Dec`. `event_range_label` uses the supplied offset and the same month abbreviations, returning one label when the formatted days match or `end_ms <= start_ms`.

- [x] **Step 5: Run the conformance and existing tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-domain -p lapcraft-formats --offline`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add conformance desktop/crates/lapcraft-domain desktop/crates/lapcraft-formats android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/events/EventTagsConformanceWriteTest.kt
git commit -m "feat(desktop): add shared event tag rules"
```

---

### Task 2: Event matcher and event groups

**Files:**
- Modify: `desktop/crates/lapcraft-domain/src/events.rs`
- Create: `conformance/events/matching.json`, `conformance/events/groups.json`
- Modify: `conformance/manifest.json`, `conformance/README.md`
- Create: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/events/EventMatchingConformanceWriteTest.kt`
- Test: `desktop/crates/lapcraft-domain/tests/events_matching_conformance.rs`, `desktop/crates/lapcraft-domain/tests/events_groups_conformance.rs`

**Interfaces:**
- Consumes: Task 1 event types.
- Produces:
  - `LapEventFacts { created_at_ms: i64, track_label: Option<String>, car_name: Option<String>, car_class: Option<String>, tyre_family: Option<String>, tyre_tier: Option<String>, lap_number: i32 }`.
  - `EventReason { Track, CarClass, Car, Tyre }`, `EventSuggestion { event: CachedEvent, score: i32, reasons: Vec<EventReason> }`, `EventMatchResult { tag: Option<EventTag>, suggestions: Vec<EventSuggestion> }`.
  - `match_event(facts: &LapEventFacts, events: &[CachedEvent]) -> EventMatchResult`.
  - `EventGroupLap { lap_id: String, event: Option<EventTag>, lap_time_ms: i32, captured_at_ms: i64 }`.
  - `LapEventGroup { key: String, tag: Option<EventTag>, status: EventStatus, laps: Vec<EventGroupLap>, best_lap_ms: i32 }`.
  - `event_groups(laps: &[EventGroupLap], cache: &[CachedEvent], now_ms: i64) -> Vec<LapEventGroup>`.

- [x] **Step 1: Write the Android matching and grouping fixture writers**

Matching cases must cover scoring and ordering: track 3, class 2, car in `cars` 3, `ownerCarName` 3 without double counting, tyre family plus allowed compound 2, outside 12 hour margin exclusion, wrong track exclusion, compatible class (`Road` with `Gr.N`, and `Road` with `Gr.N` spelled `grn`, both count as compatible), `laps < lap_number` exclusion, no-event case, single track signal auto-tag only when it is the only candidate, threshold rejection with one signal and multiple candidates, lead of exactly 1 rejecting auto-tag, tie ordering by active window then later start, and suggestions truncated to 5 with reasons in `Track`, `CarClass`, `Car`, `Tyre` order.

Grouping cases must cover current events ordered by start descending, the `No event` group after current events, past events ordered by end descending, group lookup taking a daily window from any lap, legacy daily normalization, manual tags older than the current ISO week becoming lapsed, manual tags in the current week staying unknown/current, best lap minimum, and cache-id status for auto tags.

- [x] **Step 2: Generate and register fixtures**

Run: `cd android && LAPCRAFT_WRITE_CONFORMANCE=../conformance ./gradlew :core:test --tests '*EventMatchingConformanceWriteTest'`
Expected: PASS and both fixtures exist with manifest entries.

- [x] **Step 3: Write failing Rust conformance tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-domain --offline --test events_matching_conformance --test events_groups_conformance`
Expected: FAIL because matcher and grouping functions are missing.

- [x] **Step 4: Implement matcher and grouping**

Port Android `EventMatcher`, `List<LapSummary>.eventGroups` and `EventTag.matchKey`. Normalization trims, lowercases and drops every non ASCII alphanumeric, matching Kotlin's `[^a-z0-9]` replacement on lowercased text. Preserve insertion order of first-seen event keys, use the exact Android sort keys and treat untagged laps as the last current group. `best_lap_ms` is the minimum lap time.

- [x] **Step 5: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-domain --offline`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add conformance desktop/crates/lapcraft-domain android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/events/EventMatchingConformanceWriteTest.kt
git commit -m "feat(desktop): match and group tagged laps"
```

---

### Task 3: GridStats and Polyphony feed parsers

**Files:**
- Create: `desktop/crates/lapcraft-formats/src/events_feed.rs`
- Modify: `desktop/crates/lapcraft-formats/src/lib.rs`
- Modify: `desktop/crates/lapcraft-formats/Cargo.toml` (add `time = { version = "0.3", features = ["parsing"] }`)
- Create: `conformance/events/feeds.json`
- Modify: `conformance/manifest.json`, `conformance/README.md`
- Create: `android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/events/EventFeedsConformanceWriteTest.kt`
- Modify: `android/app/build.gradle.kts` (add `sourceSets["test"].resources.srcDir(rootProject.file("../conformance"))`)
- Test: `desktop/crates/lapcraft-formats/tests/events_feed_conformance.rs`

**Interfaces:**
- Consumes: Task 1 `CachedEvent`, `EventKind`, date helpers.
- Produces:
  - `polyphony_region_folder(country_code: &str) -> i32`
  - `parse_gridstats_dailies(this_week: Option<&str>, next_week: Option<&str>, owner_daily: Option<&str>, now_ms: i64) -> Vec<CachedEvent>`
  - `parse_gridstats_time_trials(tt_live: Option<&str>, owner_tt: Option<&str>, now_ms: i64) -> Vec<CachedEvent>`
  - `parse_polyphony_active(raw: &str, now_ms: i64) -> Vec<CachedEvent>`

- [x] **Step 1: Write the Android fixture writer**

The fixture stores public-safe synthetic feed bodies and expected parsed events for:
- Daily this-week and next-week bodies with race types `A`, `B` and already prefixed `Daily Race C`, tracks, car class, laps, regulation tyre family and compounds from `required_compounds` and `compounds`, `meta_car` and `other_cars`, and owner daily car matching by race type and track. Assert the Monday 07:00 window and `Daily Race A · W47` style labels.
- Time trials with `event_id`, title, track name versus track alternate, required car, regulation compounds and owner TT car match, plus the label fallbacks (`Time Trial · <track>`, title, `Time Trial`).
- Polyphony active JSON with GB/US title and season maps, multiple leagues for the same round merging min start and max end, car class mappings for all `CAR_CLASS_GR1..GRN`, Manufacturers and Nations cup labels, and an unknown cup label.
- Region folders for country codes in every continent group plus unknown and uppercase input.
- Malformed JSON returns an empty list and null week inputs are ignored.

- [x] **Step 2: Generate the fixture**

Run: `cd android && LAPCRAFT_WRITE_CONFORMANCE=../conformance ./gradlew :app:testDebugUnitTest --tests '*EventFeedsConformanceWriteTest'`
Expected: PASS and `conformance/events/feeds.json` exists with a manifest entry.

- [x] **Step 3: Write the failing Rust conformance test**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-formats --offline --test events_feed_conformance`
Expected: FAIL because `events_feed` is missing.

- [x] **Step 4: Implement parsers with serde_json**

Port `GridStatsEventParser`, `PolyphonyCdnParser` and `PolyphonyRegion` behavior exactly. Parse dates `yyyy-MM-dd HH:mm:ss` as UTC and RFC3339 for Polyphony. Apply `normalize_race_type` and keeper/label rules. Keep first parse order and deduplicate by id.

- [x] **Step 5: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-formats --offline`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add conformance desktop/crates/lapcraft-formats android/app/build.gradle.kts android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/events/EventFeedsConformanceWriteTest.kt
git commit -m "feat(desktop): parse GridStats and Polyphony events"
```

---

### Task 4: Driver profile rules and profile parsing fixtures

**Files:**
- Create: `desktop/crates/lapcraft-domain/src/profile.rs`
- Modify: `desktop/crates/lapcraft-domain/src/lib.rs`
- Create: `conformance/profiles/rules.json`, `conformance/profiles/parsing.json`
- Modify: `conformance/manifest.json`, `conformance/README.md`
- Create: `android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/profile/ProfileConformanceWriteTest.kt`
- Test: `desktop/crates/lapcraft-domain/tests/profile_rules_conformance.rs`

**Interfaces:**
- Consumes: Android `DriverProfile.kt`, `DriverProfileStore.normalize`, `DriverProfileStore.save` merge behavior, `LibraryArchive.validProfile`, `DriverRating.kt` and `GridStatsProfileClient` parsing helpers.
- Produces in `lapcraft_domain::profile`:
  - `DriverProfile { psn_id: String, nickname: String, country_code: Option<String>, dr: Option<String>, sr: Option<String>, fetched_at_ms: Option<i64>, not_found: bool }` with serde camelCase.
  - `DriverProfile::normalized(self) -> Self`, `valid_archive_profile(profile: &DriverProfile) -> bool`.
  - `rating_label(&DriverProfile) -> Option<String>`, `rating_with_age_label(&DriverProfile, now_ms: i64, offset_seconds: i32) -> Option<String>`, `needs_refresh(&DriverProfile, now_ms: i64, expect_rating: bool, max_age_ms: i64) -> bool`, `RATING_MAX_AGE_MS: i64 = 3_600_000`.

- [x] **Step 1: Write the Android profile fixture writer**

`profiles/rules.json` covers normalization (trim, empty nickname fallback, lowercase country uppercase, invalid country dropped, DR/SR trim uppercase and max length 3, empty rating dropped), archive validation (blank PSN, PSN over 64, nickname over 64, lowercase country, invalid DR/SR, missing ratings valid), save merge (new profile preserves existing DR/SR/fetch stamp on nulls, replaces `notFound`, matches PSN case-insensitively), rating labels and age buckets (`just now`, minutes, hours, month day in supplied zone), and `needsRefresh` for missing stamp, notFound after 24 hours, missing expected rating and rating older than the max age.

`profiles/parsing.json` covers API JSON with `drivers` and `not_found`, duplicate PSN matching case-insensitively, missing nickname fallback, country uppercase, plus HTML profile pages with `<h1>` containing child tags, named and numeric entities (`&amp;`, `&#39;`, `&#x27;`), `flagcdn.com/w20/jp.png` flag extraction, missing name causing an error and missing flag leaving country null. Use synthetic PSNs only.

- [x] **Step 2: Generate fixtures**

Run: `cd android && LAPCRAFT_WRITE_CONFORMANCE=../conformance ./gradlew :app:testDebugUnitTest --tests '*ProfileConformanceWriteTest'`
Expected: PASS and both fixtures exist with manifest entries.

- [x] **Step 3: Write the failing domain conformance test**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-domain --offline --test profile_rules_conformance`
Expected: FAIL because `profile` module is missing.

- [x] **Step 4: Implement profile types and rules**

Port the Android helper functions into pure domain functions. `rating_with_age_label` formats older stamps with English month abbreviations and the supplied UTC offset. `needs_refresh` uses 24 hours for notFound and [`RATING_MAX_AGE_MS`] otherwise.

- [x] **Step 5: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-domain --offline`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add conformance desktop/crates/lapcraft-domain android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/profile/ProfileConformanceWriteTest.kt
git commit -m "feat(desktop): add driver profile rules"
```

---

### Task 5: Settings fields, profile store, event cache store and archive profiles

**Files:**
- Modify: `desktop/crates/lapcraft-storage/src/settings.rs`
- Create: `desktop/crates/lapcraft-storage/src/profiles.rs`
- Create: `desktop/crates/lapcraft-storage/src/event_cache.rs`
- Modify: `desktop/crates/lapcraft-storage/src/archive.rs`, `desktop/crates/lapcraft-storage/src/lib.rs`
- Test: `desktop/crates/lapcraft-storage/tests/store.rs` (add cases), `desktop/crates/lapcraft-storage/tests/profiles.rs`, `desktop/crates/lapcraft-storage/tests/event_cache.rs`

**Interfaces:**
- Consumes: domain `DriverProfile`, `CachedEvent`, format and normalization rules from Tasks 1 and 4.
- Produces:
  - `Settings` new fields with serde defaults: `event_tags: bool` (false), `open_edit_after_capture: bool` (true), `analytics_internal: Option<bool>` (None). Existing settings JSON without these keys must load with these defaults.
  - `DriverProfileStore::new(config_dir: &Path)`, `load(&self) -> ProfileBook`, `save_book(&self, book: &ProfileBook) -> io::Result<()>`, `ProfileBook { owner_psn: Option<String>, profiles: Vec<DriverProfile> }`.
  - `ProfileBook::owner(&self) -> Option<DriverProfile>`, `set_owner(&mut self, profile: DriverProfile)`, `profile(&self, psn_id: &str) -> Option<&DriverProfile>`, `save(&mut self, profile: DriverProfile)`, `remove(&mut self, psn_id: &str)`, `profiles_sorted(&self) -> Vec<DriverProfile>`, `import_profiles(&mut self, profiles: &[DriverProfile]) -> usize`, `export_json(&self) -> Option<String>`.
  - `EventCacheStore::new(cache_dir: &Path)`, `load(&self) -> EventCacheFile`, `save(&self, cache: &EventCacheFile) -> io::Result<()>`, `events(&self) -> Vec<CachedEvent>`, `is_gridstats_stale(&self, now_ms: i64) -> bool`, `is_polyphony_stale(&self, now_ms: i64, folder: i32) -> bool`, `replace_gridstats(&self, events: &[CachedEvent], now_ms: i64) -> io::Result<EventCacheFile>`, `replace_polyphony(&self, events: &[CachedEvent], now_ms: i64, folder: i32) -> io::Result<EventCacheFile>`.
  - `ImportReport` gains `profiles: Vec<DriverProfile>`. Archive import reads and validates `profiles.json` with a 1 MiB cap. Export already accepts `profiles_json`.

- [x] **Step 1: Write failing storage tests**

Settings tests:
- Load old JSON with only `ps5_ip` and assert defaults for new fields.
- Round-trip all new fields and corrupt JSON falling back to defaults.

Profile store tests:
- Persist and reload owner and profiles at `<config_dir>/driver-profiles.json`.
- Owner set normalizes, save merge preserves DR/SR/fetch stamp when incoming fields are None, profile lookup is case-insensitive, remove clears owner when it matches and leaves lap files untouched.
- Import skips invalid archive entries, exports no owner and no key.
- Corrupt file loads as an empty book.

Event cache tests:
- Path `<cache_dir>/events/events.json`; round-trip snake/camel JSON matching Android `EventCacheFile` field names `gridstatsFetchedAtMs`, `polyphonyFetchedAtMs`, `polyphonyFolder`, `events`.
- GridStats replace drops old gridstats events older than 30 days, keeps all polyphony events, replaces same ids; Polyphony replace keeps gridstats events; stale rules use 12 hour GridStats, 24 hour Polyphony and folder mismatch; missing daily laps count as GridStats stale.

Archive tests:
- Export with profiles JSON includes `profiles.json`; import reports validated profiles, rejects entries over 1 MiB, skips invalid profiles and still imports laps; a malformed `profiles.json` yields zero profiles and no import failure.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-storage --offline`
Expected: FAIL for missing types.

- [x] **Step 2: Implement storage types**

Use atomic writes from `store.rs` for profile and cache files. Use `serde_json` defaults for backward-compatible settings. Profile store is config data at `config_dir/driver-profiles.json`. Event cache is cache data at `cache_dir/events/events.json`. Store the owner PSN inside the profile book file, not in settings. The profile book export omits `owner_psn`.

- [x] **Step 3: Wire archive import/export**

Extend `ImportReport` and archive entry handling. Export already emits `profiles.json` when passed `Some`; keep that signature.

- [x] **Step 4: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-storage --offline`
Expected: PASS.

- [x] **Step 5: Commit**

```bash
git add desktop/crates/lapcraft-storage
git commit -m "feat(desktop): store profiles and event cache"
```

---

### Task 6: Secret store port and OS credential adapter

**Files:**
- Create: `desktop/crates/lapcraft-app/src/secrets.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Create: `desktop/crates/lapcraft-platform/Cargo.toml`, `desktop/crates/lapcraft-platform/src/lib.rs`
- Modify: `desktop/Cargo.toml` (add member `crates/lapcraft-platform`)
- Modify: `desktop/crates/lapcraft/Cargo.toml` (add `lapcraft-platform`)
- Test: `desktop/crates/lapcraft-app/tests/secrets.rs`, `desktop/crates/lapcraft-platform/src/lib.rs` unit tests

**Interfaces:**
- Consumes: OS credential service.
- Produces:
  - In `lapcraft_app::secrets`: `SecretError { Unavailable(String), Failed(String) }`, `trait SecretStore: Send + Sync { fn get(&self, key: &str) -> Result<Option<String>, SecretError>; fn set(&self, key: &str, value: &str) -> Result<(), SecretError>; fn delete(&self, key: &str) -> Result<(), SecretError>; }`, `MemorySecretStore` with interior mutability and a failure switch for tests.
  - In `lapcraft_platform`: `SystemSecretStore::new(service: impl Into<String>) -> Self` implementing `lapcraft_app::secrets::SecretStore` with `keyring` 3 features usable on macOS, Linux and Windows (`apple-native`, `windows-native`, `sync-secret-service`, `crypto-rust`). Key name for GridStats is `gridstats-api-key`.

- [x] **Step 1: Write failing tests**

App tests with `MemorySecretStore` assert get/set/delete, blank set deletes, and error mapping. The failing mode returns `Unavailable` and the caller can observe no value was stored. Platform unit test constructs a store with a unique service name and verifies that an unavailable backend surfaces `SecretError::Unavailable` rather than panicking when the environment has no secret service.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app --offline --test secrets`
Expected: FAIL because the module is missing.

- [x] **Step 2: Implement the port and keyring adapter**

Add `ureq` in Task 7. Implement `MemorySecretStore` with `Mutex<HashMap<String, String>>` and a `fail_writes: bool` option. `SystemSecretStore` maps keyring missing entry to `Ok(None)` and any backend error to `SecretError::Unavailable(error.to_string())`. Never log the value.

- [x] **Step 3: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app -p lapcraft-platform --offline`
Expected: PASS.

- [x] **Step 4: Commit**

```bash
git add desktop/Cargo.toml desktop/Cargo.lock desktop/crates/lapcraft-app desktop/crates/lapcraft-platform desktop/crates/lapcraft/Cargo.toml
git commit -m "feat(desktop): add credential store port"
```

---

### Task 7: GridStats client, profile use cases and archive merge

**Files:**
- Create: `desktop/crates/lapcraft-app/src/net.rs`
- Create: `desktop/crates/lapcraft-app/src/profiles.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Modify: `desktop/crates/lapcraft-app/Cargo.toml` (add `ureq = { version = "2", default-features = false, features = ["tls"] }` and `lapcraft-conformance` as a dev-dependency)
- Test: `desktop/crates/lapcraft-app/tests/profile_parsing.rs`, `desktop/crates/lapcraft-app/tests/profiles.rs`

**Interfaces:**
- Consumes: Task 4 profile rules and fixtures; Task 5 `ProfileBook`; Task 6 `SecretStore`; archive import report.
- Produces:
  - `HttpRequest { url: String, bearer: Option<String>, accept: &'static str }`, `HttpResponse { status: u16, body: String }`, `trait HttpTransport: Send + Sync { fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String>; }`, `UreqTransport` with 15 second connect and read timeouts and user agent `LapCraft/0.1 (+https://github.com/jlai403/lapcraft)`.
  - `ProfileError` with messages matching Android: `No GT GridStats profile found for that PSN ID.`, `GT GridStats API key was rejected.`, `GT GridStats rate limit hit; try again in a minute.`, `GT GridStats rejected the request.`, `GT GridStats returned HTTP <status>.`, and the page copy `GT GridStats profile page did not include a name.`.
  - `GridStatsClient::new(transport: Arc<dyn HttpTransport>, api_key: Option<String>)`, `fetch(&self, psn_id: &str) -> Result<DriverProfile, ProfileError>`, `fetch_batch(&self, psn_ids: &[String]) -> Result<Vec<DriverProfile>, ProfileError>` (deduplicate trimmed nonempty ids, reject more than 16 with `Batch lookup is limited to 16 drivers.`), plus public parsing functions `parse_api_profiles`, `parse_gridstats_profile` covered by `conformance/profiles/parsing.json`.
  - `refresh_profiles(book: &mut ProfileBook, client: &GridStatsClient, psn_ids: &[String]) -> Vec<(String, Result<DriverProfile, ProfileError>)>` and `stale_driver_psns(book: &ProfileBook, lap_driver_psns: &[String], now_ms: i64, expect_rating: bool) -> Vec<String>`.
  - `merge_imported_profiles(book: &mut ProfileBook, report: &ImportReport) -> usize`.

- [x] **Step 1: Write the failing parsing conformance test**

Read `profiles/parsing.json` and exercise API batch JSON, single API profile selection and HTML profile parsing, including entity decoding and error strings.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app --offline --test profile_parsing`
Expected: FAIL because the module is missing.

- [x] **Step 2: Write fake-transport use case tests**

Using a fake `HttpTransport` that records requests:
- API key set: GET `https://gt-gridstats.com/api/racers/psn_a,psn_b` with bearer key and `Accept: application/json`. Verify 401, 429, 422, 404 and 500 map to the exact errors.
- No key: GET `https://gt-gridstats.com/player/<encoded>` with spaced PSN encoded as `%20`; missing flag leaves country none.
- `refresh_profiles` saves successful lookups, records failures per PSN and does not clear existing cached fields on error.
- `stale_driver_psns` covers untagged laps, missing profiles, missing ratings when a key is set and ratings older than one hour.
- `merge_imported_profiles` validates and merges archive profiles without clearing existing DR/SR.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app --offline --test profiles`
Expected: FAIL.

- [x] **Step 3: Implement transport, parsers and use cases**

`UreqTransport` uses `ureq` with TLS, reads response status and body for 2xx and error statuses without treating 4xx as a transport failure except when `ureq` returns a transport error. String parsing implements the Android patterns without regex: find first `<h1...>` body through `</h1>`, strip tags, decode `amp`, `apos`, `gt`, `lt`, `quot` and numeric hex/decimal entities with valid scalar checks, find `flagcdn.com/w20/<two letters>.png`. API JSON DTO mapping uses `PSN_ID`, `Nickname`, `DR`, `SR`, `country_code`, `drivers` and `not_found`.

- [x] **Step 4: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app --offline`
Expected: PASS.

- [x] **Step 5: Commit**

```bash
git add desktop/crates/lapcraft-app desktop/Cargo.lock
git commit -m "feat(desktop): fetch driver profiles from GridStats"
```

---

### Task 8: Event refresh, repair and auto-tag use cases

**Files:**
- Create: `desktop/crates/lapcraft-app/src/events.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Test: `desktop/crates/lapcraft-app/tests/events_refresh.rs`

**Interfaces:**
- Consumes: Task 2 matcher, Task 3 feed parsers and region folder, Task 5 `EventCacheStore` and `LapStore::set_event`, Task 7 `HttpTransport`.
- Produces:
  - `RefreshResult { polyphony_count: usize, grid_stats_count: usize, polyphony_written: bool, grid_stats_written: bool, errors: Vec<String> }`.
  - `refresh_events(transport: &dyn HttpTransport, cache: &EventCacheStore, store: &LapStore, settings: &Settings, api_key: Option<&str>, owner_psn: Option<&str>, now_ms: i64, force: bool, region_folder: i32) -> RefreshResult`.
  - `repair_daily_tags(store: &LapStore, summaries: &[LapSummary]) -> bool`.
  - `repair_championship_tags(store: &LapStore, cached: &[CachedEvent]) -> bool`.
  - `auto_tag_lap(store: &LapStore, lap_id: &str, car_code: i32, track_label: &str, created_at_ms: i64, lap_number: i32, tyre: Option<TyreCompound>, catalog: &Catalog, cache: &EventCacheStore, enabled: bool) -> Option<EventTag>`.
  - `event_suggestions(store: &LapStore, car_code: i32, track_label: &str, created_at_ms: i64, lap_number: i32, tyre: Option<TyreCompound>, catalog: &Catalog, cache: &EventCacheStore) -> Vec<EventSuggestion>`.
  - `CachedEvent::from_tag(&EventTag) -> CachedEvent` in `lapcraft_domain::events` for library-only manual event suggestions, with source `library`, `fetched_at_ms: 0` and zero windows. The UI calls `repair_daily_tags` after loading summaries.

- [x] **Step 1: Write fake-transport tests**

Cover:
- Force refresh fetches `https://static.gt7.game.gran-turismo.com/championship/seasons/<folder>/active.json` and GridStats `/api/dailies/this-week`, `/api/dailies/next-week`, `/api/tt-live`, plus owner calls `/api/daily-live/<psn>` and `/api/tt-live/<psn>` when owner PSN is set and key exists. Refresh order is CDN then GridStats.
- Without `force`, refresh runs only when `settings.event_tags` is true or force is set, and each feed only when stale or folder changed. With a key blank, GridStats is skipped. Body null/404 reports `CDN: unavailable` or `GridStats: unavailable`; transport errors report `CDN: <message>` or `GridStats: <message>`.
- A successful CDN refresh repairs championship tags with cached updates and series/round/capture-time rematch, leaving manual tags and unrelated rounds.
- A successful GridStats refresh repairs daily tags to the 07:00 window and clears an auto daily tag whose capture is outside the repaired window while keeping manual tags.
- Auto-tag returns none when `event_tags` is false, cache is empty or matcher is ambiguous; with a unique strong match saves the event tag with `auto: true`. Suggestions include library-only manual tags merged with cached events and ranked first when their window contains capture time (use domain `CachedEvent::from_tag` helper added here).

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app --offline --test events_refresh`
Expected: FAIL because the events module is missing.

- [x] **Step 2: Implement refresh and tagging**

Match Android `EventRefresh` URL, header, timeout, error accumulation and cache replacement order. Use `EventCacheStore` atomic writes. Repair functions iterate summaries, parse `createdAt` with RFC3339, call `LapStore::set_event` with `None` when an auto daily tag no longer fits, and return whether any lap changed. Auto-tag only reads the owner driver? No: lap facts need car class from `catalog.car(car_code).and_then(|car| car.car_class.clone())`, car name via `catalog.car_name`, tyre family/tier via `TyreCompound::family()` and a new `TyreCompound::tier_name()` (`Hard`, `Medium`, `Soft`, `Intermediate`, `Wet`, `Dirt`, `Snow`).

- [x] **Step 3: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app --offline`
Expected: PASS.

- [x] **Step 4: Commit**

```bash
git add desktop/crates/lapcraft-app
git commit -m "feat(desktop): refresh events and tag captured laps"
```

---

### Task 9: Complete Settings UI and keyboard commands

**Files:**
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`
- Modify: `desktop/crates/lapcraft-ui/src/lib.rs` (run signature takes `Arc<dyn SecretStore>`)
- Modify: `desktop/crates/lapcraft/src/main.rs` (construct `SystemSecretStore` with service `io.github.jlai403.lapcraft.preview` and pass to `run_app`)
- Modify: `desktop/crates/lapcraft-ui/src/app/replay_ui.rs` (keep replay defaults section)
- Test: `desktop/crates/lapcraft-ui/src/app.rs` app tests

**Interfaces:**
- Consumes: Task 5 stores and settings, Task 6 `SecretStore`, Task 7 client/use cases, Task 8 refresh use cases.
- Produces:
  - `AppState` fields: `secrets: Arc<dyn SecretStore>`, `profile_book`, `event_cache_store`, `event_cache`, `gridstats_key: Option<String>`, `key_storage_available: bool`, `event_status: Option<String>`, `profile_status: Option<String>`, `event_refresh_task`, `profile_task`, `secret_task`, `diagnostics` data.
  - `AppState::new_with_services(paths: AppPaths, secrets: Arc<dyn SecretStore>, window, cx)`. `new_with_paths` uses `MemorySecretStore`.
  - Commands and palette entries: `ToggleEventTags`, `RefreshEvents`, `SaveOwnerPsn`, `ClearOwnerProfile`, `RefreshOwnerProfile`, `SaveGridStatsKey`, `ClearGridStatsKey`, `RefreshStaleProfiles`, `CycleDefaultSpeed`, `CycleChartWindow`, `ToggleOpenEditAfterCapture`, `CycleLibraryGrouping`, `CopyDiagnostics`, `ImportArchivesFromSettings`, `ExportArchiveFromSettings`, `ToggleAnalyticsInternal`. Palette labels are sentence case and unique.

- [x] **Step 1: Write failing app tests**

Expose test helpers to set settings fields and drive tasks. Tests:
- Display settings: cycling default speed cycles 0.5, 1.0, 1.5, 2.0 and persists; cycling chart window cycles 2 to 10 seconds and persists; units and HUD still persist and toggle with shortcuts.
- Capture and library: open-edit-after-capture defaults on and toggles; library grouping cycles Event/Track and persists.
- Event tags: toggle persists; refresh with fake transport updates cache and last-updated status; failure keeps prior cache and shows the error; enabling event tags with stale cache starts a refresh; while disabled a manual refresh is still allowed and force refreshes both feeds.
- Profiles: entering owner PSN saves a normalized profile and selects it as owner; refresh owner with a fake client updates nickname and ratings; saved list remove keeps lap driver fields and clears owner only when removed PSN was owner; `Refresh profiles (N)` fetches stale PSNs and updates count.
- Secrets: entering the GridStats key saves to the memory secret store and field clears after save; a failing store keeps the key in memory, shows "Saved for this session. System credential storage is unavailable.", and leaves `settings.json` and `driver-profiles.json` without key text. Clearing deletes from the store.
- About: 7 Version taps unlock developer tools; developer panel toggles analytics internal and persists; archive import/export rows open existing flows; acknowledgements open `https://gt-gridstats.com` and `https://www.gran-turismo.com` through `cx.open_url`.
- Keyboard routing: typing the settings shortcut letters inside the PSN and GridStats key fields does not toggle settings or fire navigation shortcuts.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-ui --offline --lib settings_ -- --nocapture`
Expected: FAIL for missing controls and commands.

- [x] **Step 2: Implement settings state and background tasks**

Add settings controls to fields and save through existing `save_settings`. Background tasks use `std::thread::spawn` and a `Receiver` polled in `AppState::tick`, following the import/export/reencode pattern. Profile fetches use `UreqTransport` and the session key. Event refresh uses the current settings, cached key and owner PSN. On `LapSaved`, or whenever event tags are enabled and the cache is stale, start the refresh off the UI thread. On startup, load the GridStats key from `SecretStore` off the UI thread; while loading, show no key. On save, trim; empty clears. On `Unavailable`, store in `gridstats_key` only and set the session-only notice.

- [x] **Step 3: Render the settings sections**

Use existing `settings_panel` and `settings_row` helpers; make the settings page scroll vertically when content exceeds the window. Sections and rows:
- Display and playback: Units, Telemetry HUD, Default playback speed (`0.5×`, `1×`, `1.5×`, `2×`), Chart window (`±2s` to `±10s`).
- Capture: PS5 address existing Save/Clear, Open lap details after capture On/Off.
- Replay compression: existing defaults.
- Library: Group by Event/Track.
- Event tags: On/Off toggle, Refresh events button, status line, `Last updated: <local date>` from cache `last_fetched_at_ms` (show `Never` when zero).
- Driver profiles: owner PSN field with Save and Remove; owner line with nickname, flag code, rating and age from domain helpers; Refresh button; GridStats API key field with Save and Clear and session-only message when unavailable; saved profiles list with Refresh on stale rows and Remove confirmation text "Laps keep the PSN ID; only the cached profile is deleted."; `Refresh profiles (N)` row when stale count is above zero.
- Privacy: keep the existing analytics row and text that this preview build sends nothing until analytics lands.
- Developer: existing tools toggle, Analytics internal toggle (`Analytics internal` row explains it excludes this install from product reporting; it does not send data by itself).
- About: Version, Channel `preview`, build identity `0.1.0`, data folder, Import library backup, Export library archive, Check for updates (disabled row reading `Updates are not enabled in this preview build`), Copy diagnostics, and Data sources with `GT GridStats` and `Gran Turismo 7` rows opening the two URLs. The Version row keeps the 7-tap developer unlock.

- [x] **Step 4: Bind commands, palette and help**

Add palette entries and shortcuts matching existing style. Ensure every new toggle/cycle/action has a palette command and appears in shortcut help. Set tab stops for the owner PSN and GridStats key text fields only while Settings is visible. Keep all new single-key shortcuts under `Shell && !TextInput`. Use `Cmd` modifiers via `secondary-`.

- [x] **Step 5: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-ui --offline --lib`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add desktop/crates/lapcraft-ui desktop/crates/lapcraft desktop/crates/lapcraft-app
git commit -m "feat(desktop): complete settings and profile controls"
```

---

### Task 10: Apply settings, events and profiles across Record, Edit lap and Library

**Files:**
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`
- Modify: `desktop/crates/lapcraft-app/src/library.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app/replay_ui.rs`
- Test: `desktop/crates/lapcraft-ui/src/app.rs` app tests

**Interfaces:**
- Consumes: Task 8 event use cases and Task 9 app state.
- Produces:
  - Player initial speed from `settings.default_playback_speed` in `open_player_replay`, `open_lap` and compare primary.
  - Chart rendering window from `settings.chart_window_seconds` around the cursor; changing the setting updates visible chart points live.
  - Record capture uses owner profile PSN as `CaptureConfig.driver_psn_id`; changing owner affects only captures started after the change.
  - Capture save auto-tags with Task 8 and opens Edit lap when `open_edit_after_capture` is on.
  - Edit lap suggestions for driver and event; library grouping by Event uses domain `event_groups`; archive import/export profiles round trip.

- [x] **Step 1: Write failing integration tests**

Tests:
- Open a lap with `default_playback_speed = 1.5` and assert player clock initial speed is 1.5; change chart window from 5 to 2 and assert chart visible points shrink to cursor ±2 s.
- Set owner PSN `owner_test`, start capture (injected capture handle) and inspect `CaptureConfig.driver_psn_id == Some("owner_test")`; change owner to `other_test` and confirm existing lap record PSN is unchanged and a new capture uses the new owner.
- Simulate `CaptureEvent::LapSaved` with event cache containing a unique matching event and event tags enabled: assert the saved lap gets the auto tag and Edit lap opens when open-edit-after-capture is on; with setting off, no overlay opens. With no cached match, no tag and manual edit remains available.
- Edit lap event suggestion cycling with `Cmd+Shift+V` fills label and kind from ranked suggestions; driver suggestion cycling with `Cmd+Shift+D` fills saved profile PSN. Manual typing a new event label still saves a manual Championship tag when `Cmd+Shift+E` selects Championship.
- Library grouping Event shows Current events, `No event`, and Past events order with event labels; grouping Track keeps track headers. Repairing a daily tag on load moves a lapsed lap into Past events.
- Export archive includes `profiles.json` from the profile book; importing that archive merges profiles into a fresh profile book and reports imported lap counts.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-ui --offline --lib integration_ -- --nocapture`
Expected: FAIL.

- [x] **Step 2: Implement playback setting application**

Use settings default speed when creating players and compare primary. Pass `chart_window_seconds` into chart rendering and slice points to `[cursor - window, cursor + window]` with cursor in telemetry ms.

- [x] **Step 3: Implement capture, edit and library integration**

Set `config.driver_psn_id` from `profile_book.owner()`. In `handle_capture_event` for `LapSaved`, call `auto_tag_lap` and refresh; open Edit lap for the saved id when enabled. In Edit lap, build suggestion lists on open, add palette commands `CycleEditEventSuggestion` and `CycleEditDriverSuggestion` with shortcuts `secondary-shift-v` and `secondary-shift-d`, and cycle through suggestions wrapping. Update save logic to preserve a selected cached event id only when the user did not change the label/kind; otherwise create the existing manual event.

In the library, convert summaries to `EventGroupLap` using `created_at` parsed to epoch milliseconds and render groups from `event_groups` when `library_grouping == Event`; keep track grouping when Track. Use `repair_daily_tags` on library refresh before building groups. In archive export pass `profile_book.export_json().as_deref()`; on successful import call `merge_imported_profiles` and persist the book, then refresh library and event repair.

- [x] **Step 4: Run tests**

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-ui -p lapcraft-app --offline`
Expected: PASS.

- [x] **Step 5: Commit**

```bash
git add desktop/crates/lapcraft-ui desktop/crates/lapcraft-app
git commit -m "feat(desktop): apply profiles, events and settings in the app"
```

---

### Task 11: Docs, parity matrix and acceptance checklist

**Files:**
- Modify: `docs/dev/implementation-notes.md`
- Modify: `docs/superpowers/plans/2026-12-24-lapcraft-desktop-identity-events-settings.md` (mark tasks complete during execution)
- Modify: `conformance/README.md` if any fixture details need correction
- Modify: `docs/specs/2026-12-23-lapcraft-desktop-parity.md` only if proof terms or scope text needs a factual correction; do not mark rows complete without reference-machine proof

**Interfaces:**
- Consumes: all prior tasks and their test evidence.
- Produces: durable explanation of the new stores, conformance fixtures, key storage behavior, settings sections and acceptance steps.

- [x] **Step 1: Update implementation notes**

Add a `Desktop profiles, events and settings` section explaining:
- Domain event tags, dates, matcher, groups and profile rules plus fixture ids `events/tags`, `events/matching`, `events/groups`, `events/feeds`, `profiles/rules`, `profiles/parsing`.
- Store paths `<config_dir>/driver-profiles.json` and `<cache_dir>/events/events.json`; archive profile exchange and validation.
- Secret store service name, key name `gridstats-api-key`, session-only behavior on unavailable storage.
- Settings sections, shortcuts and palette commands added.
- Capture owner default, auto-tag on save and post-capture edit behavior.
- Explicit note that `SET-9` update checks and `SET-10` Hide from Dock remain open in the platform plan.

- [x] **Step 2: Add reference-machine acceptance checklist**

Add unchecked items:
- M5 Pro: enter owner PSN, fetch with a personal GridStats key, confirm Keychain prompt, quit and relaunch, confirm the key is remembered and absent from settings, profile and archive files.
- M5 Pro: temporarily deny Keychain access, save a key, confirm session-only message and that Refresh profiles still works until quit.
- M5 Pro: enable Event tags, refresh events, capture a matching lap, confirm auto-tag, edit suggestions and Past events after the week rolls.
- M5 Pro: import an Android archive with `profiles.json`, confirm profiles merge and missing driver profiles fetch.
- Linux T2: repeat key storage with Secret Service available and unavailable.

- [x] **Step 3: Run full local gates**

Run:
```sh
cd desktop && cargo fmt --all --check
cd desktop && CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets --offline -- -D warnings
cd desktop && CARGO_INCREMENTAL=0 cargo test --workspace --offline
cd android && ./gradlew :core:test :app:testDebugUnitTest
```
Expected: all pass.

- [x] **Step 4: Commit**

```bash
git add docs conformance
git commit -m "docs(desktop): document profiles, events and settings"
```

---

## Reference-machine acceptance checklist

These checks need the named physical machines and are not completed by local tests. Parity rows stay open until the matching checks pass and are recorded.

- [ ] M5 Pro: enter owner PSN, fetch with a personal GridStats key, confirm Keychain prompt, quit and relaunch, confirm the key is remembered and absent from settings, profile and archive files.
- [ ] M5 Pro: temporarily deny Keychain access, save a key, confirm session-only message and that Refresh profiles still works until quit.
- [ ] M5 Pro: enable Event tags, refresh events, capture a matching lap, confirm auto-tag, edit suggestions and Past events after the week rolls.
- [ ] M5 Pro: import an Android archive with `profiles.json`, confirm profiles merge and missing driver profiles fetch.
- [ ] Linux T2: repeat key storage with Secret Service available and unavailable.

---

## Follow-up platform plan (not part of this branch)

The next stacked branch on top of this work covers `CAP-6`, `CAP-7`, `SET-10` and the remaining `RS-1` pieces: capture lifetime across minimize, unfocus and closed windows; macOS menu bar item state and actions; close and quit warnings while connected; Hide from Dock activation policy; drag and drop and open-with import routing; single-instance focus; Linux portal dialogs; and the Keychain across non-notarized update spike. `SET-9` update channels, verification and install belong with the updater plan.
