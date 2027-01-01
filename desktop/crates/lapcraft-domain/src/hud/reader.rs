use super::glyphs::HudGlyphs;
use super::sync::HudRead;

pub const UPSCALE: i32 = 4;
pub const BLUR_RADIUS: i32 = 12;
pub const MASK_THRESHOLD: i32 = 30;
pub const DIFF_SCALE: f32 = 80.0;
pub const TIMER_CELLS: usize = 8;
pub const CELL_W: i32 = 40;
pub const CELL_H: i32 = 48;
const BAND_X0: f32 = 0.36;
const BAND_X1: f32 = 0.64;
const BAND_Y0: f32 = 0.16;
const BAND_Y1: f32 = 0.32;
pub const SLOT_MARGIN: i32 = 3;
pub const ALT_GAP_MS: i32 = 20;
const TIMER_INK_THRESHOLD: f32 = 0.2;
const MIN_CELL_INK_PIXELS: usize = 8;
const MIN_INKED_CELLS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calibration {
    pub bounds: HudBox,
    pub slots: Vec<HudBox>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub min_x: i32,
    pub min_y: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub nw: i32,
    pub nh: i32,
    pub ox: i32,
    pub oy: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    pub bounds: HudBox,
    pub cell_imgs: Vec<Vec<f32>>,
    pub cell_aspects: Vec<f32>,
    pub holes: Vec<i32>,
    pub cell_count: usize,
    pub cells: Vec<HudBox>,
    pub band_width: i32,
    pub band_height: i32,
    pub band_ink: i32,
    pub placements: Vec<Placement>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Read {
    pub timer_ms: i32,
    pub score: f32,
    pub margin: f32,
}

struct Band {
    width: i32,
    height: i32,
    mask: Vec<u8>,
    diff: Vec<f32>,
}

struct Norm {
    img: Vec<f32>,
    placement: Placement,
}

struct Filter {
    start: i32,
    weights: Vec<f32>,
}

pub fn gray_from_rgba(rgba: &[u8], width: i32, height: i32) -> Vec<i32> {
    let count = (width.max(0) * height.max(0)) as usize;
    let mut gray = Vec::with_capacity(count);
    for index in 0..count {
        let base = index * 4;
        if base + 2 >= rgba.len() {
            break;
        }
        let r = i32::from(rgba[base]);
        let g = i32::from(rgba[base + 1]);
        let b = i32::from(rgba[base + 2]);
        gray.push((r * 299 + g * 587 + b * 114) / 1_000);
    }
    gray
}

pub fn format_timer(ms: i32) -> String {
    let minutes = ms / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{minutes}:{seconds:02}.{millis:03}")
}

pub fn prepare(
    gray: &[i32],
    width: i32,
    height: i32,
    bounds: Option<HudBox>,
    slots: Option<&[HudBox]>,
) -> Option<Prepared> {
    let band = build_band(gray, width, height)?;
    let uw = band.width;
    let uh = band.height;
    let bounds = match bounds {
        Some(bounds) => bounds,
        None => find_timer_box(&band.mask, uw, uh)?,
    };
    let cells = match slots {
        Some(slots) => slots.to_vec(),
        None => segment_cells(&band.mask, uw, bounds),
    };
    if cells.is_empty() {
        return None;
    }
    let ref_h = (bounds.y1 - bounds.y0 + 1).max(1);
    let norms: Vec<Norm> = cells
        .iter()
        .map(|cell| normalize_cell(&band.diff, &band.mask, uw, *cell, ref_h, CELL_W, CELL_H))
        .collect();
    let imgs: Vec<Vec<f32>> = norms.iter().map(|norm| norm.img.clone()).collect();
    let aspects: Vec<f32> = cells
        .iter()
        .map(|cell| cell_aspect(&band.mask, uw, *cell))
        .collect();
    let idxs: Vec<usize> = match slots {
        Some(_) => (0..cells.len()).collect(),
        None => select_timer_cells(&imgs, &aspects)?,
    };
    let timer_imgs: Vec<Vec<f32>> = idxs.iter().map(|index| imgs[*index].clone()).collect();
    let timer_aspects: Vec<f32> = idxs.iter().map(|index| aspects[*index]).collect();
    let holes: Vec<i32> = timer_imgs
        .iter()
        .map(|img| hole_count(img, CELL_W, CELL_H, 0.3))
        .collect();
    Some(Prepared {
        bounds,
        cell_imgs: timer_imgs,
        cell_aspects: timer_aspects,
        holes,
        cell_count: cells.len(),
        cells: idxs.iter().map(|index| cells[*index]).collect(),
        band_width: uw,
        band_height: uh,
        band_ink: band.mask.iter().filter(|value| **value != 0).count() as i32,
        placements: idxs.iter().map(|index| norms[*index].placement).collect(),
    })
}

pub fn frame_rect(bounds: HudBox, width: i32, height: i32) -> HudBox {
    if width <= 0 || height <= 0 {
        return bounds;
    }
    let band_x = (width as f32 * BAND_X0) as i32;
    let band_y = (height as f32 * BAND_Y0) as i32;
    let band_x1 = (width as f32 * BAND_X1) as i32;
    let band_y1 = (height as f32 * BAND_Y1) as i32;
    let map_x = |value: i32| round_f32_to_i32(band_x as f32 + value as f32 / UPSCALE as f32);
    let map_y = |value: i32| round_f32_to_i32(band_y as f32 + value as f32 / UPSCALE as f32);
    let x0 = map_x(bounds.x0).clamp(band_x, band_x1 - 1);
    let y0 = map_y(bounds.y0).clamp(band_y, band_y1 - 1);
    let x1 = map_x(bounds.x1).clamp(x0, band_x1 - 1);
    let y1 = map_y(bounds.y1).clamp(y0, band_y1 - 1);
    HudBox { x0, y0, x1, y1 }
}

pub fn calibrate(gray: &[i32], width: i32, height: i32) -> Option<Calibration> {
    let band = build_band(gray, width, height)?;
    let uw = band.width;
    let uh = band.height;
    let bounds = find_timer_box(&band.mask, uw, uh)?;
    let cells = segment_cells(&band.mask, uw, bounds);
    if cells.len() != TIMER_CELLS {
        return None;
    }
    let ref_h = (bounds.y1 - bounds.y0 + 1).max(1);
    let imgs: Vec<Vec<f32>> = cells
        .iter()
        .map(|cell| normalize_cell(&band.diff, &band.mask, uw, *cell, ref_h, CELL_W, CELL_H).img)
        .collect();
    let aspects: Vec<f32> = cells
        .iter()
        .map(|cell| cell_aspect(&band.mask, uw, *cell))
        .collect();
    if aspects[1] >= 0.5 || aspects[4] >= 1.1 {
        return None;
    }
    if !is_colon_like(&imgs[1], aspects[1], CELL_W, CELL_H)
        || !is_dot_like(&imgs[4], aspects[4], CELL_W, CELL_H)
    {
        return None;
    }
    let slots = cells
        .iter()
        .map(|cell| HudBox {
            x0: (cell.x0 - SLOT_MARGIN).max(0),
            y0: cell.y0,
            x1: (cell.x1 + SLOT_MARGIN).min(uw - 1),
            y1: cell.y1,
        })
        .collect();
    Some(Calibration { bounds, slots })
}

pub fn read(
    prep: &Prepared,
    glyphs: &HudGlyphs,
    lap_time_ms: i32,
    span_ms: i32,
    clip_ms: i64,
    start_max_ms: i64,
    slack_ms: i64,
) -> Option<Read> {
    if lap_time_ms <= 0 || span_ms <= 0 || prep.cell_imgs.len() != TIMER_CELLS {
        return None;
    }
    if glyphs.cell_width() != CELL_W || glyphs.cell_height() != CELL_H {
        return None;
    }
    if timer_blank(prep) {
        return None;
    }
    let ratio = f64::from(lap_time_ms) / f64::from(span_ms);
    let lo_raw = ((clip_ms - start_max_ms) as f64 * ratio - slack_ms as f64) as i64;
    let lo = lo_raw.max(0) as i32;
    let hi_raw = ((clip_ms as f64 * ratio + slack_ms as f64) as i64).min(i64::from(lap_time_ms));
    let hi = hi_raw as i32;
    if hi < lo {
        return None;
    }
    let table = score_table(prep, glyphs);
    scan(&table, glyphs, lo, hi)
}

pub fn read_near(
    prep: &Prepared,
    glyphs: &HudGlyphs,
    center_ms: i32,
    slack_ms: i32,
) -> Option<Read> {
    if prep.cell_imgs.len() != TIMER_CELLS {
        return None;
    }
    if glyphs.cell_width() != CELL_W || glyphs.cell_height() != CELL_H {
        return None;
    }
    if timer_blank(prep) {
        return None;
    }
    let table = score_table(prep, glyphs);
    let lo = (center_ms - slack_ms).max(0);
    let hi = center_ms + slack_ms;
    scan(&table, glyphs, lo, hi)
}

pub fn hole_count(img: &[f32], w: i32, h: i32, thresh: f32) -> i32 {
    let w = w as usize;
    let h = h as usize;
    let count = w * h;
    let ink: Vec<bool> = img
        .iter()
        .take(count)
        .map(|value| *value > thresh)
        .collect();
    let mut seen = vec![false; count];
    let mut stack = vec![0usize; count];
    let mut top = 0usize;
    let push = |index: usize, seen: &mut [bool], stack: &mut [usize], top: &mut usize| {
        if !ink[index] && !seen[index] {
            seen[index] = true;
            stack[*top] = index;
            *top += 1;
        }
    };
    for x in 0..w {
        push(x, &mut seen, &mut stack, &mut top);
        push((h - 1) * w + x, &mut seen, &mut stack, &mut top);
    }
    for y in 0..h {
        push(y * w, &mut seen, &mut stack, &mut top);
        push(y * w + w - 1, &mut seen, &mut stack, &mut top);
    }
    while top > 0 {
        top -= 1;
        let index = stack[top];
        let x = index % w;
        let y = index / w;
        for (dx, dy) in neighbors(x, y, w, h) {
            push(dy * w + dx, &mut seen, &mut stack, &mut top);
        }
    }
    let mut enclosed = 0;
    let mut visited = vec![false; count];
    for start in 0..count {
        if ink[start] || seen[start] || visited[start] {
            continue;
        }
        enclosed += 1;
        top = 0;
        visited[start] = true;
        stack[top] = start;
        top += 1;
        while top > 0 {
            top -= 1;
            let index = stack[top];
            let x = index % w;
            let y = index / w;
            for (dx, dy) in neighbors(x, y, w, h) {
                let next = dy * w + dx;
                if !ink[next] && !seen[next] && !visited[next] {
                    visited[next] = true;
                    stack[top] = next;
                    top += 1;
                }
            }
        }
    }
    enclosed
}

fn neighbors(x: usize, y: usize, w: usize, h: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(8);
    let has_left = x > 0;
    let has_right = x < w - 1;
    let has_up = y > 0;
    let has_down = y < h - 1;
    if has_left {
        out.push((x - 1, y));
    }
    if has_right {
        out.push((x + 1, y));
    }
    if has_up {
        out.push((x, y - 1));
    }
    if has_down {
        out.push((x, y + 1));
    }
    if has_left && has_up {
        out.push((x - 1, y - 1));
    }
    if has_right && has_up {
        out.push((x + 1, y - 1));
    }
    if has_left && has_down {
        out.push((x - 1, y + 1));
    }
    if has_right && has_down {
        out.push((x + 1, y + 1));
    }
    out
}

pub fn cell_blocks(img: &[f32], blocks: i32, w: i32, h: i32) -> Vec<f32> {
    let blocks = blocks.max(1);
    let mut out = Vec::with_capacity((blocks * blocks) as usize);
    for by in 0..blocks {
        let y0 = by * h / blocks;
        let y1 = (by + 1) * h / blocks;
        for bx in 0..blocks {
            let x0 = bx * w / blocks;
            let x1 = (bx + 1) * w / blocks;
            let mut sum = 0.0f32;
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += img[(y * w + x) as usize];
                }
            }
            let area = ((y1 - y0) * (x1 - x0)).max(1);
            out.push(sum / area as f32);
        }
    }
    out
}

