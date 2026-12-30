# Desktop spikes

M0 measurements and manual results for `desktop/`. See the desktop spec and
plan for the M0 gate.

## Task 3: GPUI shell spike

### What the spike contains

`desktop/crates/lapcraft-ui` exposes `run_shell()`, which starts one placeholder
window from `desktop/crates/lapcraft`.

- Sidebar sections `Library`, `Community`, `Record` and `Settings`, selected by
  `Modifier+1` through `Modifier+4`.
- `Modifier+K` opens the command palette. Typing filters the placeholder
  commands, Up and Down move the selection, Enter runs the command and Escape
  closes the palette and restores the previous focus owner.
- `F1` opens shortcut help and Escape closes it. The `F1` and `?` bindings are
  scoped to `Shell && !TextInput`, so they only open help outside text fields.
- Tab and Shift-Tab move through the focusable controls. Each focused control
  draws an accent border. Enter and Space activate focused buttons through
  GPUI keyboard click handling.
- A single-line text field uses `EntityInputHandler`, UTF-16 ranges, marked text
  for IME composition, arrow-key editing, Backspace, Delete and clipboard
  actions. Printable keys have no modifier-less global shortcut binding in the
  `TextInput` context.
- Overlays live on a stack. Escape closes only the topmost overlay and restores
  focus to the owner saved when that overlay opened. The palette does not open
  while help is the top overlay.
- `gpui` and `gpui_platform` are pinned to `=0.3.0` in
  `desktop/crates/lapcraft-ui/Cargo.toml` and locked in `desktop/Cargo.lock`.

### Automated verification on the virtualized Debian host

Date: 2026-12-23.

Host: virtualized Debian 13 with no owner hardware, no physical display server,
no human pointer or keyboard input and no macOS host.

Installed Debian packages for the GPUI 0.3 build:

```sh
build-essential pkg-config libfontconfig-dev libfreetype-dev libwayland-dev \
  libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libx11-dev libvulkan1
```

Results with Rust 1.100.1 from `desktop/`:

- `cargo fmt --all --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace`: passed, 14 `lapcraft-ui` tests and 1
  `lapcraft-conformance` test.
- `cargo run -p lapcraft`: started in headless mode without a window or display
  server and stayed in the event loop until an 8 second `timeout` stopped it.
  This is a startup and layout smoke check only, not a keyboard or visual test.

The CI workflow runs the same checks on Ubuntu 24.04 and macOS, checks Windows
compilation, and installs the Linux build packages in the Ubuntu jobs. Those
workflow jobs have not run on GitHub from this host.

### Manual macOS check: awaiting owner hardware

Status: not run. Requires the owner's Apple Silicon M5 Pro, 24 GB running
macOS with a physical keyboard and any installed input method.

Record date, macOS version and result here after running `cd desktop && cargo
run -p lapcraft` and completing the checklist with the pointer unused:

- [ ] Select each section by modifier shortcut.
- [ ] Open the palette and run every placeholder command by keyboard.
- [ ] Tab forward and backward through every focusable control.
- [ ] Type normal text, a dead-key character if the active layout supports one,
      and composed text if an input method is installed. Confirm no
      modifier-less shortcut fires.
- [ ] Dismiss the palette and help, then confirm focus returns where it was.

### Manual Linux check: awaiting owner hardware

Status: not run. Requires the T2 Intel Mac, 16 GB running Omarchy with the AMD
GPU disabled, in a Hyprland Wayland session and, if available, an X11 session.

Record Wayland, X11, compositor and GPU details here after running `cd desktop
&& cargo run -p lapcraft`, resizing the tiled window and repeating the keyboard
checklist with any installed input method. If GPUI cannot satisfy a keyboard
requirement, record the failing case and a proposed fix or alternative before
claiming the gate passed.

- [ ] Hyprland Wayland session: date, compositor version, GPU details, result.
- [ ] X11 session, if available: date, compositor or window manager, GPU
      details, result.
- [ ] Resize the tiled window and repeat the keyboard checklist.

### Task 4 keyboard-only pass and palette review

Status: automated palette and shortcut checks pass; hardware pass not run.

Reviewed on the virtualized Debian host:

