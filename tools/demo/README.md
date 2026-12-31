# Demo video kit

Builds a 26 second showcase of LapCraft from scripted takes. The app itself is not modified.

The four pillars are capture, replay, analyze, and compare. See `shotlist.md` for the shot card of each beat. The captions in `captions.srt` are the source of truth for the Android master, and `captions-desktop.srt` is the desktop variant. `build-master.sh` slices them per beat into an SRT and a styled ASS, then burns the ASS into the master. The ASS pins canvas coordinates, Geist, and the gutter. The same SRT can be uploaded as YouTube captions.

## Requirements

The repo pins scrcpy and ffmpeg in `mise.toml`. Run `mise install` on the machine that will build the master. adb comes from the Android SDK, since the mise Android SDK plugin installs `sdkmanager` but not `platform-tools`.

```sh
# macOS
brew install android-platform-tools
# Debian or Ubuntu
sudo apt install android-platform-tools
# Arch
sudo pacman -S android-tools
```

Python 3 is needed for the UI helper. The GT7 telemetry emulator is a Blood package, so the capture scripts also need the Blood toolchain at `~/.blood/bin/blood` or on `PATH`. The workspace already pins Blood 0.0.25, which has UDP support in `std.os`.

Run `mise run demo:setup` after `mise install`. The ubi backend installs the scrcpy binary but not `scrcpy-server`, which scrcpy pushes to the device at the start of every take. The task downloads the matching server file.

The Android takes run on an emulator by default. `tools/demo/emulator.sh` creates the `lapcraft-demo` AVD from the API 36 x86_64 Google APIs image if it is missing, boots it headless with SwiftShader, installs the debug APK, and stops it with `emulator.sh stop`. The first cold boot can take several minutes while Android builds its caches. Later boots reuse the saved snapshot.

The desktop cut runs the desktop app under Xvfb with xdotool and records the window with `x11grab`. That needs a Linux machine with `Xvfb`, `xdotool`, a Vulkan lavapipe driver, and an ffmpeg binary that supports `x11grab`. The mise conda ffmpeg does not include `x11grab`, so install a system ffmpeg as well:

```sh
sudo apt install xvfb xdotool mesa-vulkan-drivers ffmpeg
cd desktop && cargo build -p lapcraft
```

`capture-desktop.sh` looks for an ffmpeg with `x11grab` at `/usr/bin/ffmpeg` before checking `PATH`. Override it with `FFMPEG=/path/to/ffmpeg` when needed.

A phone with adb access still works with `--device` or `--serial`. `capture.sh` runs scrcpy with `--no-window` and sets `SDL_VIDEODRIVER=dummy`, so the recording machine needs no display. See the phone notes below.

## Record on the emulator

```sh
mise install
mise run demo:setup
./tools/demo/emulator.sh prepare
./tools/demo/capture.sh --beat all --dry-run
./tools/demo/capture.sh --beat all
./tools/demo/emulator.sh stop
```

`emulator.sh prepare` boots the AVD if needed, builds the debug APK when the output is missing, installs `io.github.jlai403.lapcraft.debug`, clears its data, writes the console address `10.0.2.2` and the analytics prompt flag, launches the app, and waits for both bundled seed laps. `LAPCRAFT_REBUILD=1 ./tools/demo/emulator.sh prepare` forces an APK rebuild. `emulator.sh start`, `status`, and `stop` manage the AVD without touching app data.

`capture.sh` defaults to the emulator when no device flag is given. It selects the debug package, starts the GT7 telemetry emulator for beat 01, and forwards UDP 33740 with `adb emu redir add udp:33740:33740` so the app sees packets from `10.0.2.2`. The Blood package lives at `blood/telemetry-emulator`; `tools/demo/telemetry.sh` builds it with `blood build` and runs the binary. `--dry-run` prints every command without touching the device.

The two seed laps in `android/app/src/main/assets/seed-laps.zip` are the primary `1:36.131` and the reference `1:35.842`. Both have replay clips. The primary and reference defaults are those two laps. Pass `--lap` and `--reference` when recording different laps.

`--beat all` records `01`, `02`, `03`, and `04`. Beat 01 uses the emulator's live stream state with synthetic GT7 packets; beats 02 to 04 use the seeded replays. Each take is saved to `tools/demo/beats/<beat>.mkv`. `build-master.sh` trims the leading scrcpy start-up.

The last live capture take is archived at `tools/demo/legacy/capture-01.mp4`, cropped from the device panel of the earlier master. `build-master.sh` uses it whenever `beats/01.mkv` is missing.

## Record on a phone

The emulator is the default. Use `--device` to fall back to a phone, or pass `--serial` or `--connect` to select one explicitly. `--stills sync` requires a phone because it depends on sharing a clip from the PlayStation App.

