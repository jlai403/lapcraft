use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HudBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReadOut {
    pub timer_ms: i32,
    pub score: f32,
    pub margin: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PrepareOut {
    pub handle: u64,
    pub bounds: HudBox,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HudRead {
    pub clip_ms: i64,
    pub timer_ms: i32,
    pub margin: f32,
    pub score: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HudFitOut {
    pub start_ms: i64,
    pub slope: f64,
    pub rms_residual_ms: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HudVoteOut {
    pub start_ms: i64,
    pub inliers: u64,
    pub total: u64,
    pub rms_ms: f64,
    pub slope: f64,
}

unsafe extern "C" {
    fn lc_hud_abi_version() -> u64;
    fn lc_hud_new(atlas: *const u8, atlas_len: usize) -> u64;
    fn lc_hud_free(handle: u64) -> i32;
    fn lc_hud_glyphs_cell_width(handle: u64) -> i32;
    fn lc_hud_glyphs_cell_height(handle: u64) -> i32;
    fn lc_hud_glyphs_class_count(handle: u64) -> u64;
    fn lc_hud_glyphs_index_of(handle: u64, ch: u8) -> i32;
    fn lc_hud_format_timer(ms: i32, out: *mut u8, out_len: usize) -> i64;
    fn lc_hud_prepare(
        gray: *const i32,
        gray_len: usize,
        width: i32,
        height: i32,
        out: *mut PrepareOut,
    ) -> i32;
    fn lc_hud_prepare_bounds(
        gray: *const i32,
        gray_len: usize,
        width: i32,
        height: i32,
        bounds: *const HudBox,
        out: *mut PrepareOut,
    ) -> i32;
    fn lc_hud_prepare_with(
        gray: *const i32,
        gray_len: usize,
        width: i32,
        height: i32,
        bounds: *const HudBox,
        slots: *const HudBox,
        slots_len: usize,
        out: *mut PrepareOut,
    ) -> i32;
    fn lc_hud_prepared_free(handle: u64) -> i32;
    fn lc_hud_read_prepared(
        engine: u64,
        prepared: u64,
        lap_time_ms: i32,
        span_ms: i32,
        clip_ms: i64,
        start_max_ms: i64,
        slack_ms: i64,
        out: *mut ReadOut,
    ) -> i32;
    fn lc_hud_read_near_prepared(
        engine: u64,
        prepared: u64,
        center_ms: i32,
        slack_ms: i32,
        out: *mut ReadOut,
    ) -> i32;
    fn lc_hud_calibrate(
        gray: *const i32,
        gray_len: usize,
        width: i32,
        height: i32,
        out: *mut HudBox,
        out_len: usize,
    ) -> i32;
    fn lc_hud_frame_rect(bounds: *const HudBox, width: i32, height: i32) -> HudBox;
    fn lc_hud_gray_rgba(
        rgba: *const u8,
        rgba_len: usize,
        width: i32,
        height: i32,
        out: *mut i32,
        out_len: usize,
    ) -> i64;
    fn lc_hud_implied_start_ms(clip_ms: i64, timer_ms: i32, lap_time_ms: i32, span_ms: i32) -> i64;
    fn lc_hud_probe_positions(
        clip_duration_ms: i64,
        span_ms: i32,
        count: u64,
        out: *mut i64,
        out_len: usize,
    ) -> i64;
    fn lc_hud_keyframe_probes(
        positions: *const i64,
        positions_len: usize,
        keyframes: *const i64,
        keyframes_len: usize,
        lap_start_ms: i64,
        lap_end_ms: i64,
        min_probes: u64,
        out: *mut i64,
        out_len: usize,
    ) -> i64;
    fn lc_hud_fit(
        reads: *const HudRead,
        reads_len: usize,
        lap_time_ms: i32,
        span_ms: i32,
        frame_ms: f64,
        out: *mut HudFitOut,
    ) -> i32;
    fn lc_hud_vote(
        reads: *const HudRead,
        reads_len: usize,
        lap_time_ms: i32,
        span_ms: i32,
        tolerance_ms: f64,
        step_ms: f64,
        start_min_ms: f64,
        has_start_max: i32,
        start_max_ms: f64,
        has_min_margin: i32,
        min_margin: f32,
        drop_stalled: i32,
        out: *mut HudVoteOut,
    ) -> i32;
}

fn check_abi() {
    static ABI: OnceLock<()> = OnceLock::new();
    ABI.get_or_init(|| {
        let version = unsafe { lc_hud_abi_version() };
        assert_eq!(version, 1, "blood hud ABI version mismatch: {version}");
    });
}

pub struct Glyphs {
    handle: u64,
}

impl std::fmt::Debug for Glyphs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Glyphs")
            .field("handle", &self.handle)
            .finish()
    }
}

impl Glyphs {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        check_abi();
        let handle = unsafe { lc_hud_new(bytes.as_ptr(), bytes.len()) };
        if handle == 0 {
            Err("invalid HUD atlas".to_owned())
        } else {
            Ok(Self { handle })
        }
    }

    pub fn cell_width(&self) -> i32 {
        check_abi();
        unsafe { lc_hud_glyphs_cell_width(self.handle) }
    }

    pub fn cell_height(&self) -> i32 {
        check_abi();
        unsafe { lc_hud_glyphs_cell_height(self.handle) }
    }

    pub fn class_count(&self) -> usize {
        check_abi();
        unsafe { lc_hud_glyphs_class_count(self.handle) as usize }
    }

    pub fn index_of(&self, ch: char) -> Option<usize> {
        check_abi();
        let index = unsafe { lc_hud_glyphs_index_of(self.handle, ch as u8) };
        if index < 0 {
            None
        } else {
            Some(index as usize)
        }
    }
}

impl Drop for Glyphs {
    fn drop(&mut self) {
        unsafe {
            lc_hud_free(self.handle);
        }
    }
}

pub struct Prepared {
    handle: u64,
    bounds: HudBox,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("handle", &self.handle)
            .field("bounds", &self.bounds)
            .finish()
    }
}

