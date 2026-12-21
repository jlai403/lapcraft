# Demo video kit

Builds a 26 second showcase of LapCraft from scripted takes. The app itself is not modified.

The four pillars are capture, replay, analyze, and compare. See `shotlist.md` for the shot card of each beat. The captions in `captions.srt` are the source of truth. `conform.sh` slices them per beat into an SRT and a styled ASS, then burns the ASS into the master. The ASS pins canvas coordinates, Geist, and the left gutter. The same SRT can be uploaded as YouTube captions.

## Requirements

The repo pins scrcpy and ffmpeg in `mise.toml`. Run `mise install` on the machine that will build the master. adb comes from the OS package, since the mise Android SDK plugin installs `sdkmanager` but not `platform-tools`.

```sh
# macOS
brew install android-platform-tools
# Debian or Ubuntu
sudo apt install android-tools-adb
# Arch
sudo pacman -S android-tools
```

Python 3 is the only other requirement. The helper uses the standard library.

Run `mise run demo:setup` after `mise install`. The ubi backend installs the scrcpy binary but not `scrcpy-server`, which scrcpy pushes to the phone at the start of every take. The task downloads the matching server file.

A phone with adb access is needed for the takes. `capture.sh` runs scrcpy with `--no-window` and sets `SDL_VIDEODRIVER=dummy`, so the recording machine needs no display. Preflight wakes the phone, dismisses a swipe-only keyguard, and launches Lapcraft if it is not already in front. A PIN or biometric lock still has to be dismissed beforehand. The console connection must be made on the Record screen before the run; launching the app does not restore it. `capture.sh` also exports `ADB` so a mise-installed scrcpy can find the system adb.

For wireless adb, `adb mdns services` prints the current serial, such as `adb-55231FDCR008EW-AAt5uJ._adb-tls-connect._tcp`. That name stays stable across port changes, so it is a good value for `--serial`.

The development container reaches the phone over wireless adb, so takes and stills run here. When exactly one phone answers `adb mdns services`, `capture.sh` takes that serial on its own. Both scripts have a `--dry-run` mode that prints every command without touching a device. Run the scripts through `mise exec --` unless your shell has `mise activate`, because they call `adb` and `scrcpy` from `PATH`.

For a TCP/IP connection, enable Wireless debugging in Developer options, then pair and connect from the recording machine:

```sh
adb pair <phone-ip>:<pair-port>
adb connect <phone-ip>:5555
adb devices
```

On Android 10 or older, run `adb tcpip 5555` over USB first, then `adb connect`. Pass the connected address with `--serial`, for example `mise exec -- ./tools/demo/capture.sh --beat 01 --serial 192.168.1.50:5555`. Use it whenever more than one device appears in `adb devices`, so scrcpy and the UI helper target the same phone.

The two Suzuka laps tagged W47 must already be in the app, and both must have a replay clip. The primary is `1:36.131` and the reference is `1:34.208`, both from Daily Race C W47.

Beat 01 needs a live stream: the script waits for the `Streaming` label on the Record screen and stops with an error when GT7 is not sending packets. Start a race or time trial on the PS5 first, or record only the playback beats with `--beat '02 04'`.

The last live capture take is archived at `tools/demo/legacy/capture-01.mp4`, cropped from the device panel of the earlier master. `conform.sh` uses it whenever `beats/01.mkv` is missing, so a fresh clone can rebuild both cuts without a console. A new take replaces it once `capture.sh --beat 01` succeeds.

## Record the beats

```sh
mise install
mise run demo:setup
mise exec -- adb devices
mise exec -- ./tools/demo/capture.sh --beat all --dry-run
mise exec -- ./tools/demo/capture.sh --beat all
```

`--dry-run` prints the UI lookups and gestures instead of running them. `--touches on|off` overrides the default, which is on for beat 04 and off for the rest. `--lap` and `--reference` select laps by their exact on-screen times. The defaults are `1:36.131` for the primary and `1:34.208` for the reference. Change them if those laps are replaced.

