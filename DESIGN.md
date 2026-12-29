# Design

LapCraft uses a dark, high-contrast look with dense data rows, pill controls, and a persistent bottom tab bar. Sports score and fantasy apps set the pattern: dark surfaces, accent colors, and glanceable numbers. No brand is copied.

This document is the source of truth for visual tokens and recurring UI patterns. Change the tokens in `Theme.kt` first, then the screens.

## Principles

1. **Data first.** Lap times, speed, and state are the loudest things on screen.
2. **One accent per meaning.** Green is primary/active, blue is speed, amber is RPM and secondary data, red is error or brake.
3. **Dark only.** No light theme.
4. **Big targets, short labels.** Primary actions are 50 dp pills; secondary actions are 44 dp.
5. **Cards for panels, flat rows for the library.** Settings and detail cards use 20–22 dp rounded surfaces. The library uses full-width rows separated by hairlines.
6. **Calm motion.** Material defaults only. Library rows reflow instantly; animating item placement moved a row while the test clicked it.

## Color tokens

All tokens live in `ui/Theme.kt`. Screens must use `MaterialTheme.colorScheme.*`; do not hardcode hex values outside the theme and chart palette.

| Token | Hex | Use |
|---|---|---|
| `primary` | `#34D399` | active tab, primary buttons, best lap, live status, throttle |
| `onPrimary` | `#04130D` | text/icons on mint |
| `primaryContainer` | `#0B3B2C` | reserved for tonal fills |
| `secondary` | `#38BDF8` | speed values and speed trace, tires |
| `onSecondary` | `#04131C` | text/icons on cyan |
| `tertiary` | `#FBBF24` | RPM, gear, tertiary stat chips |
| `onTertiary` | `#241800` | text/icons on amber |
| `background` | `#0D1114` | app background |
| `surface` | `#12181C` | cards, bottom bar |
| `surfaceVariant` | `#1A2226` | chips, segmented tracks, back button, inputs |
| `onSurface` | `#F8FAFC` | primary text |
| `onSurfaceVariant` | `#94A3B8` | secondary text, icons, map line |
| `outline` | `#2B3540` | inactive dots, borders |
| `Hairline` | `#2C3944` | library row dividers |
| `RowPressed` | `#12191E` | pressed lap row |
| `outlineVariant` | `#1E262B` | dividers, chart axis |
| `error` | `#F43F5E` | errors, brake trace, destructive actions |
| `errorContainer` | `#3B0E1B` | warning banners |
| `onErrorContainer` | `#FFD7E0` | warning text |
| `GhostSlate` | `#94A3B8` | muted text (secondary text, icons, map line) |
| `AccentAmber` | `#FBBF24` | reference lap in comparison charts and map, gear trace |
| `CrispWhite` | `#F8FAFC` | car body, map marker dot, highlights |
| `TyreHard` | `#F8FAFC` | hard compound badge fill |
| `TyreMedium` | `#FBBF24` | medium compound badge fill |
| `TyreSoft` | `#F43F5E` | soft compound badge fill |
| `TyreIntermediate` | `#22C55E` | intermediate compound badge fill |
| `TyreWet` | `#3B82F6` | wet compound badge fill |
| `TyreDirt` | `#C08A5A` | dirt compound badge fill |
| `TyreSnow` | `#BAE6FD` | snow compound badge fill |
| `onBackground` | `#F4F7FA` | text over background |

System bars are transparent with light icons (`enableEdgeToEdge` + `SystemBarStyle.dark`).

### App icon and system chrome

The launcher icon is an illustrated mascot on an orange disc. It stays on the launcher: the palette does not adopt its orange, and no mark or wordmark appears inside the app.

- Adaptive icon: a full-bleed foreground over `#0D1114`, plus a vector monochrome layer (`drawable/ic_launcher_monochrome`) for Android 13 themed icons.
- Status bar: `drawable/ic_stat_lapcraft`, a 24 dp white trace, which the telemetry notification sets as its small icon.
- `Theme.LapCraft` paints the launch window and the splash background `#0D1114`. The API 31 splash uses `drawable-*/splash_icon.webp`, generated at 288 dp by `tools/generate-splash-icon.py` from `docs/branding/launcher-icon-master.jpg`.

## Typography

