# LapCraft desktop parity matrix

**Status:** v0.1, binding coverage list; not implemented
**Date:** 2026-12-23
**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md`

Parity means every capability exposed by the current Android app has a
desktop path with the same observable result, vocabulary and data rules.
Android-only plumbing is listed under exclusions with its replacement. The
matrix is updated when either app gains a capability; an unlisted capability
blocks the first stable release.

Proof terms:

- **Conformance:** shared fixture under `conformance/`, checked by both
  Android and Rust tests.
- **Domain:** Rust unit or property tests at the pure layer.
- **Store:** filesystem tests for atomicity, recovery, malformed input and
  round trips.
- **Media:** real 1080p acceptance corpus and output inspection.
- **API:** fake API tests plus preview API integration where noted.
- **UI:** view/state tests, keyboard-only checks and reference-machine
  manual acceptance.
- **OS:** platform integration checks on the named machine.

## Capture

| ID | Android capability | Desktop requirement | Proof |
| --- | --- | --- | --- |
| CAP-1 | Bind UDP `0.0.0.0:33740`; send heartbeat `C` to PS5 port `33739` every 100 ms; accept A, B, `~`, C; filter by source; reject short datagrams; Salsa20 decrypt and magic check; packet fields and steering presence. | Same protocol, timing and diagnostics. Listener is owned by the running process. | Conformance, Domain, OS with a fake sender |
| CAP-2 | Show connection state, packet rate, accepted/raw/decode-error/foreign counts, last failure source and age, speed, gear, throttle, brake, RPM, lap count, flags, car code and last lap time. | Same information and warning semantics on Record; sessions are not connected when no packet arrived in the last 2 s. | Domain, UI |
| CAP-3 | Lap detection with line crossings, mid-lap starts, packet-id dedupe, plausible lap bounds and measured fallback for missing lap time. | Same state machine and inputs, including clock injection for deterministic tests. | Conformance, Domain |
| CAP-4 | Buffer up to 15 minutes, keep 3 s after a boundary, arm Capture this lap only after a start crossing, save at the next matching boundary, reject unobserved starts, cancel on disconnect. | Same rules. Buffer and save are off the UI thread. | Conformance, Domain, Store |
| CAP-5 | Save one standalone lap with samples, capture time, owner driver, tyre/TCS/brake balance defaults and auto event tag when enabled. No replay is attached. | Same lap record and files, followed by the optional post-capture edit action. | Store, Conformance, UI |
| CAP-6 | Capture survives app backgrounding through an Android foreground service. | Capture survives minimized, unfocused and closed-window macOS while the process runs. Linux capture runs while the process runs; closing the last window quits after a warning. No background daemon in v1. | OS, UI |
| CAP-7 | Connect/disconnect and capture actions are available in the notification and app. | Record has the same actions. macOS menu bar item shows state and offers Connect/Disconnect, Capture this lap/Cancel capture, Open LapCraft, Quit. | OS, UI |

## Replay import, sync and trim

| ID | Android capability | Desktop requirement | Proof |
| --- | --- | --- | --- |
| RS-1 | Import a video through the share sheet or Files picker, copy it to pending `source.mp4`, mark laps that already have a replay, allow replacement, reject unreadable input. Interrupted replacement keeps the old clip playable. | Native picker, drag and drop and open-with feed the same import flow. The PlayStation App launcher is omitted. Same pending marker, replacement and resume behavior. | Store, UI |
| RS-2 | Replay quality controls: presets, keyframe interval, codec, resolution, audio and live approximate size estimate; settings defaults and per-import override that is not saved. | Same controls with keyboard operation and live estimates. | Domain, UI |
| RS-3 | Auto-sync always runs on a new source. Probes keyframes across the lap window, calibrates the timer from up to six candidates, reads the 192-glyph atlas with exact band crop and normalization, votes, re-reads near the prediction and votes again. Falls back to exact frames when needed. | Same algorithm, atlas, resampling, probe order, votes and result. The 1080p corpus must match Android's chosen start within the same tolerance and agree on every reported probe. | Conformance, Media, Domain |
| RS-4 | Show scan progress, landed start and end stills, `N of M frames scanned successfully`, whole-clip strip, Review frames with timer crops and implied starts, retry, manual mode with frame ruler. Failed read leaves no start and disables save. No typed offset. | Same states, information and disabled states, operable by keyboard. | Domain, UI, Media |
| RS-5 | The lap window uses real tick span, not reported milliseconds. Trim starts at the keyframe needed for the selected start, preserves samples to the late end guard, stores `leadInMs`, derives the end from the span and validates before save. | Same clock math, real PTS/span, keyframe lead-in, B-frame-safe tail and derived finish. | Conformance, Media |
| RS-6 | Compact the trimmed clip with the selected profile; failure keeps the trimmed source. Save attaches atomically, deletes superseded source, resets offset, and deletes an old replay only after the new one is in place. | Same profile semantics and swapping. Background job exposes progress and cancel. | Media, Store, OS |
| RS-7 | Discard a pending clip; remove a saved replay while keeping telemetry and metadata; recover leftovers after interruption. | Same actions and cleanup. Old replay stays playable until replacement succeeds. | Store, UI |
| RS-8 | Developer tools can re-encode an attached clip at the same resolution, codec and bitrate with 0.1 s keyframes, swapping atomically and cleaning old files. | Same hidden developer access and re-encode behavior. | Media, Store, UI |

## Playback and comparison

| ID | Android capability | Desktop requirement | Proof |
| --- | --- | --- | --- |
| PB-1 | Primary player with labelled lap time, ruler, play/pause, previous/next brake point, plus/minus one frame, loop and speed 0.5/1/1.5/2. Exact seeks are latest-wins and wait for a rendered frame; no queued backlog. | Same mapping and controls with keyboard equivalents, in a footer pinned to the bottom of the window with round transport buttons, loop toggle, speed stepper and frame ruler. Dragging the ruler steps frames, zooms with Z and ticks the macOS trackpad haptic. The ruler supports brake/throttle/apex/exit markers. | Domain, Media, UI, OS |
| PB-2 | Charts and map follow the cursor; readouts and points interpolate between samples, gear snaps, video frame and cursor line agree. | Same sample interpolation and track progress mapping. | Conformance, UI |
| PB-3 | Synthetic lap clock plays charts, map, HUD and cursor when a lap has no replay. Frame steps are hidden. | Same synthetic behavior without needing a clip. | Domain, UI |
| PB-4 | Player overlays include optional telemetry HUD with the last 2 s of throttle/brake, collapsible header with track, driver, car, lap stats and ghost summary, speed/gear and throttle/brake charts, RPM bar, tyre heatmap and steering wheel only when steering was recorded. | Same content, visibility and missing-steering behavior, with combined Throttle / Brake traces before the Speed / Gear chart. | Domain, UI |
| PB-5 | Track map shows driven line, pedal-strength coloring, dashed grey ghost for the fastest lap on the same track, Follow (on by default; driver-perspective tilt zoomed to the next ~2 s), Ghost and Reset controls, and vertical legend. | Same map, ghost selection and controls, with the same driver-perspective tilt and speed-based zoom while Follow is on and a centered follow view in Compare. | Domain, UI |
| PB-6 | Replay plays with game audio; speed changes affect audio and clock together. | Audio follows the video clock, is muted cleanly when no audio track exists, and stays aligned through pause, seek, speed, loop and step. | Media, OS |
| CMP-1 | Compare is available for two laps on the same track and, when the primary is tagged, the same event. The first pick is Primary; later picks and filters apply that scope. The reference can be changed. | Same eligibility and selection, including from the player and library, keyboard-only. | Domain, Conformance, UI |
| CMP-2 | Primary owns the clock and cursor. Reference is matched by driven-path place alignment, falls back to lap-time progress when alignment is unavailable, seeks frame exactly and never plays audio. Charts, map dots, readouts and delta use the same aligned instant. | Same ported alignment and shared transport, with two exact decoders that keep pace and overlaid BRK, THR, SPD, RPM and GEAR charts. | Conformance, Media, Domain |
| CMP-3 | Reference is read-only and no unrelated playback state leaks into it. | Same. | Domain, UI |

## Library, identity and metadata

| ID | Android capability | Desktop requirement | Proof |
| --- | --- | --- | --- |
| LIB-1 | Flat lap feed with flag, driver, lap time, track, car, replay/community/status pills, date and data size; fastest marker per track based on the whole library; owner and profile entry in the header. | Same data and rules in a desktop list with keyboard focus and no card boxes. | Domain, Conformance, UI |
| LIB-2 | Group by event or track; current, no-event and lapsed groups; filters All/Daily/Time Trial/World Series, track and car; sorts newest, fastest and track; search. | Same grouping, ordering and persistence. | Domain, Conformance, UI |
| LIB-3 | Edit track, driver, event, tyre, TCS and brake balance, replay actions, data sizes and delete confirmation. Fetched laps are read-only. Edits commit without dismissing. | Same edit behavior and read-only rules, through a keyboard-complete sheet. | Domain, Store, UI |
| LIB-4 | Delete removes the lap directory including telemetry, replay and pending source. Removing a replay is separate from deleting the lap. | Same filesystem result with clear confirmation. | Store, UI |
| LIB-5 | Track identification uses length and bounding box gates, racing-line proximity and margin, reverse configurations, collision handling, ranked candidates, manual rename that always wins, and one backfill per signature version. | Same thresholds, ranking, backfill and manual override. | Conformance, Domain |
| LIB-6 | Car names resolve from the bundled car catalogue, falling back to `Car #<code>`. | Same catalogue data and fallback. Refresh procedure stays documented. | Conformance, Domain |
| LIB-7 | Driver profile book: owner default, PSN id, GT nickname, country, optional DR/SR; fetch once on request from GT GridStats using an optional user API key or public page fallback; manual entry; refresh missing or stale ratings; changing a driver never changes video or telemetry. | Same behavior. The API key is stored in the OS credential store and never exported. | Domain, API, Store |
| LIB-8 | Event tags are snapshots with ids, kinds, labels and windows. Auto-tagging uses the cached feeds and matching rules; manual tags remain available; Daily Race windows use the 07:00 UTC rollover; ISO week labels and regional schedule folders follow Android. | Same cache, refresh, match, repair, grouping and lapsed-event rules. | Conformance, Domain, API |
| LIB-9 | Tyre compound, TCS and brake balance are manual optional fields carried on the record, edit sheet and player/compare badges. | Same values, labels, defaults and unset state. | Domain, Store, UI |
| LIB-10 | Export a library archive of selected laps; import merges and skips existing ids, counts corrupt entries, rejects unsafe paths and clears missing clip references. Fetched laps are excluded from export. | Same archive format and behavior through a native save/open dialog or drag and drop. | Store, Conformance |
| LIB-11 | Export lap telemetry as CSV. | Same columns and values, using a native save dialog. | Conformance, UI |
| LIB-12 | Empty library, archive import, data volume, placeholder and error states. | Same states with desktop-appropriate copy and file-picker actions. | UI |

