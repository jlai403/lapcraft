# LapCraft desktop Real Preview 1 implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the placeholder desktop shell with a narrow, real LapCraft app: capture, store, browse, review and import laps with the Android visual language.

**Architecture:** Add `lapcraft-domain`, `lapcraft-formats`, `lapcraft-storage` and `lapcraft-app` behind the existing `lapcraft-ui` crate. Pure rules and formats port the Android implementation against shared `conformance/` fixtures. `lapcraft-ui` renders Library, Record, Settings and Player from real data and replaces the placeholder shell. Background threads own UDP capture, archive import and media work.

**Tech stack:** Rust 2024, GPUI 0.3.0, bundled FFmpeg libraries, SQLite-free atomic lap directories, Android `:core` conformance fixtures.

**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md`

**Parity matrix:** `docs/specs/2026-12-23-lapcraft-desktop-parity.md`

## Global constraints

- No Android app behavior changes; Android edits are limited to test fixtures and deterministic archive timestamps.
- Real acceptance clips stay ignored; public-safe fixtures only.
- No comments in new code. Match the repository coding preferences.
- The preview UI must work from the keyboard, keep background work off the foreground thread and persist user data atomically.

## Tasks

- [x] Task 1: Port GT7 protocol, lap detection, capture buffering, track identification and catalogs into `lapcraft-domain` and `lapcraft-formats` with shared conformance fixtures.
- [x] Task 2: Port lap records, telemetry codecs, CSV export, settings and atomic lap directories into `lapcraft-formats` and `lapcraft-storage`.
- [x] Task 3: Implement background UDP capture, lap saving, library sorting and player interpolation in `lapcraft-app`.
- [x] Task 4: Replace the placeholder shell with the Android theme, Geist fonts, Library, Record, Settings and Player views, command palette, overlays and keyboard shortcuts.
- [x] Task 5: Import Android library backups from the UI and prove Android archive compatibility with a generated fixture.
- [ ] Task 6: Build the unsigned preview DMG from CI and complete owner acceptance on the M5 Pro with real laps and a live PS5 session.

## Out of scope

Replay clip playback, replay import, HUD sync, trim, comparison, community, accounts, settings sync, updates, macOS menu bar and Dock policy, and Linux packaging.
