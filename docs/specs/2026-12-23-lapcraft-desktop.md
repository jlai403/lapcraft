# LapCraft desktop product and technical spec

**Status:** v0.1, binding for the desktop implementation; not implemented
**Date:** 2026-12-23
**Scope:** the native desktop client in `desktop/`
**Companions:** `docs/specs/2026-12-23-lapcraft-desktop-parity.md`, `docs/superpowers/plans/2026-12-23-lapcraft-desktop-m0.md`

This spec resolves desktop choices. The Android product and technical spec
(`docs/specs/2026-11-10-lapcraft.md`), community architecture
(`docs/specs/2026-12-11-community-architecture.md`), `GLOSSARY.md`,
`DESIGN.md` and the ADRs remain authoritative for shared behavior and
vocabulary. If this spec conflicts with them on shared behavior, they win.
Where it describes a desktop platform choice, this spec wins.

## 1. Summary

LapCraft desktop is a second client for the same telemetry, replay, library
and community features as the Android app. It is written in Rust and uses
GPUI for its interface. It is local-first by default, reads and writes the
current LapCraft lap formats, uses the existing community API, and keeps the
user's work in ordinary lap directories that Android can exchange through
library archives.

The app must feel immediate. User input paints on the next frame, heavy work
never runs on the UI thread, seeks supersede stale work instead of queueing,
and 1080p60 playback and comparison stay real time on the reference machines.

## 2. Scope and parity

### 2.1 Full parity

The first stable release supports every capability the Android app exposes,
adapted to a keyboard-first desktop:

- Telemetry capture: UDP ingest, heartbeat, packet decoding, connection
  diagnostics, lap detection, capture of the current lap at the next line,
  cancellation and post-capture editing.
- Library: lap feed, grouping, filters, sorts, track identification, driver
  profiles, events, car names, tyre compound, traction control, brake
  balance, lap editing, deletion, data sizes, library archive import and
  export, CSV export and the fastest-lap marker.
- Replay: clip import from a file picker, drag and drop or open-with, pending
  import recovery, the replay quality presets and estimates, per-import
  overrides, HUD auto-sync, manual start selection, review frames, trimming,
  compaction and re-encoding, replacement, removal and recovery.
- Playback: a primary player with audio, exact frame seeks, speed, loop,
  brake-point skips, frame steps, a zoomable ruler, charts, a driver-perspective
  track map with Follow on by default, HUD overlay, readouts, ghost and a
  synthetic clock when there is no replay.
- Comparison: selection under the track and event scope, place alignment,
  frame-exact reference seeking, shared transport, aligned charts, map dots
  and deltas.
- Settings: display and playback settings, PS5 address, replay defaults,
  event tags, driver profile settings, developer tools, data sources,
  acknowledgements, build details and manual update checks.
- Community: account sign-in by email one-time code, account PSN, settings
  sync, browse and search, own published laps, publish, unpublish, replay
  upload and retry, fetch, replay download, local removal, and the reporting
  or account actions exposed by the current Android build.
- Desktop behavior: signing, update channels, analytics consent, the macOS
  menu bar item, Hide from Dock, native menus and file dialogs, drag and
  drop, keyboard operation and crash reporting.

The parity matrix defines the coverage and proof for each area.

### 2.2 Exclusions and replacements

Android-only plumbing is replaced, not emulated:

- Android share intents become native file pickers, drag and drop and
  open-with. The PlayStation App launch option has no desktop equivalent and
  is omitted; the Files source remains.
- The foreground service and its notification become capture owned by the
  running desktop process, plus the macOS menu bar item. Linux has no tray
  or background daemon in v1.
- Touch gestures are Android-only. The frame ruler gives a macOS trackpad
  haptic tick per frame step while dragging, with visible keyboard and pointer
  equivalents elsewhere.
- The APK update check and browser download are replaced by desktop update
  channels described below.
- The administrator console remains the signed-in web app at `/admin`, as it
  is on Android.