fn build_band(gray: &[i32], width: i32, height: i32) -> Option<Band> {
    if width <= 0 || height <= 0 || gray.len() < (width * height) as usize {
        return None;
    }
    let x0 = (width as f32 * BAND_X0) as i32;
    let x1 = (width as f32 * BAND_X1) as i32;
    let y0 = (height as f32 * BAND_Y0) as i32;
    let y1 = (height as f32 * BAND_Y1) as i32;
    let bw = x1 - x0;
    let bh = y1 - y0;
    if bw <= 0 || bh <= 0 {
        return None;
    }
    let uw = bw * UPSCALE;
    let uh = bh * UPSCALE;
    let up = crop_upscale(gray, width, x0, y0, bw, bh, UPSCALE);
    let blur = box_blur(&up, uw, uh, BLUR_RADIUS);
    let mut mask = vec![0u8; (uw * uh) as usize];
    let mut diff = vec![0.0f32; (uw * uh) as usize];
    for index in 0..mask.len() {
        let d = up[index] - blur[index];
        mask[index] = u8::from(d > MASK_THRESHOLD);
        diff[index] = (d as f32 / DIFF_SCALE).clamp(0.0, 1.0);
    }
    Some(Band {
        width: uw,
        height: uh,
        mask,
        diff,
    })
}

