#!/usr/bin/env python3
"""adb and subtitle helpers used by the demo capture scripts."""

import argparse
import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

TIME = r"(\d{2}):(\d{2}):(\d{2}),(\d{3})"
FOCUS = re.compile(r"mCurrentFocus=Window\{\S+ \S+ ([^}\s]+)")
LAP_TIME = re.compile(r"^\d{1,3}:\d{2}\.\d{3}$")


def adb(*args: str) -> str:
    binary = os.environ.get("ADB", "adb")
    serial = os.environ.get("ADB_SERIAL", "")
    command = [binary] + (["-s", serial] if serial else []) + list(args)
    result = subprocess.run(command, capture_output=True, text=True, timeout=15)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or "adb failed")
    return result.stdout.strip()


def bounds(node: ET.Element) -> tuple[int, int, int, int]:
    boxes = re.findall(r"\[(-?\d+),(-?\d+)\]", node.get("bounds", ""))
    if len(boxes) != 2:
        raise ValueError(f"bad bounds: {node.get('bounds')}")
    (x1, y1), (x2, y2) = [(int(x), int(y)) for x, y in boxes]
    return x1, y1, x2, y2


def dump_root() -> ET.Element | None:
    """Read the UI tree in one adb round trip.

    `exec-out uiautomator dump /dev/tty` takes about 2.4 s against 3.5 s for the
    old rm + dump + cat, and a tty dump cannot leave a stale tree on disk for the
    next tap to match.
    """
    try:
        output = adb("exec-out", "uiautomator", "dump", "/dev/tty")
        start = output.find("<?xml")
        end = output.rfind("</hierarchy>")
        if start < 0 or end < 0 or "ERROR" in output[:start]:
            return None
        return ET.fromstring(output[start : end + len("</hierarchy>")])
    except (subprocess.TimeoutExpired, RuntimeError, ET.ParseError):
        return None


def focused_package() -> str:
    """The package holding input focus, in about 0.25 s.

    Check this before paying for a 2.4 s dump: the chat client runs on the phone,
    so focus is the cheapest way to tell whether the target app is in front.
    """
    output = adb("shell", "dumpsys window | grep -m1 mCurrentFocus")
    match = FOCUS.search(output)
    return match.group(1).split("/")[0] if match else ""


def find(pattern: str, min_y: int = 0, row: bool = False) -> list[ET.Element]:
    root = dump_root()
    if root is None:
        return []
    parents = {child: parent for parent in root.iter() for child in parent}
    hits = []
    for node in root.iter("node"):
        if min_y and bounds(node)[1] < min_y:
            continue
        matched = any(
            node.get(key, "") and re.search(pattern, node.get(key, ""), re.IGNORECASE)
            for key in ("text", "content-desc")
        )
        if not matched:
            continue
        if row:
            while node is not None and node.get("clickable") != "true":
                node = parents.get(node)
            if node is None:
                continue
        hits.append(node)
    return hits