- Desktop has no legacy Android `sessions/` layout to migrate. It reads and
  writes current lap records, telemetry codecs and library archives. Legacy
  clip offsets stored inside a current record are honored as specified for
  Android.
- Like Android, desktop imports two sample Suzuka laps once on a fresh empty
  library and opens a guided tour through Library, a lap, Compare, Record,
  Community, Settings and the command palette. Deleting the sample laps is
  final.
- No admin, server, Android UI or Android core behavior changes are required.
  Changes to shared formats or API contracts require their existing review
  processes, not a desktop-only fork.

## 3. Platforms and distribution

| Platform | v1 support | Package | Update ownership |
| --- | --- | --- | --- |
| macOS | Apple Silicon. macOS 13 or newer unless the GPUI floor is higher; record the final floor in the build settings. | Non-notarized DMG. | In-app check, prompt, verified install and relaunch. Developer ID notarization is an optional later upgrade. |
| Linux | x86_64, Wayland and X11, Vulkan-capable GPU. Ubuntu 24.04+, Debian 13+, current Fedora and Arch/Omarchy. | Self-updating AppImage; stable-only AUR package. | AppImage updates itself. AUR installations are updated by the package manager and never replace their own files. |
| Windows | Compiles in CI from the first foundation change. Full support ships after macOS and Linux. | Unchosen. | Unchosen. |

Reference machines:

- macOS: Apple Silicon M5 Pro, 24 GB RAM.
- Linux: T2 Intel Mac with 16 GB RAM running Omarchy; AMD discrete GPU
  disabled, so Intel graphics and software paths are the baseline.

Linux package-managed installations explain that updates come from their
package manager. Flatpak, deb and rpm packages are deferred until needed.
Intel Macs are deferred until a real Intel machine can complete the same
acceptance pass as Apple Silicon. No Intel build is advertised as supported
before that.

### 3.1 Build channels and identities

Preview and stable are separate builds with compile-time channel, API base
and update feed. A build cannot switch channel in Settings.

| | Stable | Preview |
| --- | --- | --- |
| Display name | LapCraft | LapCraft Preview |
| Bundle/application id | `io.github.jlai403.lapcraft` | `io.github.jlai403.lapcraft.preview` |
| Local data | Stable app data directories | Separate preview app data directories |
| Community API | Production API | Preview API |
| Update feed | Stable channel only | Preview channel only |
| Package names | `LapCraft.dmg`, `LapCraft-x86_64.AppImage`, AUR stable package | `LapCraft-Preview.dmg`, `LapCraft-Preview-x86_64.AppImage` |

Preview and stable install side by side and do not share laps, settings,
account sessions or updates. Each PostHog event records the surface and
channel without adding identifiers.

### 3.2 Update behavior

- The app checks on launch and at most once every 24 hours, and offers a
  manual check in Settings and About.
- Only a newer version on the same channel is offered. A preview build never
  accepts a stable feed and a stable build never accepts a preview feed.
- The prompt shows the new version and release notes. Installation starts
  only after the user accepts it. The download is verified against a pinned
  EdDSA public key, its channel and its version before installation.
- Installation is atomic from the user's point of view. A failed install
  leaves the current app runnable. The app relaunches after a successful
  update.
- macOS uses Sparkle 2 if a spike proves it can update the non-notarized,
  Developer ID-free app with our EdDSA key and a self-signed or ad-hoc
  signature. Otherwise a small in-app updater performs the same verified
  app-bundle replacement. Either way, the first download still requires the
  documented first-launch approval in System Settings.
- Linux AppImages replace their own file atomically after verification. AUR
  builds report that package-manager updates are required instead of
  replacing files owned by the package manager.
- Update network requests are functional requests, not analytics. Failures
  are non-blocking and quiet except after an explicit manual check.

### 3.3 Privacy, analytics and crash reporting

Local-first behavior is unchanged: with no account and no explicit action,
the app makes no community requests. Update checks are the only automatic
network request and carry no lap data.

