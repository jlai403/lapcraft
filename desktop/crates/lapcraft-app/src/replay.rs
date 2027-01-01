use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use lapcraft_domain::clip::progress::TrackProgress;
use lapcraft_domain::clip::{
    FrameTimeline, LapClock, SyncCheck, TrimRange, TrimTicks, check_sync, sync_trim_plan,
};
use lapcraft_domain::hud::{
    Calibration, HudBox, HudGlyphs, HudRead, HudSync, Prepared, Read, TIMER_CELLS, calibrate,
    frame_rect, gray_from_rgba, prepare, probe_positions, read, read_near,
};
use lapcraft_formats::{LapOrigin, LapRecord, ReplayProfile};
use lapcraft_media::{
    FrameImage, MediaError, extract_frame_at, extract_hud_frame, frame_times_us, keyframe_times_ms,
    probe_clip, transcode, trim_remux,
};
use lapcraft_storage::LapStore;

pub const HUD_PROBES: usize = 20;
const PROBE_RETRIES: usize = 3;
const PROBE_RETRY_STEP_MS: i64 = 250;
const CALIBRATION_FRAMES: usize = 6;
const VERIFY_SLACK_MS: i32 = 30;
const VERIFY_KEEP_MS: i32 = 10;
const STILL_WIDTH: u32 = 1280;
const STILL_HEIGHT: u32 = 720;
const CROP_PAD: i32 = 4;
const BAND_LIMIT: i32 = 1_000_000;
const WHOLE_BAND_BOX: HudBox = HudBox {
    x0: -BAND_LIMIT,
    y0: -BAND_LIMIT,
    x1: BAND_LIMIT,
    y1: BAND_LIMIT,
};

#[derive(Clone, Debug)]
struct ClipCalibration {
    calibration: Calibration,
    crop_box: HudBox,
}

fn glyphs() -> Result<HudGlyphs, String> {
    let bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../conformance/hud/atlas-v2.bin"
    ));
    HudGlyphs::from_bytes(bytes)
}

