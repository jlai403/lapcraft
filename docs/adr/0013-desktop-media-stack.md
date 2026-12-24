# 13: Desktop media stack

**Status:** Proposed for the M0 gate

## Decision

`desktop/crates/lapcraft-media` owns all FFmpeg and audio-output access. Other
crates use its own frame, probe, decoder and audio types and never import FFmpeg
types.

- FFmpeg binding: `ffmpeg-next 9.1.0` with `ffmpeg-sys-next 9.1.1`, pinned in
  `desktop/Cargo.lock`. The binding detects the installed FFmpeg version and
  supports FFmpeg 3.4 through 9.1. Builds need a C toolchain, `pkg-config`,
  `clang` and `libclang` for bindgen, plus the FFmpeg and ALSA development
  packages. Both crates are WTFPL licensed.
- FFmpeg version: the M0 spike builds and runs against Debian 13 FFmpeg 7.1.6
  (`libavcodec 61.19.101`, `libavformat 61.7.103`, `libavutil 59.39.100`,
  `libswscale 8.3.100`, `libswresample 5.3.100`). The first bundled release
  pins the FFmpeg 7.1.x series from source and measures that exact build.
  Moving to a later FFmpeg series is a separate decision with re-run media
  tests and measurements.
- Feature set: `ffmpeg-next` is used with `codec`, `format`,
  `software-resampling` and `software-scaling` only. Device capture and filter
  graph features are off; capture is telemetry only.
- Audio output: `cpal 0.18.2`, Apache-2.0, behind `AudioOutput` in
  `lapcraft-media`. Linux uses its default host, which is ALSA on the build
  host and reaches PipeWire through the ALSA plugin on Omarchy. macOS uses
  CoreAudio. Audio chunks are decoded off the UI thread, queued in a bounded
  buffer, and correct drift against the primary video presentation timestamp
  clock by waiting or dropping stale samples. No independent audio playback
  clock drives video.

## License implications

FFmpeg's default build is LGPL 2.1 or later. Enabling GPL components such as
`libx264` or `libx265` makes the combined FFmpeg build GPL 2.0 or later; that is
compatible with LapCraft's GPL-3.0-only license. The bundled distribution must
ship the FFmpeg license text, notices for enabled components and the
corresponding source offer. `cpal` is Apache-2.0 and compatible with GPLv3.
`image` and the Rust crates already in the workspace keep their own license
notices in the build acknowledgements.

## Bundled distribution method

- macOS: build the pinned FFmpeg shared libraries, embed them in
  `LapCraft.app/Contents/Frameworks`, rewrite install names to `@rpath`, and
  sign them with the app bundle. The build does not depend on Homebrew FFmpeg
  at runtime.
- Linux: bundle the same shared libraries inside the AppImage with an rpath
  relative to the AppImage mount, so the app does not depend on a system
  FFmpeg package. Package-manager installs still report updates through the
  package manager.
- Windows: compile-only in M0, using the CI vcpkg FFmpeg installation to prove
  the crate links. Distribution is decided with Windows support.

## Consequences

The binding is maintained but in maintenance mode, so the pinned FFmpeg series
and `ffmpeg-next` version move together and are verified by the committed
fixtures on both reference machines. The FFmpeg shared libraries add bundle
size, which is measured at the M0 gate. Hardware decode and encode stay off
until a measured reference-machine run shows a benefit without changing timing
or output.