Analytics and crash reporting use PostHog under the same off-by-default,
revocable consent as Android. They cover desktop-appropriate events, never
telemetry contents, clips, account email, PSN id, PS5 address or file paths.
Android-only events (installer, foreground-service, haptics) are not sent.
When consent is off, no event, person property or crash payload is queued or
sent. The internal marker behavior follows Android and stays excluded from
normal product reporting.

## 4. Desktop experience

### 4.1 Window and navigation

There is one primary window. The sidebar lists Library, Community, Record
and Settings. Playback and comparison open as a focused workspace in the
main area, with a clear way back to the previous list and focus.

Herdr, Rex, Ghostty and Zed are interaction references: dense information,
obvious focus, keyboard paths, a command palette and cheatsheet, direct
manipulation where useful, and chrome that stays out of the way. Their visual
designs are not copied. LapCraft's palette, type, vocabulary and flat library
presentation carry over, with desktop density appropriate to window sizes.

### 4.2 Keyboard model

Every flow works with a keyboard alone: first run, PS5 address, connect,
capture, library navigation, editing, file selection, replay import, sync
review, frame stepping, trimming, playback, comparison, settings, updates,
sign-in, community publishing and all confirmations.

- Focus is visible, deterministic and restored when a sheet, menu or page
  closes.
- Tab and Shift-Tab traverse controls; arrows move inside lists, tabs,
  sliders, rulers and charts; Enter or Space activates; Escape dismisses the
  innermost layer.
- Every pointer target has a focusable equivalent and a named command. Drag
  and drop is never the only path.
- Frequent actions have shortcuts, listed in shortcut help and the command
  palette. The only persistent shortcut hint is the sidebar `Commands` key
  for the palette. Single-key shortcuts do not fire while typing in a text
  field. Command modifiers follow the platform (Command on macOS, Super on
  Linux, Control on Windows).
- The first-run annotation tour points at each screen, opens a sample lap,
  picks the second sample lap for Compare and ends by opening the command
  palette. It can be replayed from Settings or the palette.
- Custom widgets such as the frame ruler, trim strip, chart cursor, track
  map and timeline expose keyboard operations and accessibility names.
- Native file dialogs and portals are used so their own keyboard behavior
  remains available.

### 4.3 Capture lifetime and platform behavior

Capture runs as long as the app process is alive, independent of focus,
minimization or window state. Stopping capture or quitting disconnects and
cancels a pending capture. Sleep suspends capture like any other process;
the app shows disconnected state until packets return.

macOS:

- A menu bar item shows disconnected, connecting, connected and capturing
  states. Its actions are Connect or Disconnect, Capture this lap when
  eligible or Cancel capture while capturing, Open LapCraft and Quit.
  If the PS5 address is unset, it directs the user to open the app and set
  it.
- Closing the main window keeps the process and capture running. Quit warns
  when capture is connected. The warning can cancel or quit.
- **Hide from Dock** is off by default. When enabled, the activation policy
  becomes accessory: the Dock icon disappears, Command-Tab stops listing
  the app, and the menu bar item remains the entry point. Toggling applies
  immediately and persists. Window commands opened from the menu bar bring
  the main window back.

Linux:

- Closing the last window quits after warning when capture is connected.
- There is no tray icon or startup daemon in v1.

The PS5 address is edited only in Settings. Record shows a path to Settings
when it is unset. Source-address filtering, foreign-packet warnings and
decode diagnostics match Android.

### 4.4 Desktop adaptations

- File pickers, drag and drop and opening a supported file or archive route
  into the same import flow. Keyboard-only pickers are sufficient.
- Replay sync has no video player, matching Android: auto-read probes,
  landing stills, review frames, trim strip, manual fallback and frame
  ruler.
- The player and comparison use the same clock, seek and trim contracts as
  Android. A synthetic lap clock keeps charts, map and HUD usable with no
  clip. The player footer is pinned to the bottom of the window with round
  transport buttons, a loop toggle, speed stepper and frame ruler; comparison
  uses the compact footer row.
