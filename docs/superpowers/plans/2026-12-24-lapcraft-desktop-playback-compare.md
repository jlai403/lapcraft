# LapCraft Desktop Playback and Compare Plan

**Status:** implemented in Rust, reference-machine acceptance pending
**Parent:** `docs/specs/2026-12-23-lapcraft-desktop-parity.md`
**Scope:** `PB-1` to `PB-6` and `CMP-1` to `CMP-3`

## Delivery

1. Headless playback engine in `desktop/crates/lapcraft-playback`.
2. Player replay playback, synthetic fallback, controls, ruler, HUD, steering, tyre heatmap and map.
3. Compare selection from Library and Player, shared alignment, dual decoders and compare screen.
4. Shared Android compare conformance fixture.
5. Packaged macOS and reference-machine acceptance.

## Implemented

- [x] Add `lapcraft-playback` with video and audio workers, latest-wins seeks, exact frame stepping, pause, speed `0.5/1/1.5/2`, loop bounds and clean shutdown.
- [x] Add speed-aware audio output timestamps and pitch-shifting resampling for non-1x playback.
- [x] Load saved replay clips in Player using `leadInMs` and span bounds, with synthetic playback for laps without a clip and error fallback.
- [x] Add keyboard and command-palette actions for play, frame step, 1 second step, start/end, speed, loop, brake points, header, ghost, ruler zoom and map reset.
- [x] Add video pane, labelled Lap and Clip readouts, zoomable event ruler, collapsible header, telemetry HUD over the video, steering wheel when recorded and tyre temperature coloring.
- [x] Add pedal-colored track map, fastest other lap dashed ghost, Follow, Ghost and Reset controls and vertical legend.
- [x] Port `TrackProgress.align` and reference cursor fallback to lap progress, with Android shared fixture `conformance/compare/alignment.json`.
- [x] Add compare mode in Library with Primary and reference scope filtering, Player `Compare with` entry, two video panes, aligned readouts, delta, primary and reference speed charts and two map dots.
- [x] Mute the reference video engine and keep it read-only.
- [x] Add Rust tests for playback clock, seeking, stepping, looping, speed, alignment, compare scope, compare decoders and UI state.

## Reference-machine acceptance

- [ ] M5 Pro: 1080p60 replay with audio plays from the bundled FFmpeg, scrub is latest-wins, frame stepping is exact and speed changes keep audio aligned.
- [ ] M5 Pro: no-replay synthetic playback, corrupt replay fallback and clip shorter than the lap behave as documented.
- [ ] M5 Pro: HUD, steering wheel, tyre heatmap, brake point jumps, ruler zoom and ghost map match Android behavior.
- [ ] M5 Pro: Library and Player compare entry, scope rejection messages, shared transport, fit of two decoders, delta and map dots match Android behavior.
- [ ] Update parity matrix proof and run the full macOS package workflow.