- [x] Palette labels are unique, non-empty and reachable by filter; 106 commands cover every flow.
- [x] Single-key shortcuts are scoped to `Shell && !TextInput`; text fields own `TextInput` bindings, so typing in Settings, Edit lap, search and palette fields does not trigger global shortcuts.
- [x] Help shows the platform command modifier on macOS and Linux and lists the first-run, update, edit, replay, compare, settings and community shortcuts.
- [x] First-run intro has Open Record and Import backup actions; Enter and `C` open Record, `I` opens Import backup, palette Go to Record and Import library backup and sidebar navigation complete the intro without signing in, enabling analytics or requesting a PS5 address.
- [x] Package script syntax checks cover `package-macos.sh`, `package-linux-appimage.sh` and `build-ffmpeg-macos.sh`; behavior checks cover compiled build info rejection for channel, version, build and key, cross-compiled record fallback, base64 32-byte key decoding and AppImage dependency closure.
- [x] Package script docs and help copy use the actual build identity and Gatekeeper Open Anyway instructions without telling users to disable Gatekeeper globally.

Manual keyboard-only pass, pointer unused, on M5 Pro and T2 Omarchy:

- [ ] First run: Tab reaches Open Record and Import backup; Enter and C open Record, I opens import; palette and sidebar routes complete the intro; Escape closes overlays with focus restored.
- [ ] Record: set the PS5 address in Settings, connect, capture and cancel by keyboard; unset address points to Settings.
- [ ] Library: search, sort, grouping, edit lap fields and suggestions, archive import/export, CSV export and delete confirmations.
- [ ] Replay: import, auto-sync, manual start and ruler, review frames, quality controls and save or discard.
- [ ] Player and compare: transport, speed, loop, brake points, ruler zoom, map follow, ghost, header and compare selection.
- [ ] Settings, About and updates: every toggle, field save, data source, acknowledgements, diagnostics, manual update check and update prompt.
- [ ] Community: sign in, browse search, filters, publish, upload retry, unpublish, fetch, download and settings sync.
- [ ] Windows CI `desktop-check-windows` compiles the workspace; no runtime claim.

### Windows compile check

Status: not run locally. The Windows job in
`.github/workflows/desktop.yml` runs `cargo check --workspace --all-targets`.
Windows does not launch the app in M0.

## Task 5: FFmpeg decode and playback spike

### What the spike contains

`desktop/crates/lapcraft-media` owns FFmpeg and audio output. It exposes:

- `probe(path) -> Result<ProbeResult, MediaError>` with duration, video codec,
  width, height, pixel format, frame rate if reported, and optional audio
  codec, sample rate and channels. Failures are typed: missing file, invalid
  UTF-8 path, unsupported stream, or FFmpeg error.
- `VideoDecoder` producing timestamped packed RGBA frames, exact frame seeking
  by presentation timestamp, and `frame_before` for backward stepping.
- `AudioDecoder` with FFmpeg resampling to stereo `f32` at the requested
  output sample rate, timestamped chunks and exact seeking.
- `AudioOutput` using `cpal`, with a bounded queue, underrun and drop counters,
  buffer depth, drift estimate, and wait-or-drop correction against the primary
  video timestamp clock.

`desktop/crates/lapcraft-ui/examples/media_spike.rs` opens the GPUI shell with
two views side by side and drives decode workers off the UI thread over bounded
channels:

- Space toggles primary playback.
- Left and Right seek primary by one second. Seeks carry a generation; the
  worker applies the latest pending target and superseded frame replies are
  discarded.
- Comma and Period pause and step primary one frame using real timestamps:
  forward seeks past the current timestamp, backward uses `frame_before`.
- R toggles reference playback.
- Escape closes and prints the final summary.

The primary view timestamp is the clock. The audio output is reset and resynced
to it on play, pause, seek, step and loop. Both streams loop at the end so a
short clip can run for the full `--seconds` measurement. Every second and on
exit the spike prints frames presented, dropped or late frames, decode
p50/p95, image construction p50/p95, seek request-to-frame latency,
audio underruns, audio dropped frames, buffer depth and estimated drift.

The media ADR (`docs/adr/0013-desktop-media-stack.md`) records the binding,
FFmpeg version, license implications and bundled distribution method.

### Committed media fixtures

Three small synthetic fixtures generated with FFmpeg and safe to commit:

- `desktop/crates/lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4`:
  2 seconds, 320x180, 30 fps H.264 yuv420p, stereo 48 kHz AAC, 122 KB.
- `desktop/crates/lapcraft-media/tests/fixtures/tone_only.m4a`: 0.5 seconds,
  stereo 48 kHz AAC with no video stream, 4 KB.
- `desktop/crates/lapcraft-media/tests/fixtures/solid_red_16x16_30fps.mp4`:
  0.2 seconds, 16x16, 30 fps solid red H.264 yuv420p, 3 KB.

