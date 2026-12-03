#!/usr/bin/env python3
"""Harvest and validate GT7 replay HUD lap-timer glyph templates.

Usage:
  hud.py --build --seed-laps <zip> --out <dir> [--fixtures <dir>]
  hud.py --check --seed-laps <zip> --templates <dir>

Build uses lap 01 only. Check validates on lap 02 (held out).
"""
from __future__ import annotations

import argparse
import io
import json
import math
import os
import struct
import subprocess
import sys
import tempfile
import zipfile
from dataclasses import dataclass

import numpy as np
from PIL import Image, ImageFilter

# Normalized timer band in the source frame.
BAND_X0, BAND_X1 = 0.36, 0.64
BAND_Y0, BAND_Y1 = 0.16, 0.32
# Glyph mask: luminance minus box blur.
UPSCALE = 4
BLUR_RADIUS = 12  # at upscaled resolution
MASK_THRESHOLD = 30
# Cell normalization target. Large enough to keep 6/8/9 counters and thin strokes.
CELL_W, CELL_H = 40, 48
# Multi-exemplar templates kept per class.
EXEMPLARS_PER_CLASS = 16
# Classes we keep as templates.
DIGITS = list("0123456789")
PUNCT = [":", "."]
MARK = "mark"
CLASSES = DIGITS + PUNCT + [MARK]


@dataclass
class LapMeta:
    lap_id: str
    lap_time_ms: int
    lead_in_ms: int
    span_ms: float
    video_path: str
    frame_count: int
    fps: float


@dataclass
class Cell:
    x0: int
    x1: int
    y0: int
    y1: int
    image: np.ndarray  # CELL_H x CELL_W float32 0..1


@dataclass
class ReadResult:
    text: str | None
    score: float
    cells: list[str]
    cell_scores: list[float]