Taps are found through `uiautomator dump`, matching either UI text or a content description such as `Frame ruler` and `Next brake point`. Coordinates are read from the node bounds, so one script works on a phone and on an emulator at any density. The dump is read from the device's tty in one round trip and rejected when uiautomator prints an error, because a stale or partial tree is what makes a scripted tap look like it missed.

Playback is confirmed by the picture changing, not by the play/pause label: two screenshots are hashed 0.6 s apart, and Play is tapped again only when they match. Tapping on the label alone led to double taps that paused the replay a moment after it started.

Every take is checked by `take_health`, which rejects a take whose frame timestamps have a gap larger than 1.5 s, then retries up to three times. A take that passes still needs a manual watch before publishing.

The compare screen is landscape only, so beat 04 pins the display with `user_rotation 1` before opening the reference and restores portrait afterwards. On a portrait-locked display the app is letterboxed into a scaled window and every landscape tap lands somewhere else. The Telemetry tab is also visited once before recording, since a cold switch takes about two seconds to lay out the map and the charts.

There is no manual picker step. Both laps already have clips. Beat 01 sits on the Record screen with a live stream. Beat 02 plays the primary lap at 2x from the start line for four seconds, pauses, then steps back through the corner with the ruler. Beat 04 picks the reference, jumps to the first brake point, plays for four seconds and switches to the Telemetry tab.

Record two or three takes per beat. Injected input has about 100 to 300 ms of jitter per command, so the pause and the tab switch land a few frames off between runs. Keep the take where the rewind and the switch read clearly.

Each take is saved to `tools/demo/beats/<beat>.mkv`. `conform.sh` trims the leading second of scrcpy start-up.

## Driving the phone

The chat client runs on the same phone, so a reply moves focus off the app. Two habits follow.

- Check focus before paying for a UI look. `python3 demo.py focus` prints the package holding input focus in about 0.25 s; a `uiautomator dump` costs about 2.4 s. The dump is one round trip through `exec-out uiautomator dump /dev/tty`, so it cannot leave a stale tree for the next tap.
- Never tap a point that a fresh dump did not produce. `demo.py tap-xy X Y --expect "text"` refuses to tap unless that text is on screen, and the beats call `require_screen` before a group of `tap_xy` taps.

A backgrounded share cannot be raised with `am start` of the PlayStation App launcher; that shows its home screen. Use the recents card: `KEYCODE_APP_SWITCH`, then the card labelled `PS App`. `wait_for_share` does that at most every 30 s and logs the package that had focus.

## Build the master

```sh
mise exec -- ./tools/demo/conform.sh --layout wide --dry-run
mise exec -- ./tools/demo/conform.sh --layout wide
mise exec -- ./tools/demo/conform.sh --layout tall
mise exec -- ./tools/demo/conform.sh --layout wide --music tools/demo/music.wav
```

`--layout wide` writes `master.mp4` at 1920 by 1080 for YouTube and the website. `--layout tall` writes `master-vertical.mp4` at 1080 by 1920 for the Play Store. Each beat is fitted to a dark blurred backdrop with a phone shadow, hairline border, and a mint progress bar along the bottom. Portrait beats use a device about 1000 px tall in the wide layout and 1400 px in the tall one, with Geist Medium captions in the side gutter on wide and under the device on tall. Beat 04 uses a landscape stage with its caption underneath the device. Chapter labels are Geist Mono in the top-left. There is no end card; the master ends on the compare shot.

The compare segment is trimmed automatically: `conform.sh` finds the frame where beat 04 switches to the Telemetry tab and starts four seconds earlier, so the cut always shows four seconds of replay and five of telemetry. Beat 02 and its analysis share one take, cut at `TURN1_TRIM`.