For wireless adb, `adb mdns services` prints the current serial, such as `adb-55231FDCR008EW-AAt5uJ._adb-tls-connect._tcp`. That name stays stable across port changes, so it is a good value for `--serial`.

For a TCP/IP connection, enable Wireless debugging in Developer options, then pair and connect from the recording machine:

```sh
adb pair <phone-ip>:<pair-port>
adb connect <phone-ip>:5555
adb devices
```

On Android 10 or older, run `adb tcpip 5555` over USB first, then `adb connect`. Pass the connected address with `--serial`, for example `./tools/demo/capture.sh --beat all --serial 192.168.1.50:5555 --device`. Use it whenever more than one device appears in `adb devices`, so scrcpy and the UI helper target the same phone.

A phone session needs the two Suzuka laps already in the app with replay clips, a live GT7 console connection for beat 01, and the console address set before the run. `beat_01` waits for `Streaming` and fails when GT7 is not sending packets.

## Driving the Android app

Taps are found through `uiautomator dump`, matching either UI text or a content description such as `Frame ruler` and `Next brake point`. Coordinates are read from the node bounds, so one script works on a phone and on an emulator at any density. The dump is read from the device's tty in one round trip and rejected when uiautomator prints an error, because a stale or partial tree is what makes a scripted tap look like it missed.

Playback is confirmed by the picture changing, not by the play/pause label: two screenshots are hashed 0.6 s apart, and Play is tapped again only when they match. Tapping on the label alone led to double taps that paused the replay a moment after it started.

Every take is checked by `take_health`, which rejects a take whose frame timestamps have a gap larger than 1.5 s, then retries up to three times. A take that passes still needs a manual watch before publishing.

The compare screen is landscape only, so beat 04 pins the display with `user_rotation 1` before opening the reference and restores portrait afterwards. On a portrait-locked display the app is letterboxed into a scaled window and every landscape tap lands somewhere else. The Telemetry tab is also visited once before recording, since a cold switch takes about two seconds to lay out the map and the charts.

There is no manual picker step. Both laps already have clips. Beat 01 sits on the Record screen with a live stream. Beat 02 plays the primary lap at 2x from the start line for four seconds, pauses, then steps back through the corner with the ruler. Beat 04 picks the reference, jumps to the first brake point, plays for four seconds and switches to the Telemetry tab.

Record two or three takes per beat. Injected input has about 100 to 300 ms of jitter per command, so the pause and the tab switch land a few frames off between runs. Keep the take where the rewind and the switch read clearly.

The chat client can run on the same phone, so a reply moves focus off the app. Two habits follow. `python3 demo.py focus` prints the package holding input focus in about 0.25 s; a `uiautomator dump` costs about 2.4 s. Never tap a point that a fresh dump did not produce: `demo.py tap-xy X Y --expect "text"` refuses to tap unless that text is on screen, and the beats call `require_screen` before a group of `tap_xy` taps. A backgrounded share cannot be raised with `am start` of the PlayStation App launcher; use the recents card: `KEYCODE_APP_SWITCH`, then the card labelled `PS App`.

## Record the desktop cut

```sh
./tools/demo/capture-desktop.sh --beat all --dry-run
./tools/demo/capture-desktop.sh --beat all
./tools/demo/build-master.sh --layout desktop
```

`capture-desktop.sh` starts Xvfb on a free display, seeds an isolated desktop profile under `tools/demo/.build/desktop-profile` with the same two bundled laps, writes a settings file with `127.0.0.1` as the console address, launches the Preview build in a 1280x820 window, and records the window with ffmpeg `x11grab`. It clears any emulator UDP 33740 redirect first so the desktop app can bind the port. The GT7 telemetry emulator runs against `127.0.0.1` for beat 01.

The desktop beats use the real desktop interface: Record with live telemetry, the lap player at 2x, the full-lap ruler rewinding twice, and the Compare screen with both video panes, charts, and track map playing together. Takes are saved to `tools/demo/beats-desktop/<beat>.mkv`. The desktop captions use `captions-desktop.srt`, where the replay line says desktop instead of phone.

## Build the master

```sh
./tools/demo/build-master.sh --layout wide --dry-run
./tools/demo/build-master.sh --layout wide
./tools/demo/build-master.sh --layout tall
./tools/demo/build-master.sh --layout desktop
./tools/demo/build-master.sh --layout wide --music tools/demo/music.wav
```

`--layout wide` writes `master.mp4` at 1920 by 1080 for YouTube and the website. `--layout tall` writes `master-vertical.mp4` at 1080 by 1920 for the Play Store. `--layout desktop` reads `tools/demo/beats-desktop/` and writes `master-desktop.mp4` at 1920 by 1080. Each beat is fitted to a dark blurred backdrop with a window or phone shadow, hairline border, and a mint progress bar along the bottom. Portrait beats use a device about 1000 px tall in the wide layout and 1400 px in the tall one, with Geist Medium captions in the side gutter on wide and under the device on tall. The desktop cut uses a 1280x820 window scaled to 760 px tall with its caption underneath. Beat 04 on Android uses a landscape stage with its caption underneath the device. Chapter labels are Geist Mono in the top-left. There is no end card; the master ends on the compare shot.

