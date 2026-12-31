# Demo video shot list

26 seconds at 1920 by 1080, and the same cut at 1080 by 1920. Four beats, no end card. The compare shot is the last frame. A separate 1920 by 1080 desktop cut uses the same timeline and captions.

The two laps are the bundled seed laps in `android/app/src/main/assets/seed-laps.zip`. The primary is the slower lap, 1:36.131. The reference is 1:35.842. Both have clips. The emulator live stream comes from the GT7 telemetry emulator during beat 01, and no lap is captured.

## 00 Hero, 0 to 2

App icon over the near-black backdrop, the `LapCraft` wordmark, and `Find the tenth.`, fading in and out.

## 01 Capture, 2 to 7

Record screen with a live stream: `Streaming`, `packets/s`, `GT7 lap`, speed, and the Capture card on Android, or `Connected`, `packets / s`, speed, gear, and the Capture button on desktop. The emulator take uses the GT7 telemetry emulator. A legacy phone take remains at `tools/demo/legacy/capture-01.mp4`; `build-master.sh` uses it when `beats/01.mkv` is absent.

Caption `Capture telemetry from every hot lap.` runs from 2.3 to 6.0. Touches off.

## 02 Replay, 7 to 11

Open the primary lap and play at 2x from the start line for four seconds.

Caption `Replay your laps on your phone.` for Android, and `Replay your laps on your desktop.` for desktop, running from 7.3 to 11.0. Touches off.

## 03 Analyze, 11 to 17

Pause on a corner and drag back through it twice. On Android the ruler steps one frame per 6 dp, so each drag is a full-width sweep (two of them rewind about two seconds); a short `−200 px` drag no longer moves the picture. Avoid the figure-8 crossing: `TrackProgress.align` searches 10 m behind to 30 m ahead, and its full path search can pick the wrong branch at the crossing. On desktop the full-lap timeline rewinds about 14 seconds per drag.

Caption `Analyze each lap with telemetry on the replay.` runs from 11.3 to 16.5. Touches off.

## 04 Compare, 17 to 26

On Android, open compare from the player's `Compare` pill and pick 1:35.842 as the reference. Jump to the first brake point, play four seconds through the corner, then switch to the Telemetry tab for the map and the five charts. On desktop, open Compare from the lap, choose 1:35.842, jump to the first brake point, and play through the corner with both video panes, charts, and map visible together.

Caption `Compare your laps on one clock.` runs from 17.3 to 24.0. Touches on for Android. The last two seconds have no caption.

## Before the shoot

- The emulator path uses the debug APK and `emulator.sh prepare`, which sets the console address to 10.0.2.2 and skips the analytics prompt.
- The desktop path uses an isolated profile with console address 127.0.0.1 and onboarding complete.
- Both laps have a clip, or the reference pane shows an `Add clip` prompt.
- Stable channel build so the Developer card is absent from Settings. The emulator and desktop scripts use their debug or preview build with developer tools off.
- On a phone, the settings console address matches the PS5 and GT7 is on track so the Record screen reads `Streaming`. Do not complete a lap while the Record screen is live.

## Verification

Watch each take before rendering. On Android check that the touch dot is visible in beat 04 and absent in beats 01 and 02, that the replay clock is moving in beats 02 and 04, and that the delta is readable in beat 04 with no toast on screen. On desktop check that beat 03 rewinds, beat 04 plays through a corner, and no pointer or onboarding overlay is visible. Watch the master muted at arm's length: if the captions are hard to read, raise the font size in `build-master.sh` rather than moving them over the app.
