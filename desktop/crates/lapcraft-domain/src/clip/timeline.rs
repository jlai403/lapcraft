#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTimeline {
    pts_us: Vec<i64>,
}

impl FrameTimeline {
    pub fn of(pts_us: &[i64]) -> Option<Self> {
        let mut sorted = pts_us.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() {
            return None;
        }
        Some(Self { pts_us: sorted })
    }

    pub fn size(&self) -> usize {
        self.pts_us.len()
    }

    pub fn index_at(&self, us: i64) -> usize {
        if self.pts_us.is_empty() {
            return 0;
        }
        if us < self.pts_us[0] {
            return 0;
        }
        match self.pts_us.binary_search(&us) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1).min(self.pts_us.len() - 1),
        }
    }

    pub fn frame_start_us(&self, index: usize) -> i64 {
        self.pts_us[index.min(self.pts_us.len() - 1)]
    }

    pub fn frame_at(&self, us: i64) -> i64 {
        if self.pts_us.is_empty() {
            return us;
        }
        self.frame_start_us(self.index_at(us))
    }

    pub fn mid_us(&self, index: usize) -> i64 {
        let i = index.min(self.pts_us.len() - 1);
        let span = if i < self.pts_us.len() - 1 {
            self.pts_us[i + 1] - self.pts_us[i]
        } else if self.pts_us.len() >= 2 {
            self.pts_us[self.pts_us.len() - 1] - self.pts_us[self.pts_us.len() - 2]
        } else {
            16_683
        };
        self.pts_us[i] + span / 2
    }

    pub fn target_us(&self, us: i64, frames: i32) -> Option<i64> {
        if self.pts_us.is_empty() {
            return None;
        }
        let raw = self.index_at(us) as i64 + i64::from(frames);
        let index = raw.clamp(0, self.pts_us.len() as i64 - 1) as usize;
        Some(self.mid_us(index))
    }
}
