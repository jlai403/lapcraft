# LapCraft Desktop Library Completion Plan

**Status:** implemented in Rust, reference-machine acceptance pending
**Parent:** `docs/specs/2026-12-23-lapcraft-desktop-parity.md`
**Scope:** `LIB-3`, `LIB-5`, `LIB-6`, `LIB-9`, `LIB-12`, `LIB-10`, `LIB-11`, `RS-8`

## Implemented

- [x] Add atomic `LapStore::update_metadata` and `set_event`; fetched laps reject metadata edits.
- [x] Add keyboard-complete Edit lap overlay: track, driver PSN, event label, event kind, tyre, TCS and brake balance commit without closing.
- [x] Add edit overlay replay actions, data sizes, CSV export and delete confirmation entry.
- [x] Add `conformance` compatible archive export in `lapcraft-storage`, excluding fetched and missing laps, with stored media entries and deterministic manifest fields.
- [x] Add Export laps overlay with all-local default selection, keyboard move, toggle, select all and clear, native save dialog and background archive write.
- [x] Add CSV telemetry export through a native save dialog from the edit overlay and Player/Library commands.
- [x] Add developer unlock by tapping Version 7 times, persisted developer setting and Developer settings panel.
- [x] Add developer re-encode job with source resolution, codec, bitrate estimate, 0.1 s keyframes, progress, failure handling and atomic clip replacement.
- [x] Add bundled car catalogue resolution and one-time track/car metadata backfill for blank imported lap fields.
- [x] Add Library Edit and Export buttons, fetched badge, shortcut help and palette commands.
- [x] Add tests for metadata persistence and read-only guards, archive export and round trip, CSV export dialog, export overlay selection, developer unlock and re-encode.

## Reference-machine acceptance

- [ ] M5 Pro: edit and save every metadata field, including clearing driver and event fields, and confirm Player/Library refresh.
- [ ] M5 Pro: export selected laps to a zip, import it into Android, and confirm ids, metadata, telemetry and clips.
- [ ] M5 Pro: export CSV and open it in a spreadsheet.
- [ ] M5 Pro: unlock developer tools, re-encode a 1080p60 clip and confirm frame seeking and playback.