They prove probing, typed missing and unsupported-stream errors, sequential
frame timestamps, RGBA channel order for a known pixel color, exact seek and
backward frame step, audio resample to 48 kHz and 24 kHz, audio seek, non-ASCII
paths with spaces, and the no-device audio error path. They do not replace the
1080p acceptance corpus.

### Automated verification on the virtualized Debian host

Date: 2026-12-23.

Host: virtualized Debian 13 with no owner hardware, no display server, no
audio device and no macOS host. Installed build packages: FFmpeg 7.1.6
development libraries (`libavcodec-dev`, `libavformat-dev`, `libavutil-dev`,
`libswresample-dev`, `libswscale-dev`), `libasound2-dev`, `clang`,
`libclang-dev` and `pkg-config`.

- `cargo test -p lapcraft-media`: passed, 5 unit tests and 10 integration tests.
  The corpus test printed
  `acceptance corpus missing: /root/development/lapcraft/desktop/crates/lapcraft-media/../../.test-corpus/seed-laps-1080p`
  and returned; no acceptance clip is present.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo fmt --all --check`: passed.
- Headless smoke run with the 2 second synthetic fixture for both streams:
  `target/debug/examples/media_spike --primary .../color_bars_320x180_30fps.mp4 --reference .../color_bars_320x180_30fps.mp4 --seconds 3`.
  Both streams presented 89 frames over 3 seconds, including the loop at 2
  seconds, with 0 dropped or late frames, decode p50 0.14 ms and p95 0.27 ms,
  image construction p50 and p95 0.00 ms, and loop seek p95 4.28 ms. Audio
  reported `audio output unavailable` with a typed no-device error and the
  window continued at 30 fps per stream. This is a channel, timing and loop
  smoke on a 320x180 fixture, not a 1080p60 performance result.

The ALSA library prints its own missing-card diagnostics while probing with no
audio device. CI installs the same Linux packages plus FFmpeg and LLVM for
macOS through Homebrew and FFmpeg through vcpkg on Windows; those CI jobs have
not run from this host. Console CI uses only the committed fixtures; the
acceptance corpus test skips with its explicit message when the corpus is
absent.

### Manual 1080p60 two-stream pass: awaiting Task 4 and owner hardware

Status: not run. Requires the public-safe 1080p seed clips from Task 4 and both
reference machines (Apple Silicon M5 Pro, 24 GB; T2 Intel Mac, 16 GB Omarchy
with the AMD GPU disabled). Do not claim this pass from the synthetic fixture.

Run on each machine:

```sh
cd desktop
cargo run --release -p lapcraft-ui --example media_spike -- \
  --primary ../.test-corpus/seed-laps-1080p/<clip-a> \
  --reference ../.test-corpus/seed-laps-1080p/<clip-a> \
  --seconds 60
```

While it plays, press Space to pause, Left/Right ten times in quick succession,
Comma and Period to step, Space to resume, and R to pause and resume reference.
Record the machine, date, display server and compositor, GPU details, clip
identity and the one-second and final summaries in `docs/dev/desktop-spikes.md`.
Pass condition: both views stay real time over the run, rapid seeks leave only
the latest target pending, and primary audio stays continuous and audibly
aligned. If software decode misses on the T2 machine, test hardware decode and
record whether it fixes timing without changing behavior. This pass is a
blocking M0 gate item and is currently open.

### Manual encode baseline: awaiting Task 4 and owner hardware

Status: not run. Requires a representative 1080p corpus clip on both reference
machines. Measure wall time from the chosen FFmpeg path to the default desktop
replay preset: 1080p HEVC at about 5 Mbps, 0.1 second keyframes, stereo AAC.
Record wall time and whether hardware acceleration was used. This is a
baseline measurement, not a preset change, and is currently open.

## Blood UI spike

Status: run on the virtualised Debian host only; real hardware pass open.
Reference: `rnd/blood-desktop-spike/README.md`.

A throwaway screen tested whether Blood's `pkg/ui` could replace GPUI while
keeping the Rust engine. The Blood app linked a Rust static library over the C
ABI, decoded `site/public/media/demo.mp4` into an uploaded image, overlaid
traffic and showed a canvas speed trace with click-to-seek and keyboard
transport. On the virtualised host the seam worked, the 960x540 frame path cost
3.5 ms per frame, backward seeks cost 247 ms at p50, and the headless wgpu
render at 2x showed 125 strokes and 1 image with a 142 us submit p50 on
llvmpipe. Per-frame image updates needed the older `Window.run_with` and raw
`WindowHost.image` because `ui.app.run` callbacks have no window handle.
Hardware performance, audio, IME, native menus, file dialogs and packaging
remain unverified. The desktop stays on GPUI.