fn crop_upscale(
    src: &[i32],
    stride: i32,
    src_x0: i32,
    src_y0: i32,
    src_w: i32,
    src_h: i32,
    factor: i32,
) -> Vec<i32> {
    let dw = src_w * factor;
    let dh = src_h * factor;
    let mut ix0 = vec![0i32; dw as usize];
    let mut ix1 = vec![0i32; dw as usize];
    let mut wx = vec![0.0f32; dw as usize];
    for dx in 0..dw {
        let fx =
            (((dx as f32 + 0.5) * src_w as f32 / dw as f32) - 0.5).clamp(0.0, (src_w - 1) as f32);
        let ix = fx as i32;
        ix0[dx as usize] = ix;
        ix1[dx as usize] = (ix + 1).min(src_w - 1);
        wx[dx as usize] = fx - ix as f32;
    }
    let mut out = vec![0i32; (dw * dh) as usize];
    for dy in 0..dh {
        let fy =
            (((dy as f32 + 0.5) * src_h as f32 / dh as f32) - 0.5).clamp(0.0, (src_h - 1) as f32);
        let iy = fy as i32;
        let iy1 = (iy + 1).min(src_h - 1);
        let wy = fy - iy as f32;
        let row_a = ((src_y0 + iy) * stride + src_x0) as usize;
        let row_b = ((src_y0 + iy1) * stride + src_x0) as usize;
        for dx in 0..dw {
            let index = dx as usize;
            let top = src[row_a + ix0[index] as usize] as f32 * (1.0 - wx[index])
                + src[row_a + ix1[index] as usize] as f32 * wx[index];
            let bot = src[row_b + ix0[index] as usize] as f32 * (1.0 - wx[index])
                + src[row_b + ix1[index] as usize] as f32 * wx[index];
            let value = round_f32_to_i32(top * (1.0 - wy) + bot * wy);
            out[(dy * dw + dx) as usize] = value.clamp(0, 255);
        }
    }
    out
}

