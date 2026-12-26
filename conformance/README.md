# Conformance corpus

This directory holds language-neutral fixtures and expected results shared by
the Android JVM tests and the Rust tests under `desktop/`. Fixtures are data,
not copies of Android source.

`manifest.json` lists every fixture:

- `schema_version`: manifest format version, currently `1`.
- `fixtures`: array of fixture entries.
- `id`: stable fixture identifier used by tests to look up bytes.
- `area`: domain area for grouping, such as `protocol`.
- `path`: fixture file path relative to `conformance/`.
- `sha256`: lower-case hex SHA-256 of the fixture file bytes.

Fixtures are generated from the Android implementation or the repository
reference tools, not written by hand. The opt-in Android
`ConformanceWriteTest`, `SessionConformanceWriteTest`,
`ReplayConformanceWriteTest`, `CompareConformanceWriteTest`,
`EventTagsConformanceWriteTest`, `EventMatchingConformanceWriteTest`,
`EventFeedsConformanceWriteTest` and `ProfileConformanceWriteTest` write
`protocol/packet-a-basic.json`, `records/lap-record-v3.json`, `records/lap-record-v4.json`,
`telemetry/lap-telemetry-v2.json`, `archive/library-format2.zip`,
`replay/clip-rules.json`, `replay/hud-sync.json`, `compare/alignment.json`,
`events/tags.json`, `events/matching.json`, `events/groups.json`,
`events/feeds.json`, `profiles/rules.json` and `profiles/parsing.json` when
`LAPCRAFT_WRITE_CONFORMANCE` points at this directory. The archive fixture uses
a fixed export timestamp and fixed zip entry times so the bytes stay
deterministic.

The HUD corpus under `conformance/hud` and `conformance/hud1080` holds the
timer frames and atlas used by both clients. Android keeps its runtime atlas
copy checked against the shared atlas by test.

Both implementations verify the manifest and every recorded hash. When
shared behavior changes, update the generator and the shared fixture together
with the Android and Rust changes, then update the manifest hash from the
written file. A desktop-only workaround to avoid a conformance failure is not
allowed.

Fixtures must stay small, public-safe and deterministic. No private data,
real account identifiers, real email addresses, PSN IDs or tokens may enter
this directory.