## Settings and app behavior

| ID | Android capability | Desktop requirement | Proof |
| --- | --- | --- | --- |
| SET-1 | Display and playback: units, telemetry HUD, default speed, chart window. Touch haptics is Android-only. | Same settings except haptics. The frame ruler gives macOS trackpad haptics without a setting. Every control is keyboard accessible and changes apply live where Android applies them live. | Domain, UI |
| SET-2 | PS5 IPv4 address is edited only in Settings; validation, clear action, and Record/sync guidance when unset. | Same, with capture menu bar guidance when unset. | Domain, UI, OS |
| SET-3 | Replay defaults for preset, keyframe interval, resolution, codec and audio. | Same defaults, captions and estimates, used by imports. | Domain, UI |
| SET-4 | Event tags toggle, refresh, last-fetched state and region-aware schedule cache. | Same network rules and refresh behavior. Network only on explicit actions or enabled scheduled refresh matching Android. | Domain, API |
| SET-5 | Driver profile settings, owner, GridStats key and refresh action. | Same; key goes to OS credential storage. | Domain, OS, API |
| SET-6 | Library archive export/import, developer tools unlock, internal analytics marker, version/build identity, manual update check, acknowledgements and data sources. | Same discoverable behavior; Android APK-specific text is replaced with desktop build and update information. | UI, API |
| SET-7 | Settings sync: while signed in and enabled, debounced merge of the allow-listed preference keys, adopting server values and excluding PS5 address, consent, internal flag, developer tools, GridStats key, current setup state and other Android-only keys. | Same allow list, exclusions, first-sync merge, dirty retry and toggle. Tests compare exact key sets with Android. | Conformance, Domain, API |
| SET-8 | Optional PostHog analytics and crash capture, off by default, with internal marker excluded from product reporting. | Same consent, project and exclusions with desktop events. No queued data before opt-in. | API, Domain |
| SET-9 | Update check with build-specific channel. | Preview checks and accepts only previews; stable checks and accepts only stable releases. Signed prompts, verified download, atomic install, relaunch. AUR is package-manager owned. | OS, Domain |
| SET-10 | No equivalent (desktop new). | macOS Hide from Dock setting, off by default, immediate activation-policy switch and persistence. Applies only on macOS. | OS |

