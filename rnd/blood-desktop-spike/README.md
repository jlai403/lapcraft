# Blood UI desktop spike

A throwaway proof for the question "should LapCraft desktop switch from GPUI to Blood's UI kit?". It builds one screen: the Library shell, a video player showing a frame decoded by LapCraft's Rust media stack, a live telemetry HUD and a canvas timeline with pointer seek and keyboard transport. The Blood UI calls a Rust static library over the C ABI.

## Layout

- `engine/` is a small Rust crate that depends on `desktop/crates/lapcraft-media` and `desktop/crates/lapcraft-domain`. It decodes `site/public/media/demo.mp4` at 960x540 RGBA, synthesises a 60 Hz `lapcraft_domain::Sample` lap for the same duration, and exports a `spike_*` C ABI. Builds to `liblapcraft_spike_engine.a`.
- `app/` is the Blood package. `app.blood` declares an `extern service SpikeEngine`, uploads decoded RGBA frames as a Blood `ImageId`, draws the shell, player HUD and speed-trace canvas, and drives a 33 ms playback timer. `spike_tests.blood` holds engine, layout and input tests.
- `build.sh` builds the Rust engine, copies the static library into `app/vendor/lib`, locks dependencies and runs check, tests and the app build.

## Requirements

- Blood `0.0.25` with `$HOME/.blood/bin` on `PATH`.
- Rust with the desktop workspace's FFmpeg and ALSA development packages, already needed by `desktop/`.
- For a real window or `--headless-render`, Linux also needs wgpu-native v29 plus HarfBuzz, FreeType and Fontconfig headers. In this environment they came from `apt-get install libharfbuzz-dev` and the wgpu-native v29.0.1.1 `wgpu-linux-x86_64-release.zip` unpacked into `/usr/local`, with a `BLOOD_CC` wrapper that adds `-DUI_LINUX_HAS_WGPU=1 -I/usr/local/include -L/usr/local/lib -Wl,-rpath,/usr/local/lib`.

Run the gate with `./rnd/blood-desktop-spike/build.sh`. For the rendered screenshot on Linux:

```sh
export PATH="$HOME/.blood/bin:$PATH"
BLOOD_CC=/path/to/wgpu-cc blood build spike.main -o build/spike
./build/spike --headless-render /tmp/lapcraft-spike.png --frames 30
```

## What was measured

Host: virtualised Debian 13, no physical display, software Vulkan (`llvmpipe`) and CPU FFmpeg decode. Do not read these as target-hardware numbers.

- **Engine build and call cost.** Cold release build of the Rust crate: 61 s (dependencies from the local cargo cache). Sequential decode plus C ABI copy of 780 frames at 960x540: 2.74 s (3.51 ms/frame average, p50 3.36 ms, p95 4.96 ms, max 20.09 ms). Backward seeks are expensive: p50 247 ms, p95 786 ms, max 1033 ms because FFmpeg seeks to a keyframe and decodes forward. This is the media crate's naive seek path, not a Blood issue; the shipping app would keep its playback engine and keyframe strategy.
- **UI render.** `--headless-render` at 2x produced a 2360x1760 PNG: 17 quads, 24 text runs, 125 strokes, 1 image; GPU submit p50 142 us, p99 3.3 ms on llvmpipe. The headless input script pressed Space, so the screenshot is mid-playback at 1.19 s with the video frame, speed, gear, pedal bars and timeline playhead all updating.
- **Blood iteration.** `blood check` 0.19 s, warm `blood build` 2.2 s, `blood test` about 7 s, first native UI build 10 to 20 s once the Rust static library exists. Final binary 1.6 MB; Rust static library 29 MB. Code: 509 lines in `app.blood`, 90 lines in `spike_tests.blood`, 282 lines in the engine.

## What worked

- The Rust engine stayed in Rust: a static library linked through Blood's `ffi` manifest and a nine-function `extern service`; no headers or bindgen step were needed. Real FFmpeg decode, CPAL-linked media dependencies and `lapcraft_domain::Sample` crossed the seam untouched.
- Blood's `ui.canvas` handled the trace, grid, progress line and playhead within its 256-stroke budget. `ui.View.on_input` gave pointer coordinates for click-to-seek, and `v.key` gave Space, Left, Right and Escape bindings that the headless host exercised.
- Warm incremental UI checks are fast and the produced binary is small. Headless tests run without a display or GPU.

## Frictions and gaps

- **Video frame updates lack a first-class hook in the recommended `ui.app.run` API.** `draw` and `on` receive no `Window` or host handle, and `Window.replace_image` needs a mutable `Window`. The recommendation in `ui.app.run` is to upload once before the loop. This spike used the older `ui.Window.run_with`, cached `sh.core.host_handle()` in state, and called the raw `ui.WindowHost.image(host, id, rgba, w, h)` from `on` to replace the frame. That works but is an undocumented-feeling seam for a video player; a frame-sink or runner window callback would be needed for a real app.
- **No native window pass on real hardware.** No display or physical GPU was available; macOS and Omarchy performance, HiDPI behavior, vsync and input method behavior are unverified. The macOS manifest links Homebrew FFmpeg through `ld_flags`, which assumes the library is installed there.
- **Only the screen was built.** Text input and IME, command palette, native menus, file dialogs, drag and drop, audio output, updater, packaging and signing were not exercised, though `pkg/ui` and `pkg/ui.desktop` expose APIs for many of them. The layout is fixed-size, the font is the system sans/mono rather than Geist, and there are no animations beyond the playback timer.
- **Blood is still pre-alpha.** v0.0.25, no compatibility before 1.0, and cryptography/TLS are explicitly unaudited. The Rust side would still own storage, networking, updates and media for the foreseeable future.

## Verdict

The seam is viable: a Blood UI can drive a real FFmpeg-backed frame, telemetry and timeline over a small C ABI, with good build speed and a small binary. The next proof would have to cover the real hardware pass (GPU upload at 1080p60, macOS and Omarchy), audio sync, text input/IME, native menus and file dialogs, and screenshot-level visual parity with GPUI. Nothing here changes the recommendation to keep the shipping desktop on GPUI now; this is a useful reference if Blood's UI kit becomes a serious candidate later.