fn box_blur(src: &[i32], width: i32, height: i32, radius: i32) -> Vec<i32> {
    if radius <= 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0i32; src.len()];
    let mut dst = vec![0i32; src.len()];
    let div = 2 * radius + 1;
    for y in 0..height {
        let mut sum = 0i32;
        let row = (y * width) as usize;
        for x in -radius..=radius {
            sum += src[row + x.clamp(0, width - 1) as usize];
        }
        for x in 0..width {
            tmp[row + x as usize] = sum / div;
            let x_out = (x - radius).clamp(0, width - 1) as usize;
            let x_in = (x + radius + 1).clamp(0, width - 1) as usize;
            sum += src[row + x_in] - src[row + x_out];
        }
    }
    for x in 0..width {
        let mut sum = 0i32;
        for y in -radius..=radius {
            sum += tmp[(y.clamp(0, height - 1) * width + x) as usize];
        }
        for y in 0..height {
            dst[(y * width + x) as usize] = sum / div;
            let y_out = (y - radius).clamp(0, height - 1);
            let y_in = (y + radius + 1).clamp(0, height - 1);
            sum += tmp[(y_in * width + x) as usize] - tmp[(y_out * width + x) as usize];
        }
    }
    dst
}

#[allow(clippy::too_many_arguments)]
fn col_runs(
    mask: &[u8],
    width: i32,
    y0: i32,
    y1: i32,
    x0: i32,
    x1: i32,
    gap_bridge: i32,
    thresh_frac: f32,
) -> Vec<[i32; 3]> {
    let h = y1 - y0 + 1;
    let n = x1 - x0 + 1;
    if n <= 0 {
        return Vec::new();
    }
    let mut col = vec![0i32; n as usize];
    for y in y0..=y1 {
        let row = (y * width) as usize;
        for x in 0..n {
            col[x as usize] += i32::from(mask[row + (x0 + x) as usize]);
        }
    }
    let thresh = 1.0f32.max(h as f32 * thresh_frac);
    let mut on: Vec<bool> = col.iter().map(|value| *value as f32 > thresh).collect();
    let mut i = 0;
    while i < n {
        if on[i as usize] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && !on[j as usize] {
            j += 1;
        }
        if i > 0 && j < n && j - i <= gap_bridge {
            for k in i..j {
                on[k as usize] = true;
            }
        }
        i = j;
    }
    let mut runs = Vec::new();
    i = 0;
    while i < n {
        if !on[i as usize] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && on[j as usize] {
            j += 1;
        }
        let mut area = 0i32;
        for x in i..j {
            area += col[x as usize];
        }
        runs.push([i, j - 1, area]);
        i = j;
    }
    runs
}