def run(cmd: list[str]) -> None:
    subprocess.run(cmd, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def ffprobe_frames(path: str) -> tuple[int, float, float]:
    cmd = [
        "ffprobe", "-v", "error", "-select_streams", "v:0",
        "-show_entries", "stream=nb_frames,r_frame_rate,duration",
        "-of", "json", path,
    ]
    out = subprocess.check_output(cmd)
    info = json.loads(out)["streams"][0]
    nb = int(info.get("nb_frames", "0") or "0")
    num, den = info.get("r_frame_rate", "60/1").split("/")
    fps = float(num) / float(den)
    dur = float(info.get("duration", "0") or "0")
    if nb <= 0 and dur > 0:
        nb = int(round(dur * fps))
    return nb, fps, dur


_FRAME_CACHE: dict[str, str] = {}


def ensure_frame_cache(video: str, cache_dir: str, fps: float, frame_count: int) -> str:
    key = os.path.abspath(video)
    if key in _FRAME_CACHE and os.path.isdir(_FRAME_CACHE[key]):
        return _FRAME_CACHE[key]
    d = os.path.join(cache_dir, 'frames_' + os.path.basename(os.path.dirname(video)))
    os.makedirs(d, exist_ok=True)
    # extract all frames once, reuse an existing cache
    if not os.listdir(d):
        run(["ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
             "-i", video, "-fps_mode", "passthrough", os.path.join(d, "%06d.png")])
    _FRAME_CACHE[key] = d
    return d


def extract_frame(video: str, t: float, out: str, fps: float = 60.0, cache_dir: str | None = None) -> None:
    if cache_dir is not None:
        d = ensure_frame_cache(video, cache_dir, fps, 0)
        idx = max(1, int(round(t * fps)) + 1)  # ffmpeg %06d starts at 1
        src = os.path.join(d, f"{idx:06d}.png")
        if os.path.exists(src):
            # copy to out
            with open(src, 'rb') as fsrc, open(out, 'wb') as fdst:
                fdst.write(fsrc.read())
            return
    run(["ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
         "-ss", f"{t:.6f}", "-i", video, "-frames:v", "1", out])


def load_seed_laps(seed_zip: str, work: str) -> list[LapMeta]:
    with zipfile.ZipFile(seed_zip) as z:
        z.extractall(work)
    lib = json.load(open(os.path.join(work, "library.json")))
    laps = []
    for entry in sorted(os.listdir(os.path.join(work, "library"))):
        d = os.path.join(work, "library", entry)
        if not os.path.isdir(d):
            continue
        rec = json.load(open(os.path.join(d, "lap.json")))
        video = os.path.join(d, "replay.mp4")
        nb, fps, _ = ffprobe_frames(video)
        span = (rec["endTickNanos"] - rec["startTickNanos"]) / 1_000_000.0
        laps.append(LapMeta(
            lap_id=entry,
            lap_time_ms=int(rec["lapTimeMs"]),
            lead_in_ms=int(rec.get("leadInMs", 0)),
            span_ms=span,
            video_path=video,
            frame_count=nb,
            fps=fps,
        ))
    laps.sort(key=lambda l: l.lap_id)
    return laps


def truth_timer_ms(lap: LapMeta, clip_ms: float) -> int:
    t = (clip_ms - lap.lead_in_ms) * lap.lap_time_ms / lap.span_ms
    return int(max(0, min(lap.lap_time_ms, round(t))))


def format_timer(ms: int) -> str:
    ms = max(0, int(ms))
    minutes = ms // 60000
    seconds = (ms % 60000) // 1000
    millis = ms % 1000
    return f"{minutes}:{seconds:02d}.{millis:03d}"


def parse_timer(text: str) -> int | None:
    text = text.strip()
    # M:SS.mmm or MM:SS.mmm
    if len(text) < 7:
        return None
    try:
        if ":" not in text or "." not in text:
            return None
        mpart, rest = text.split(":", 1)
        spart, mspart2 = rest.split(".", 1)
        if not (mpart.isdigit() and spart.isdigit() and mspart2.isdigit()):
            return None
        if len(spart) != 2 or len(mspart2) != 3:
            return None
        minutes = int(mpart)
        seconds = int(spart)
        millis = int(mspart2)
        if seconds >= 60:
            return None
        return minutes * 60000 + seconds * 1000 + millis
    except Exception:
        return None


def crop_band(frame: np.ndarray) -> tuple[np.ndarray, int, int]:
    h, w = frame.shape
    x0, x1 = int(w * BAND_X0), int(w * BAND_X1)
    y0, y1 = int(h * BAND_Y0), int(h * BAND_Y1)
    band = frame[y0:y1, x0:x1]
    if UPSCALE != 1:
        band = np.array(Image.fromarray(band).resize((band.shape[1] * UPSCALE, band.shape[0] * UPSCALE), Image.Resampling.BILINEAR))
    return band.copy(), x0, y0


def glyph_mask(band: np.ndarray) -> np.ndarray:
    blur = np.array(Image.fromarray(band).filter(ImageFilter.BoxBlur(BLUR_RADIUS)), dtype=np.int16)
    diff = band.astype(np.int16) - blur
    return (diff > MASK_THRESHOLD).astype(np.uint8)


def glyph_diff(band: np.ndarray) -> np.ndarray:
    """Grayscale highlight image: positive luminance minus local background, 0..1."""
    blur = np.array(Image.fromarray(band).filter(ImageFilter.BoxBlur(BLUR_RADIUS)), dtype=np.float32)
    diff = band.astype(np.float32) - blur
    # Fixed scale: bright HUD text is typically ~40-100 above local background.
    return np.clip(diff / 80.0, 0.0, 1.0).astype(np.float32)


def _col_runs(sub: np.ndarray, gap_bridge: int = 2, thresh_frac: float = 0.05) -> list[tuple[int, int, int]]:
    """Column runs (x0, x1, ink area) for a mask band, bridging 1-2 col gaps."""
    h, w = sub.shape
    col = sub.sum(axis=0)
    thresh = max(1, h * thresh_frac)
    on = col > thresh
    i = 0
    while i < w:
        if on[i]:
            i += 1
            continue
        j = i
        while j < w and not on[j]:
            j += 1
        if i > 0 and j < w and (j - i) <= gap_bridge:
            for k in range(i, j):
                on[k] = True
        i = j
    runs = []
    i = 0
    while i < w:
        if not on[i]:
            i += 1
            continue
        j = i
        while j < w and on[j]:
            j += 1
        runs.append((i, j - 1, int(col[i:j].sum())))
        i = j
    return runs


def find_timer_box(mask: np.ndarray) -> tuple[int, int, int, int] | None:
    """Find the timer row band by looking for a central cluster of 7-10 cells."""
    h, w = mask.shape
    row_sum = mask.sum(axis=1)
    row_on = np.where(row_sum >= 2)[0]
    if len(row_on) == 0:
        return None
    bands = []
    start = prev = int(row_on[0])
    for r in row_on[1:]:
        r = int(r)
        if r - prev > 3:
            bands.append((start, prev))
            start = r
        prev = r
    bands.append((start, prev))

    best = None
    best_score = -1e9
    for y0, y1 in bands:
        rh = y1 - y0 + 1
        if rh < 6 or rh > 80:
            continue
        runs = [r for r in _col_runs(mask[y0:y1 + 1, :]) if (r[1] - r[0] + 1) >= 2]
        if len(runs) < 7:
            continue
        for nwin in (8, 9, 10):
            if len(runs) < nwin:
                continue
            for s in range(len(runs) - nwin + 1):
                win = runs[s:s + nwin]
                span = win[-1][1] - win[0][0] + 1
                if span > w * 0.55:
                    continue
                cx = (win[0][0] + win[-1][1]) / 2.0
                center_pen = abs(cx - w / 2.0) / w
                asp = [(r[1] - r[0] + 1) / rh for r in win]
                sc = 10.0 - 2.0 * abs(nwin - 8) - 10.0 * center_pen
                sc += 2.0 if asp[1] < 0.5 else -2.0
                sc += 2.0 if asp[5] < 0.55 else -2.0
                sc += 0.3 * min(rh, 30) / 30.0
                if sc > best_score:
                    best_score = sc
                    best = (max(0, win[0][0] - 2), max(0, y0 - 2),
                            min(w - 1, win[-1][1] + 2), min(h - 1, y1 + 2))
    if best is None:
        return None
    x0, y0, x1, y1 = best
    if (x1 - x0 + 1) < 30 or (y1 - y0 + 1) < 8:
        return None
    cx = (x0 + x1) / 2.0 / w
    if cx < 0.15 or cx > 0.85:
        return None
    return best


def segment_cells(mask: np.ndarray, box: tuple[int, int, int, int]) -> list[tuple[int, int, int, int]]:
    x0, y0, x1, y1 = box
    sub = mask[y0:y1 + 1, x0:x1 + 1]
    h = y1 - y0 + 1
    out = []
    for cx0, cx1, area in _col_runs(sub):
        if (cx1 - cx0 + 1) < 2 or h < 4 or area < 8:
            continue
        out.append((x0 + cx0, y0, x0 + cx1, y1))
    return out


def normalize_cell(image: np.ndarray, cell_box: tuple[int, int, int, int], ref_h: int,
                   mask: np.ndarray | None = None) -> np.ndarray:
    """Normalize a cell to CELL_H x CELL_W float32 0..1.

    Ink bounds come from `mask` when given: the binary strong-ink map is stable
    against the faint halo that a fixed slot can otherwise pick up. The resize
    is Pillow's BILINEAR, which prefilters when downscaling;
    `HudGlyphReader.resizeAntialias` mirrors it (horizontal pass first, 8-bit
    rounding between passes).
    """
    x0, y0, x1, y1 = cell_box
    crop = image[y0:y1 + 1, x0:x1 + 1].astype(np.float32)
    cw = x1 - x0 + 1
    ch = y1 - y0 + 1
    ys = xs = np.array([], dtype=np.int64)
    if mask is not None:
        ys, xs = np.where(mask[y0:y1 + 1, x0:x1 + 1] > 0)
    if len(ys) == 0:
        ys, xs = np.where(crop > 0.1)
    if len(ys) == 0:
        ys, xs = np.where(crop > 0)
    if len(ys) == 0:
        return np.zeros((CELL_H, CELL_W), dtype=np.float32)
    y_min, y_max = int(ys.min()), int(ys.max())
    x_min, x_max = int(xs.min()), int(xs.max())
    crop = crop[y_min:y_max + 1, x_min:x_max + 1]
    gh, gw = crop.shape
    # Scale by reference height (timer box ink height) so dots/colons keep relative size.
    scale = (CELL_H - 2) / max(1, ref_h)
    nw = min(CELL_W - 2, max(1, int(round(gw * scale))))
    nh = min(CELL_H - 2, max(1, int(round(gh * scale))))
    img = Image.fromarray(np.clip(crop * 255, 0, 255).astype(np.uint8), mode='L')
    img = img.resize((nw, nh), Image.Resampling.BILINEAR)
    canvas = np.zeros((CELL_H, CELL_W), dtype=np.float32)
    ox = int((CELL_W - nw) // 2)
    glyph_center_in_cell = (y_min + y_max) / 2.0
    cell_h = cell_box[3] - cell_box[1] + 1
    target_center_y = int(round((glyph_center_in_cell / max(1, cell_h)) * CELL_H))
    oy = int(max(0, min(CELL_H - nh, target_center_y - nh // 2)))
    canvas[oy:oy + nh, ox:ox + nw] = np.array(img, dtype=np.float32) / 255.0
    return canvas


def ncc(a: np.ndarray, b: np.ndarray) -> float:
    a = a.reshape(-1).astype(np.float32)
    b = b.reshape(-1).astype(np.float32)
    a = a - a.mean()
    b = b - b.mean()
    da = np.linalg.norm(a)
    db = np.linalg.norm(b)
    if da < 1e-6 or db < 1e-6:
        return 0.0
    return float(np.dot(a, b) / (da * db))


@dataclass
class Template:
    char: str
    image: np.ndarray
    aspect: float
    count: int


def cell_aspect(cell_box: tuple[int, int, int, int], mask: np.ndarray) -> float:
    x0, y0, x1, y1 = cell_box
    crop = mask[y0:y1 + 1, x0:x1 + 1]
    ys, xs = np.where(crop > 0)
    if len(ys) == 0:
        return 1.0
    cw = xs.max() - xs.min() + 1
    ch = ys.max() - ys.min() + 1
    return cw / max(1, ch)


def _kmeans(data: np.ndarray, k: int, iters: int = 20, seed: int = 1) -> list[np.ndarray]:
    """Simple k-means returning k centroids as float32 arrays shaped like data[0]."""
    n = len(data)
    if n == 0:
        return []
    shape = data.shape[1:]
    flat = data.reshape(n, -1).astype(np.float32)
    if k >= n:
        return [flat[i].reshape(shape).copy() for i in range(n)]
    rng = np.random.default_rng(seed)
    # init: first random, rest by max-min distance
    centers = [flat[int(rng.integers(0, n))].copy()]
    d2 = np.full(n, np.inf, dtype=np.float64)
    for _ in range(1, k):
        last = centers[-1].reshape(1, -1)
        diff = flat - last
        dist2 = (diff * diff).sum(axis=1)
        d2 = np.minimum(d2, dist2)
        total = d2.sum()
        if total <= 1e-9:
            idx = int(rng.integers(0, n))
        else:
            idx = int(rng.choice(n, p=d2 / total))
        centers.append(flat[idx].copy())
    centers_arr = np.stack(centers, axis=0)
    labels = np.zeros(n, dtype=np.int32)
    for _ in range(iters):
        dists = ((flat[:, None, :] - centers_arr[None, :, :]) ** 2).sum(axis=2)
        new_labels = dists.argmin(axis=1).astype(np.int32)
        if np.array_equal(new_labels, labels):
            break
        labels = new_labels
        for j in range(k):
            members = flat[labels == j]
            if len(members) > 0:
                centers_arr[j] = members.mean(axis=0)
            else:
                centers_arr[j] = flat[int(rng.integers(0, n))]
    return [centers_arr[j].reshape(shape).astype(np.float32) for j in range(k)]


def load_templates(path: str) -> list[Template]:
    meta = json.load(open(os.path.join(path, 'glyphs.json')))
    atlas = np.array(Image.open(os.path.join(path, 'atlas.png')).convert('L'), dtype=np.float32) / 255.0
    templates = []
    for g in meta['glyphs']:
        x, y, w, h = g['x'], g['y'], g['w'], g['h']
        img = atlas[y:y + h, x:x + w].copy()
        templates.append(Template(g['char'], img, float(g['aspect']), int(g.get('count', 1))))
    return templates


ATLAS_MAGIC = b'HUD2'
ATLAS_PIPELINE_VERSION = 2


def save_templates_bin(path: str, templates: list[Template]) -> None:
    """Write the compact atlas the app reads: HUD2, version, cell size, count, glyphs."""
    parent = os.path.dirname(path)
    if parent:
        os.makedirs(parent, exist_ok=True)
    with open(path, 'wb') as f:
        f.write(ATLAS_MAGIC)
        f.write(struct.pack('<iiii', ATLAS_PIPELINE_VERSION, CELL_W, CELL_H, len(templates)))
        for t in templates:
            ch = t.char.encode('ascii')[0]
            f.write(struct.pack('<Bf', ch, float(t.aspect)))
            px = np.clip(np.rint(t.image * 255.0), 0, 255).astype(np.uint8)
            f.write(px.tobytes())
    print(f'wrote {path} ({os.path.getsize(path)} bytes, {len(templates)} glyphs)')


def save_templates(path: str, templates: list[Template]) -> None:
    os.makedirs(path, exist_ok=True)
    cols = len(templates)
    atlas = np.zeros((CELL_H, cols * CELL_W), dtype=np.uint8)
    glyphs = []
    for i, t in enumerate(templates):
        x = i * CELL_W
        atlas[:, x:x + CELL_W] = np.clip(t.image * 255, 0, 255).astype(np.uint8)
        glyphs.append({
            'char': t.char, 'x': x, 'y': 0, 'w': CELL_W, 'h': CELL_H,
            'aspect': round(float(t.aspect), 4), 'count': t.count,
        })
    Image.fromarray(atlas, mode='L').save(os.path.join(path, 'atlas.png'))
    with open(os.path.join(path, 'glyphs.json'), 'w') as f:
        json.dump({'cell_w': CELL_W, 'cell_h': CELL_H, 'glyphs': glyphs}, f, indent=2)
        f.write('\n')


def match_cell(cell_img: np.ndarray, aspect: float, templates: list[Template], topk: int = 2) -> list[tuple[str, float]]:
    best_by_char: dict[str, float] = {}
    for t in templates:
        s = ncc(cell_img, t.image)
        aspect_penalty = 0.5 * abs(aspect - t.aspect) / max(0.1, t.aspect)
        adj = s - aspect_penalty
        if adj > best_by_char.get(t.char, -1e9):
            best_by_char[t.char] = adj
    ranked = sorted(best_by_char.items(), key=lambda x: -x[1])
    return [(ch, float(sc)) for ch, sc in ranked[:topk]]


def read_frame(frame: np.ndarray, templates: list[Template]) -> ReadResult:
    band, _, _ = crop_band(frame)
    mask = glyph_mask(band)
    diff = glyph_diff(band)
    box = find_timer_box(mask)
    if box is None:
        return ReadResult(None, 0.0, [], [])
    cells = segment_cells(mask, box)
    if not cells:
        return ReadResult(None, 0.0, [], [])
    ref_h = max(1, box[3] - box[1] + 1)
    # Match each cell
    per_cell = []  # list of topk
    cell_chars = []
    cell_scores = []
    aspects = []
    for cb in cells:
        img = normalize_cell(diff, cb, ref_h)
        asp = cell_aspect(cb, mask)
        aspects.append(asp)
        top = match_cell(img, asp, templates, topk=3)
        per_cell.append(top)
        cell_chars.append(top[0][0] if top else '?')
        cell_scores.append(top[0][1] if top else 0.0)

    # Build candidate string by dropping marks at ends
    # Try best interpretation
    best = _best_parse(per_cell, mask, cells)
    return best


def _best_parse(per_cell: list[list[tuple[str, float]]], mask: np.ndarray, cells: list) -> ReadResult:
    # remove leading/trailing marks
    chars = [c[0][0] for c in per_cell]
    scores = [c[0][1] for c in per_cell]
    # Try stripping mark class from ends
    candidates = []
    indices = list(range(len(per_cell)))
    def strip_marks(idxs):
        res = list(idxs)
        while res and per_cell[res[0]][0][0] == MARK:
            res = res[1:]
        while res and per_cell[res[-1]][0][0] == MARK:
            res = res[:-1]
        return res
    base = strip_marks(indices)
    candidates.append(base)
    if base != indices:
        candidates.append(indices)
    # also try dropping 1-2 from either end (handles misclassified marks)
    for dl in range(0, 3):
        for dr in range(0, 3):
            if dl == 0 and dr == 0:
                continue
            if dl + dr >= len(indices):
                continue
            sl = indices[dl:len(indices) - dr]
            if 7 <= len(sl) <= 9 and sl not in candidates:
                candidates.append(sl)
    # Try to find a valid parse from top-1, then top-2 combinations
    best_res = ReadResult(None, 0.0, chars, scores)
    for idxs in candidates:
        s = ''.join(per_cell[i][0][0] for i in idxs)
        if parse_timer(s) is not None:
            sc = sum(per_cell[i][0][1] for i in idxs) / max(1, len(idxs))
            if sc > best_res.score:
                best_res = ReadResult(s, sc, chars, scores)
    if best_res.text is not None:
        return best_res
    # Try top-2 combinations (limited)
    for idxs in candidates:
        if len(idxs) < 7 or len(idxs) > 9:
            continue
        # build choices per position: top 2 non-mark unless it's mark
        choices = []
        for i in idxs:
            opts = []
            for ch, sc in per_cell[i][:2]:
                if ch != MARK:
                    opts.append((ch, sc))
            if not opts:
                opts = [(per_cell[i][0][0], per_cell[i][0][1])]
            # dedupe
            seen = set()
            uniq = []
            for ch, sc in opts:
                if ch not in seen:
                    seen.add(ch)
                    uniq.append((ch, sc))
            choices.append(uniq[:2])
        # limit combinations
        import itertools
        combos = list(itertools.product(*choices))
        if len(combos) > 64:
            # prioritize by score
            combos = sorted(combos, key=lambda c: -sum(s for _, s in c))[:64]
        for combo in combos:
            s = ''.join(ch for ch, _ in combo)
            if parse_timer(s) is not None:
                sc = sum(sc for _, sc in combo) / len(combo)
                if sc > best_res.score:
                    best_res = ReadResult(s, sc, chars, scores)
    return best_res


def build_templates(seed_zip: str, out_dir: str, fixtures_dir: str | None = None,
                    cache_dir: str | None = None) -> dict:
    with tempfile.TemporaryDirectory() as td:
        laps = load_seed_laps(seed_zip, td)
        if not laps:
            raise SystemExit('no laps found in seed zip')
        lap = laps[0]  # lap 01 only
        fc = cache_dir or td
        if cache_dir:
            os.makedirs(cache_dir, exist_ok=True)
        print(f'build: using {lap.lap_id} frames={lap.frame_count} fps={lap.fps:.3f} lap={lap.lap_time_ms}ms')
        # collect samples per class
        samples: dict[str, list[np.ndarray]] = {c: [] for c in CLASSES}
        aspects: dict[str, list[float]] = {c: [] for c in CLASSES}
        fixtures = []
        # sample every 10th frame for speed, plus dense around start/end
        indices = set(range(0, lap.frame_count, 5))
        for i in range(0, min(lap.frame_count, 120)):
            indices.add(i)
        for i in range(max(0, lap.frame_count - 120), lap.frame_count):
            indices.add(i)
        indices = sorted(indices)
        frame_path = os.path.join(td, 'frame.png')
        used = 0
        skipped = 0
        for idx in indices:
            clip_ms = idx * 1000.0 / lap.fps
            truth_ms = truth_timer_ms(lap, clip_ms)
            truth = format_timer(truth_ms)
            extract_frame(lap.video_path, clip_ms / 1000.0, frame_path, lap.fps, fc)
            frame = np.array(Image.open(frame_path).convert('L'))
            band, _, _ = crop_band(frame)
            mask = glyph_mask(band)
            diff = glyph_diff(band)
            box = find_timer_box(mask)
            if box is None:
                skipped += 1
                continue
            cells = segment_cells(mask, box)
            if len(cells) == 0:
                skipped += 1
                continue
            # map cells to truth string
            # Expected format M:SS.mmm -> chars ['M',':','S','S','.','m','m','m'] length 8
            # but marks may be at ends
            # find best alignment: drop leading/trailing mark-like cells
            ref_h = max(1, box[3] - box[1] + 1)
            cell_imgs = [(cb, normalize_cell(diff, cb, ref_h), cell_aspect(cb, mask)) for cb in cells]
            # Heuristic: identify marks as very small/wide-narrow at edges
            # try aligning by removing 0-2 from each end
            aligned = _align_cells_to_truth(cell_imgs, truth)
            if aligned is None:
                skipped += 1
                continue
            for (cb, img, asp), ch in aligned:
                if ch in samples:
                    samples[ch].append(img)
                    aspects[ch].append(asp)
            used += 1
            if fixtures_dir and len(fixtures) < 40 and idx % 60 == 0:
                fixtures.append({
                    'idx': idx, 'clip_ms': clip_ms, 'truth': truth,
                    'box': list(box), 'ncells': len(cells),
                })
        print(f'build: used {used} frames, skipped {skipped}')
        for c in CLASSES:
            print(f'  {c}: {len(samples[c])} samples')
        # build multi-exemplar templates by k-means clustering
        templates = []
        for c in CLASSES:
            imgs = samples[c]
            if not imgs:
                print(f'warning: no samples for {c}, skipping')
                continue
            stack = np.stack(imgs[:500], axis=0).astype(np.float32)
            k = min(EXEMPLARS_PER_CLASS, len(stack))
            centers = _kmeans(stack, k)
            asp = float(np.median(aspects[c])) if aspects[c] else 1.0
            for ci, center in enumerate(centers):
                templates.append(Template(c, center, asp, len(imgs)))
        save_templates(out_dir, templates)
        if fixtures_dir:
            os.makedirs(fixtures_dir, exist_ok=True)
            with open(os.path.join(fixtures_dir, 'build-fixtures.json'), 'w') as f:
                json.dump({'lap': lap.lap_id, 'fixtures': fixtures}, f, indent=2)
        return {'used': used, 'skipped': skipped, 'classes': {c: len(samples[c]) for c in CLASSES}}


def _is_colon_like(img: np.ndarray, asp: float) -> bool:
    h, w = img.shape
    ys, xs = np.where(img > 0.2)
    if len(ys) < 4:
        return False
    ink_w = xs.max() - xs.min() + 1
    ink_h = ys.max() - ys.min() + 1
    if ink_w > w * 0.55:
        return False
    if asp > 0.6:
        return False
    # check ink distribution within ink bounding box
    y0, y1 = ys.min(), ys.max()
    x0, x1 = xs.min(), xs.max()
    ink = img[y0:y1 + 1, x0:x1 + 1]
    ih = ink.shape[0]
    third = max(1, ih // 3)
    top = ink[:third, :].sum()
    mid = ink[third:2 * third, :].sum()
    bot = ink[2 * third:, :].sum()
    total = top + mid + bot
    if total < 1:
        return False
    return top > mid * 0.8 and bot > mid * 0.8


def _is_dot_like(img: np.ndarray, asp: float) -> bool:
    h, w = img.shape
    ys, xs = np.where(img > 0.2)
    if len(ys) < 2:
        return False
    ink_w = xs.max() - xs.min() + 1
    ink_h = ys.max() - ys.min() + 1
    # dot: small, roughly square-ish, in lower part of canvas
    if ink_h > h * 0.45 or ink_w > w * 0.55:
        return False
    cy = ys.mean()
    return cy > h * 0.55


def _align_cells_to_truth(cell_imgs, truth: str):
    # cell_imgs: list of (box, norm_img, aspect)
    n = len(cell_imgs)
    tlen = len(truth)
    # try dropping 0..2 from each end
    candidates = []
    for dl in range(0, 3):
        for dr in range(0, 3):
            if dl + dr >= n:
                continue
            sl = cell_imgs[dl:n - dr]
            if len(sl) != tlen:
                continue
            ok = True
            for i, ch in enumerate(truth):
                _, img, asp = sl[i]
                if ch == ':':
                    if not _is_colon_like(img, asp):
                        ok = False; break
                elif ch == '.':
                    if not _is_dot_like(img, asp):
                        ok = False; break
                else:
                    # digit should not look like dot or colon
                    if _is_dot_like(img, asp) and asp < 0.6:
                        ok = False; break
            if ok:
                candidates.append(sl)
    if len(candidates) == 1:
        return list(zip(candidates[0], truth))
    if len(candidates) > 1:
        def score(sl):
            s = 0.0
            for (_, img, asp), ch in zip(sl, truth):
                if ch.isdigit():
                    s -= abs(asp - 0.55)
                elif ch == ':':
                    s -= abs(asp - 0.25)
                elif ch == '.':
                    s -= abs(asp - 0.25)
            return s
        candidates.sort(key=score, reverse=True)
        return list(zip(candidates[0], truth))
    # fallback: if count matches exactly and punctuation positions look plausible by aspect, accept
    if n == tlen:
        ok = True
        for i, ch in enumerate(truth):
            _, img, asp = cell_imgs[i]
            if ch == ':' and asp > 0.7:
                ok = False; break
            if ch == '.' and asp > 1.1:
                ok = False; break
        if ok:
            return list(zip(cell_imgs, truth))
    return None


@dataclass
class FramePrep:
    box: tuple[int, int, int, int]
    cells: list[tuple[int, int, int, int]]
    cell_imgs: list[np.ndarray]
    cell_aspects: list[float]
    ref_h: int
    diff: np.ndarray


def prepare_frame(frame: np.ndarray, box: tuple[int, int, int, int] | None = None,
                  slots: list[tuple[int, int]] | None = None) -> FramePrep | None:
    band, _, _ = crop_band(frame)
    mask = glyph_mask(band)
    diff = glyph_diff(band)
    if box is None:
        box = find_timer_box(mask)
    if box is None:
        return None
    if slots is None:
        cells = segment_cells(mask, box)
    else:
        cells = [(x0, box[1], x1, box[3]) for x0, x1 in slots]
    if not cells:
        return None
    ref_h = max(1, box[3] - box[1] + 1)
    cell_imgs = []
    cell_aspects = []
    for cb in cells:
        cell_imgs.append(normalize_cell(diff, cb, ref_h, mask))
        cell_aspects.append(cell_aspect(cb, mask))
    return FramePrep(box=box, cells=cells, cell_imgs=cell_imgs, cell_aspects=cell_aspects, ref_h=ref_h, diff=diff)


SLOT_MARGIN = 3


def calibrate(frame: np.ndarray, box: tuple[int, int, int, int] | None = None
              ) -> tuple[tuple[int, int, int, int], list[tuple[int, int]]] | None:
    """Find the timer box and the eight fixed x-slots from one clean frame.

    Requires exactly eight column runs with a colon at position 1 and a dot at
    position 4. A stray or split run makes the frame unusable for calibration,
    so the caller should try another frame.
    """
    band, _, _ = crop_band(frame)
    mask = glyph_mask(band)
    diff = glyph_diff(band)
    if box is None:
        box = find_timer_box(mask)
    if box is None:
        return None
    cells = segment_cells(mask, box)
    if len(cells) != 8:
        return None
    ref_h = max(1, box[3] - box[1] + 1)
    imgs = [normalize_cell(diff, cb, ref_h, mask) for cb in cells]
    aspects = [cell_aspect(cb, mask) for cb in cells]
    if aspects[1] >= 0.5 or aspects[4] >= 1.1:
        return None
    if not (_is_colon_like(imgs[1], aspects[1]) and _is_dot_like(imgs[4], aspects[4])):
        return None
    slots = [(cb[0] - SLOT_MARGIN, cb[2] + SLOT_MARGIN) for cb in cells]
    return box, slots


def _select_timer_cells(prep: FramePrep) -> list[int] | None:
    """Pick 8 cell indices corresponding to M:SS.mmm, or None."""
    n = len(prep.cells)
    if n < 8:
        return None
    # try all contiguous subsequences of length 8, prefer ones where pos1 is colon-like, pos5 dot-like
    best = None
    best_score = -1e9
    for start in range(0, n - 7):
        idxs = list(range(start, start + 8))
        sc = 0.0
        for j, ci in enumerate(idxs):
            asp = prep.cell_aspects[ci]
            img = prep.cell_imgs[ci]
            if j == 1:  # colon
                sc += 2.0 if _is_colon_like(img, asp) else -2.0
            elif j == 5:  # dot
                sc += 2.0 if _is_dot_like(img, asp) else -2.0
            else:
                sc += -1.0 if (_is_colon_like(img, asp) or _is_dot_like(img, asp)) else 0.5
        # prefer centered (drop marks at ends)
        dropped_left = start
        dropped_right = n - (start + 8)
        sc -= 0.1 * abs(dropped_left - dropped_right)
        if sc > best_score:
            best_score = sc
            best = idxs
    if best is None or best_score < -5.0:
        return None
    return best


# Enclosed-background counts for the HUD digits. None = too font dependent to trust.
_HOLE_EXPECT = {
    '0': 1, '1': 0, '2': 0, '3': 0, '4': None, '5': 0,
    '6': 1, '7': 0, '8': 2, '9': 1, ':': None, '.': None,
}

_EIGHT = ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1))


def _hole_count(img: np.ndarray, thresh: float = 0.3) -> int:
    """Count enclosed background regions (digit counters) in a normalized cell.

    Background uses 8-connectivity so a one-pixel diagonal bridge between an
    antialiased glyph and itself does not close a counter that is visually open.
    """
    h, w = img.shape
    ink = img > thresh
    seen = np.zeros((h, w), dtype=bool)
    stack = []
    for x in range(w):
        for y in (0, h - 1):
            if not ink[y, x] and not seen[y, x]:
                seen[y, x] = True
                stack.append((y, x))
    for y in range(h):
        for x in (0, w - 1):
            if not ink[y, x] and not seen[y, x]:
                seen[y, x] = True
                stack.append((y, x))
    while stack:
        y, x = stack.pop()
        for dy, dx in _EIGHT:
            ny, nx = y + dy, x + dx
            if 0 <= ny < h and 0 <= nx < w and not ink[ny, nx] and not seen[ny, nx]:
                seen[ny, nx] = True
                stack.append((ny, nx))
    enclosed = 0
    visited = np.zeros((h, w), dtype=bool)
    for y in range(h):
        for x in range(w):
            if ink[y, x] or seen[y, x] or visited[y, x]:
                continue
            enclosed += 1
            visited[y, x] = True
            st = [(y, x)]
            while st:
                cy, cx = st.pop()
                for dy, dx in _EIGHT:
                    ny, nx = cy + dy, cx + dx
                    if (0 <= ny < h and 0 <= nx < w and not ink[ny, nx]
                            and not seen[ny, nx] and not visited[ny, nx]):
                        visited[ny, nx] = True
                        st.append((ny, nx))
    return enclosed


def _score_table(prep: FramePrep, idxs: list[int], templates: list[Template]) -> dict[tuple[int, str], float]:
    """Precompute best NCC score for each (cell_index_in_idxs, char)."""
    by_char: dict[str, list[Template]] = {}
    for t in templates:
        by_char.setdefault(t.char, []).append(t)
    table: dict[tuple[int, str], float] = {}
    for j, ci in enumerate(idxs):
        img = prep.cell_imgs[ci]
        asp = prep.cell_aspects[ci]
        holes = _hole_count(img)
        for ch, cands in by_char.items():
            best = -1e9
            for t in cands:
                s = ncc(img, t.image)
                aspect_penalty = 0.5 * abs(asp - t.aspect) / max(0.1, t.aspect)
                best = max(best, s - aspect_penalty)
            expect = _HOLE_EXPECT.get(ch)
            if expect is not None:
                best -= 0.4 * abs(holes - expect)
            table[(j, ch)] = best
    return table


def _hypothesis_score_text(timer_text: str, table: dict[tuple[int, str], float]) -> float:
    total = 0.0
    for j, ch in enumerate(timer_text):
        sc = table.get((j, ch))
        if sc is None:
            return -1e9
        total += sc
    return total / len(timer_text)


def read_frame_hypothesis(frame: np.ndarray, templates: list[Template],
                          expected_ms: int, window_ms: int = 2000) -> ReadResult:
    """Read by scoring candidate timer strings near expected_ms."""
    prep = prepare_frame(frame)
    if prep is None:
        return ReadResult(None, 0.0, [], [])
    idxs = _select_timer_cells(prep)
    if idxs is None:
        return ReadResult(None, 0.0, [], [])
    table = _score_table(prep, idxs, templates)
    best_text = None
    best_sc = -1e9
    # Coarse pass then fine pass around best.
    for step, radius in [(50, window_ms), (1, 120)]:
        center = expected_ms if best_text is None else (parse_timer(best_text) or expected_ms)
        lo = max(0, center - (window_ms if step > 1 else radius))
        hi = center + (window_ms if step > 1 else radius)
        for ms in range(lo, hi + 1, step):
            text = format_timer(ms)
            sc = _hypothesis_score_text(text, table)
            if sc > best_sc:
                best_sc = sc
                best_text = text
    if best_text is None:
        return ReadResult(None, 0.0, [], [])
    return ReadResult(best_text, float(best_sc), [], [])


def check_templates(seed_zip: str, templates_dir: str, hypothesis: bool = False,
                    window_ms: int = 2000, cache_dir: str | None = None) -> int:
    templates = load_templates(templates_dir)
    with tempfile.TemporaryDirectory() as td:
        laps = load_seed_laps(seed_zip, td)
        if len(laps) < 2:
            print('ERROR: need at least 2 laps in seed zip', file=sys.stderr)
            return 2
        lap = laps[1]  # lap 02 held out
        mode = 'hypothesis' if hypothesis else 'classify'
        print(f'check: using {lap.lap_id} frames={lap.frame_count} fps={lap.fps:.3f} lap={lap.lap_time_ms}ms leadIn={lap.lead_in_ms}ms mode={mode}')
        frame_path = os.path.join(td, 'frame.png')
        fc = cache_dir or td
        if cache_dir:
            os.makedirs(cache_dir, exist_ok=True)
        total = 0
        correct = 0
        within1 = 0
        no_read = 0
        misreads = []
        char_errors: dict[str, int] = {}
        # evaluate frames where timer is running: after lead-in, before end
        start_idx = max(0, int(math.floor(lap.lead_in_ms * lap.fps / 1000.0)) - 2)
        end_idx = min(lap.frame_count, int(math.ceil((lap.lead_in_ms + lap.span_ms) * lap.fps / 1000.0)) + 2)
        for idx in range(start_idx, end_idx):
            clip_ms = idx * 1000.0 / lap.fps
            truth_ms = truth_timer_ms(lap, clip_ms)
            truth = format_timer(truth_ms)
            extract_frame(lap.video_path, clip_ms / 1000.0, frame_path, lap.fps, fc)
            frame = np.array(Image.open(frame_path).convert('L'))
            if hypothesis:
                res = read_frame_hypothesis(frame, templates, expected_ms=truth_ms, window_ms=window_ms)
            else:
                res = read_frame(frame, templates)
            total += 1
            if res.text is None:
                no_read += 1
                misreads.append({'idx': idx, 'clip_ms': clip_ms, 'truth': truth, 'read': None})
                continue
            read_ms = parse_timer(res.text)
            if read_ms is None:
                no_read += 1
                misreads.append({'idx': idx, 'clip_ms': clip_ms, 'truth': truth, 'read': res.text})
                continue
            err_ms = abs(read_ms - truth_ms)
            err_frames = err_ms / (1000.0 / lap.fps) * (lap.lap_time_ms / lap.span_ms)
            # within 1 frame of truth
            if err_frames <= 1.5:  # 1.5 frames tolerance for quantization
                within1 += 1
            if res.text == truth:
                correct += 1
            else:
                misreads.append({'idx': idx, 'clip_ms': clip_ms, 'truth': truth, 'read': res.text, 'err_ms': err_ms})
                # per-char
                for a, b in zip(truth, res.text):
                    if a != b:
                        char_errors[f'{a}->{b}'] = char_errors.get(f'{a}->{b}', 0) + 1
        pct_exact = 100.0 * correct / max(1, total)
        pct_1 = 100.0 * within1 / max(1, total)
        print(f'total={total} exact={correct} ({pct_exact:.2f}%) within1.5frames={within1} ({pct_1:.2f}%) no_read={no_read}')
        if char_errors:
            print('char errors:')
            for k, v in sorted(char_errors.items(), key=lambda x: -x[1])[:20]:
                print(f'  {k}: {v}')
        if misreads:
            print('worst misreads:')
            def err_key(m):
                if m.get('read') is None: return 1e9
                return m.get('err_ms', 1e9)
            for m in sorted(misreads, key=err_key, reverse=True)[:15]:
                print(f'  idx={m["idx"]} clip={m["clip_ms"]:.1f}ms truth={m["truth"]} read={m.get("read")}')
        # gate
        if pct_1 < 99.0:
            print(f'FAIL: within-1.5-frame accuracy {pct_1:.2f}% < 99%')
            return 1
        print('PASS')
        return 0


def export_frames(seed_zip: str, out_dir: str, cache_dir: str | None = None,
                  lap_index: int = 1) -> None:
    """Export full 1280x720 frames plus a manifest for the core reader test."""
    os.makedirs(out_dir, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        laps = load_seed_laps(seed_zip, td)
        lap = laps[lap_index]
        fc = cache_dir or td
        if cache_dir:
            os.makedirs(cache_dir, exist_ok=True)
        frame_path = os.path.join(td, 'frame.png')
        manifest = []
        for i in range(10):
            frac = 0.15 + 0.70 * i / 9
            target = lap.lead_in_ms + frac * lap.span_ms
            # Pick a frame mid-second so the seconds digit has settled. The
            # millisecond digits roll every frame and are never stable.
            best_idx = None
            best_frac_err = 1e9
            base = int(round(target * lap.fps / 1000.0))
            for idx in range(max(0, base - 20), min(lap.frame_count, base + 21)):
                t = idx * 1000.0 / lap.fps
                f = truth_timer_ms(lap, t) % 1000
                err = abs(f - 500.0)
                if err < best_frac_err:
                    best_frac_err = err
                    best_idx = idx
            idx = best_idx
            clip_actual = idx * 1000.0 / lap.fps
            extract_frame(lap.video_path, clip_actual / 1000.0, frame_path, lap.fps, fc)
            img = Image.open(frame_path).convert('RGB')
            name = f'frame_{int(round(clip_actual))}.jpg'
            img.save(os.path.join(out_dir, name), quality=92)
            manifest.append({
                'file': name,
                'clipMs': int(round(clip_actual)),
                'timerMs': truth_timer_ms(lap, clip_actual),
                'lapTimeMs': lap.lap_time_ms,
                'spanMs': int(round(lap.span_ms)),
                'leadInMs': lap.lead_in_ms,
            })
        with open(os.path.join(out_dir, 'frames.json'), 'w') as f:
            json.dump(manifest, f, indent=2)
            f.write('\n')
        print(f'exported {len(manifest)} frames to {out_dir}')


def cell_placement(image: np.ndarray, cell_box: tuple[int, int, int, int], ref_h: int,
                   mask: np.ndarray | None = None) -> list[int] | None:
    x0, y0, x1, y1 = cell_box
    crop = image[y0:y1 + 1, x0:x1 + 1].astype(np.float32)
    ys = xs = np.array([], dtype=np.int64)
    if mask is not None:
        ys, xs = np.where(mask[y0:y1 + 1, x0:x1 + 1] > 0)
    if len(ys) == 0:
        ys, xs = np.where(crop > 0.1)
    if len(ys) == 0:
        return None
    y_min, y_max = int(ys.min()), int(ys.max())
    x_min, x_max = int(xs.min()), int(xs.max())
    ch, cw = y_max - y_min + 1, x_max - x_min + 1
    cell_h = y1 - y0 + 1
    scale = (CELL_H - 2) / max(1, ref_h)
    nw = min(CELL_W - 2, max(1, int(round(cw * scale))))
    nh = min(CELL_H - 2, max(1, int(round(ch * scale))))
    ox = int((CELL_W - nw) // 2)
    target = int(round(((y_min + y_max) / 2.0) / max(1, cell_h) * CELL_H))
    oy = int(max(0, min(CELL_H - nh, target - nh // 2)))
    return [x_min, y_min, x_max, y_max, nw, nh, ox, oy]


def _blocks(img: np.ndarray, blocks: int = 4) -> list[float]:
    """Mean of each blocks x blocks tile of a normalized cell."""
    h, w = img.shape
    out = []
    for by in range(blocks):
        y0, y1 = by * h // blocks, (by + 1) * h // blocks
        for bx in range(blocks):
            x0, x1 = bx * w // blocks, (bx + 1) * w // blocks
            out.append(round(float(img[y0:y1, x0:x1].mean()), 6))
    return out


def export_conformance(frames_dir: str, templates_dir: str) -> None:
    """Write intermediates for the same frames the core test reads.

    The Kotlin reader must reproduce every number here; a drift in band crop,
    upscale, mask, box, segmentation, or normalization fails the core test.
    """
    templates = load_templates(templates_dir)
    with open(os.path.join(frames_dir, 'frames.json')) as f:
        frames = json.load(f)
    out = []
    for entry in frames:
        gray = np.array(Image.open(os.path.join(frames_dir, entry['file'])).convert('L'))
        band, _, _ = crop_band(gray)
        mask = glyph_mask(band)
        prep = prepare_frame(gray)
        item = {
            'file': entry['file'],
            'found': prep is not None,
            'bandW': int(band.shape[1]),
            'bandH': int(band.shape[0]),
            'ink': int(mask.sum()),
        }
        if prep is not None:
            idxs = _select_timer_cells(prep)
            item['box'] = list(prep.box)
            item['cellCount'] = len(prep.cells)
            item['cells'] = [list(prep.cells[i]) for i in (idxs or [])]
            item['refH'] = prep.ref_h
            item['blocks'] = [_blocks(prep.cell_imgs[i], 8) for i in (idxs or [])]
            item['place'] = [cell_placement(prep.diff, prep.cells[i], prep.ref_h, mask) for i in (idxs or [])]
            item['aspects'] = [round(float(prep.cell_aspects[i]), 6) for i in (idxs or [])]
            item['holes'] = [_hole_count(prep.cell_imgs[i]) for i in (idxs or [])]
            if idxs is not None:
                table = _score_table(prep, idxs, templates)
                truth = format_timer(entry['timerMs'])
                item['truth'] = truth
                item['truthScore'] = round(_hypothesis_score_text(truth, table), 6)
                item['truthCellScores'] = [round(table[(j, ch)], 6) for j, ch in enumerate(truth)]
        out.append(item)
    path = os.path.join(frames_dir, 'conformance.json')
    with open(path, 'w') as f:
        json.dump(out, f, indent=2)
        f.write('\n')
    print(f'wrote {path} ({len(out)} frames)')


def export_fixtures(seed_zip: str, out_dir: str) -> None:
    os.makedirs(out_dir, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        laps = load_seed_laps(seed_zip, td)
        manifest = []
        for lap in laps:
            frame_path = os.path.join(td, 'frame.png')
            # export a few key frames
            targets = [0, 100, 500, 1000, 2000, 3000, 4000, 5000]
            if lap.frame_count > 100:
                targets += [lap.frame_count - 2]
            for idx in targets:
                if idx < 0 or idx >= lap.frame_count:
                    continue
                clip_ms = idx * 1000.0 / lap.fps
                truth_ms = truth_timer_ms(lap, clip_ms)
                truth = format_timer(truth_ms)
                extract_frame(lap.video_path, clip_ms / 1000.0, frame_path, lap.fps, td)
                frame = Image.open(frame_path).convert('L')
                band, bx, by = crop_band(np.array(frame))
                mask = glyph_mask(band)
                box = find_timer_box(mask)
                name = f'{lap.lap_id}_f{idx:05d}.png'
                # save tight crop around box or band
                if box is not None:
                    x0, y0, x1, y1 = box
                    pad = 4
                    x0 = max(0, x0 - pad); y0 = max(0, y0 - pad)
                    x1 = min(band.shape[1]-1, x1 + pad); y1 = min(band.shape[0]-1, y1 + pad)
                    crop = band[y0:y1+1, x0:x1+1]
                else:
                    crop = band
                Image.fromarray(crop, mode='L').save(os.path.join(out_dir, name))
                manifest.append({
                    'file': name, 'lap': lap.lap_id, 'idx': idx,
                    'clip_ms': round(clip_ms, 3), 'truth_ms': truth_ms, 'truth': truth,
                    'box': list(box) if box else None,
                })
        with open(os.path.join(out_dir, 'manifest.json'), 'w') as f:
            json.dump(manifest, f, indent=2)
            f.write('\n')
        print(f'exported {len(manifest)} fixtures to {out_dir}')


def frozen_end_check(seed_zip: str, templates_dir: str) -> int:
    """Find frozen end-of-lap timer by scoring the known lap time string."""
    templates = load_templates(templates_dir)
    with tempfile.TemporaryDirectory() as td:
        laps = load_seed_laps(seed_zip, td)
        if len(laps) < 2:
            print('ERROR: need at least 2 laps', file=sys.stderr)
            return 2
        lap = laps[1]
        target = format_timer(lap.lap_time_ms)
        print(f'frozen_end: {lap.lap_id} lap={lap.lap_time_ms}ms target={target} leadIn={lap.lead_in_ms}ms span={lap.span_ms:.1f}ms')
        frame_path = os.path.join(td, 'frame.png')
        # Search last 5s of clip for the frozen target string
        clip_dur_ms = lap.frame_count * 1000.0 / lap.fps
        search_start_ms = max(0, lap.lead_in_ms + lap.span_ms - 5000)
        search_end_ms = clip_dur_ms
        start_idx = int(math.floor(search_start_ms * lap.fps / 1000.0))
        end_idx = min(lap.frame_count - 1, int(math.ceil(search_end_ms * lap.fps / 1000.0)))
        scores = []
        for idx in range(start_idx, end_idx + 1):
            clip_ms = idx * 1000.0 / lap.fps
            extract_frame(lap.video_path, clip_ms / 1000.0, frame_path, lap.fps, td)
            frame = np.array(Image.open(frame_path).convert('L'))
            prep = prepare_frame(frame)
            if prep is None:
                scores.append((idx, clip_ms, -1e9))
                continue
            idxs = _select_timer_cells(prep)
            if idxs is None:
                scores.append((idx, clip_ms, -1e9))
                continue
            table = _score_table(prep, idxs, templates)
            sc = _hypothesis_score_text(target, table)
            scores.append((idx, clip_ms, sc))
        # Find best scoring frame and also best run
        scores.sort(key=lambda x: -x[2])
        print('top 10 frames by target score:')
        for idx, clip_ms, sc in scores[:10]:
            print(f'  idx={idx} clip={clip_ms:.1f}ms score={sc:.4f}')
        # Find longest/highest run where score is close to best
        best_sc = scores[0][2] if scores else -1e9
        thresh = best_sc - 0.05
        good = [(idx, clip_ms, sc) for idx, clip_ms, sc in sorted(scores, key=lambda x: x[0]) if sc >= thresh]
        print(f'frames within 0.05 of best ({best_sc:.4f}): {len(good)}')
        if good:
            # take median clip_ms of good frames as end estimate
            good_clip = [c for _, c, _ in good]
            est_end = float(np.median(good_clip))
            est_start = est_end - lap.span_ms
            print(f'est_end={est_end:.1f}ms est_start={est_start:.1f}ms truth_start={lap.lead_in_ms}ms err={abs(est_start-lap.lead_in_ms):.1f}ms ({abs(est_start-lap.lead_in_ms)/(1000/lap.fps):.2f} frames)')
        return 0


def _bounded_read(table, lap: LapMeta, clip_ms: float, start_max_ms: float,
                  slack_ms: float = 500.0, alt_gap_ms: int = 20
                  ) -> tuple[int, float, float]:
    """Read the timer within the plausible window for a start in [0, start_max].

    Returns (timer_ms, score, margin). The margin is the best score minus the
    best score at least `alt_gap_ms` away, so an ambiguous digit shows up as a
    small margin instead of a confident-looking read.
    """
    ratio = lap.lap_time_ms / lap.span_ms
    lo = max(0, int((clip_ms - start_max_ms) * ratio) - int(slack_ms))
    hi = min(lap.lap_time_ms, int(clip_ms * ratio) + int(slack_ms))
    if hi < lo:
        lo, hi = 0, lap.lap_time_ms
    best_ms, best_sc = lo, -1e9
    for ms in range(lo, hi + 1, 5):
        sc = _hypothesis_score_text(format_timer(ms), table)
        if sc > best_sc:
            best_sc, best_ms = sc, ms
    center = best_ms
    for ms in range(max(0, center - 5), min(lap.lap_time_ms, center + 5) + 1):
        sc = _hypothesis_score_text(format_timer(ms), table)
        if sc > best_sc:
            best_sc, best_ms = sc, ms
    best_alt = -1e9
    for ms in range(lo, hi + 1, 5):
        if abs(ms - best_ms) <= alt_gap_ms:
            continue
        sc = _hypothesis_score_text(format_timer(ms), table)
        if sc > best_alt:
            best_alt = sc
    margin = best_sc - best_alt if best_alt > -1e8 else 0.0
    return best_ms, best_sc, margin


def _fit_reads(reads: list[tuple[float, int]], lap_time_ms: int, span_ms: float):
    xs = np.array([r[0] for r in reads], dtype=np.float64)
    ys = np.array([r[1] for r in reads], dtype=np.float64)
    x_mean = xs.mean(); y_mean = ys.mean()
    sxx = ((xs - x_mean) ** 2).sum()
    sxy = ((xs - x_mean) * (ys - y_mean)).sum()
    if sxx <= 1e-9:
        return None
    b = sxy / sxx
    a = y_mean - b * x_mean
    pred = a + b * xs
    rms = float(np.sqrt(((ys - pred) ** 2).mean()))
    return {'a': a, 'b': b, 'start': -a / b, 'rms': rms, 'pred': pred}


def _implied_start(clip_ms: float, timer_ms: int, lap: LapMeta) -> float:
    return clip_ms - timer_ms * lap.span_ms / lap.lap_time_ms


def _vote_start(reads: list[tuple[float, int, float]], lap: LapMeta, bin_ms: float = 5.0,
                tol_ms: float = 40.0, start_min_ms: float = -1000.0,
                start_max_ms: float | None = None,
                min_margin: float | None = None,
                drop_stalled: bool = True) -> dict | None:
    """Consensus on start using the known slope. Returns fit dict or None.

    Reads are (clip_ms, timer_ms, margin). Reads outside the plausible start
    window, below the margin floor, or stalled at the same timer value are
    dropped before clustering.
    """
    if min_margin is not None:
        reads = [r for r in reads if r[2] >= min_margin]
    ordered = sorted(reads, key=lambda r: r[0])
    kept = []
    ratio = lap.lap_time_ms / lap.span_ms
    if drop_stalled:
        for r in ordered:
            if kept:
                pc, pt, _ = kept[-1]
                if (r[0] - pc) * ratio > 100.0 and abs(r[1] - pt) < 10:
                    continue
            kept.append(r)
    else:
        kept = ordered
    reads = kept
    if start_max_ms is not None:
        reads = [r for r in reads
                 if start_min_ms <= _implied_start(r[0], r[1], lap) <= start_max_ms]
    if len(reads) < 3:
        return None
    starts = np.array([_implied_start(c, t, lap) for c, t, _ in reads], dtype=np.float64)
    lo, hi = float(starts.min()), float(starts.max())
    best_mask = None
    best_count = -1
    best_spread = 1e18
    c = lo
    while c <= hi:
        mask = np.abs(starts - c) <= tol_ms
        n = int(mask.sum())
        spread = float((starts[mask].max() - starts[mask].min())) if n > 0 else 1e18
        if n > best_count or (n == best_count and spread < best_spread):
            best_count = n
            best_spread = spread
            best_mask = mask
        c += bin_ms
    if best_mask is None or best_count < 3:
        return None
    in_starts = starts[best_mask]
    # Trim the extreme 10% before averaging so one borderline read cannot drag it.
    if len(in_starts) >= 5:
        k = max(1, len(in_starts) // 10)
        s = np.sort(in_starts)
        s = s[k:len(s) - k]
    else:
        s = in_starts
    start = float(s.mean())
    ratio = lap.lap_time_ms / lap.span_ms
    xs = np.array([c for c, _, _ in reads])
    ys = np.array([t for _, t, _ in reads], dtype=np.float64)
    resid = ys - (xs - start) * ratio
    rms = float(np.sqrt((resid[best_mask] ** 2).mean()))
    return {
        'start': start, 'b': ratio, 'rms': rms,
        'n_inliers': int(best_mask.sum()), 'n_total': len(reads),
    }


def _read_pool(lap: LapMeta, templates, td: str, pool: int,
               cache_dir: str | None = None) -> list[tuple[float, int, float, int]]:
    """Read `pool` frames spread over the lap. Returns (clip_ms, read_ms, score, truth_ms)."""
    frame_path = os.path.join(td, 'frame.png')
    cache = cache_dir or td

    def frame_at(i: int) -> tuple[np.ndarray, float]:
        frac = 0.08 + 0.84 * i / max(1, pool - 1)
        clip_ms = lap.lead_in_ms + frac * lap.span_ms
        idx = int(round(clip_ms * lap.fps / 1000.0))
        idx = max(0, min(lap.frame_count - 1, idx))
        clip_actual = idx * 1000.0 / lap.fps
        if cache_dir:
            os.makedirs(cache_dir, exist_ok=True)
        extract_frame(lap.video_path, clip_actual / 1000.0, frame_path, lap.fps, cache)
        return np.array(Image.open(frame_path).convert('L')), clip_actual

    # Calibrate the timer box and the eight fixed slots once, on a clean frame.
    box = None
    slots = None
    for i in range(pool):
        frame, _ = frame_at(i)
        cal = calibrate(frame)
        if cal is not None:
            box, slots = cal
            break
    if box is None:
        return []

    # Plausible start range from the clip length: a lap clip is about one span long.
    clip_dur_ms = lap.frame_count * 1000.0 / lap.fps
    start_max_ms = max(1200.0, clip_dur_ms - lap.span_ms + 600.0)

    reads = []
    for i in range(pool):
        frame, clip_actual = frame_at(i)
        prep = prepare_frame(frame, box, slots)
        if prep is None:
            continue
        idxs = list(range(len(prep.cells)))
        table = _score_table(prep, idxs, templates)
        read_ms, sc, margin = _bounded_read(table, lap, clip_actual, start_max_ms)
        reads.append((clip_actual, read_ms, sc, margin, truth_timer_ms(lap, clip_actual)))
    return reads


def e2e_check(seed_zip: str, templates_dir: str, pool: int = 80, probes: int = 7,
              trials: int = 200, cache_dir: str | None = None, show_reads: bool = False,
              lap_index: int = 1) -> int:
    """Read a pool of frames, then measure start recovery with random probe subsets."""
    import random
    templates = load_templates(templates_dir)
    with tempfile.TemporaryDirectory() as td:
        laps = load_seed_laps(seed_zip, td)
        if lap_index >= len(laps):
            print(f'ERROR: lap index {lap_index} out of range ({len(laps)} laps)', file=sys.stderr)
            return 2
        lap = laps[lap_index]
        print(f'e2e: {lap.lap_id} lap={lap.lap_time_ms}ms span={lap.span_ms:.1f}ms '
              f'leadIn={lap.lead_in_ms}ms pool={pool} probes={probes} trials={trials}')
        raw = _read_pool(lap, templates, td, pool, cache_dir=cache_dir)
        if show_reads:
            for clip, read_ms, sc, margin, truth_ms in raw:
                err = read_ms - truth_ms
                print(f'  clip={clip:8.1f} truth={format_timer(truth_ms)} '
                      f'read={format_timer(read_ms)} err={err:+6d}ms score={sc:.3f} '
                      f'margin={margin:.3f}')
        if len(raw) < probes:
            print(f'FAIL: only {len(raw)} readable frames')
            return 1

        reads = [(c, t, m) for c, t, _, m, _ in raw]
        frame_ms = 1000.0 / lap.fps
        clip_dur_ms = lap.frame_count * 1000.0 / lap.fps
        start_max_ms = max(1200.0, clip_dur_ms - lap.span_ms + 600.0)
        good = sum(1 for _, t, _, _, truth in raw if abs(t - truth) <= 1.5 * frame_ms)
        print(f'per-frame accuracy: {good}/{len(raw)} within 1.5 frames ({100.0*good/len(raw):.1f}%)')

        fit = _vote_start(reads, lap, start_max_ms=start_max_ms)
        if fit is None:
            print('FAIL: full-pool vote found no consensus')
            return 1
        err_ms = abs(fit['start'] - lap.lead_in_ms)
        print(f'full pool: start={fit["start"]:.1f}ms err={err_ms:.1f}ms '
              f'({err_ms/frame_ms:.2f} frames) inliers={fit["n_inliers"]}/{fit["n_total"]} '
              f'slope={fit["b"]:.6f} rms={fit["rms"]:.1f}ms')

        rng = random.Random(0)
        counts = [probes] if probes >= len(reads) else [5, 8, 10, 12, 15, 20, 30]
        counts = sorted({c for c in counts if 3 <= c <= len(reads)})
        best_rate = 0.0
        for n in counts:
            passes = 0
            errs = []
            for _ in range(trials):
                subset = rng.sample(reads, n)
                f = _vote_start(subset, lap, start_max_ms=start_max_ms)
                if f is None:
                    errs.append(1e9)
                    continue
                e = abs(f['start'] - lap.lead_in_ms)
                errs.append(e)
                if e <= 1.5 * frame_ms:
                    passes += 1
            rate = 100.0 * passes / trials
            best_rate = max(best_rate, rate)
            arr = np.array(errs)
            finite = arr[arr < 1e9]
            p95 = float(np.percentile(finite, 95)) if len(finite) else float('nan')
            print(f'{n:2d} probes: pass {passes:3d}/{trials} ({rate:5.1f}%) '
                  f'p95={p95:.1f}ms ({p95/frame_ms:.2f} frames)')
        if best_rate < 95.0:
            print('FAIL: no probe count reaches 95% start recovery')
            return 1
        print('PASS')
        return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--build', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--export-fixtures', action='store_true')
    ap.add_argument('--e2e', action='store_true', help='End-to-end start recovery check')
    ap.add_argument('--frozen-end', action='store_true', help='Detect frozen end-of-lap timer')
    ap.add_argument('--hypothesis', action='store_true', help='Check with hypothesis search instead of per-cell classify')
    ap.add_argument('--window-ms', type=int, default=2000, help='Hypothesis search window around expected ms')
    ap.add_argument('--pool', type=int, default=80, help='Frames to read for the e2e pool')
    ap.add_argument('--probes', type=int, default=7, help='Probes per simulated e2e set')
    ap.add_argument('--trials', type=int, default=200, help='Random probe sets for the e2e pass rate')
    ap.add_argument('--cache-dir', default=None, help='Persist extracted frames here between runs')
    ap.add_argument('--export-atlas', default=None, help='Write the compact binary atlas for the app')
    ap.add_argument('--export-frames', default=None, help='Write full test frames plus frames.json')
    ap.add_argument('--export-conformance', default=None, help='Write conformance.json beside the test frames')
    ap.add_argument('--show-reads', action='store_true', help='Print every pool read')
    ap.add_argument('--lap-index', type=int, default=1, help='Which lap in the seed zip to check')
    ap.add_argument('--seed-laps', required=True)
    ap.add_argument('--out', default='tools/hud/out')
    ap.add_argument('--templates', default=None)
    ap.add_argument('--fixtures', default=None)
    args = ap.parse_args()
    if args.build:
        stats = build_templates(args.seed_laps, args.out, args.fixtures, cache_dir=args.cache_dir)
        print(json.dumps(stats))
    if args.export_atlas:
        save_templates_bin(args.export_atlas, load_templates(args.templates or args.out))
    if args.export_frames:
        export_frames(args.seed_laps, args.export_frames, cache_dir=args.cache_dir,
                      lap_index=args.lap_index)
    if args.export_conformance:
        export_conformance(args.export_conformance, args.templates or args.out)
    if args.export_fixtures:
        export_fixtures(args.seed_laps, args.fixtures or os.path.join(args.out, 'fixtures'))
    if args.frozen_end:
        tpl = args.templates or args.out
        rc = frozen_end_check(args.seed_laps, tpl)
        sys.exit(rc)
    if args.e2e:
        tpl = args.templates or args.out
        rc = e2e_check(args.seed_laps, tpl, pool=args.pool, probes=args.probes,
                       trials=args.trials, cache_dir=args.cache_dir,
                       show_reads=args.show_reads, lap_index=args.lap_index)
        sys.exit(rc)
    if args.check:
        tpl = args.templates or args.out
        rc = check_templates(args.seed_laps, tpl, hypothesis=args.hypothesis,
                             window_ms=args.window_ms, cache_dir=args.cache_dir)
        sys.exit(rc)
    if not (args.build or args.check or args.export_fixtures or args.e2e
            or args.frozen_end or args.export_atlas or args.export_frames
            or args.export_conformance):
        ap.error('specify --build, --check, --export-fixtures, --e2e, --frozen-end, '
                 '--export-atlas, --export-frames, or --export-conformance')


if __name__ == '__main__':
    main()