The audio track is silent unless `--music` is given. Speech and music are added in the edit, never recorded from the device.

Intermediates are kept in `tools/demo/.build/` for debugging.

## Which build to run against

`capture.sh` drives the installed app, not a build from this checkout. `debug` is its own package `io.github.jlai403.lapcraft.debug` with a `-debug` version suffix, so it installs beside stable and preview. To record against a release package, use the already-installed preview package:

```sh
APP_PKG=io.github.jlai403.lapcraft.preview ./tools/demo/capture.sh --beat all
```

If the preview package is missing, install a signed APK from the `preview-latest` release instead of rebuilding. Release keys live only in the GitHub `android` environment, so there is no local signed build to make.

## Device side effects

`preflight` turns on stay-awake, extends the screen-off timeout, shows touches when `--touches on`, and pins rotation for beat 04. It does not touch DND, so the capture notification stays visible. These are snapshotted before the first change and restored through an `EXIT` trap, so the phone returns to its previous settings even when a take fails or the script is interrupted. `--stills [marketing|sync|all]` captures screenshots in a separate pass (no scrcpy): running `adb screencap` while scrcpy records over a wireless link stalls the video stream, which is what froze beat 04 in the 11-28 run. `marketing` shoots the Record screen, the player, the charts and both compare panes; `sync` shoots the landed Sync clip screen as `stills/sync-result.png` for the guide, and `tools/site-assets.sh` scales that still to `site/src/assets/how-to/sync-result.png` at 864 wide.

Add `--video` to `--stills sync` or `--stills all` to record the read itself to `beats/sync.mkv`. scrcpy starts once `Choose a lap` is up, the take runs through the pill tap to the landed screen, and the recording stops before the still is taken, because `adb screencap` during a recording stalls the wireless stream.

On preview and debug builds the run writes `lapcraft_capture_phase` and the app mirrors it into an ongoing notification, so the phone says what the script is doing while the user is in the PlayStation App. The status bar shows an hourglass while it waits for the share, a play glyph while it works and an alert glyph on failure. The shade carries the words, for example `Share the 1:54.821 clip in the PS App` or `Reading the lap timer`, a countdown to the moment the script gives up, and a `Clip ready` action the user can tap once the share is on screen; it collapses the shade and marks the notification acknowledged.

`policy_control` no longer hides the status bar on Android 17, so `tools/site-assets.sh` crops the top 120 px out of the still and the animation. The notification therefore never reaches the guide assets even though the bar stays on screen during the take.

`--stills sync` requires `--lap '<time>'` and refuses to guess, so ask which lap before the run.
`demo.py laps` prints the rows that are on screen when a time does not match, and `demo.py pill`
prints the `Replace`/`Attach` pill's coordinates for a row, which is how the run finds the pill
before it starts recording.

The sync still needs a clip whose HUD timer matches the lap time, and the app's copy of an attached clip is private, so the human step is sharing that lap's clip from the PlayStation App to LapCraft. The script waits for the share, taps that lap's `Replace` or `Attach` pill on Choose a lap, waits for `frames scanned successfully`, and discards the copy so the attached replay stays. An open `Sync clip` screen is used as it is; there is no lap or edit-sheet navigation, because those taps could miss and leave the sheet on screen while the script waited. Rows in `Choose a lap` have no click action of their own: the pill is the target, and `demo.py pill` picks the pill nearest the row's lap time, because the pill sits below the time text and a strict overlap test misses it. If the phone leaves adb between runs the serial changes; `capture.sh` reads it from `adb mdns services` when only one phone answers, otherwise pass `--serial`.

## Checks before publishing

- Watch the master muted on a phone at arm's length. The captions must be readable with the picture behind them.
- Confirm the caption on the compare beat disappears before the rewind starts.
- Confirm no warning banner, toast, keyboard, or Developer card appears in any take.
- Check the delta in beat 04 against the two lap times. It must read the same way the app reports it.