fn find_timer_box(mask: &[u8], width: i32, height: i32) -> Option<HudBox> {
    let mut row_ink = vec![0i32; height as usize];
    for y in 0..height {
        let row = (y * width) as usize;
        let mut sum = 0i32;
        for x in 0..width {
            sum += i32::from(mask[row + x as usize]);
        }
        row_ink[y as usize] = sum;
    }
    let row_on: Vec<i32> = (0..height).filter(|y| row_ink[*y as usize] >= 2).collect();
    if row_on.is_empty() {
        return None;
    }
    let mut bands: Vec<[i32; 2]> = Vec::new();
    let mut start = row_on[0];
    let mut previous = row_on[0];
    for row in row_on.iter().skip(1) {
        if *row - previous > 3 {
            bands.push([start, previous]);
            start = *row;
        }
        previous = *row;
    }
    bands.push([start, previous]);

    let mut best: Option<HudBox> = None;
    let mut best_score = -1e9f64;
    for band in bands {
        let y0 = band[0];
        let y1 = band[1];
        let rh = y1 - y0 + 1;
        if !(6..=80).contains(&rh) {
            continue;
        }
        let runs: Vec<[i32; 3]> = col_runs(mask, width, y0, y1, 0, width - 1, 2, 0.05)
            .into_iter()
            .filter(|run| run[1] - run[0] + 1 >= 2)
            .collect();
        if runs.len() < 7 {
            continue;
        }
        for nwin in [8usize, 9, 10] {
            if runs.len() < nwin {
                continue;
            }
            for s in 0..=runs.len() - nwin {
                let first = runs[s];
                let last = runs[s + nwin - 1];
                let span = last[1] - first[0] + 1;
                if span as f32 > width as f32 * 0.55 {
                    continue;
                }
                let cx = (first[0] + last[1]) as f64 / 2.0;
                let center_pen = (cx - width as f64 / 2.0).abs() / width as f64;
                let asp1 = (runs[s + 1][1] - runs[s + 1][0] + 1) as f32 / rh as f32;
                let asp5 = (runs[s + 5][1] - runs[s + 5][0] + 1) as f32 / rh as f32;
                let mut score = 10.0 - 2.0 * ((nwin as i32 - 8).abs() as f64) - 10.0 * center_pen;
                score += if asp1 < 0.5 { 2.0 } else { -2.0 };
                score += if asp5 < 0.55 { 2.0 } else { -2.0 };
                score += 0.3 * f64::from(rh.min(30)) / 30.0;
                if score > best_score {
                    best_score = score;
                    best = Some(HudBox {
                        x0: (first[0] - 2).max(0),
                        y0: (y0 - 2).max(0),
                        x1: (last[1] + 2).min(width - 1),
                        y1: (y1 + 2).min(height - 1),
                    });
                }
            }
        }
    }
    let bounds = best?;
    if bounds.x1 - bounds.x0 + 1 < 30 || bounds.y1 - bounds.y0 + 1 < 8 {
        return None;
    }
    let cx = (bounds.x0 + bounds.x1) as f64 / 2.0 / width as f64;
    if !(0.15..=0.85).contains(&cx) {
        return None;
    }
    Some(bounds)
}

fn segment_cells(mask: &[u8], width: i32, bounds: HudBox) -> Vec<HudBox> {
    let h = bounds.y1 - bounds.y0 + 1;
    let mut out = Vec::new();
    for run in col_runs(
        mask, width, bounds.y0, bounds.y1, bounds.x0, bounds.x1, 2, 0.05,
    ) {
        if run[1] - run[0] + 1 < 2 || h < 4 || run[2] < 8 {
            continue;
        }
        out.push(HudBox {
            x0: bounds.x0 + run[0],
            y0: bounds.y0,
            x1: bounds.x0 + run[1],
            y1: bounds.y1,
        });
    }
    out
}