def find_row_pill(root: ET.Element | None, time_label: str) -> tuple[int, int, str] | None:
    """The Replace/Attach pill on the row whose lap time is [time_label].

    The lap time node's bounds cover just the text, and the pill sits lower in the row,
    so a vertical-overlap test misses it. Rows are far apart, so the nearest pill to the
    time wins.
    """
    if root is None:
        return None
    time_y = None
    for node in root.iter("node"):
        if (node.get("text") or "").strip() != time_label:
            continue
        try:
            box = bounds(node)
        except ValueError:
            continue
        time_y = (box[1] + box[3]) // 2
        break
    if time_y is None:
        return None
    best: tuple[int, str, tuple[int, int, int, int]] | None = None
    for node in root.iter("node"):
        name = (node.get("text") or "").strip()
        if name not in ("Replace", "Attach"):
            continue
        try:
            box = bounds(node)
        except ValueError:
            continue
        distance = abs((box[1] + box[3]) // 2 - time_y)
        if best is None or distance < best[0]:
            best = (distance, name, box)
    if best is None or best[0] > 160:
        return None
    _, name, box = best
    return ((box[0] + box[2]) // 2, (box[1] + box[3]) // 2, name)


def lap_rows() -> list[tuple[str, str]]:
    """The visible Choose a lap rows as (lap time, pill label).

    The row time is what the user reads off their library, so this is the menu to
    offer when the run does not know which lap to use.
    """
    root = dump_root()
    if root is None:
        return []
    rows = []
    for node in root.iter("node"):
        lap_time = (node.get("text") or "").strip()
        if not LAP_TIME.match(lap_time):
            continue
        pill = find_row_pill(root, lap_time)
        rows.append((lap_time, pill[2] if pill else ""))
    return rows


def print_lap_rows() -> None:
    rows = lap_rows()
    if not rows:
        raise SystemExit("no lap rows on screen; open Choose a lap first")
    for lap_time, pill in rows:
        print(f"{lap_time} {pill}".strip())


def tap_row_pill(time_label: str, label: str = "", attempts: int = 5) -> None:
    """Tap the pill on the row whose lap time is [time_label].

    Rows in Choose a lap carry no click action: the lap time text sits beside a
    Replace/Attach pill, and the pill is the only target. A lap with a replay reads
    Replace and one without reads Attach, so an empty [label] accepts either.
    """
    for attempt in range(1, attempts + 1):
        hit = find_row_pill(dump_root(), time_label)
        if hit is not None and (not label or hit[2] == label):
            adb("shell", "input", "tap", str(hit[0]), str(hit[1]))
            print(f"tap {hit[2]} on the {time_label} row at {hit[0]},{hit[1]}")
            return
        print(f"attempt {attempt}/{attempts}: no pill on the {time_label} row", flush=True)
        time.sleep(0.5)
    raise SystemExit(pill_failure(time_label, label))


def pill_failure(time_label: str, label: str = "") -> str:
    visible = ", ".join(lap_time for lap_time, _ in lap_rows()) or "none"
    return f"no {label or 'Replace or Attach'} pill on the {time_label} row (visible: {visible})"


def find_pill_xy(time_label: str, attempts: int = 5) -> None:
    """Print the pill's coordinates for the row, for a tap after recording starts."""
    for attempt in range(1, attempts + 1):
        hit = find_row_pill(dump_root(), time_label)
        if hit is not None:
            print(f"{hit[0]} {hit[1]} {hit[2]}")
            return
        print(f"attempt {attempt}/{attempts}: no pill on the {time_label} row", flush=True)
        time.sleep(0.5)
    raise SystemExit(pill_failure(time_label))


def target(pattern: str, min_y: int = 0, row: bool = False) -> ET.Element:
    hits = find(pattern, min_y, row)
    if not hits:
        raise SystemExit(f"no UI node matches {pattern!r}")
    if len(hits) > 1:
        print(f"warning: {len(hits)} nodes match {pattern!r}, using the first", file=sys.stderr)
    return hits[0]


def wait_for(pattern: str, timeout: float, min_y: int = 0) -> None:
    start = time.monotonic()
    deadline = start + timeout
    reported = 0.0
    while time.monotonic() < deadline:
        if find(pattern, min_y):
            return
        elapsed = time.monotonic() - start
        if elapsed - reported >= 5:
            print(f"waiting for {pattern!r} ({int(elapsed)}s)", flush=True)
            reported = elapsed
        time.sleep(0.4)
    raise SystemExit(f"timed out waiting for {pattern!r}")


def wait_focus(pattern: str, timeout: float) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if re.search(pattern, focused_package()):
            return
        time.sleep(0.3)
    raise SystemExit(f"timed out waiting for focus {pattern!r}")


def tap(pattern: str, min_y: int = 0, row: bool = False) -> None:
    x1, y1, x2, y2 = bounds(target(pattern, min_y, row))
    x, y = (x1 + x2) // 2, (y1 + y2) // 2
    adb("shell", "input", "tap", str(x), str(y))
    print(f"tap {x},{y}")


def coords(pattern: str, min_y: int = 0, row: bool = False) -> None:
    x1, y1, x2, y2 = bounds(target(pattern, min_y, row))
    print(f"{(x1 + x2) // 2} {(y1 + y2) // 2}")


def swipe(pattern: str, dx: int, duration: int, min_y: int = 0, repeat: int = 1, gap: int = 500) -> None:
    x1, y1, x2, y2 = bounds(target(pattern, min_y))
    y = (y1 + y2) // 2
    span = x2 - x1
    for i in range(max(1, repeat)):
        if abs(dx) >= span // 2:
            if dx < 0:
                start, end = x2 - 8, x1 + 8
            else:
                start, end = x1 + 8, x2 - 8
        else:
            middle = (x1 + x2) // 2
            start = middle + dx // 2 if dx < 0 else middle - dx // 2
            end = start + dx
            start = max(x1 + 8, min(x2 - 8, start))
            end = max(x1 + 8, min(x2 - 8, end))
        adb("shell", "input", "swipe", str(start), str(y), str(end), str(y), str(duration))
        print(f"swipe {start},{y} to {end},{y} in {duration} ms ({i + 1}/{repeat})")
        if i + 1 < repeat:
            time.sleep(gap / 1000.0)


def screenshot(out: str, scale: int = 1) -> None:
    binary = os.environ.get("ADB", "adb")
    serial = os.environ.get("ADB_SERIAL", "")
    command = [binary] + (["-s", serial] if serial else []) + ["exec-out", "screencap", "-p"]
    result = subprocess.run(command, capture_output=True, timeout=30)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.decode("utf-8", "replace").strip() or "screencap failed")
    Path(out).parent.mkdir(parents=True, exist_ok=True)
    Path(out).write_bytes(result.stdout)
    if scale > 1:
        # Look checks only need a glance; a 360 px wide copy costs a fraction of the
        # tokens of the 1080x2424 frame. ffmpeg is already a kit requirement.
        scaled = f"{out}.scaled.png"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", out,
             "-vf", f"scale=iw/{scale}:-1", "-frames:v", "1", scaled],
            check=True,
        )
        os.replace(scaled, out)
    print(f"screenshot {out} ({Path(out).stat().st_size} bytes)")