impl Prepared {
    pub fn bounds(&self) -> HudBox {
        self.bounds
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        unsafe {
            lc_hud_prepared_free(self.handle);
        }
    }
}

pub fn prepare(
    gray: &[i32],
    width: i32,
    height: i32,
    bounds: Option<HudBox>,
    slots: Option<&[HudBox]>,
) -> Option<Prepared> {
    check_abi();
    let mut out = PrepareOut::default();
    let status = unsafe {
        match (bounds, slots) {
            (Some(bounds), Some(slots)) => lc_hud_prepare_with(
                gray.as_ptr(),
                gray.len(),
                width,
                height,
                &bounds,
                slots.as_ptr(),
                slots.len(),
                &mut out,
            ),
            (Some(bounds), None) => {
                lc_hud_prepare_bounds(gray.as_ptr(), gray.len(), width, height, &bounds, &mut out)
            }
            (None, _) => lc_hud_prepare(gray.as_ptr(), gray.len(), width, height, &mut out),
        }
    };
    match status {
        1 => Some(Prepared {
            handle: out.handle,
            bounds: out.bounds,
        }),
        2 => None,
        other => panic!("blood hud prepare failed with status {other}"),
    }
}

pub fn calibrate(gray: &[i32], width: i32, height: i32) -> Option<(HudBox, Vec<HudBox>)> {
    check_abi();
    let mut boxes = [HudBox::default(); 9];
    let status = unsafe {
        lc_hud_calibrate(
            gray.as_ptr(),
            gray.len(),
            width,
            height,
            boxes.as_mut_ptr(),
            boxes.len(),
        )
    };
    match status {
        1 => Some((boxes[0], boxes[1..].to_vec())),
        2 => None,
        other => panic!("blood hud calibrate failed with status {other}"),
    }
}

pub fn read_prepared(
    glyphs: &Glyphs,
    prep: &Prepared,
    lap_time_ms: i32,
    span_ms: i32,
    clip_ms: i64,
    start_max_ms: i64,
    slack_ms: i64,
) -> Option<ReadOut> {
    check_abi();
    let mut out = ReadOut::default();
    let status = unsafe {
        lc_hud_read_prepared(
            glyphs.handle,
            prep.handle,
            lap_time_ms,
            span_ms,
            clip_ms,
            start_max_ms,
            slack_ms,
            &mut out,
        )
    };
    match status {
        1 => Some(out),
        2 => None,
        other => panic!("blood hud read failed with status {other}"),
    }
}