fn normalize_cell(
    image: &[f32],
    mask: &[u8],
    width: i32,
    cell: HudBox,
    ref_h: i32,
    cell_w: i32,
    cell_h: i32,
) -> Norm {
    let cw = cell.x1 - cell.x0 + 1;
    let ch = cell.y1 - cell.y0 + 1;
    let mut min_x = cw;
    let mut min_y = ch;
    let mut max_x = -1;
    let mut max_y = -1;
    let scan =
        |use_mask: bool, min_x: &mut i32, min_y: &mut i32, max_x: &mut i32, max_y: &mut i32| {
            for y in 0..ch {
                let row = ((cell.y0 + y) * width + cell.x0) as usize;
                for x in 0..cw {
                    let index = row + x as usize;
                    let on = if use_mask {
                        mask[index] != 0
                    } else {
                        image[index] > 0.1
                    };
                    if on {
                        *min_x = (*min_x).min(x);
                        *min_y = (*min_y).min(y);
                        *max_x = (*max_x).max(x);
                        *max_y = (*max_y).max(y);
                    }
                }
            }
            *max_x >= *min_x
        };
    if !scan(true, &mut min_x, &mut min_y, &mut max_x, &mut max_y) {
        scan(false, &mut min_x, &mut min_y, &mut max_x, &mut max_y);
    }
    if max_x < min_x {
        return Norm {
            img: vec![0.0; (cell_w * cell_h) as usize],
            placement: Placement {
                min_x: 0,
                min_y: 0,
                max_x: -1,
                max_y: -1,
                nw: 0,
                nh: 0,
                ox: 0,
                oy: 0,
            },
        };
    }
    let tw = max_x - min_x + 1;
    let th = max_y - min_y + 1;
    let scale = (cell_h - 2) as f32 / ref_h.max(1) as f32;
    let nw = (cell_w - 2).min(1.max(round_even_f32(tw as f32 * scale)));
    let nh = (cell_h - 2).min(1.max(round_even_f32(th as f32 * scale)));
    let small = resize_antialias(
        image,
        width,
        cell.x0 + min_x,
        cell.y0 + min_y,
        tw,
        th,
        nw,
        nh,
    );
    let mut out = vec![0.0f32; (cell_w * cell_h) as usize];
    let ox = (cell_w - nw) / 2;
    let center_in_cell = (min_y + max_y) as f32 / 2.0;
    let target_center_y = round_even_f32((center_in_cell / ch.max(1) as f32) * cell_h as f32);
    let oy = 0.max((cell_h - nh).min(target_center_y - nh / 2));
    for dy in 0..nh {
        let dst_row = ((oy + dy) * cell_w + ox) as usize;
        let src_row = (dy * nw) as usize;
        for dx in 0..nw {
            out[dst_row + dx as usize] = small[src_row + dx as usize];
        }
    }
    Norm {
        img: out,
        placement: Placement {
            min_x,
            min_y,
            max_x,
            max_y,
            nw,
            nh,
            ox,
            oy,
        },
    }
}