The Android compare segment is trimmed automatically: `build-master.sh` finds the frame where beat 04 switches to the Telemetry tab and starts four seconds earlier, so the cut always shows four seconds of replay and five of telemetry. The desktop compare screen shows video and telemetry together, so its beat 04 uses the normal pre-roll trim.

The audio track is silent unless `--music` is given. Speech and music are added in the edit, never recorded from the device.

Intermediates are kept in `tools/demo/.build/` for debugging.

## Which build to run against

On the emulator the scripts always install the debug APK from this checkout (`io.github.jlai403.lapcraft.debug`) and preseed its settings. On a phone `capture.sh` drives the installed app, not a build from this checkout. `debug` is its own package `io.github.jlai403.lapcraft.debug` with a `-debug` version suffix, so it installs beside stable and preview. To record against a release package on a phone, use the already-installed preview package:

```sh
APP_PKG=io.github.jlai403.lapcraft.preview ./tools/demo/capture.sh --device --beat all
```

If the preview package is missing, install a signed APK from the `preview-latest` release instead of rebuilding. Release keys live only in the GitHub `android` environment, so there is no local signed build to make.

## Device side effects

`preflight` turns on stay-awake, extends the screen-off timeout, shows touches when `--touches on`, and pins rotation for beat 04. It does not touch DND, so the capture notification stays visible. These are snapshotted before the first change and restored through an `EXIT` trap, so the device returns to its previous settings even when a take fails or the script is interrupted. `--stills [marketing|sync|all]` captures screenshots in a separate pass (no scrcpy): running `adb screencap` while scrcpy records over a wireless link stalls the video stream, which is what froze beat 04 in the 11-28 run. `marketing` shoots the Record screen, the player, the charts and both compare panes; it works on the emulator and uses the GT7 telemetry emulator for the Record screen. `sync` shoots the landed Sync clip screen as `stills/sync-result.png` for the guide, and `tools/site-assets.sh` scales that still to `site/src/assets/how-to/sync-result.png` at 864 wide.

Add `--video` to `--stills sync` or `--stills all` to record the read itself to `beats/sync.mkv`. scrcpy starts once `Choose a lap` is up, the take runs through the pill tap to the landed screen, and the recording stops before the still is taken, because `adb screencap` during a recording stalls the wireless stream.

On preview and debug builds the run writes `lapcraft_capture_phase` and the app mirrors it into an ongoing notification, so the phone says what the script is doing while the user is in the PlayStation App. The status bar shows an hourglass while it waits for the share, a play glyph while it works and an alert glyph on failure. The shade carries the words, for example `Share the 1:54.821 clip in the PS App` or `Reading the lap timer`, a countdown to the moment the script gives up, and a `Clip ready` action the user can tap once the share is on screen; it collapses the shade and marks the notification acknowledged.

`policy_control` no longer hides the status bar on Android 17, so `tools/site-assets.sh` crops the top 120 px out of the still and the animation. The notification therefore never reaches the guide assets even though the bar stays on screen during the take.

`--stills sync` requires `--lap '<time>'` and refuses to guess, so ask which lap before the run. `demo.py laps` prints the rows that are on screen when a time does not match, and `demo.py pill` prints the `Replace`/`Attach` pill's coordinates for a row, which is how the run finds the pill before it starts recording.

The sync still needs a clip whose HUD timer matches the lap time, and the app's copy of an attached clip is private, so the human step is sharing that lap's clip from the PlayStation App to LapCraft. The script waits for the share, taps that lap's `Replace` or `Attach` pill on Choose a lap, waits for `frames scanned successfully`, and discards the copy so the attached replay stays. An open `Sync clip` screen is used as it is; there is no lap or edit-sheet navigation, because those taps could miss and leave the sheet on screen while the script waited. Rows in `Choose a lap` have no click action of their own: the pill is the target, and `demo.py pill` picks the pill nearest the row's lap time, because the pill sits below the time text and a strict overlap test misses it. If the phone leaves adb between runs the serial changes; `capture.sh` reads it from `adb mdns services` when only one phone answers, otherwise pass `--serial`.

## Checks before publishing

- Watch the master muted on a phone at arm's length. The captions must be readable with the picture behind them.
- Confirm the caption on the compare beat disappears before the rewind starts.
- Confirm no warning banner, toast, keyboard, onboarding tour, or Developer card appears in any take.
- Check the delta in beat 04 against the two lap times. It must read the same way the app reports it.
- On desktop, confirm the pointer is absent and the window sits fully inside the caption gutter.