def tap_xy(x: int, y: int, expect: str) -> None:
    """Tap a point only after a fresh dump proves the expected screen is up.

    A blind coordinate tap is what lands in whatever app happens to be in front
    after a reply moves focus. Refuse instead of guessing.
    """
    if not find(expect):
        raise SystemExit(f"refusing to tap {x},{y}: {expect!r} is not on screen")
    adb("shell", "input", "tap", str(x), str(y))
    print(f"tap {x},{y} (saw {expect!r})")


def to_ms(match: re.Match[str], offset: int) -> int:
    hours, minutes, seconds, millis = (int(match.group(offset + i)) for i in range(4))
    return ((hours * 60 + minutes) * 60 + seconds) * 1000 + millis


def fmt(ms: int) -> str:
    hours, rest = divmod(max(ms, 0), 3_600_000)
    minutes, rest = divmod(rest, 60_000)
    seconds, millis = divmod(rest, 1000)
    return f"{hours:02d}:{minutes:02d}:{seconds:02d},{millis:03d}"


def ass_time(ms: int) -> str:
    hours, rest = divmod(max(ms, 0), 3_600_000)
    minutes, rest = divmod(rest, 60_000)
    seconds, millis = divmod(rest, 1000)
    return f"{hours}:{minutes:02d}:{seconds:02d}.{millis // 10:02d}"


STYLE_FORMAT = (
    "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, "
    "OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, "
    "ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, "
    "Alignment, MarginL, MarginR, MarginV, Encoding"
)
EVENT_FORMAT = (
    "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text"
)