fn axis_coeffs(in_size: i32, out_size: i32) -> Vec<Filter> {
    let scale = f64::from(in_size) / f64::from(out_size);
    let filter_scale = if scale > 1.0 { scale } else { 1.0 };
    let support = filter_scale;
    let ss = 1.0 / filter_scale;
    let mut out = Vec::with_capacity(out_size as usize);
    for i in 0..out_size {
        let center = (f64::from(i) + 0.5) * scale;
        let mut start = (center - support + 0.5) as i32;
        if start < 0 {
            start = 0;
        }
        let mut end = (center + support + 0.5) as i32;
        if end > in_size {
            end = in_size;
        }
        let mut weights = vec![0.0f32; (end - start).max(0) as usize];
        let mut sum = 0.0f64;
        for (k, slot) in weights.iter_mut().enumerate() {
            let x = start + k as i32;
            let weight = 1.0 - ((f64::from(x) - center + 0.5) * ss).abs();
            if weight > 0.0 {
                *slot = weight as f32;
                sum += weight;
            }
        }
        if sum != 0.0 {
            for weight in &mut weights {
                *weight = (*weight as f64 / sum) as f32;
            }
        }
        out.push(Filter { start, weights });
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn resize_antialias(
    src: &[f32],
    stride: i32,
    src_x0: i32,
    src_y0: i32,
    sw: i32,
    sh: i32,
    dw: i32,
    dh: i32,
) -> Vec<f32> {
    let mut crop = vec![0.0f32; (sw * sh) as usize];
    for y in 0..sh {
        let row = ((src_y0 + y) * stride + src_x0) as usize;
        for x in 0..sw {
            crop[(y * sw + x) as usize] = quantize_trunc(src[row + x as usize]);
        }
    }
    let xs = axis_coeffs(sw, dw);
    let ys = axis_coeffs(sh, dh);
    let mut tmp = vec![0.0f32; (dw * sh) as usize];
    for y in 0..sh {
        let row = (y * sw) as usize;
        let trow = (y * dw) as usize;
        for dx in 0..dw {
            let filter = &xs[dx as usize];
            let mut sum = 0.0f32;
            for (k, weight) in filter.weights.iter().enumerate() {
                sum += weight * crop[row + (filter.start + k as i32) as usize];
            }
            tmp[trow + dx as usize] = quantize_round(sum);
        }
    }
    let mut out = vec![0.0f32; (dw * dh) as usize];
    for dy in 0..dh {
        let filter = &ys[dy as usize];
        let drow = (dy * dw) as usize;
        for dx in 0..dw {
            let mut sum = 0.0f32;
            for (k, weight) in filter.weights.iter().enumerate() {
                sum += weight * tmp[((filter.start + k as i32) * dw + dx) as usize];
            }
            out[drow + dx as usize] = quantize_round(sum);
        }
    }
    out
}

fn quantize_trunc(value: f32) -> f32 {
    let clamped = value.clamp(0.0, 1.0);
    ((clamped * 255.0) as i32) as f32 / 255.0
}

fn quantize_round(value: f32) -> f32 {
    let clamped = value.clamp(0.0, 1.0);
    ((clamped * 255.0 + 0.5) as i32).min(255) as f32 / 255.0
}

fn cell_aspect(mask: &[u8], width: i32, cell: HudBox) -> f32 {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = -1;
    let mut max_y = -1;
    for y in cell.y0..=cell.y1 {
        let row = (y * width) as usize;
        for x in cell.x0..=cell.x1 {
            if mask[row + x as usize] != 0 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x < min_x {
        return 1.0;
    }
    (max_x - min_x + 1) as f32 / (max_y - min_y + 1).max(1) as f32
}

fn select_timer_cells(imgs: &[Vec<f32>], aspects: &[f32]) -> Option<Vec<usize>> {
    let n = imgs.len();
    if n < TIMER_CELLS {
        return None;
    }
    let mut best: Option<Vec<usize>> = None;
    let mut best_score = -1e9f64;
    for start in 0..=n - TIMER_CELLS {
        let idxs: Vec<usize> = (start..start + TIMER_CELLS).collect();
        let mut score = 0.0f64;
        for (j, ci) in idxs.iter().enumerate() {
            let img = &imgs[*ci];
            let aspect = aspects[*ci];
            score += match j {
                1 => {
                    if is_colon_like(img, aspect, CELL_W, CELL_H) {
                        2.0
                    } else {
                        -2.0
                    }
                }
                5 => {
                    if is_dot_like(img, aspect, CELL_W, CELL_H) {
                        2.0
                    } else {
                        -2.0
                    }
                }
                _ => {
                    if is_colon_like(img, aspect, CELL_W, CELL_H)
                        || is_dot_like(img, aspect, CELL_W, CELL_H)
                    {
                        -1.0
                    } else {
                        0.5
                    }
                }
            };
        }
        let dropped_left = start as f64;
        let dropped_right = (n - (start + TIMER_CELLS)) as f64;
        score -= 0.1 * (dropped_left - dropped_right).abs();
        if score > best_score {
            best_score = score;
            best = Some(idxs);
        }
    }
    match best {
        Some(cells) if best_score >= -5.0 => Some(cells),
        _ => None,
    }
}

fn is_colon_like(img: &[f32], aspect: f32, w: i32, h: i32) -> bool {
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = -1;
    let mut max_y = -1;
    let mut count = 0;
    for y in 0..h {
        for x in 0..w {
            if img[(y * w + x) as usize] > 0.2 {
                count += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if count < 4 {
        return false;
    }
    let ink_w = max_x - min_x + 1;
    if ink_w as f32 > w as f32 * 0.55 {
        return false;
    }
    if aspect > 0.6 {
        return false;
    }
    let ink_h = max_y - min_y + 1;
    let third = 1.max(ink_h / 3);
    let mut top = 0.0f32;
    let mut mid = 0.0f32;
    let mut bottom = 0.0f32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let value = img[(y * w + x) as usize];
            if y < min_y + third {
                top += value;
            } else if y < min_y + 2 * third {
                mid += value;
            } else {
                bottom += value;
            }
        }
    }
    let total = top + mid + bottom;
    if total < 1.0 {
        return false;
    }
    top > mid * 0.8 && bottom > mid * 0.8
}

fn is_dot_like(img: &[f32], aspect: f32, w: i32, h: i32) -> bool {
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = -1;
    let mut max_y = -1;
    let mut sum_y = 0.0f32;
    let mut count = 0;
    for y in 0..h {
        for x in 0..w {
            if img[(y * w + x) as usize] > 0.2 {
                count += 1;
                sum_y += y as f32;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if count < 2 {
        return false;
    }
    let ink_w = max_x - min_x + 1;
    let ink_h = max_y - min_y + 1;
    if ink_h as f32 > h as f32 * 0.45 || ink_w as f32 > w as f32 * 0.55 {
        return false;
    }
    let _ = aspect;
    sum_y / count as f32 > h as f32 * 0.55
}

fn timer_blank(prep: &Prepared) -> bool {
    let inked = prep
        .cell_imgs
        .iter()
        .filter(|img| {
            img.iter()
                .filter(|value| **value > TIMER_INK_THRESHOLD)
                .count()
                >= MIN_CELL_INK_PIXELS
        })
        .count();
    inked < MIN_INKED_CELLS
}

fn score_table(prep: &Prepared, glyphs: &HudGlyphs) -> Vec<Vec<f32>> {
    let classes = glyphs.class_count();
    let mut table = Vec::with_capacity(prep.cell_imgs.len());
    let mut temp = vec![0.0f32; classes];
    for (index, img) in prep.cell_imgs.iter().enumerate() {
        glyphs.scores(img, prep.cell_aspects[index], prep.holes[index], &mut temp);
        table.push(temp.clone());
    }
    table
}

fn score_text(text: &str, table: &[Vec<f32>], glyphs: &HudGlyphs) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() != table.len() {
        return -1e9;
    }
    let mut sum = 0.0f32;
    for (j, ch) in chars.iter().enumerate() {
        let Some(class_index) = glyphs.index_of(*ch) else {
            return -1e9;
        };
        let score = table[j][class_index];
        if score <= -1e8 {
            return -1e9;
        }
        sum += score;
    }
    sum / chars.len() as f32
}

fn scan(table: &[Vec<f32>], glyphs: &HudGlyphs, lo_ms: i32, hi_ms: i32) -> Option<Read> {
    if hi_ms < lo_ms {
        return None;
    }
    let mut best_ms = lo_ms;
    let mut best_score = -1e9f32;
    let mut ms = lo_ms;
    while ms <= hi_ms {
        let score = score_text(&format_timer(ms), table, glyphs);
        if score > best_score {
            best_score = score;
            best_ms = ms;
        }
        ms += 1;
    }
    let mut best_alt = -1e9f32;
    let mut ms = lo_ms;
    while ms <= hi_ms {
        if (ms - best_ms).abs() > ALT_GAP_MS {
            let score = score_text(&format_timer(ms), table, glyphs);
            if score > best_alt {
                best_alt = score;
            }
        }
        ms += 1;
    }
    let margin = if best_alt > -1e8 {
        best_score - best_alt
    } else {
        0.0
    };
    Some(Read {
        timer_ms: best_ms,
        score: best_score,
        margin,
    })
}

pub fn read_prepared(
    prep: &Prepared,
    glyphs: &HudGlyphs,
    lap_time_ms: i32,
    span_ms: i32,
    clip_ms: i64,
    start_max_ms: i64,
) -> Option<Read> {
    read(
        prep,
        glyphs,
        lap_time_ms,
        span_ms,
        clip_ms,
        start_max_ms,
        500,
    )
}

pub fn hud_read_from(read: Read, clip_ms: i64) -> HudRead {
    HudRead {
        clip_ms,
        timer_ms: read.timer_ms,
        margin: read.margin,
        score: read.score,
    }
}

fn round_even_f32(value: f32) -> i32 {
    f64::from(value).round_ties_even() as i32
}

fn round_f32_to_i32(value: f32) -> i32 {
    (f64::from(value) + 0.5).floor() as i32
}
