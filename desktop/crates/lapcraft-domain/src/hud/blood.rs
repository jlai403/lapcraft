use lapcraft_blood::hud as raw;

pub const UPSCALE: i32 = 4;
pub const BLUR_RADIUS: i32 = 12;
pub const MASK_THRESHOLD: i32 = 30;
pub const DIFF_SCALE: f32 = 80.0;
pub const TIMER_CELLS: usize = 8;
pub const CELL_W: i32 = 40;
pub const CELL_H: i32 = 48;
pub const SLOT_MARGIN: i32 = 3;
pub const ALT_GAP_MS: i32 = 20;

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

#[derive(Debug)]
pub struct Prepared {
    pub bounds: HudBox,
    inner: raw::Prepared,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Read {
    pub timer_ms: i32,
    pub score: f32,
    pub margin: f32,
}

pub struct HudGlyphs {
    inner: raw::Glyphs,
}

impl HudGlyphs {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        raw::Glyphs::from_bytes(bytes).map(|inner| Self { inner })
    }

    pub fn cell_width(&self) -> i32 {
        self.inner.cell_width()
    }

    pub fn cell_height(&self) -> i32 {
        self.inner.cell_height()
    }

    pub fn class_count(&self) -> usize {
        self.inner.class_count()
    }

    pub fn index_of(&self, ch: char) -> Option<usize> {
        self.inner.index_of(ch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudRead {
    pub clip_ms: i64,
    pub timer_ms: i32,
    pub margin: f32,
    pub score: f32,
}

impl HudRead {
    pub fn new(clip_ms: i64, timer_ms: i32) -> Self {
        Self {
            clip_ms,
            timer_ms,
            margin: 0.0,
            score: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HudFit {
    pub start_ms: i64,
    pub slope: f64,
    pub rms_residual_ms: f64,
    pub reads: Vec<HudRead>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HudVote {
    pub start_ms: i64,
    pub inliers: usize,
    pub total: usize,
    pub rms_ms: f64,
    pub slope: f64,
}

pub struct HudSync;

impl HudSync {
    pub fn implied_start_ms(read: HudRead, lap_time_ms: i32, span_ms: i32) -> i64 {
        raw::implied_start_ms(read.clip_ms, read.timer_ms, lap_time_ms, span_ms)
    }

    pub fn keyframe_probes(
        positions_ms: &[i64],
        keyframes_ms: &[i64],
        lap_start_ms: i64,
        lap_end_ms: i64,
        min_probes: usize,
    ) -> Vec<i64> {
        raw::keyframe_probes(
            positions_ms,
            keyframes_ms,
            lap_start_ms,
            lap_end_ms,
            min_probes,
        )
    }

    pub fn fit(reads: &[HudRead], lap_time_ms: i32, span_ms: i32, frame_ms: f64) -> Option<HudFit> {
        let raw_reads: Vec<raw::HudRead> = reads
            .iter()
            .map(|read| raw::HudRead {
                clip_ms: read.clip_ms,
                timer_ms: read.timer_ms,
                margin: read.margin,
                score: read.score,
            })
            .collect();
        raw::fit(&raw_reads, lap_time_ms, span_ms, frame_ms).map(|fit| HudFit {
            start_ms: fit.start_ms,
            slope: fit.slope,
            rms_residual_ms: fit.rms_residual_ms,
            reads: reads.to_vec(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn vote(
        reads: &[HudRead],
        lap_time_ms: i32,
        span_ms: i32,
        tolerance_ms: f64,
        step_ms: f64,
        start_min_ms: f64,
        start_max_ms: Option<f64>,
        min_margin: Option<f32>,
        drop_stalled: bool,
    ) -> Option<HudVote> {
        let raw_reads: Vec<raw::HudRead> = reads
            .iter()
            .map(|read| raw::HudRead {
                clip_ms: read.clip_ms,
                timer_ms: read.timer_ms,
                margin: read.margin,
                score: read.score,
            })
            .collect();
        raw::vote(
            &raw_reads,
            lap_time_ms,
            span_ms,
            tolerance_ms,
            step_ms,
            start_min_ms,
            start_max_ms,
            min_margin,
            drop_stalled,
        )
        .map(|vote| HudVote {
            start_ms: vote.start_ms,
            inliers: vote.inliers as usize,
            total: vote.total as usize,
            rms_ms: vote.rms_ms,
            slope: vote.slope,
        })
    }
}

pub fn format_timer(ms: i32) -> String {
    raw::format_timer(ms)
}

pub fn gray_from_rgba(rgba: &[u8], width: i32, height: i32) -> Vec<i32> {
    raw::gray_from_rgba(rgba, width, height)
}

fn box_from_raw(value: raw::HudBox) -> HudBox {
    HudBox {
        x0: value.x0,
        y0: value.y0,
        x1: value.x1,
        y1: value.y1,
    }
}

fn box_to_raw(value: HudBox) -> raw::HudBox {
    raw::HudBox {
        x0: value.x0,
        y0: value.y0,
        x1: value.x1,
        y1: value.y1,
    }
}

pub fn prepare(
    gray: &[i32],
    width: i32,
    height: i32,
    bounds: Option<HudBox>,
    slots: Option<&[HudBox]>,
) -> Option<Prepared> {
    let raw_bounds = bounds.map(box_to_raw);
    let raw_slots: Option<Vec<raw::HudBox>> =
        slots.map(|boxes| boxes.iter().copied().map(box_to_raw).collect());
    raw::prepare(gray, width, height, raw_bounds, raw_slots.as_deref()).map(|inner| Prepared {
        bounds: box_from_raw(inner.bounds()),
        inner,
    })
}

pub fn frame_rect(bounds: HudBox, width: i32, height: i32) -> HudBox {
    box_from_raw(raw::frame_rect(box_to_raw(bounds), width, height))
}

pub fn calibrate(gray: &[i32], width: i32, height: i32) -> Option<Calibration> {
    raw::calibrate(gray, width, height).map(|(bounds, slots)| Calibration {
        bounds: box_from_raw(bounds),
        slots: slots.into_iter().map(box_from_raw).collect(),
    })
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
    raw::read_prepared(
        &glyphs.inner,
        &prep.inner,
        lap_time_ms,
        span_ms,
        clip_ms,
        start_max_ms,
        slack_ms,
    )
    .map(|out| Read {
        timer_ms: out.timer_ms,
        score: out.score,
        margin: out.margin,
    })
}

pub fn read_near(
    prep: &Prepared,
    glyphs: &HudGlyphs,
    center_ms: i32,
    slack_ms: i32,
) -> Option<Read> {
    raw::read_near_prepared(&glyphs.inner, &prep.inner, center_ms, slack_ms).map(|out| Read {
        timer_ms: out.timer_ms,
        score: out.score,
        margin: out.margin,
    })
}

pub fn probe_positions(clip_duration_ms: i64, span_ms: i32, count: usize) -> Vec<i64> {
    raw::probe_positions(clip_duration_ms, span_ms, count)
}