def ass_document(
    cues: list[tuple[int, int, str]],
    font_size: int,
    margin: int,
    chapter: str,
    length_ms: int,
    width: int,
    height: int,
    align: int,
    margin_v: int,
    chapter_margin: int,
) -> str:
    caption_style = (
        "Style: Caption,Geist Medium,"
        f"{font_size},&H00FCFAF8,&H00FCFAF8,&H00000000,&H00000000,"
        f"0,0,0,0,100,100,8,0,1,0,0,{align},{margin},0,{margin_v},1"
    )
    chapter_style = (
        "Style: Chapter,Geist Mono Medium,20,&H00B0BEC5,&H00B0BEC5,"
        "&H00000000,&H00000000,0,0,0,0,100,100,2,0,1,0,0,7,"
        f"{margin},0,{chapter_margin},1"
    )
    number, _, label = chapter.partition(" ")
    chapter_text = "{\\c&H0099D334&}" + number + "{\\c&H00B0BEC5&}"
    if label:
        chapter_text += " / " + label

    lines = [
        "[Script Info]",
        "ScriptType: v4.00+",
        f"PlayResX: {width}",
        f"PlayResY: {height}",
        "WrapStyle: 2",
        "ScaledBorderAndShadow: no",
        "",
        "[V4+ Styles]",
        STYLE_FORMAT,
        caption_style,
        chapter_style,
        "",
        "[Events]",
        EVENT_FORMAT,
        f"Dialogue: 0,0:00:00.00,{ass_time(length_ms)},Chapter,,0,0,0,,{chapter_text}",
    ]
    for start, end, text in cues:
        escaped = text.replace("\n", "\\N")
        lines.append(
            f"Dialogue: 0,{ass_time(start)},{ass_time(end)},Caption,,0,0,0,,"
            "{\\fad(150,150)}" + escaped
        )
    return "\n".join(lines) + "\n"


