use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, JoinHandle};

use lapcraft_media::{AudioMode, ProbeResult, TranscodeProfile, VideoCodec, probe, transcode};
use lapcraft_storage::LapStore;

#[derive(Clone, Debug, PartialEq)]
pub enum ReencodeEvent {
    Progress {
        lap_id: String,
        fraction: f32,
    },
    Finished {
        lap_id: String,
        result: Result<(), String>,
    },
}

pub struct ReencodeHandle {
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub events: Receiver<ReencodeEvent>,
}

impl ReencodeHandle {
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

impl Drop for ReencodeHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn start_reencode(data_dir: &Path, lap_id: &str) -> ReencodeHandle {
    let data_dir = data_dir.to_path_buf();
    let lap_id = lap_id.to_owned();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    let (sender, events) = channel();
    let thread_lap = lap_id.clone();
    let join = thread::spawn(move || {
        let result = run_reencode(&data_dir, &thread_lap, &thread_cancel, &sender);
        let _ = sender.send(ReencodeEvent::Finished {
            lap_id: thread_lap,
            result,
        });
    });
    ReencodeHandle {
        cancel,
        join: Some(join),
        events,
    }
}

fn run_reencode(
    data_dir: &Path,
    lap_id: &str,
    cancel: &AtomicBool,
    events: &std::sync::mpsc::Sender<ReencodeEvent>,
) -> Result<(), String> {
    let store = LapStore::new(data_dir);
    let dir = store.lap_dir(lap_id).map_err(|error| error.to_string())?;
    let replay = dir.join("replay.mp4");
    if !replay.is_file() {
        return Err("No replay clip".to_owned());
    }
    let info = probe(&replay).map_err(|error| error.to_string())?;
    let profile = reencode_profile(&replay, &info)?;
    let output = dir.join("replay.mp4.reencode.mp4");
    let _ = fs::remove_file(&output);
    transcode(
        &replay,
        &output,
        &profile,
        &mut |fraction| {
            let _ = events.send(ReencodeEvent::Progress {
                lap_id: lap_id.to_owned(),
                fraction,
            });
        },
        cancel,
    )
    .map_err(|error| {
        let _ = fs::remove_file(&output);
        if cancel.load(Ordering::SeqCst) {
            "Re-encode cancelled".to_owned()
        } else {
            error.to_string()
        }
    })?;
    if output.metadata().map_or(true, |meta| meta.len() == 0) {
        let _ = fs::remove_file(&output);
        return Err("Re-encode produced an empty clip".to_owned());
    }
    swap_replay(&replay, &output).inspect_err(|_| {
        let _ = fs::remove_file(&output);
    })?;
    Ok(())
}

fn reencode_profile(path: &Path, info: &ProbeResult) -> Result<TranscodeProfile, String> {
    let duration_ms = info
        .duration
        .map(|duration| duration.as_millis() as i64)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| "Replay clip has no duration".to_owned())?;
    let bytes = fs::metadata(path).map_err(|error| error.to_string())?.len();
    let source_bitrate = ((bytes as i64 * 8 * 1_000 / duration_ms).max(1_000_000)) as i64;
    let codec = if info.video.codec.to_ascii_lowercase().contains("hevc")
        || info.video.codec.to_ascii_lowercase().contains("265")
    {
        VideoCodec::Hevc
    } else {
        VideoCodec::H264
    };
    Ok(TranscodeProfile {
        width: info.video.width,
        height: info.video.height,
        codec,
        video_bitrate: (source_bitrate as f64 * 1.35).round() as i64,
        keyframe_interval_seconds: 0.1,
        audio: if info.audio.is_some() {
            AudioMode::Stereo
        } else {
            AudioMode::Remove
        },
        audio_bitrate: 96_000,
    })
}

fn swap_replay(replay: &Path, output: &Path) -> Result<(), String> {
    let backup = replay.with_file_name("replay.mp4.bak");
    let _ = fs::remove_file(&backup);
    fs::rename(replay, &backup).map_err(|error| error.to_string())?;
    if fs::rename(output, replay).is_ok() {
        let _ = fs::remove_file(&backup);
        Ok(())
    } else {
        let _ = fs::rename(&backup, replay);
        let _ = fs::remove_file(output);
        Err("Could not replace the replay clip".to_owned())
    }
}
