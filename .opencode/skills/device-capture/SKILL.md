---
name: Device capture
description: Record video or screenshots of the LapCraft app on the user's phone. Asks which lap first, then runs tools/demo/capture.sh. Use when asked to capture, screenshot or record the app on a device.
---

## Ask first

The chat client runs on the phone. A reply moves focus, so a run that starts before the lap is
chosen records the wrong thing.

1. Ask which lap, using the time shown in the library: "Which lap should I record? Send the time as
   shown, for example 1:54.821."
2. Tell the user to share the clip for that same lap in the PlayStation App. A clip from another lap
   records the wrong row.
3. Never guess a lap time or reuse the previous run's.

## Run

```sh
./tools/demo/capture.sh --stills sync --video --lap '<time>'
```

Start the run, then tell the user to share while it waits. The script waits for the share, taps
the row pill on Choose a lap, records to `tools/demo/beats/sync.mkv`, stops, writes
`tools/demo/stills/sync-result.png` and discards the copy. It does not open the lap or the edit
sheet, so nothing can leave the phone on a sheet while the run waits. It prints one line per step.

The phone shows an ongoing notification while it runs: an hourglass with a countdown while it
waits, a play glyph while it works, an alert glyph on failure. The text names the action, for
example `Share the 1:54.821 clip in the PS App`, and a `Clip ready` action collapses the shade
and acknowledges once the share is on screen. The script checks for Choose a lap every few
seconds, so the action is a convenience, not a requirement.

Tell the user the share wait is up to 4 minutes and to leave the phone alone for it. Do not start a
silent multi-minute command. Report each step line as it arrives.

## When it fails

- No row for that time: run `python3 tools/demo/demo.py laps` to list the visible rows, then ask
  again with one of them.
- Focus left the app: stop. Do not tap. Ask for the share back.
- The kit manual is `tools/demo/README.md`. This skill covers the order; the manual covers the kit.