Two bundled OFL families, both from [Geist](https://github.com/vercel/geist-font) v1.9.2:

| Family | Weights | Use |
|---|---|---|
| **Geist Sans** | Regular, Medium, SemiBold, Bold, Black | all interface text: titles, body, labels, buttons, tabs |
| **Geist Mono** | Regular, Medium, SemiBold, Bold | numeric values only: lap times, speed, gear, RPM, packets/s, sync offsets |

Rules:

- UI copy is Geist Sans. Never set body paragraphs in mono.
- Standalone numbers use `NumericText` (Components.kt), which applies `GeistMonoFamily`.
- Mono values are fixed-width, so digits do not shift as speed, RPM, or the cursor changes.
- Font files live in `res/font/`; the license is `licenses/Geist-OFL.txt`.

| Style | Family | Size | Weight | Use |
|---|---|---:|---|---|
| `displaySmall` | Sans | 34 sp | Black, -0.6 tracking | lap time hero on a library card, set in mono by `NumericText` |
| `headlineMedium` | Sans | 25 sp | Black, -0.3 | screen titles, `ScreenHeader` |
| `titleLarge` | Sans | 20 sp | Bold | card titles, section numbers |
| `titleMedium` | Sans | 16 sp | SemiBold | row titles, supporting emphasis |
| `bodyLarge` | Sans | 16 sp | Normal | long copy |
| `bodyMedium` | Sans | 14 sp | Normal | standard copy, dates |
| `bodySmall` | Sans | 12 sp | Normal | metadata, subtitles, hints |
| `labelLarge` | Sans | 14 sp | SemiBold | buttons, tabs |
| `labelMedium` | Sans | 12 sp | SemiBold, 0.4 tracking | uppercase section labels, chips |
| `labelSmall` | Sans | 11 sp | Medium, 0.5 tracking | compact labels, legends, ruler ticks |
| `NumericText` | Mono | inherits | inherits | lap times, stat values, cursor, telemetry row |

Line heights are set in `Theme.kt` to Geist metrics (for example 25/30 for `headlineMedium`, 20/26 for `titleLarge`). Adjust type sizes and line heights together.

Rules:

- Screen titles are `headlineMedium`, one line, ellipsized.
- Numeric emphasis uses `titleLarge` or `titleMedium` plus an accent color.
- Section labels are uppercase `labelMedium` in `onSurfaceVariant`; helper `SectionLabel` does this.
- Body copy is sentence case. No exclamation marks.

## Shape and spacing

| Token | Radius | Use |
|---|---:|---|
| `extraSmall` | 8 dp | small inline blocks |
| `small` | 12 dp | inputs, toggle rows |
| `medium` | 16 dp | chips, stat blocks |
| `large` | 22 dp | cards, video frame |
| `extraLarge` | 28 dp | reserved |

Layout:

- Screen padding: **20 dp horizontal, 8 dp vertical**.
- Section gap: **14 dp** (Library, Record, Settings); **12 dp** inside the player.
- Card padding: **16 dp**; library lap rows use **14 dp vertical and 20 dp horizontal**, with no card surface.
- Row gap: **8–10 dp**; chip padding **14 × 12 dp**.
- Primary pill: **50 dp** tall, 24 dp horizontal padding, `CircleShape`.
- Secondary/ghost pill: **44 dp** tall, 18 dp horizontal padding.
- Back button: **40 dp** circle on `surfaceVariant`.

Containers:

- Root is `Surface(background)` → `windowInsetsPadding(WindowInsets.safeDrawing)` → `Column`.
- Top-level screens get the bottom tab bar; detail screens do not.
- The tab bar uses `NavigationBar` with zero window insets, because the root already handles safe areas. Never add per-screen status-bar padding.
- Lists use `LazyColumn` with 14 dp gaps (Library) or 10 dp (laps).

## Components

Defined in `ui/Components.kt` unless noted.

| Component | Contract |
|---|---|
| `ScreenHeader` | optional 40 dp back button, one-line title, optional subtitle, trailing action row |
| `PrimaryPill` | one main action per screen; green fill, dark text, 50 dp |
| `GhostPill` | secondary actions; outlined, 44 dp; optional leading icon; pass `contentColor = error` for destructive |
| `StatChip` | compact metric block: accent value over muted label, 16 dp radius |
| `SegmentedChoice` | equal-width pill segments inside a `CircleShape` track; selected segment is green |
| `SectionCard` | 22 dp surface card with 16 dp padding, an optional uppercase title, and an optional trailing action |
| `SectionLabel` | uppercase muted label for groups inside a card |
| `SettingRow` | settings row: label, one-line supporting text, value and trailing control right, whole row tappable, 44 dp min |
| `SettingToggleRow` | settings toggle row: `toggleable` with `Role.Switch`, display-only `Switch`, one semantic node |
| `EditRow` | form row: uppercase label, a one-line ellipsised value, and actions flush to the right edge; every field in the edit sheet uses it |
| `StatusDot` | 10 dp circle: green when live, outline when idle |
| `FrameRuler` | 64 dp surface strip with a fixed green needle; frame ticks, half-second labels, and horizontal drag at 6 dp per frame. A tap does nothing; a drag past the touch slop steps frames from the playhead it started on. The strip follows the finger, so drag right to rewind and left to move forward. The drag reports total frames from the playhead it started on; the ruler and time readout jump to the requested frame at once while seeks are coalesced to one in flight, and one haptic tick fires per step unless disabled |
| `TrimStrip` | 36 dp surface strip on the sync screen; the whole clip as ticks, with the interval chosen from the clip length so ticks never crowd. An accent bar marks the selected lap, the start marker is a 2 dp accent tick snapped to a real frame, and the derived out marker is muted and not draggable. A tap or a drag sets the start; the strip is dimmed until a start exists |
| `FramePair` | two full-width 16:9 stills stacked on the sync screen under `START` and `END`, each with its clip time in mono; decoded behind a 70 ms debounce, with `No start` / `…` placeholders |
| `ProbeGrid` | three columns of probe thumbnails while auto-sync reads, each captioned with its HUD read and clip time, filling in as the reader decodes; tapping one opens the frame pager at that probe |
| `ProbeViewer` | full-screen pager over all probes: a 720p still decoded on demand, the magnified timer crop the reader scored, `HUD` read, clip time, implied start, score and margin; `n of N` counter and Close, with `‹`/`›` arrows over the frame edges that dim at the ends |
| `LapCard` | the library's `LapRow` inside swipe actions and a menu: tap opens, swipe edits or deletes, long press offers publish, unpublish, edit and delete |
| `LapRow` (LapRow.kt) | shared three-line row: 24 dp flag column, driver, right-aligned mono time, `track · car`, status pills and date |
| Swipe actions | full-height action background under the card, Gmail-style; horizontal drag clamped to 60% of the card width; Edit pinned left on a right swipe, Delete pinned right on a left swipe; below the 35% threshold the card springs back to zero, and it always returns to the default state; never dismisses the card |
| `PullToRefreshBox` | library list gesture; the spinner follows the refresh state |
| `DriverPickerRow` | flag, nickname, PSN with `DR/SR · updated` when cached, Change menu; pass `onOpenLink` to add GT GridStats, `onRemoveProfile` for a per-driver `×` |
| `EditLapSheet` | modal bottom sheet for track, event, driver, replay and data, built from `EditRow`; edits commit immediately and the footer is `Done` |
| `TyreBadge` | filled circle carrying a two-letter GT7 compound code, coloured by hardness tier (hard white, medium yellow, soft red, intermediate green, wet blue, dirt tan, snow ice) with a content description; hidden when the lap is untagged |
| `SetupRow` / `SetupPickerDialog` | one-line label, value, and `Set` / `Change` pill for traction control and brake balance; the picker lists the allowed levels with `Current` and `Clear` |
| `ReplaySourcePill` | one pill that opens Files or the PlayStation App |
| `Replay source menu` | pill with a trailing chevron; dropdown rows for Files and PlayStation App, each with a one-line subtitle |
| `AppBottomBar` (App.kt) | Library / Community / Record / Settings tabs, green indicator, no elevation |

Dialogs use Material 3 `AlertDialog`. Destructive confirmation labels are red; cancel stays neutral.

## Screens

### Library

- Header: `Library` with subtitle `N laps · M tracks · Best M:SS.mmm`, hidden when the library is empty or previewing. The owner chip (`🇬🇧 Nickname ▾`) opens GT GridStats and Edit profile. A profile is optional; without one the chip reads `Add GT profile`.
- Toolbar: an equal-width kind tab row (`All · Daily · Time Trial · World Series`). The tab font shrinks from 14 to 11 sp until the longest label fits, then falls back to a scrollable row at large font scales. Selecting a tab sets `EventFilter.Kind`; All resets it. Next come `All tracks ▾` and `All cars ▾`, each with a funnel icon, inside a horizontally scrolling row, then a 44 dp circular sort button (sort glyph, current order in its accessibility label) and `Clear` while a filter is active, both outside that scroll, so a long car name can never push either off screen. There is no event pill: kind is in the tabs and a single event is in the feed's group headers. A pinned
view button (tune glyph, `library-view`) opens a menu with `Group by` (Event/Track) and `Sort by`
(Newest/Fastest/Track/Event); `Track` sort is hidden in track mode. Grouping defaults to Event and is
persisted. In track mode the feed has no past-events fold and each row shows its event label. The icons are Material Symbols paths vendored in `ui/FilterIcons.kt`. The toolbar hides when the library is empty or previewing. An empty kind tab points at Settings when event tags are off; otherwise it suggests tagging laps in Edit lap. Both offer `Show all laps`.
- Pull to refresh replaces the refresh button. The spinner follows the gesture and the manual reload only, not the automatic reload after an edit.
- Event sections: the feed is grouped by event tag. Each current event opens with a header. It shows the event label (`Daily Race A · W47`, `Time Trial · Suzuka`, `World Series · R3`), then `series · Nov 16 – Nov 23 · Gr.4 · Suzuka · 2 laps · Best 1:23.456`. The header is not interactive for current events; the laps follow. Laps with no tag captured this week collect under a `No event` header.
- Past events: lapsed events (and laps captured before the current ISO week, including untagged ones) collapse into one `Past events · N laps · M events` row below the current sections, where M counts only real events. Tapping expands it into each lapsed event's header and laps; tapping again collapses it. Everything else starts expanded.
- Row (`ui/LapRow.kt`, shared with the community tab): three lines, no surface box or radius. Line 1 carries a fixed 24 dp flag column, the driver name, and the 34 sp mono lap time in a right-hand column so times line up down the feed. Line 2 holds `track · car`, with a `Fastest` label or a `+0.412` delta on the right; in track grouping the track is dropped and the line starts with the event label. Line 3 holds status pills on the left and the short date on the right: `Published` in cyan with the groups glyph only when the lap's published reference matches the signed-in account, `Published by another account` in cyan for a lap published by a different account (with no Publish or Unpublish action), `Fetched` in slate with the download glyph and a 3 dp slate rail down the left edge of the row, `Replay` in mint with the clapperboard glyph when the lap has a replay, or `Sync pending` in amber with the same glyph. A private captured lap shows only `Replay`. Rating is not shown on the row. The whole row opens the lap.
- Rows are separated by a 1 dp full-bleed `Hairline` (#2C3944) divider; there is no divider after the last lap. Row backgrounds stay on `background`, so the feed is one flat surface.
- Fastest is computed per track across every lap, ignores the active filter, and only appears when the track has two or more laps. The other laps on that track show the delta.
- Every row shows the lap's driver: flag and nickname, the PSN when the profile is unknown, or `Driver not set` in muted text. The flag comes from the cached profile and falls back to the country stored on the lap, so a fetched lap keeps the flag it had in the feed.
- Swipe right opens Edit. Swipe left opens the delete confirmation, and the card springs back. Long press opens a menu with `Publish to community` for a lap that can be published, or `Unpublish` with a confirmation for a lap published by the signed-in account, then `Edit lap` and `Delete lap`; a lap published by another account shows `Published by another account` and has no Publish or Unpublish action. TalkBack custom actions offer the same.
- Edit sheet: every field is an `EditRow` with a label, a value, and one or more pills flush to the right edge, matching the driver picker. Track shows the name plus `Rename` (unknown laps open straight in the field), the event row is a text field with cached-event suggestions and a `Refresh events` pill when the cache is empty, the driver row is the shared picker without profile links (each saved friend carries a `×` to remove them), the replay row holds `Add a replay` / `Replace replay` / `Resume sync`, and a data row shows `N MB total` with the replay/pending/telemetry breakdown. The published state reads `Only on this device.`, `Published.`, or `Published by another account.` Edits commit as you make them; the footer is `Done`.
- Deleting a lap published by the signed-in account confirms that it stays in the community until you unpublish it (`It stays in the community until you unpublish it.`). Deleting a lap published by another account says `It stays in the community under the account that published it.` Local delete never unpublishes.
- Empty state: `No laps yet`, the Record instruction, and `Go to Record`. A filtered empty list adds `Clear filters`.
- Developer: Settings → Developer → `Developer tools` exposes maintenance actions such as `Re-encode clip` in the Edit lap sheet. `Preview empty library` renders the empty state over a banner with `Turn off` while the laps stay on disk. Preview builds only.

### Community

- Signed out: `Community` title, a groups glyph, one line `See laps other drivers have published, and share yours.`, and a `Sign in` pill that opens the same email/code dialog as the Account card. No feed, no search field.
- Signed in: a `Browse` / `Yours` segment sits under the title. `Browse` is search-first: a pill search field with a leading search glyph and a clear button when it has text, placeholder `Track, car, or driver`, debounced, matching track, car, driver PSN and event label. The library's kind tabs sit under it. A row under the tabs shows the result count on the left and a `Fastest` or `Newest` pill on the right; fastest by default.
- The feed groups rows by event in first-appearance order. Each header carries the event label and `N laps · Best M:SS.mmm`. Laps published by the signed-in account never appear.
- Rows use the shared `LapRow`: flag from the board row, driver PSN, `track · car`, the time with `Fastest` or a delta inside the group, the publish date, and `Replay` with the clapperboard glyph when the lap has a clip or `In library` once fetched. Tapping a row fetches the telemetry and opens the lap player; the time slot reads `Fetching…` while it fetches. A row already in the library opens without a fetch.
- Loading shows three skeleton rows. A failed load shows the message and `Retry`. An empty search shows `No laps match that search.` and `Clear search`. The first page loads on open and a `Load more` row fetches the next. Search, kind and sort reset the page.
- `Yours` is a server-backed list of the signed-in account's published laps, newest first, with the same row and `Published` pill. With a local copy it shows `Upload replay` when there is a local replay to upload and `Unpublish`. Without a local copy the row stays after a local delete and shows `Download`, which restores the lap as an owned captured lap and opens it. Removing a local copy is separate from unpublishing. It is the only place to manage published laps; there is no `Published · N` sheet, no `Copy id` and no fetch-by-id.

### Record

- Header: `Record`, subtitle `Connect to GT7, then capture laps.`
- The console address lives in Settings. The screen has two cards.
- `Stream` card: live dot, health line (`Streaming` / `Waiting for the first packet` / `Packets stopped` / `Packet rate is low`), a summary line (`59.8 packets/s · last packet 12 ms ago`), then three stat chips (packets/s, GT7 lap, km/h or mph from Settings), a `Tyres` row with the compound badge and its name, `Traction control` and `Brake balance` rows, and the `Connect` / `Disconnect` pill in the card header. With no saved address the pill reads `Set address` and opens Settings. `Disconnect` is disabled while a lap is capturing. While disconnected, one hint names the next step (`Connect to start listening.` or `GT7 sends telemetry only while a race or time trial is on screen.`).
- `Show details` reveals the car name (via `CarCatalog`, falling back to the code), the track state, pedals, accepted packets and decode errors, received datagrams with the foreign count, the laps captured plus GT7's own counter, the last five events, and `Copy diagnostics`. Packet ID, flags hex and the last decode failure appear only in the copied text, which also carries version, build number and commit.
- Warnings render in one `WarningBanner` above the cards: the service error, and packets arriving from another address. The foreign-address banner is visible without expanding details.
- `Capture` card: `Capture this lap` is disabled until the stream is connected and the start line has been observed; the helper line states the next action. `Cancel` appears while capturing. A saved lap shows `Lap saved` with the mono lap time and `Capture another lap` / `View lap`.

### Player

- Header: `Lap N · M:SS.mmm` with a chevron. Collapsed shows only the title; tapping expands track, driver flag/name, car, the tyre compound name, traction control and brake balance, lap stats (top/min/avg), and the vs-ghost comparison. A `Compare` pill opens a picker of other laps on the same track; it is disabled when there is nothing to compare. One overflow menu: `Share video`, `Share screenshot`, `Export CSV`, `Edit lap`.
- Video: 16:9, black, clipped to 22 dp; the stock Media3 controller is hidden. The lap player uses a `TextureView`-backed `PlayerView` so the telemetry HUD can draw over the video. A telemetry HUD overlays the top centre with the last 2 s of throttle/brake traces when enabled in Settings.
- Replay management lives in the `Edit lap` sheet: the lap time as the header, track, event, driver, add/replace replay, resume a pending sync, and the lap's data volume (replay + telemetry). The main screen keeps only `Add replay` when no clip exists. With Developer tools on, the sheet adds `Re-encode clip`, which rebuilds the clip with a 0.1 s keyframe interval for frame-exact scrubbing and deletes the old clip and its temporary files. The sheet stays open while the transcode runs, showing a spinner and `Re-encoding…`, then `Re-encoded with 0.1 s keyframes.` (or a failure line, with the clip unchanged).
- New imports are trimmed and then compacted with the Settings replay profile (default 1080p HEVC, ~5 Mbps, 0.1 s keyframes, stereo; ~35% larger than 0.5 s keyframes). If compaction fails the trimmed clip is kept and a `Compaction failed` toast appears.
- The sync screen has three states and no player. While auto-sync reads it shows a loader and a `ProbeGrid` of the frames being read, each with its clip time. When it lands it shows the stacked `FramePair` stills with their clip times under `START` / `END`, `N of M frames scanned successfully` with `Review frames`, the trim strip, a one-line compression summary that expands with `Change`, the `Set start frame manually` and `Retry auto-sync` pills, and a pinned `Discard` / `Save clip` row under a hairline. A failed read shows one warning line, leaves the start unset, and disables Save. The strip and the steps all move the lap start; the frame ruler appears only after `Set start frame manually` or a failed read, and the end follows the lap span.
- Without a clip there is no video pane. A fetched lap, or an own published lap whose local replay is missing, checks the server before showing a replay prompt. With a server replay it opens on a `Replay not downloaded` card above the telemetry, with `Download replay`; a finished download scrolls the screen to the top. Without a server replay, an own published lap shows the `No replay attached` card and source pill after the telemetry and track map, while a fetched lap shows `No replay on the server` with no action. A failed check offers `Retry` instead of Download. Another captured lap opens on the telemetry and track-map cards, then a `Replay` card with `No replay attached`, a one-sentence explanation, and the source pill. The footer stays. Play, ruler scrub, brake jumps, speed, and loop run off a synthetic lap clock that interpolates between 60 Hz samples. The `−1`/`+1` frame steps are hidden because there are no frames.
- Playback footer (sticky): a labelled `clock / end` readout in mono (e.g. `Lap 0:12.431 / 1:30.000`) with the Loop toggle and the `− / +` speed stepper on the right, the frame ruler, then one centred transport row: `−1` frame, skip to the previous brake point, play/pause, skip to the next brake point, `+1` frame. Frame steps repeat while held. The ruler is the only scrubber and shows a progress track, event dots, and pinch zoom. A tap does nothing; drags and the release seek the exact frame, with at most one seek in flight. The readout and telemetry follow the requested frame immediately. The sync screen has no playback footer.
- Content above the footer changes with the lap. With a clip it shows video, a telemetry card with trace toggles, and a track-map card. Without one it shows telemetry, the track map, then the `Replay` card. The rendered frame or the synthetic clock drives the charts and map, including while paused. The telemetry card's `Speed` / `Gear` row starts with the lap's tyre badge and `TCS n · BB +n` when set, so a tagged lap shows its setup without expanding the header.
- Speed changes last until you leave the lap screen; the default comes from Settings.

### Compare

- Landscape only. Entering the screen requests landscape; leaving restores the previous orientation. Portrait hides the content behind a `Rotate to landscape` prompt and pauses playback.
- Overflow menu: `Share video`, `Share screenshot`, `Export CSV`, `Publish to community` when the lap can be published, and `Edit lap`.
- Chrome: one 44 dp row with no title. The back button sits left, the `Video` / `Telemetry` tabs centre, and `Δ ±0.342 s` right (green ahead, red behind). The primary lap is the one opened or picked first.
- **Video tab:** two panes side by side, black, clipped to 18 dp, filling their 16:9 boxes (445 × 250 dp on a Pixel 10). The panes carry no text: GT7's own HUD is recorded into the frame, so the only overlay is the 2 s throttle/brake HUD at the top centre when `Telemetry HUD` is on, and the 30 dp readout strip sits underneath: `THR`/`BRK`/`RPM` mini bars, a 13 dp 2×2 tyre heatmap (corner letters in the content descriptions), and a 26 dp steering wheel. Each pane's accessibility label names the lap, its lap time, and the cursor time. A pane without a replay shows `No clip yet` and an `Add clip` pill.
- **Telemetry tab:** no readout strip. The track map sits in a fixed 320 dp pane (capped at 42 % of the width), clipped to its bounds, with lap 1's marker pinned to the pane centre (follow mode, pedal-coloured primary, solid slate reference, both cursors, horizontal legend); both driving lines are drawn at 1.5 dp. The map supports pinch zoom and two-finger pan (0.6×–8×) with a double-tap reset and opens at maximum zoom in follow mode. Five charts take the rest: each with the primary in cyan and the reference solid slate, a shared ±N s time axis centred on the cursor (clamped at the lap ends) and one cursor line. The `Speed`/`Gear` row sits above the charts, showing lap 1 / reference values plus a signed delta (speed delta mint when lap 1 is faster, red when slower; gear delta mint in a higher gear, red in a lower one, muted when equal). Each lap's tyre badge and `TCS n · BB +n` sit beside its own speed value, so the setup is never separated from the lap. All five charts are always visible (no scroll); the legend sits above them. The window is configurable in Settings (±2/±3/±5/±10 s, default ±5).
- Lap 1 owns the clock. Lap 2 is muted, never plays, and is seeked frame-exactly to the primary's **place on track** on every rendered frame.
- Place alignment: the reference's samples are projected onto lap 1's driven path, resampled every 2.5 m, searching only 10 m behind to 30 m ahead of the previous answer so a track that crosses itself cannot capture the wrong branch. The axis never runs backwards. Video seek, chart traces, map dots and `Δ` all read that one axis, so a corner is compared with the same corner even when the two lines differ; when the path cannot be built the screen falls back to percent of each lap's own distance.
- Footer: one 48 dp row with `−1 ⏮ ▶ ⏭ +1`, a compact frame ruler, a `1×` button that cycles the rate, and a loop icon. Switching tabs never pauses or seeks.

### Settings

- Header: `Settings`, subtitle `Account, display, capture, and data`.
- Cards in order: **Account**, **Display & playback**, **Capture**, **Replay compression**, **Library**, **Event tags**, **Privacy**, **Developer** (preview channel only), **About**.
- Every setting uses `SettingRow`: label left, at most one line of supporting text, value and trailing control flush right; the whole row is the 44 dp target. `SettingToggleRow` uses `toggleable` with `Role.Switch` and a display-only `Switch`, so a row is one semantic node. Toggle rows are fully clickable; the switch is display-only.
- Account card: `Account` row (the signed-in email, or `Not signed in`) opens a dialog with the email/code sign-in or `Sign out`; `PSN ID` row opens a dialog with the PSN field, `Save`, and `Remove`, and the saved value is the default driver for new laps. The cached profile shows the flag, nickname, `DR (B) · SR (S) · updated Nov 3` and a `Refresh` action. `Sync settings` appears when signed in. `Drivers and ratings` is a disclosure holding the saved drivers (each with `Rating` / `Refresh` / `Remove`), `Refresh profiles (N)`, and the optional GT GridStats API key.
- The account owns the PSN ID. Signing in adopts the account's PSN as the default driver; an account without one takes this device's PSN; editing it from the card saves locally first and pushes to the account. Signing out keeps the local driver, and existing laps keep the PSN they were saved with.
- Settings sync: when signed in and `Sync settings` is on (the default), `imperial_units`, `frame_ruler_haptics`, `telemetry_hud`, `default_playback_speed`, `chart_window_seconds`, the five replay defaults, `open_edit_after_capture`, `event_tags`, and `library_grouping` follow the account. The first sync adopts the account copy and pushes only local values that differ from the defaults; later syncs push keys changed since the last sync and adopt the rest. The PS5 address, usage sharing and the internal marker, developer tools, preview empty library, seed and track versions, the Community API address, the GridStats key, the current tyre/TCS/brake balance, and the toggle itself stay on this device.
- Display & playback: `Imperial units`, `Frame ruler haptics` (supporting text `Ticks as you drag the ruler.`), `Telemetry HUD`, plus `Default playback speed` (0.5×/1×/1.5×/2×) and `Chart window` (±2/±3/±5/±10 s) dropdown rows. Tapping the row opens its menu. Haptics and HUD are on by default.
- Capture: `PS5 address` row showing the saved address or `Not set`. Tapping opens a dialog with the IPv4 field and `Save IP` / `Cancel`; an invalid address keeps the dialog open with `Enter a valid IPv4 address`, and a valid save closes it and the row reads `Saved <ip>`. `Open lap details after capture` opens the lap's edit sheet when a lap is saved.
- Replay compression: `Preset` (Original / Balanced / Compact) plus an `Advanced` disclosure holding `Resolution` (1080p/720p), `Codec` (HEVC/H.264), `Keyframes` (Frame 0.1 s / Fast 0.5 s / Standard 1 s / Sparse 2 s), and `Audio` (Stereo 96 kbps / Mono 64 kbps / Remove). Defaults: Balanced, 1080p, HEVC, Frame, Stereo. Each control shows a caption describing its effect; a non-default choice is prefixed `Changed:` and uses the primary colour. These are defaults; the import screen can override them per lap.
- Library card: lap count and size, with `Export laps…` / `Import library…` and the transfer status.
- Event tags card: `Event tags` toggle, `Refresh events`, status and last-updated line. A manual refresh fills both feeds even while tags are off; the line shows the newest schedule or GridStats fetch, and the status counts only the feeds that wrote.
- Privacy card: `Share anonymous usage` and `Copy diagnostics`.
- Developer card (preview channel): `Developer tools` and `Preview empty library` toggles. When `Developer tools` is on, an `Updates` subsection shows the channel-aware status line (`Checks GitHub releases once a day.`, `You are on the latest build.`, `Version X (build N) is available.`) and one action: `Check for updates` or, when an update exists, `Open releases` (the browser, which owns the download and install). Failures use `error` color and name the next action. On `stable` builds there is no manual update entry; the automatic check and the launch dialog still run. Turning Developer tools off hides the update controls.
- About card: collapsed to `Version X · channel · sha`; tapping expands the build rows (version name, code, channel, CI build number, short commit SHA). A `Data sources` block is always visible: GT GridStats (driver profiles, DR/SR, Daily Races, Time Trials, car catalogue) and Gran Turismo 7 (World Series schedule), followed by the independence disclaimer.
- When an update is found, a launch dialog offers `Open releases` / `Later`; Settings remains the place to retry with Developer tools on.

## Charts and track map

`ui/TelemetryCharts.kt`.

- Throttle/brake: green and red on one 0–255 chart (top).
- Speed: blue trace with gear overlaid as an amber step trace, each scaled to its own peak (second).
- RPM is a value bar, not a chart.
- X axis: a ±5 s window around the cursor, centred and clamped at the lap ends, labelled `±5 s`; time and progress interpolate between samples. Laps with no track positions still plot by lap time.
- A reference lap (when present) overlays the same traces as solid lines; maxima cover both laps.
- Compare charts (`CompareCharts`) use one chart per metric (`BRK`, `THR`, `SPD`, `RPM`, `GEAR`): primary solid cyan (`AccentCyan`), reference solid amber (`AccentAmber`), shared cursor.
- Axis: 1 px `outlineVariant`; cursor: 3 px `onSurface`.
- Trace stroke: 2 px. Chart heights: 52 dp.
- Map: coloured 1.5 px segments by pedal state, intensity lerped from muted grey to mint (throttle) or red (brake) by pedal strength; 12 px crisp-white dot at the cursor, 200 dp tall. A dashed grey ghost lap overlays the fastest lap on the same track; compare replaces it with a solid amber (`AccentAmber`) reference line drawn at 1.5 px and an open ring at its cursor.
- Turn markers: the ruler marks brake, throttle, apex, and exit events. The map colours segments by pedal strength but draws no turn-in dots.
- Map chips: `Follow` is on by default and centres on the car, puts the heading up, anchors the car near the bottom, squashes the vertical axis 0.35× for a driver's-perspective tilt, and zooms to the next ~2 s; `Ghost` toggles the reference lap; `Reset` returns to fit-all. The legend is a vertical list of brake, throttle, and ghost under the title, above the map.
- Downsample traces to roughly one point per horizontal pixel; map to about 400 points.
- Readout: three 44 dp bar rows (THR green, BRK red, RPM amber) with labels above and values right, no speed/gear text and no per-bar sparklines; the 2×2 tire heatmap (32 dp tiles, blue cold → green optimal → red hot) sits to the right, vertically centered, with a 40 dp F1 steering wheel under it that turns with the recorded wheel angle (laps recorded before steering was parsed show no wheel). Labels use `labelSmall`; values use Geist Mono.
- Values and the map dot interpolate between the two samples that bracket the cursor time, including tyre temperatures and fuel; gear snaps to the nearest sample. The cursor line stays on the video frame.

## Telemetry notification

The phone records no video and no audio. The foreground telemetry service is the only persistent surface outside the app.

- The notification summary is `GT7 stream · ready`, `GT7 stream · waiting`, `GT7 stream · capturing lap`, or `GT7 stream · saved 1:30.000`. It has a `Disconnect` action.
- Expanding it shows `Streaming` or `Waiting for GT7 telemetry`, packets/s, decode errors, the last decode failure, the age of the last packet, packet ID, car code, flags, lap count, last lap, and the last event.
- The channel is `IMPORTANCE_LOW`. Updates are silent and use `setOnlyAlertOnce`, so the notification appears in the shade without a heads-up.
- The Record tab shows the same state in its cards. One warning banner carries service errors and packets from another host.

## Copy and tone

- Terse, factual, sentence case: `Capture this lap`, `Sync pending`, `No replay attached`, `Driver not set`.
- Avoid jargon the driver does not need; say `packets/s` and `lap`, not decoder internals.
- Errors name the next action, as in `Could not open UDP 33740. Another app may be using it.`

## Accessibility

- Minimum touch targets: 44 dp for ghost pills, 50 dp for primary, 40 dp for the icon-only back button.
- Every icon-only control needs a `contentDescription` such as `Back`.
- Do not rely on color alone: pair accents with labels or numbers.
- Keep text contrast at or above Material 3 defaults; muted text is for metadata only.
- The app is edge-to-edge; all content must stay inside `safeDrawing`.

## Implementation rules

- Tokens: add colors, type, and shapes in `Theme.kt`; screens consume `MaterialTheme`.
- Reuse `Components.kt` before creating a one-off card or button.
- New top-level destination: add a tab in `App.kt` and a `Screen` case; new detail screen: no tab, include a back action.
- The code is the source of truth for strings. Compose tests match exact text, so change the string and its test together. Examples of asserted copy: `Library`, `No laps yet`, `Go to Record`, `Fastest lap`, `Driver not set`, `Edit lap`, `Share video`, `Export CSV`, `Speed`, `Track map`, `Rotate to landscape`, `Newer clip waiting to be synced.`
- Compose UI tests run on the JVM via Robolectric (`:app:testDebugUnitTest`), so visual changes should keep semantics stable.

## File map

| File | Purpose |
|---|---|
| `ui/Theme.kt` | color, type, shape tokens |
| `ui/Components.kt` | shared header, pills, chips, cards, segmented control |
| `ui/VectorIcons.kt` / `ui/TransportIcons.kt` / `ui/FilterIcons.kt` | vendored Material Symbols paths: transport controls, funnel and sort |
| `ui/App.kt` | tab state, safe-area root, bottom navigation |
| `ui/LibraryScreen.kt` | flat lap feed, compare mode, filters |
| `ui/CommunityScreen.kt` | community tab: Browse search feed, Yours management list, fetch on tap |
| `ui/AccountDialog.kt` | shared email-code sign-in and sign-out dialog |
| `ui/RecordScreen.kt` | telemetry + capture arm |
| `ui/LapPlayerScreen.kt` | video, sync, charts, map |
| `ui/LapCompareScreen.kt` | landscape two-lap comparison, track-progress sync |
| `ui/ImportPickScreen.kt` / `ImportSyncScreen.kt` | clip attach and sync |
| `ui/SettingsScreen.kt` | display, console, replay, driver, library, event, developer, and about settings |
| `ui/TelemetryCharts.kt` | traces and track map |
| `ui/EditLapSheet.kt` / `LapCard.kt` | lap editing and row presentation |
| `ui/ReplayCompressionControls.kt` / `ui/CompareReadout.kt` | shared replay quality controls and the compare readout |
| `ui/DriverPickerRow.kt` / `AddDriverDialog.kt` / `DriverProfileSection.kt` | driver picker, add-driver dialog, Settings `AccountSection` |
| `res/font/` | bundled Geist Sans and Geist Mono TTF files |
| `licenses/Geist-OFL.txt` | Geist OFL-1.1 license |
| `share/LibraryTransfer.kt` | library archive export and import through SAF |
| `MainActivity.kt` | edge-to-edge system bars, permissions, service wiring |

## Not in v0.2

- Light theme or dynamic color.
- Custom icon set beyond Material Icons Core.
- Motion/transition choreography.
- Tablet-specific layouts.
