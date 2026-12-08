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

The script opens the lap, waits for the share, raises the PS App task from recents when focus
leaves, taps the row pill, records to `tools/demo/beats/sync.mkv`, stops, writes
`tools/demo/stills/sync-result.png` and discards the copy. It prints one line per step.

The phone shows an ongoing notification while it runs: an hourglass with a countdown while it
waits for the share, a play glyph while it works, an alert glyph on failure. Use it to tell the
user what the phone is doing without asking them to reply.

Tell the user the share wait is up to 4 minutes and to leave the phone alone for it. Do not start a
silent multi-minute command. Report each step line as it arrives.

## When it fails

- No row for that time: run `python3 tools/demo/demo.py laps` to list the visible rows, then ask
  again with one of them.
- Focus left the app: stop. Do not tap. Ask for the share back.
- The kit manual is `tools/demo/README.md`. This skill covers the order; the manual covers the kit.