- Copy diagnostics provides clipboard text.
- Menus, shortcut help and the command palette expose the same commands as
  visible controls; they do not create separate behavior.

## 5. Architecture

### 5.1 Workspace

`desktop/` is a Cargo workspace:

| Crate | Responsibility |
| --- | --- |
| `lapcraft-domain` | Pure rules: GT7 protocol, samples, lap detection, capture state, clocks, trim math, track signatures, events, profiles, reads, HUD sync, alignment and summaries. No OS, network, graphics or media. |
| `lapcraft-formats` | Lap directory records, `lap.gt7lap` codecs, library archives, CSV, settings serialization and conformance codecs. |
| `lapcraft-media` | FFmpeg probing, frame and audio decoding, stills, HUD probes, exact frame timing, trim and transcode jobs, playback engine and audio output abstraction. No GPUI. |
| `lapcraft-community` | HTTP client, DTO mapping, auth and account calls, publish, clip upload, fetch, browse, reporting and settings sync. Depends on domain/formats, not storage or UI. |
| `lapcraft-storage` | Atomic lap directories, archive import/export transaction, local settings, caches, driver profiles and paths. |
| `lapcraft-app` | Use cases and state: capture runtime, library projection, replay jobs, playback/compare coordination, settings sync, update coordinator, shell model and analytics gate. |
| `lapcraft-platform` | OS integration: key storage, dialogs/portals, macOS menu bar item and activation policy, updater installation, file opening, single instance and clipboard. |
| `lapcraft-ui` | GPUI views, focus and keymap, command palette, charts, maps, timeline, trim strip, HUD and video presentation. |
| `lapcraft` | Composition root and binary. The only place concrete adapters are paired together. |

Dependency direction points inward. Domain and formats never depend on
storage, media, community, UI or platform. Media owns FFmpeg types and
exposes LapCraft frame/audio data; UI never calls FFmpeg. Community is
testable against a fake API. UI reaches platform and jobs through app
commands, not OS calls.

GPUI is pinned to a tested release (`0.3.0` is the starting candidate) and
updated deliberately. No GPUI type appears in domain, formats, media,
community, storage or app models.

### 5.2 Execution model

- The GPUI foreground owns only visible state, focus and paint. It performs
  no blocking file, network, hash, decode, encode or sleep work.
- Capture, network and media work run outside the foreground. Work is sent
  in bounded messages and results back in coalesced messages. A full queue
  drops stale progress, never input.
- A seek is latest-wins. Each request carries a generation; replies older
  than the current generation are discarded. The UI cursor shows the
  requested value until the matching frame arrives.
- Background jobs expose progress, cancel and a final outcome. Cancellation
  responds promptly and never leaves a half-attached replay or broken lap.
- Long-running state changes are recoverable from files on disk after a
  crash or quit. Temporary files are never the only copy of user data.

### 5.3 Storage and compatibility

- macOS data lives under the app's Application Support directory, with a
  separate location for preview. Linux follows XDG data, config and cache
  directories. Logs live under cache or the platform log location.
- `laps/<lapId>/` is the unit. It holds `lap.json` (write schema 3, read 2
  and 3), `lap.gt7lap` (read codec versions 1 and 2, write 2), optional
  `replay.mp4`, pending `source.mp4` and optional retained `raw.mp4`.
  Replay state is derived from which files exist.
- Library archives use format 2 with one `library/<id>/` directory per lap,
  `library.json`, optional `profiles.json` and the same media storage rules
  as Android. Import is merge-only, skips existing ids, reports corrupt
  entries, clears missing clip references and rejects unsafe paths. Fetched
  laps are excluded from export.
- CSV and archive bytes match Android's format; tests import Android output
  and parse desktop output with Android readers.
- Settings are a versioned local file. Shared settings are available on
  Android through settings sync, not by sharing files. Archives never carry
  settings, credentials, PS5 address, consent or API keys.