def slice_srt(
    source: Path,
    start: float,
    duration: float,
    out: Path,
    font_size: int,
    margin: int,
    chapter: str,
    width: int,
    height: int,
    align: int,
    margin_v: int,
    chapter_margin: int,
) -> None:
    start_ms = round(start * 1000)
    end_ms = start_ms + round(duration * 1000)
    cues = []
    for block in re.split(r"\n\s*\n", source.read_text(encoding="utf-8").strip()):
        match = re.search(TIME + r"\s*-->\s*" + TIME, block)
        if match is None:
            continue
        cue_start = to_ms(match, 1)
        cue_end = to_ms(match, 5)
        if cue_end <= start_ms or cue_start >= end_ms:
            continue
        lines = block.splitlines()
        arrow = next(i for i, line in enumerate(lines) if "-->" in line)
        text = "\n".join(lines[arrow + 1 :]).strip()
        cues.append((cue_start - start_ms, min(cue_end, end_ms) - start_ms, text))
    out.write_text(
        "\n\n".join(
            f"{index}\n{fmt(cue_start)} --> {fmt(cue_end)}\n{text}"
            for index, (cue_start, cue_end, text) in enumerate(cues, 1)
        )
        + ("\n" if cues else ""),
        encoding="utf-8",
    )
    ass = out.with_suffix(".ass")
    ass.write_text(
        ass_document(
            cues, font_size, margin, chapter, round(duration * 1000),
            width, height, align, margin_v, chapter_margin,
        ),
        encoding="utf-8",
    )
    print(f"wrote {out} and {ass} with {len(cues)} cue(s)")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)

    wait = commands.add_parser("wait", help="wait for a UI node")
    wait.add_argument("pattern")
    wait.add_argument("--timeout", type=float, default=12)
    wait.add_argument("--min-y", type=int, default=0)

    tap_cmd = commands.add_parser("tap", help="tap a UI node")
    tap_cmd.add_argument("pattern")
    tap_cmd.add_argument("--min-y", type=int, default=0)
    tap_cmd.add_argument("--row", action="store_true", help="tap the clickable ancestor row")

    coords_cmd = commands.add_parser("coords", help="print the centre of a UI node")
    coords_cmd.add_argument("pattern")
    coords_cmd.add_argument("--min-y", type=int, default=0)
    coords_cmd.add_argument("--row", action="store_true")

    pill_cmd = commands.add_parser(
        "tap-row-pill",
        help="tap the Replace/Attach pill on the row with this lap time",
    )
    pill_cmd.add_argument("time")
    pill_cmd.add_argument("--label", default="", help="Replace or Attach; empty accepts either")

    coords_pill = commands.add_parser("pill", help="print the pill coordinates for a lap row")
    coords_pill.add_argument("time")

    swipe_cmd = commands.add_parser("swipe", help="drag a UI node horizontally")
    swipe_cmd.add_argument("pattern")
    swipe_cmd.add_argument("--min-y", type=int, default=0)
    swipe_cmd.add_argument("--dx", type=int, required=True)
    swipe_cmd.add_argument("--duration", type=int, default=800)
    swipe_cmd.add_argument("--repeat", type=int, default=1, help="number of identical drags")
    swipe_cmd.add_argument("--gap", type=int, default=500, help="pause between drags in ms")

    commands.add_parser("dump", help="print the current uiautomator tree")

    commands.add_parser("laps", help="print the visible Choose a lap rows")

    commands.add_parser("focus", help="print the package holding input focus")

    focus_wait = commands.add_parser("wait-focus", help="wait for a package to take focus")
    focus_wait.add_argument("pattern")
    focus_wait.add_argument("--timeout", type=float, default=12)

    xy = commands.add_parser("tap-xy", help="tap a screen point after proving the screen")
    xy.add_argument("x", type=int)
    xy.add_argument("y", type=int)
    xy.add_argument("--expect", required=True, help="UI text that must be on screen first")

    shot_cmd = commands.add_parser("screenshot", help="save a PNG of the device screen")
    shot_cmd.add_argument("out")
    shot_cmd.add_argument(
        "--scale", type=int, default=1,
        help="downscale by this factor for look checks (3 gives a 360 px wide copy)",
    )

    cut = commands.add_parser("slice-srt", help="cut one beat out of the master subtitles")
    cut.add_argument("source", type=Path)
    cut.add_argument("start", type=float)
    cut.add_argument("duration", type=float)
    cut.add_argument("out", type=Path)
    cut.add_argument("--font-size", type=int, default=44)
    cut.add_argument("--margin", type=int, default=80)
    cut.add_argument("--chapter", default="01 CAPTURE")
    cut.add_argument("--width", type=int, default=1920)
    cut.add_argument("--height", type=int, default=1080)
    cut.add_argument("--align", type=int, default=4)
    cut.add_argument("--margin-v", type=int, default=0)
    cut.add_argument("--chapter-margin", type=int, default=54)

    args = parser.parse_args()
    if args.command == "wait":
        wait_for(args.pattern, args.timeout, args.min_y)
    elif args.command == "tap":
        tap(args.pattern, args.min_y, args.row)
    elif args.command == "coords":
        coords(args.pattern, args.min_y, args.row)
    elif args.command == "tap-row-pill":
        tap_row_pill(args.time, args.label)
    elif args.command == "pill":
        find_pill_xy(args.time)
    elif args.command == "swipe":
        swipe(args.pattern, args.dx, args.duration, args.min_y, args.repeat, args.gap)
    elif args.command == "screenshot":
        screenshot(args.out, args.scale)
    elif args.command == "dump":
        root = dump_root()
        print(ET.tostring(root, encoding="unicode") if root is not None else "no UI tree")
    elif args.command == "laps":
        print_lap_rows()
    elif args.command == "focus":
        print(focused_package())
    elif args.command == "wait-focus":
        wait_focus(args.pattern, args.timeout)
    elif args.command == "tap-xy":
        tap_xy(args.x, args.y, args.expect)
    elif args.command == "slice-srt":
        slice_srt(
            args.source, args.start, args.duration, args.out,
            args.font_size, args.margin, args.chapter,
            args.width, args.height, args.align, args.margin_v, args.chapter_margin,
        )


if __name__ == "__main__":
    main()