pub fn read_near_prepared(
    glyphs: &Glyphs,
    prep: &Prepared,
    center_ms: i32,
    slack_ms: i32,
) -> Option<ReadOut> {
    check_abi();
    let mut out = ReadOut::default();
    let status = unsafe {
        lc_hud_read_near_prepared(glyphs.handle, prep.handle, center_ms, slack_ms, &mut out)
    };
    match status {
        1 => Some(out),
        2 => None,
        other => panic!("blood hud read near failed with status {other}"),
    }
}

pub fn frame_rect(bounds: HudBox, width: i32, height: i32) -> HudBox {
    check_abi();
    unsafe { lc_hud_frame_rect(&bounds, width, height) }
}

pub fn gray_from_rgba(rgba: &[u8], width: i32, height: i32) -> Vec<i32> {
    check_abi();
    let count = (width.max(0) as usize) * (height.max(0) as usize);
    let mut out = vec![0i32; count];
    let written = unsafe {
        lc_hud_gray_rgba(
            rgba.as_ptr(),
            rgba.len(),
            width,
            height,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    if written < 0 {
        panic!("blood hud gray conversion failed with {written}");
    }
    out.truncate(written as usize);
    out
}

pub fn format_timer(ms: i32) -> String {
    check_abi();
    let mut buffer = [0u8; 128];
    let written = unsafe { lc_hud_format_timer(ms, buffer.as_mut_ptr(), buffer.len()) };
    if written < 0 || written as usize > buffer.len() {
        panic!("blood hud format timer failed with {written}");
    }
    String::from_utf8_lossy(&buffer[..written as usize]).into_owned()
}

pub fn implied_start_ms(clip_ms: i64, timer_ms: i32, lap_time_ms: i32, span_ms: i32) -> i64 {
    check_abi();
    unsafe { lc_hud_implied_start_ms(clip_ms, timer_ms, lap_time_ms, span_ms) }
}

pub fn probe_positions(clip_duration_ms: i64, span_ms: i32, count: usize) -> Vec<i64> {
    check_abi();
    if count == 0 {
        return Vec::new();
    }
    let mut out = vec![0i64; count];
    let written = unsafe {
        lc_hud_probe_positions(
            clip_duration_ms,
            span_ms,
            count as u64,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    if written < 0 {
        panic!("blood hud probe positions failed with {written}");
    }
    out.truncate(written as usize);
    out
}

pub fn keyframe_probes(
    positions: &[i64],
    keyframes: &[i64],
    lap_start_ms: i64,
    lap_end_ms: i64,
    min_probes: usize,
) -> Vec<i64> {
    check_abi();
    if positions.is_empty() || keyframes.is_empty() || lap_start_ms > lap_end_ms {
        return Vec::new();
    }
    let mut out = vec![0i64; positions.len()];
    let written = unsafe {
        lc_hud_keyframe_probes(
            positions.as_ptr(),
            positions.len(),
            keyframes.as_ptr(),
            keyframes.len(),
            lap_start_ms,
            lap_end_ms,
            min_probes as u64,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    if written < 0 {
        panic!("blood hud keyframe probes failed with {written}");
    }
    out.truncate(written as usize);
    out
}

pub fn fit(reads: &[HudRead], lap_time_ms: i32, span_ms: i32, frame_ms: f64) -> Option<HudFitOut> {
    check_abi();
    let mut out = HudFitOut::default();
    let status = unsafe {
        lc_hud_fit(
            reads.as_ptr(),
            reads.len(),
            lap_time_ms,
            span_ms,
            frame_ms,
            &mut out,
        )
    };
    match status {
        1 => Some(out),
        2 => None,
        other => panic!("blood hud fit failed with status {other}"),
    }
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
) -> Option<HudVoteOut> {
    check_abi();
    let mut out = HudVoteOut::default();
    let status = unsafe {
        lc_hud_vote(
            reads.as_ptr(),
            reads.len(),
            lap_time_ms,
            span_ms,
            tolerance_ms,
            step_ms,
            start_min_ms,
            i32::from(start_max_ms.is_some()),
            start_max_ms.unwrap_or(0.0),
            i32::from(min_margin.is_some()),
            min_margin.unwrap_or(0.0),
            i32::from(drop_stalled),
            &mut out,
        )
    };
    match status {
        1 => Some(out),
        2 => None,
        other => panic!("blood hud vote failed with status {other}"),
    }
}