#[derive(Clone, Debug)]
pub struct HudProbeView {
    pub clip_ms: i64,
    pub timer_ms: Option<i32>,
    pub score: f32,
    pub margin: f32,
    pub thumb: Option<FrameImage>,
    pub crop: Option<FrameImage>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HudSyncOutcome {
    pub start_ms: i64,
    pub inliers: usize,
    pub total: usize,
    pub rms_ms: f64,
    pub keyframes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplaySaveOutcome {
    Saved { compact_failed: bool },
    Failed { message: String },
}

#[derive(Clone, Debug)]
pub enum ReplayEvent {
    SourcePrepared {
        lap_id: String,
        duration_ms: i64,
        frame_duration_us: i64,
        frame_times: Vec<i64>,
        had_clip: bool,
    },
    SyncProgress {
        lap_id: String,
        done: usize,
        total: usize,
    },
    SyncProbe {
        lap_id: String,
        probe: HudProbeView,
    },
    SyncFinished {
        lap_id: String,
        outcome: Option<HudSyncOutcome>,
    },
    Stills {
        lap_id: String,
        start: Option<FrameImage>,
        end: Option<FrameImage>,
    },
    SaveProgress {
        lap_id: String,
        fraction: f32,
    },
    SaveFinished {
        lap_id: String,
        outcome: ReplaySaveOutcome,
    },
    Failed {
        lap_id: String,
        message: String,
    },
    Cancelled {
        lap_id: String,
    },
}

pub struct ReplayHandle {
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub events: Receiver<ReplayEvent>,
}

impl ReplayHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn join(mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for ReplayHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn lap_span_ms(record: &LapRecord) -> i32 {
    let span = ((record.end_tick_nanos - record.start_tick_nanos) / 1_000_000) as i32;
    if span >= record.lap_time_ms - 2_000 && span <= record.lap_time_ms + 2_000 {
        span
    } else {
        record.lap_time_ms
    }
}

pub fn discard_pending(data_dir: &Path, lap_id: &str) -> Result<bool, String> {
    let store = LapStore::new(data_dir);
    store
        .discard_source(lap_id)
        .map_err(|error| error.to_string())
}

pub fn remove_replay(data_dir: &Path, lap_id: &str) -> Result<bool, String> {
    let store = LapStore::new(data_dir);
    store
        .remove_replay(lap_id)
        .map_err(|error| error.to_string())
}

pub fn start_replay_import(data_dir: &Path, lap_id: &str, source: Option<PathBuf>) -> ReplayHandle {
    let data_dir = data_dir.to_path_buf();
    let lap_id = lap_id.to_owned();
    spawn_job(data_dir.clone(), lap_id.clone(), move |events, cancel| {
        let data_dir = data_dir.as_path();
        let lap_id = lap_id.as_str();
        let store = LapStore::new(data_dir);
        let source = match source {
            Some(path) => match store.copy_source(lap_id, &path) {
                Ok(path) => path,
                Err(error) => {
                    let _ = events.send(ReplayEvent::Failed {
                        lap_id: lap_id.to_owned(),
                        message: error.to_string(),
                    });
                    return;
                }
            },
            None => match store.lap_dir(lap_id) {
                Ok(dir) => dir.join("source.mp4"),
                Err(error) => {
                    let _ = events.send(ReplayEvent::Failed {
                        lap_id: lap_id.to_owned(),
                        message: error.to_string(),
                    });
                    return;
                }
            },
        };
        if !source.is_file() {
            let _ = events.send(ReplayEvent::Failed {
                lap_id: lap_id.to_owned(),
                message: "The replay source could not be found.".to_owned(),
            });
            return;
        }
        let probe = match probe_clip(&source) {
            Ok(probe) => probe,
            Err(error) => {
                let _ = store.discard_source(lap_id);
                let _ = events.send(ReplayEvent::Failed {
                    lap_id: lap_id.to_owned(),
                    message: format!("Could not read the replay: {error}"),
                });
                return;
            }
        };
        let duration_ms = if probe.duration_ms > 0 {
            probe.duration_ms
        } else {
            let record = store.load(lap_id);
            record
                .map(|record| i64::from(record.lap_time_ms) + i64::from(record.lead_in_ms))
                .unwrap_or(0)
        };
        let frame_times = frame_times_us(&source).unwrap_or_default();
        let keyframes = keyframe_times_ms(&source).unwrap_or_default();
        let had_clip = store
            .lap_dir(lap_id)
            .map(|dir| dir.join("replay.mp4").is_file())
            .unwrap_or(false);
        let _ = events.send(ReplayEvent::SourcePrepared {
            lap_id: lap_id.to_owned(),
            duration_ms,
            frame_duration_us: probe.frame_duration_us,
            frame_times,
            had_clip,
        });
        let Some(record) = store.load(lap_id) else {
            let _ = events.send(ReplayEvent::Failed {
                lap_id: lap_id.to_owned(),
                message: "Lap not found.".to_owned(),
            });
            return;
        };
        let span_ms = lap_span_ms(&record);
        let glyphs = match glyphs() {
            Ok(glyphs) => glyphs,
            Err(message) => {
                let _ = events.send(ReplayEvent::Failed {
                    lap_id: lap_id.to_owned(),
                    message,
                });
                return;
            }
        };
        let result = run_hud_sync(
            &source,
            &glyphs,
            record.lap_time_ms,
            span_ms,
            duration_ms,
            &keyframes,
            &mut |probe| {
                let _ = events.send(ReplayEvent::SyncProbe {
                    lap_id: lap_id.to_owned(),
                    probe,
                });
            },
            &mut |done, total| {
                let _ = events.send(ReplayEvent::SyncProgress {
                    lap_id: lap_id.to_owned(),
                    done,
                    total,
                });
            },
            cancel,
        );
        match result {
            Ok(outcome) => {
                let _ = events.send(ReplayEvent::SyncFinished {
                    lap_id: lap_id.to_owned(),
                    outcome,
                });
            }
            Err(MediaError::Cancelled) => {
                let _ = events.send(ReplayEvent::Cancelled {
                    lap_id: lap_id.to_owned(),
                });
            }
            Err(error) => {
                let _ = events.send(ReplayEvent::Failed {
                    lap_id: lap_id.to_owned(),
                    message: error.to_string(),
                });
            }
        }
    })
}

pub fn start_replay_stills(
    data_dir: &Path,
    lap_id: &str,
    source_ms: i64,
    end_ms: i64,
) -> ReplayHandle {
    let data_dir = data_dir.to_path_buf();
    let lap_id = lap_id.to_owned();
    spawn_job(data_dir.clone(), lap_id.clone(), move |events, cancel| {
        let data_dir = data_dir.as_path();
        let lap_id = lap_id.as_str();
        let store = LapStore::new(data_dir);
        let Ok(dir) = store.lap_dir(lap_id) else {
            return;
        };
        let source = dir.join("source.mp4");
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let start = extract_frame_at(&source, source_ms, STILL_WIDTH, STILL_HEIGHT)
            .ok()
            .flatten();
        let end = extract_frame_at(&source, end_ms, STILL_WIDTH, STILL_HEIGHT)
            .ok()
            .flatten();
        let _ = events.send(ReplayEvent::Stills {
            lap_id: lap_id.to_owned(),
            start,
            end,
        });
    })
}

pub fn start_replay_save(
    data_dir: &Path,
    lap_id: &str,
    start_ms: i64,
    profile: ReplayProfile,
) -> ReplayHandle {
    let data_dir = data_dir.to_path_buf();
    let lap_id = lap_id.to_owned();
    spawn_job(data_dir.clone(), lap_id.clone(), move |events, cancel| {
        let data_dir = data_dir.as_path();
        let lap_id = lap_id.as_str();
        let store = LapStore::new(data_dir);
        let Some(record) = store.load(lap_id) else {
            let _ = events.send(ReplayEvent::SaveFinished {
                lap_id: lap_id.to_owned(),
                outcome: ReplaySaveOutcome::Failed {
                    message: "Lap not found.".to_owned(),
                },
            });
            return;
        };
        if record.origin == LapOrigin::Fetched {
            let _ = events.send(ReplayEvent::SaveFinished {
                lap_id: lap_id.to_owned(),
                outcome: ReplaySaveOutcome::Failed {
                    message: "Fetched laps are read-only.".to_owned(),
                },
            });
            return;
        }
        let Ok(dir) = store.lap_dir(lap_id) else {
            let _ = events.send(ReplayEvent::SaveFinished {
                lap_id: lap_id.to_owned(),
                outcome: ReplaySaveOutcome::Failed {
                    message: "Lap directory is not valid.".to_owned(),
                },
            });
            return;
        };
        let source = dir.join("source.mp4");
        if !source.is_file() {
            let _ = events.send(ReplayEvent::SaveFinished {
                lap_id: lap_id.to_owned(),
                outcome: ReplaySaveOutcome::Failed {
                    message: "No pending replay to save.".to_owned(),
                },
            });
            return;
        }
        let span_ms = lap_span_ms(&record);
        let duration_ms = probe_clip(&source)
            .map(|probe| probe.duration_ms)
            .unwrap_or(0)
            .max(i64::from(record.lap_time_ms) + i64::from(record.lead_in_ms));
        let clock = LapClock::for_lap_start(start_ms, record.lap_time_ms, span_ms);
        let frames = FrameTimeline::of(&frame_times_us(&source).unwrap_or_default());
        let Some(range) = sync_trim_plan(clock, duration_ms, frames.as_ref(), None) else {
            let _ = events.send(ReplayEvent::SaveFinished {
                lap_id: lap_id.to_owned(),
                outcome: ReplaySaveOutcome::Failed {
                    message: "The clip is shorter than the lap.".to_owned(),
                },
            });
            return;
        };
        let _ = events.send(ReplayEvent::SaveProgress {
            lap_id: lap_id.to_owned(),
            fraction: 0.0,
        });
        let stage = dir.join("replay.mp4.tmp");
        let trim = trim_remux(
            &source,
            &stage,
            lapcraft_media::TrimWindow {
                start_ms: range.start_ms,
                end_ms: range.end_ms,
            },
            cancel,
        );
        let trimmed = match trim {
            Ok(trimmed) => trimmed,
            Err(MediaError::Cancelled) => {
                let _ = events.send(ReplayEvent::Cancelled {
                    lap_id: lap_id.to_owned(),
                });
                return;
            }
            Err(error) => {
                let _ = events.send(ReplayEvent::SaveFinished {
                    lap_id: lap_id.to_owned(),
                    outcome: ReplaySaveOutcome::Failed {
                        message: error.to_string(),
                    },
                });
                return;
            }
        };
        let _ = events.send(ReplayEvent::SaveProgress {
            lap_id: lap_id.to_owned(),
            fraction: 0.35,
        });
        let mut compact_failed = false;
        if profile.transcode {
            let compact = dir.join("replay.mp4.compact.mp4");
            let transcode_profile = lapcraft_media::TranscodeProfile {
                width: profile.width.max(1) as u32,
                height: profile.height.max(1) as u32,
                codec: match profile.codec {
                    lapcraft_formats::ReplayCodec::H264 => lapcraft_media::VideoCodec::H264,
                    lapcraft_formats::ReplayCodec::Hevc => lapcraft_media::VideoCodec::Hevc,
                },
                video_bitrate: i64::from(profile.video_bitrate),
                keyframe_interval_seconds: profile.keyframe_interval_seconds,
                audio: match profile.audio {
                    lapcraft_formats::ReplayAudio::Stereo => lapcraft_media::AudioMode::Stereo,
                    lapcraft_formats::ReplayAudio::Mono => lapcraft_media::AudioMode::Mono,
                    lapcraft_formats::ReplayAudio::Remove => lapcraft_media::AudioMode::Remove,
                },
                audio_bitrate: i64::from(profile.audio_bitrate),
            };
            let result = transcode(
                &stage,
                &compact,
                &transcode_profile,
                &mut |fraction| {
                    let _ = events.send(ReplayEvent::SaveProgress {
                        lap_id: lap_id.to_owned(),
                        fraction: 0.35 + fraction * 0.55,
                    });
                },
                cancel,
            );
            match result {
                Ok(()) => {
                    if std::fs::rename(&compact, &stage).is_err() {
                        compact_failed = true;
                    }
                    let _ = std::fs::remove_file(&compact);
                }
                Err(MediaError::Cancelled) => {
                    let _ = std::fs::remove_file(&stage);
                    let _ = std::fs::remove_file(&compact);
                    let _ = events.send(ReplayEvent::Cancelled {
                        lap_id: lap_id.to_owned(),
                    });
                    return;
                }
                Err(_) => {
                    compact_failed = true;
                    let _ = std::fs::remove_file(&compact);
                }
            }
        }
        match store.attach_trimmed_clip(lap_id, &stage, trimmed.start_offset_ms) {
            Ok(Some(_)) => {
                let _ = events.send(ReplayEvent::SaveProgress {
                    lap_id: lap_id.to_owned(),
                    fraction: 1.0,
                });
                let _ = events.send(ReplayEvent::SaveFinished {
                    lap_id: lap_id.to_owned(),
                    outcome: ReplaySaveOutcome::Saved { compact_failed },
                });
            }
            Ok(None) => {
                let _ = events.send(ReplayEvent::SaveFinished {
                    lap_id: lap_id.to_owned(),
                    outcome: ReplaySaveOutcome::Failed {
                        message: "Lap not found.".to_owned(),
                    },
                });
            }
            Err(error) => {
                let _ = std::fs::remove_file(&stage);
                let _ = events.send(ReplayEvent::SaveFinished {
                    lap_id: lap_id.to_owned(),
                    outcome: ReplaySaveOutcome::Failed {
                        message: error.to_string(),
                    },
                });
            }
        }
    })
}

fn spawn_job<F>(_data_dir: PathBuf, _lap_id: String, job: F) -> ReplayHandle
where
    F: FnOnce(Sender<ReplayEvent>, &AtomicBool) + Send + 'static,
{
    let (sender, receiver) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    let join = thread::spawn(move || job(sender, thread_cancel.as_ref()));
    ReplayHandle {
        cancel,
        join: Some(join),
        events: receiver,
    }
}

struct HudProbeAttempt {
    prep: Option<Prepared>,
    read: Option<Read>,
    probe: HudProbeView,
}

fn probe_retry_times(
    point_ms: i64,
    points: &[i64],
    keyframes: &[i64],
    sync_only: bool,
    lap_start_ms: i64,
    lap_end_ms: i64,
    clip_duration_ms: i64,
) -> Vec<i64> {
    if clip_duration_ms <= 0 {
        return Vec::new();
    }
    let min_ms = lap_start_ms.max(0);
    let max_ms = lap_end_ms.min(clip_duration_ms - 1);
    if max_ms < min_ms {
        return Vec::new();
    }
    let mut out = Vec::new();
    if sync_only {
        let mut candidates: Vec<i64> = keyframes
            .iter()
            .copied()
            .filter(|keyframe| {
                *keyframe >= min_ms && *keyframe <= max_ms && !points.contains(keyframe)
            })
            .collect();
        candidates.sort_by_key(|keyframe| ((keyframe - point_ms).abs(), *keyframe));
        candidates.dedup();
        candidates.truncate(PROBE_RETRIES);
        return candidates;
    }
    for offset in [
        PROBE_RETRY_STEP_MS,
        -PROBE_RETRY_STEP_MS,
        PROBE_RETRY_STEP_MS * 2,
    ] {
        if out.len() >= PROBE_RETRIES {
            break;
        }
        let candidate = (point_ms + offset).clamp(min_ms, max_ms);
        if candidate == point_ms || points.contains(&candidate) || out.contains(&candidate) {
            continue;
        }
        out.push(candidate);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn probe_hud_frame(
    source: &Path,
    clip_ms: i64,
    glyphs: &HudGlyphs,
    lap_time_ms: i32,
    span_ms: i32,
    start_max: i64,
    calibration: Option<&Calibration>,
    crop_box: HudBox,
    bounds: &mut Option<HudBox>,
    slots: Option<&[HudBox]>,
) -> Result<Option<HudProbeAttempt>, MediaError> {
    let Some(frame) = extract_hud_frame(source, clip_ms)? else {
        return Ok(None);
    };
    let gray = gray_from_rgba(&frame.rgba, frame.width as i32, frame.height as i32);
    let prep = if let Some(calibration) = calibration {
        prepare(
            &gray,
            frame.width as i32,
            frame.height as i32,
            Some(calibration.bounds),
            Some(&calibration.slots),
        )
    } else {
        let prepared = prepare(
            &gray,
            frame.width as i32,
            frame.height as i32,
            *bounds,
            slots,
        );
        if bounds.is_none() {
            *bounds = prepared.as_ref().map(|prepared| prepared.bounds);
        }
        prepared
    };
    let crop = crop_timer(&frame, crop_box);
    let found = prep.as_ref().and_then(|prepared| {
        read(
            prepared,
            glyphs,
            lap_time_ms,
            span_ms,
            clip_ms,
            start_max,
            500,
        )
    });
    let probe = HudProbeView {
        clip_ms,
        timer_ms: found.map(|found| found.timer_ms),
        score: found.map_or(0.0, |found| found.score),
        margin: found.map_or(0.0, |found| found.margin),
        thumb: frame.thumbnail(),
        crop,
    };
    Ok(Some(HudProbeAttempt {
        prep,
        read: found,
        probe,
    }))
}

#[allow(clippy::too_many_arguments)]
fn run_hud_sync(
    source: &Path,
    glyphs: &HudGlyphs,
    lap_time_ms: i32,
    span_ms: i32,
    duration_ms: i64,
    keyframes: &[i64],
    on_probe: &mut dyn FnMut(HudProbeView),
    on_progress: &mut dyn FnMut(usize, usize),
    cancel: &AtomicBool,
) -> Result<Option<HudSyncOutcome>, MediaError> {
    if lap_time_ms <= 0 || span_ms <= 0 || duration_ms <= 0 {
        return Ok(None);
    }
    let start_max = (duration_ms - i64::from(span_ms) + 600).max(1_200);
    let calibrated = calibrate_clip(source, duration_ms, keyframes, cancel)?;
    let crop_box = calibrated
        .as_ref()
        .map_or(WHOLE_BAND_BOX, |calibrated| calibrated.crop_box);
    let calibration = calibrated
        .as_ref()
        .map(|calibrated| &calibrated.calibration);
    let mut bounds = calibration.map(|calibration| calibration.bounds);
    let slots = calibration.map(|calibration| calibration.slots.clone());
    let total = HUD_PROBES;
    let positions = probe_positions(duration_ms, span_ms, total);
    let lap_start = (duration_ms - i64::from(span_ms)).max(0);
    let lap_end = lap_start + i64::from(span_ms);
    let on_keyframes = HudSync::keyframe_probes(&positions, keyframes, lap_start, lap_end, 3);
    let sync_only = !on_keyframes.is_empty();
    let points = if on_keyframes.is_empty() {
        positions
    } else {
        on_keyframes
    };
    let mut reads: Vec<HudRead> = Vec::new();
    let mut prepared = Vec::new();
    for (index, clip_ms) in points.iter().copied().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        let primary = probe_hud_frame(
            source,
            clip_ms,
            glyphs,
            lap_time_ms,
            span_ms,
            start_max,
            calibration,
            crop_box,
            &mut bounds,
            slots.as_deref(),
        )?;
        let mut selected = primary;
        if selected
            .as_ref()
            .is_some_and(|attempt| attempt.prep.is_some() && attempt.read.is_none())
        {
            let retry_times = probe_retry_times(
                clip_ms,
                &points,
                keyframes,
                sync_only,
                lap_start,
                lap_end,
                duration_ms,
            );
            for retry_ms in retry_times {
                if cancel.load(Ordering::Relaxed) {
                    return Err(MediaError::Cancelled);
                }
                let Some(attempt) = probe_hud_frame(
                    source,
                    retry_ms,
                    glyphs,
                    lap_time_ms,
                    span_ms,
                    start_max,
                    calibration,
                    crop_box,
                    &mut bounds,
                    slots.as_deref(),
                )?
                else {
                    continue;
                };
                if attempt.read.is_some() {
                    selected = Some(attempt);
                    break;
                }
            }
        }
        let (prep, read_result, probe) = match selected {
            Some(attempt) => (attempt.prep, attempt.read, attempt.probe),
            None => (
                None,
                None,
                HudProbeView {
                    clip_ms,
                    timer_ms: None,
                    score: 0.0,
                    margin: 0.0,
                    thumb: None,
                    crop: None,
                },
            ),
        };
        let read_clip_ms = probe.clip_ms;
        on_probe(probe);
        if let (Some(prepared_frame), Some(found)) = (prep, read_result) {
            reads.push(HudRead {
                clip_ms: read_clip_ms,
                timer_ms: found.timer_ms,
                margin: found.margin,
                score: found.score,
            });
            prepared.push((read_clip_ms, prepared_frame));
        }
        on_progress(index + 1, points.len());
    }
    if reads.len() < 3 {
        return Ok(None);
    }
    let Some(mut vote) = HudSync::vote(
        &reads,
        lap_time_ms,
        span_ms,
        40.0,
        5.0,
        -1_000.0,
        Some(start_max as f64),
        None,
        true,
    ) else {
        return Ok(None);
    };
    if vote.inliers < 3 {
        return Ok(None);
    }
    let ratio = f64::from(lap_time_ms) / f64::from(span_ms);
    let mut refined = Vec::new();
    for (clip_ms, prepared) in &prepared {
        let center = (((*clip_ms - vote.start_ms) as f64 * ratio) + 0.5).floor() as i32;
        let Some(found) = read_near(prepared, glyphs, center, VERIFY_SLACK_MS) else {
            continue;
        };
        if (found.timer_ms - center).abs() <= VERIFY_KEEP_MS {
            refined.push(HudRead {
                clip_ms: *clip_ms,
                timer_ms: found.timer_ms,
                margin: found.margin,
                score: found.score,
            });
        }
    }
    let mut final_reads = reads;
    if refined.len() >= 3
        && let Some(second) = HudSync::vote(
            &refined,
            lap_time_ms,
            span_ms,
            40.0,
            5.0,
            -1_000.0,
            Some(start_max as f64),
            None,
            true,
        )
        && second.inliers >= 3
    {
        vote = second;
        final_reads = refined;
    }
    if vote.start_ms < 0 || vote.start_ms > duration_ms - i64::from(span_ms) + 2_000 {
        return Ok(None);
    }
    let _ = (final_reads, sync_only);
    Ok(Some(HudSyncOutcome {
        start_ms: vote.start_ms,
        inliers: vote.inliers,
        total: vote.total,
        rms_ms: vote.rms_ms,
        keyframes: sync_only,
    }))
}

fn calibrate_clip(
    source: &Path,
    duration_ms: i64,
    keyframes: &[i64],
    cancel: &AtomicBool,
) -> Result<Option<ClipCalibration>, MediaError> {
    let mut candidates = calibrate_points(source, duration_ms, keyframes, cancel)?;
    if candidates.is_empty() && !keyframes.is_empty() {
        candidates = calibrate_points(source, duration_ms, &[], cancel)?;
    }
    Ok(merge_calibration(candidates))
}

fn merge_calibration(candidates: Vec<Calibration>) -> Option<ClipCalibration> {
    if candidates.is_empty() {
        return None;
    }
    let crop_box = union_bounds(candidates.iter().map(|candidate| &candidate.bounds))?;
    if candidates.len() == 1 {
        let calibration = candidates.into_iter().next().unwrap();
        return Some(ClipCalibration {
            calibration,
            crop_box,
        });
    }
    let y0 = median(candidates.iter().map(|c| c.bounds.y0).collect());
    let y1 = median(candidates.iter().map(|c| c.bounds.y1).collect());
    let slots = (0..TIMER_CELLS)
        .map(|index| HudBox {
            x0: median(candidates.iter().map(|c| c.slots[index].x0).collect()),
            y0,
            x1: median(candidates.iter().map(|c| c.slots[index].x1).collect()),
            y1,
        })
        .collect::<Vec<_>>();
    let bounds = HudBox {
        x0: slots.first().unwrap().x0,
        y0,
        x1: slots.last().unwrap().x1,
        y1,
    };
    Some(ClipCalibration {
        calibration: Calibration { bounds, slots },
        crop_box,
    })
}

fn union_bounds<'a>(mut boxes: impl Iterator<Item = &'a HudBox>) -> Option<HudBox> {
    let first = boxes.next()?;
    let mut out = *first;
    for item in boxes {
        out.x0 = out.x0.min(item.x0);
        out.y0 = out.y0.min(item.y0);
        out.x1 = out.x1.max(item.x1);
        out.y1 = out.y1.max(item.y1);
    }
    Some(out)
}

fn crop_timer(frame: &FrameImage, box_: HudBox) -> Option<FrameImage> {
    let rect = frame_rect(box_, frame.width as i32, frame.height as i32);
    let x0 = (rect.x0 - CROP_PAD).max(0);
    let y0 = (rect.y0 - CROP_PAD).max(0);
    let x1 = (rect.x1 + CROP_PAD).min(frame.width as i32 - 1);
    let y1 = (rect.y1 + CROP_PAD).min(frame.height as i32 - 1);
    frame.crop(x0, y0, x1, y1)
}

fn calibrate_points(
    source: &Path,
    duration_ms: i64,
    keyframes: &[i64],
    cancel: &AtomicBool,
) -> Result<Vec<Calibration>, MediaError> {
    let sync_only = !keyframes.is_empty();
    let mut points = Vec::new();
    for index in 0..CALIBRATION_FRAMES {
        let fraction = 0.15 + 0.70 * index as f64 / (CALIBRATION_FRAMES - 1).max(1) as f64;
        let target = round_half_up(fraction * duration_ms as f64);
        let clip_ms = if sync_only {
            keyframes
                .iter()
                .copied()
                .min_by_key(|keyframe| (keyframe - target).abs())
                .unwrap_or(target)
        } else {
            target
        };
        let clamped = clip_ms.clamp(0, (duration_ms - 1).max(0));
        if !points.contains(&clamped) {
            points.push(clamped);
        }
    }
    let mut candidates = Vec::new();
    for clip_ms in points {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        let Some(frame) = extract_hud_frame(source, clip_ms)? else {
            continue;
        };
        let gray = gray_from_rgba(&frame.rgba, frame.width as i32, frame.height as i32);
        if let Some(calibration) = calibrate(&gray, frame.width as i32, frame.height as i32) {
            candidates.push(calibration);
        }
    }
    Ok(candidates)
}

fn median(mut values: Vec<i32>) -> i32 {
    values.sort_unstable();
    values[values.len() / 2]
}

fn round_half_up(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

pub fn sync_preview(
    data_dir: &Path,
    lap_id: &str,
    start_ms: Option<i64>,
) -> Result<ReplaySyncPreview, String> {
    let store = LapStore::new(data_dir);
    let record = store
        .load(lap_id)
        .ok_or_else(|| "Lap not found.".to_owned())?;
    let dir = store.lap_dir(lap_id).map_err(|error| error.to_string())?;
    let source = dir.join("source.mp4");
    let duration_ms = if source.is_file() {
        probe_clip(&source)
            .map(|probe| probe.duration_ms)
            .unwrap_or(0)
    } else {
        0
    };
    let frame_times = if source.is_file() {
        frame_times_us(&source).unwrap_or_default()
    } else {
        Vec::new()
    };
    let samples = store.read_samples(lap_id).unwrap_or_default();
    let span_ms = lap_span_ms(&record);
    let lap_clock =
        start_ms.map(|start| LapClock::for_lap_start(start, record.lap_time_ms, span_ms));
    let frames = FrameTimeline::of(&frame_times);
    let range =
        lap_clock.and_then(|clock| sync_trim_plan(clock, duration_ms, frames.as_ref(), None));
    let check = lap_clock.map(|clock| {
        let end_percent =
            TrackProgress::percent_at(&samples, record.start_tick_nanos, record.lap_time_ms);
        check_sync(clock, duration_ms, end_percent, 2.0)
    });
    Ok(ReplaySyncPreview {
        record,
        duration_ms,
        frame_times,
        frame_duration_us: if source.is_file() {
            probe_clip(&source)
                .map(|probe| probe.frame_duration_us)
                .unwrap_or(33_000)
        } else {
            33_000
        },
        range,
        check,
    })
}

pub struct ReplaySyncPreview {
    pub record: LapRecord,
    pub duration_ms: i64,
    pub frame_times: Vec<i64>,
    pub frame_duration_us: i64,
    pub range: Option<TrimRange>,
    pub check: Option<SyncCheck>,
}

pub fn snap_to_frame(frame_times: &[i64], clip_ms: i64) -> i64 {
    let timeline = FrameTimeline::of(frame_times);
    TrimTicks::snap_ms(clip_ms, timeline.as_ref())
}

pub fn build_still(source: &Path, clip_ms: i64) -> Option<FrameImage> {
    extract_frame_at(source, clip_ms, STILL_WIDTH, STILL_HEIGHT)
        .ok()
        .flatten()
}

pub fn frame_step(frame_times: &[i64], base_ms: i64, frames: i32, frame_duration_us: i64) -> i64 {
    let timeline = FrameTimeline::of(frame_times);
    if let Some(timeline) = timeline.as_ref()
        && let Some(target) = timeline.target_us(base_ms * 1_000, frames)
    {
        return (target + 999) / 1_000;
    }
    let target_us = base_ms * 1_000 + i64::from(frames) * frame_duration_us;
    if target_us <= 0 {
        0
    } else {
        (target_us + 999) / 1_000
    }
}

#[cfg(test)]
mod hud_crop_tests {
    use super::*;

    fn calibration(x0: i32, y0: i32, x1: i32, y1: i32) -> Calibration {
        let bounds = HudBox { x0, y0, x1, y1 };
        Calibration {
            bounds,
            slots: vec![bounds; TIMER_CELLS],
        }
    }

    #[test]
    fn merged_calibration_crops_from_the_union_of_candidate_boxes() {
        let merged = merge_calibration(vec![
            calibration(10, 20, 108, 60),
            calibration(14, 18, 120, 62),
            calibration(8, 22, 112, 58),
        ])
        .unwrap();

        assert_eq!(
            merged.crop_box,
            HudBox {
                x0: 8,
                y0: 18,
                x1: 120,
                y1: 62,
            }
        );
    }

    #[test]
    fn missing_calibration_falls_back_to_the_whole_timer_band() {
        let rect = frame_rect(WHOLE_BAND_BOX, 1920, 1080);

        assert_eq!(
            rect,
            HudBox {
                x0: 691,
                y0: 172,
                x1: 1227,
                y1: 344,
            }
        );
    }
}

#[cfg(test)]
mod probe_retry_tests {
    use super::*;

    #[test]
    fn keyframe_retries_use_nearest_unused_keyframes_in_the_lap() {
        let points = [1_000, 5_000];
        let keyframes = [1_000, 900, 1_200, 1_600, 5_000, 5_100, 9_000];

        let retries = probe_retry_times(1_000, &points, &keyframes, true, 0, 8_000, 8_000);

        assert_eq!(retries, vec![900, 1_200, 1_600]);
    }

    #[test]
    fn exact_retries_step_250ms_and_avoid_other_probe_points() {
        let points = [9_750, 10_000, 10_250];

        let retries = probe_retry_times(10_000, &points, &[], false, 1_000, 12_000, 12_000);

        assert_eq!(retries, vec![10_500]);
    }

    #[test]
    fn exact_retries_clamp_to_the_lap_window() {
        let retries = probe_retry_times(11_900, &[11_900], &[], false, 1_000, 12_000, 12_000);

        assert_eq!(retries, vec![11_999, 11_650]);
    }
}