## Community

| ID | Android capability | Desktop requirement | Proof |
| --- | --- | --- | --- |
| COM-1 | Sign in with email one-time code, retain session, sign out, use bearer token for account requests. | Same flow with desktop email entry and code fields, secure token storage, and clear message when secure storage is unavailable. No account required outside Community. | API, OS, UI |
| COM-2 | Account profile and PSN; account PSN becomes the default driver on sign-in; local driver is kept on sign-out; existing laps keep their stored PSN. | Same rules and offline handling. | Domain, API, UI |
| COM-3 | Community scope uses Library grouping, filters, sorts and row details. Browse is search-first by track, car or driver, filters kind, sorts fastest or newest, paginates with Load more and retries errors. | Same result ordering, search, grouping, pagination, keyboard navigation and state. | API, Domain, UI |
| COM-4 | Publishing is an explicit two-step metadata and telemetry operation; retry is idempotent; listed laps require track id, assigned driver and passing validation; auto-publish is opt-in, owner-only and never for fetched laps. | Same gates, confirmations, retry and ownership rules. | Domain, API, Conformance |
| COM-5 | Upload a published lap's own replay after publish in 8 MiB parts with resume/retry. A failure leaves the lap published without a clip and exposes Upload replay. | Same chunking, progress, cancellation, retry and published-without-clip state. | API, Store, UI |
| COM-6 | Yours lists published laps, offers Upload replay and Unpublish. Unpublish deletes the server lap and retires its id; local removal is a separate action. | Same distinction and confirmations. | API, Store, UI |
| COM-7 | Fetch stores a read-only library lap with telemetry; Video is locked until Download replay completes. Local remove is allowed; fetched laps are excluded from export and cannot publish. | Same read-only projection, replay download with progress/cancel, and local remove. | API, Store, UI |
| COM-8 | Account session expiry, signed-out, suspended and unavailable-server states show clear errors without losing local laps; no background community polling. | Same. No request before sign-in or user action. | API, Domain, UI |
| COM-9 | Community lap links resolve to account-gated content in the web app. | Open the same account-gated web links in the browser when an Android-supported community link is followed. No anonymous API fetch. | Domain, OS |
| COM-10 | Published state is account-scoped: `PublishedRef` carries the account id and lap schema v4 stores it. Sign-in, sign-out and account switches keep the device-local library. Only the owning account gets Published, Unpublish and Upload replay; another account gets Published by another account and Edit only. Yours loads every `GET /v1/me/laps` page, binds legacy refs only when their id is listed without clearing missing refs, and Download restores an owned lap as captured with its published ref and account id, idempotently. | Same records, actions, pagination, reconcile and restore behavior; delete copy warns that a published community copy stays until unpublished even when signed out. | Conformance, Domain, Store, API, UI |
| COM-11 | Background publish and replay upload jobs persist before network work, survive screen and app backgrounding, resume on app open, keep the account id and reserved server id, run serially, check publish and telemetry conflicts against server state, and upload replay parts with resume, retry, progress and cancel. Cancel affects only the job. | Same durable job file, startup resume, reserved id and account rules, conflict checks, serial worker owned by the running process across window close and screen changes, replay part resume and cancel, and no duplicate notices or analytics when a window reopens over retained terminal jobs. | API, Domain, Store, UI, OS |
| COM-12 | Auto-publish is local and off by default, prompted once after the first successful manual publish, queues only new owner captured laps with a track id and telemetry and replays saved for captured laps published by the active account, never existing laps or edits, and turning it off cancels automatic jobs only. | Same prompt and queue rules, settings sync exclusion, prompt flags written by the UI main thread, and automatic-job-only cancel. | Domain, Store, API, UI |