- Lap-directory changes are written to a temporary sibling and renamed into
  place. Replacing a replay preserves the current clip until the new one is
  complete. Interrupted imports remain resumable or discardable.

Local data stays authoritative. A derived index or cache may be added only
after a benchmark shows startup or filtering needs it, and it must rebuild
from the lap files.

### 5.4 Media

Bundled FFmpeg libraries are the only probe, decode, trim and encode engine.
GPUI presents frames; platform audio output plays sound. Decoded frame
delivery may use a CPU buffer at first and a native GPU path later, but the
engine interface and clock behavior do not change.

- Video is the playback clock, matching Android. Audio follows it with a
  small bounded buffer and drift correction. Pausing, stepping and seeking
  silence or reposition audio cleanly.
- Frame stepping and trimming use real presentation timestamps, not an
  assumed constant frame rate. Trimming keeps the lap's real tick span, cuts
  from the keyframe needed for the start, records lead-in and cannot end
  before the late samples of the last frame are handled.
- Auto-sync ports the HUD band, calibration, cell normalization, resampling
  and atlas scoring exactly. The atlas and its pipeline version are shared
  data. The reader returns the same probes, implied starts and result on the
  conformance corpus.
- Quality presets, keyframe interval, codec, resolution, audio settings and
  per-import overrides match Android's descriptions and estimates. A
  compaction failure keeps the trimmed clip. Re-encode is a developer tool
  matching Android and uses the same recovery rules.
- Software decode is always available. Hardware decode or encode is enabled
  per platform only when measurements show a clear benefit without changing
  timing, output compatibility or failure behavior. Intel graphics with the
  AMD GPU disabled on Omarchy must not be assumed present.

### 5.5 Platform integration details

- macOS menu bar state and activation policy use native APIs. The menu
  actions call the same commands as the window.
- File dialogs on Linux use the desktop portal when available, so Wayland
  and Hyprland keep working. Direct toolkit dialogs are a fallback only.
- Account tokens and any user-supplied GridStats API key use the OS
  credential store: Keychain on macOS and Secret Service on Linux. If Secret
  Service is unavailable, the session stays in memory and the user is told
  sign-in cannot be remembered. Secrets never enter settings files, logs,
  archives, analytics or crash reports.
- Before relying on Keychain for signed-in state, verify access across
  updates of the non-notarized app. If macOS ties access to a changing
  signature, adopt a stable signing identity or require a clearly explained
  reapproval; plaintext fallback is not allowed.
- One instance owns the library and capture port. A second launch focuses
  the running app unless an explicit CLI/testing mode says otherwise.
- Update checks, downloads and installs run away from the UI. Failures leave
  the installed app untouched.

## 6. Conformance with Android

Behavior that must agree is pinned by a shared corpus under `conformance/`.
It contains language-neutral fixtures and expected results generated from
the Android implementation and reference tools, never a copy of Android
source. Both Android JVM tests and Rust tests verify the manifest and read
the same files.

Suites cover at least: GT7 packets and decoder diagnostics, lap detection,
capture coordinator states, telemetry codec v1/v2, lap records, archives,
CSV, lap clocks, trim plans, track progress and alignment, track
identification, HUD calibration and reads, events, driver/profile rules and
community DTO and validation contracts. Timing-dependent code takes
timestamps as inputs so fixtures are deterministic.

When shared behavior changes, the Android change and the new fixture land
together; the desktop implementation must pass the updated suite. Adding a
desktop-only workaround to avoid a conformance failure is not allowed. If
Android is ahead, the matrix records a known gap and the release gate stays
closed until it is implemented and proven.

Real clips are a separate acceptance corpus. The public-safe 1080p seed zip
is downloaded into an ignored local directory. A manifest records its
SHA-256 and clip identities. The acceptance suite runs when that corpus is
present and states clearly when it is missing; CI uses only small
publish-safe derived fixtures.

## 7. Responsiveness and quality