COM-10 to COM-12 have automated fixture, domain, store, API and UI test
coverage in `desktop/`. Their reference-machine acceptance remains open until
`desktop/acceptance/own-laps-publish.md` runs on the M5 Pro and Linux T2.

Report submission and the moderation queue are deferred in the current
Android app and therefore not in the desktop parity gate. Reports become a
required desktop feature when Android implements them. Deleting an account
is also absent from the current Android UI; it is added to parity when
exposed there. Admin tools are web-only.

## Desktop release behavior

| ID | Requirement | Proof |
| --- | --- | --- |
| DESK-1 | First run imports two sample laps, explains local-first use with an annotation tour through Library, a lap, Compare, Record, Community, Settings and the command palette, asks for the PS5 address only when needed, and never enables analytics or signs in on its own. | UI, Domain |
| DESK-2 | Keyboard-only operation from first run through every matrix row, including native dialogs, sheets, frame ruler, trim strip and community flows. | UI, Keyboard pass |
| DESK-3 | Command palette and shortcut help cover every command with a visible path, and shortcuts do not fire while typing. | Domain, UI |
| DESK-4 | Preview and stable install and update side by side without sharing app data, accounts, feed or library. | OS, Domain |
| DESK-5 | First-launch macOS approval and update verification instructions name the actual build identity and never tell users to disable Gatekeeper globally. | OS, docs review |
| DESK-6 | Windows builds compile in CI from M0. Windows has no support claim until packaged, reviewed and tested on hardware in its later milestone. | CI |
| DESK-7 | Builds carry license and data-source acknowledgements required by Android and the FFmpeg and crate dependencies. | Docs, packaging |

## Explicit exclusions

| Android item | Disposition |
| --- | --- |
| Share sheet and receiving `ACTION_SEND` | Replaced by native file picker, drag and drop and open-with. |
| PlayStation App launch option | Omitted; the Files source is available. |
| Foreground-service notification and Android notification permission | Replaced by running-process capture and the macOS menu bar item. Linux has no tray in v1. |
| Touch swipe gestures | Not applicable. The same actions are visible, keyboard-accessible controls; the frame ruler also emits a macOS trackpad haptic per frame step. |
| Android APK update manager and browser release page | Replaced by desktop self-update channels. |
| Android package signing, installer, Play Protect and store metadata | Not applicable to desktop packages. |
| Android share targets, `FileProvider` roots and scoped-storage plumbing | Replaced by desktop files, dialogs and portals. |
| Old Android `sessions/` layout migration | Not applicable to a new desktop install. Current archives and lap records are imported. |

## Gate rule

A row is complete only when its proof is present and its manual keyboard and
reference-machine check passed when applicable. Benchmark numbers and spike
outcomes live in the spec and ADRs. Any new Android feature that is not
listed here gets an id and proof before the next stable desktop release.