The M0 spikes set numeric budgets on the M5 Pro and the T2 Omarchy machine.
Spec v0.2 records them. These invariants hold regardless of the numbers:

- Discrete input produces visible feedback within the next frame on both
  machines. No interaction stalls on disk, network, decode, encode or lock
  contention.
- Timeline input never builds a seek queue. The newest target wins and the
  displayed cursor never regresses to an older answer.
- Primary 1080p60 playback and dual playback stay real time and keep audio
  continuous through seeks, speed changes, loop and frame steps. Software
  fallback is measured on the T2 machine with the AMD GPU disabled.
- Import, trim, encode, hashing and network transfers run in the background
  with progress and cancel, and do not reduce UI or playback cadence.
- Scrolling and filtering a large library remain bounded and do not parse
  every lap on the UI thread. Memory stays bounded across seeks and long
  sessions.
- A cold start with an intact library never blocks on a rescan of every
  replay or clip.

Quality gates:

- Unit, property and malformed-input tests for every decoder and parser.
- Cross-language conformance tests in both CI suites.
- Media output validated by container/stream inspection, decoded frame
  checks and interrupted-operation tests.
- Filesystem tests for full disk, permission failure, crash leftovers,
  duplicate ids and path traversal archives.
- Malformed media and archive handling must fail without panic and without
  damaging existing laps.
- Fake-API tests for every community flow, retries, resumed uploads and
  settings merge. Integration tests run against the preview API with seed
  accounts. Production verification is read-only until a release candidate.
- Privacy tests prove no analytics or community traffic exists before
  consent or explicit action.
- A keyboard-only manual pass covers every parity matrix row. Screen-reader
  names and roles are present for custom controls.
- Signature and update tests cover cross-channel rejection, bad keys,
  downgrade attempts, interrupted downloads and rollback.

Manual acceptance runs on both reference machines. Windows is compile-only
until its support phase.

## 8. Delivery order

Implementation is phased so each milestone yields working, testable
software:

1. M0: contract, corpus and platform spikes.
2. M1: portable domain and formats against the conformance corpus.
3. M2: capture, storage and the library, then full lap metadata flows.
4. M3: replay import, HUD sync, trim and encode.
5. M4: playback and comparison.
6. M5: community, accounts and settings sync.
7. M6: release hardening, macOS and Linux public releases, then Windows.

Preview builds follow an explicit preview track that may run ahead of the
milestone order, under the same updates-first discipline:

- Real Preview 1 is a narrow usable build: GT7 telemetry capture, Android
  compatible lap storage, library browsing, telemetry review and library
  archive import, with the Android visual language. It replaces the M0
  placeholder shell.
- Later previews add replay import, HUD sync, trim and clip playback, then
  comparison, then community, settings sync and updates.

M0 macOS and Linux platform integration spikes remain open but do not block
Real Preview 1. They close as part of platform hardening for the features
that need them: menu bar state, Dock policy, Keychain, portal and updater.
The M0 gate stays open until those spikes close with evidence.

The first stable release waits for every required parity item. The detailed
task plan covers M0 and the shape of M1; each later milestone receives its
own executable plan written before that milestone starts, using the lessons
and measurements from the gates before it.

## 9. M0 decisions to settle before M1

M0 exists to remove the unknowns that would otherwise distort the code:

- exact GPUI pin, Wayland/Hyprland behavior, keyboard routing, IME and focus;
- exact macOS floor, menu bar item approach and Hide from Dock policy
  switching;
- decoded-frame presentation and dual 1080p60 performance in GPUI;
- FFmpeg integration and packaging size, decode/encode choices on both
  machines, audio output and clock accuracy;
- macOS non-notarized update path and Keychain across updates;
- Linux AppImage self-replacement, AUR behavior, portals, Secret Service and
  audio on Omarchy;
- the 1080p seed zip and its manifest;
- numeric responsiveness budgets for spec v0.2.

An ADR records each decision that constrains later work. The spec and plan
are updated when a spike contradicts an assumption.
