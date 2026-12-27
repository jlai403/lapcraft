use super::*;
use crate::replay_state::{AutoSyncState, ReplayScreenState, to_render_image};
use gpui::{ImageSource, ObjectFit, PathPromptOptions, img};
use lapcraft_app::{
    ReplayEvent, ReplaySaveOutcome, discard_pending, remove_replay, start_replay_import,
    start_replay_save, start_replay_stills,
};
use lapcraft_domain::clip::TrimRange;
use lapcraft_domain::hud::{HudRead, HudSync, format_timer};
use lapcraft_formats::{
    ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayProfile, ReplayResolution,
    audio_caption, codec_caption, estimate_replay_bytes, keyframes_caption, preset_caption,
    resolution_caption,
};

use lapcraft_storage::PublishedAction;

impl AppState {
    pub(super) fn poll_replay_jobs(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut events = Vec::new();
        if let Some(handle) = self.replay_job.as_ref() {
            while let Ok(event) = handle.events.try_recv() {
                events.push(event);
            }
        }
        for event in events {
            changed = true;
            self.handle_replay_event(event, cx);
        }
        let mut still_events = Vec::new();
        if let Some(handle) = self.stills_job.as_ref() {
            while let Ok(event) = handle.events.try_recv() {
                still_events.push(event);
            }
        }
        for event in still_events {
            changed = true;
            self.handle_replay_event(event, cx);
        }
        changed
    }

    pub(super) fn close_replay_screen(&mut self) {
        if let Some(handle) = self.replay_job.take() {
            handle.cancel();
        }
        if let Some(handle) = self.stills_job.take() {
            handle.cancel();
        }
        self.replay_screen = None;
        self.replay_images.clear();
    }

    pub(super) fn close_replay_top(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        if screen.confirming_discard {
            screen.confirming_discard = false;
            cx.notify();
            return;
        }
        if screen.review_index.is_some() {
            screen.review_index = None;
            cx.notify();
            return;
        }
        if screen.saving {
            if let Some(handle) = self.replay_job.as_ref() {
                handle.cancel();
            }
            cx.notify();
            return;
        }
        self.close_replay_screen();
        cx.notify();
    }

    fn ensure_replay_screen(&mut self, lap_id: &str) -> bool {
        if self
            .replay_screen
            .as_ref()
            .is_some_and(|screen| screen.lap_id == lap_id)
        {
            return true;
        }
        let Some(record) = self.store.load(lap_id) else {
            self.set_notice("Could not read lap metadata", NoticeKind::Error);
            return false;
        };
        if record.origin == LapOrigin::Fetched {
            self.set_notice("Fetched laps are read-only", NoticeKind::Info);
            return false;
        }
        let samples = self.store.read_samples(lap_id).unwrap_or_default();
        let had_clip = self
            .store
            .lap_dir(lap_id)
            .map(|dir| dir.join("replay.mp4").is_file())
            .unwrap_or(false);
        if let Some(handle) = self.replay_job.take() {
            handle.cancel();
        }
        if let Some(handle) = self.stills_job.take() {
            handle.cancel();
        }
        self.replay_images.clear();
        self.replay_screen = Some(ReplayScreenState::new(
            lap_id,
            record,
            samples,
            had_clip,
            &self.settings,
        ));
        true
    }

    fn raw_replay_target_lap(&self, cx: &App) -> Option<String> {
        if let Some(screen) = self.replay_screen.as_ref() {
            return Some(screen.lap_id.clone());
        }
        if let Some(player) = self.player.as_ref() {
            return Some(player.lap_id.clone());
        }
        if self.section == Section::Library {
            return self
                .library_rows(cx)
                .get(self.library_selected)
                .map(|summary| summary.lap_id.clone());
        }
        None
    }

    fn reject_fetched_replay(&mut self, lap_id: &str) -> bool {
        if self
            .store
            .load(lap_id)
            .is_some_and(|record| record.origin == LapOrigin::Fetched)
        {
            self.set_notice("Fetched laps are read-only", NoticeKind::Info);
            true
        } else {
            false
        }
    }

    pub(super) fn replay_target_lap(&mut self, cx: &App) -> Result<Option<String>, ()> {
        let Some(lap_id) = self.raw_replay_target_lap(cx) else {
            return Ok(None);
        };
        if self.reject_fetched_replay(&lap_id) {
            return Err(());
        }
        Ok(Some(lap_id))
    }

    pub(super) fn lap_has_pending(&self, lap_id: &str) -> bool {
        self.store
            .lap_dir(lap_id)
            .map(|dir| dir.join("source.mp4").is_file())
            .unwrap_or(false)
    }

    pub(super) fn start_replay_import_with_screen(
        &mut self,
        lap_id: &str,
        source: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if !self.ensure_replay_screen(lap_id) {
            return;
        }
        if let Some(screen) = self.replay_screen.as_mut() {
            screen.retry();
            screen.source_ready = false;
        }
        self.replay_images.clear();
        if let Some(handle) = self.replay_job.take() {
            handle.cancel();
        }
        self.overlay = None;
        self.replay_job = Some(start_replay_import(
            &self.paths.data_dir,
            lap_id,
            Some(source),
        ));
        cx.notify();
    }

    pub(super) fn pick_replay_source_for_lap(
        &mut self,
        lap_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_fetched_replay(lap_id) {
            cx.notify();
            return;
        }
        let lap_id = lap_id.to_owned();
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a replay clip".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            this.update_in(cx, |app, _window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        app.start_replay_import_with_screen(&lap_id, path, cx);
                    } else {
                        app.set_notice("Replay import cancelled", NoticeKind::Info);
                        cx.notify();
                    }
                }
                Ok(Ok(None)) => {
                    app.set_notice("Replay import cancelled", NoticeKind::Info);
                    cx.notify();
                }
                Ok(Err(error)) => {
                    app.set_notice(
                        format!("Could not open the file picker: {error}"),
                        NoticeKind::Error,
                    );
                    cx.notify();
                }
                Err(_) => {}
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn resume_replay_for_lap(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        if self.reject_fetched_replay(lap_id) {
            cx.notify();
            return;
        }
        if !self.lap_has_pending(lap_id) {
            self.set_notice("No pending replay clip to resume", NoticeKind::Error);
            cx.notify();
            return;
        }
        if !self.ensure_replay_screen(lap_id) {
            return;
        }
        if let Some(screen) = self.replay_screen.as_mut() {
            screen.retry();
            screen.source_ready = false;
        }
        self.replay_images.clear();
        if let Some(handle) = self.replay_job.take() {
            handle.cancel();
        }
        self.overlay = None;
        self.replay_job = Some(start_replay_import(&self.paths.data_dir, lap_id, None));
        cx.notify();
    }

    pub(super) fn remove_replay_for_lap(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        if self.reject_fetched_replay(lap_id) {
            cx.notify();
            return;
        }
        match remove_replay(&self.paths.data_dir, lap_id) {
            Ok(had) => {
                if self
                    .replay_screen
                    .as_ref()
                    .is_some_and(|screen| screen.lap_id == lap_id)
                {
                    self.close_replay_screen();
                }
                if let Some(player) = self.player.as_mut()
                    && player.lap_id == lap_id
                {
                    player.clear_replay();
                }
                self.refresh_library();
                self.set_notice(
                    if had {
                        "Replay removed"
                    } else {
                        "No replay was attached"
                    },
                    NoticeKind::Info,
                );
            }
            Err(error) => self.set_notice(
                format!("Could not remove the replay: {error}"),
                NoticeKind::Error,
            ),
        }
        cx.notify();
    }

    pub(super) fn palette_open_replay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lap_id = match self.replay_target_lap(cx) {
            Ok(Some(lap_id)) => lap_id,
            Ok(None) => {
                self.set_notice("Select a lap first", NoticeKind::Error);
                cx.notify();
                return;
            }
            Err(()) => {
                cx.notify();
                return;
            }
        };
        if self.replay_screen.is_none() && self.lap_has_pending(&lap_id) {
            self.resume_replay_for_lap(&lap_id, cx);
            return;
        }
        self.pick_replay_source_for_lap(&lap_id, window, cx);
    }

    pub(super) fn palette_resume_replay(&mut self, cx: &mut Context<Self>) {
        let lap_id = match self.replay_target_lap(cx) {
            Ok(Some(lap_id)) => lap_id,
            Ok(None) => {
                self.set_notice("Select a lap first", NoticeKind::Error);
                cx.notify();
                return;
            }
            Err(()) => {
                cx.notify();
                return;
            }
        };
        self.resume_replay_for_lap(&lap_id, cx);
    }

    pub(super) fn palette_remove_replay(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let lap_id = match self.replay_target_lap(cx) {
            Ok(Some(lap_id)) => lap_id,
            Ok(None) => {
                self.set_notice("Select a lap first", NoticeKind::Error);
                cx.notify();
                return;
            }
            Err(()) => {
                cx.notify();
                return;
            }
        };
        self.remove_replay_for_lap(&lap_id, cx);
    }

    pub(super) fn save_replay_clip(&mut self, cx: &mut Context<Self>) {
        let Some(lap_id) = self
            .replay_screen
            .as_ref()
            .map(|screen| screen.lap_id.clone())
        else {
            return;
        };
        if self.reject_fetched_replay(&lap_id) {
            cx.notify();
            return;
        }
        let Some(screen) = self.replay_screen.as_ref() else {
            return;
        };
        if !screen.save_enabled() {
            let message = screen
                .sync_message()
                .unwrap_or_else(|| "Choose a valid start frame before saving".to_owned());
            self.set_notice(message, NoticeKind::Info);
            cx.notify();
            return;
        }
        let start_ms = screen.lap_start_ms.unwrap_or(0);
        let profile = screen.profile();
        if let Some(screen) = self.replay_screen.as_mut() {
            screen.saving = true;
            screen.save_progress = 0.0;
            screen.error = None;
            screen.confirming_discard = false;
        }
        if let Some(handle) = self.replay_job.take() {
            handle.cancel();
        }
        self.replay_job = Some(start_replay_save(
            &self.paths.data_dir,
            &lap_id,
            start_ms,
            profile,
        ));
        cx.notify();
    }

    pub(super) fn retry_hud_sync(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_ref() else {
            return;
        };
        if !screen.source_ready || screen.saving {
            return;
        }
        let lap_id = screen.lap_id.clone();
        if let Some(screen) = self.replay_screen.as_mut() {
            screen.retry();
        }
        self.replay_images.clear();
        if let Some(handle) = self.replay_job.take() {
            handle.cancel();
        }
        self.replay_job = Some(start_replay_import(&self.paths.data_dir, &lap_id, None));
        cx.notify();
    }

    pub(super) fn start_manual_replay(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        screen.start_manual();
        self.spawn_stills(cx);
        cx.notify();
    }

    pub(super) fn open_replay_review(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        if screen.probes.is_empty() {
            self.set_notice(
                "No probe frames were scanned for this clip",
                NoticeKind::Info,
            );
            cx.notify();
            return;
        }
        if screen.saving {
            return;
        }
        screen.review_index = Some(0);
        cx.notify();
    }

    pub(super) fn toggle_replay_quality(&mut self, cx: &mut Context<Self>) {
        if let Some(screen) = self.replay_screen.as_mut() {
            screen.quality_expanded = !screen.quality_expanded;
            cx.notify();
        }
    }

    fn with_replay_quality(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ReplayScreenState),
    ) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        if screen.saving {
            return;
        }
        change(screen);
        cx.notify();
    }

    pub(super) fn cycle_replay_preset(&mut self, cx: &mut Context<Self>) {
        self.with_replay_quality(cx, |screen| screen.cycle_preset());
    }

    pub(super) fn toggle_replay_resolution(&mut self, cx: &mut Context<Self>) {
        self.with_replay_quality(cx, |screen| screen.toggle_resolution());
    }

    pub(super) fn toggle_replay_codec(&mut self, cx: &mut Context<Self>) {
        self.with_replay_quality(cx, |screen| screen.toggle_codec());
    }

    pub(super) fn cycle_replay_keyframes(&mut self, cx: &mut Context<Self>) {
        self.with_replay_quality(cx, |screen| screen.cycle_keyframes());
    }

    pub(super) fn cycle_replay_audio(&mut self, cx: &mut Context<Self>) {
        self.with_replay_quality(cx, |screen| screen.cycle_audio());
    }

    pub(super) fn request_discard_pending(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        if screen.saving {
            return;
        }
        screen.confirming_discard = true;
        cx.notify();
    }

    fn confirm_discard_pending(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_ref() else {
            return;
        };
        let lap_id = screen.lap_id.clone();
        let result = discard_pending(&self.paths.data_dir, &lap_id);
        match result {
            Ok(_) => {
                self.close_replay_screen();
                self.refresh_library();
                self.set_notice("Clip discarded", NoticeKind::Info);
            }
            Err(error) => {
                if let Some(screen) = self.replay_screen.as_mut() {
                    screen.confirming_discard = false;
                    screen.error = Some(format!("Could not discard the clip: {error}"));
                }
            }
        }
        cx.notify();
    }

    fn cancel_discard_pending(&mut self, cx: &mut Context<Self>) {
        if let Some(screen) = self.replay_screen.as_mut() {
            screen.confirming_discard = false;
            cx.notify();
        }
    }

    pub(super) fn replay_step(&mut self, frames: i32, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        if screen.saving || !screen.source_ready {
            return;
        }
        if let Some(index) = screen.review_index.as_mut() {
            let count = screen.probes.len();
            if count > 0 {
                let next = (*index as i32 + frames).rem_euclid(count as i32) as usize;
                *index = next;
                cx.notify();
            }
            return;
        }
        if screen.review_index.is_some() {
            return;
        }
        screen.step_frames(frames);
        self.spawn_stills(cx);
        cx.notify();
    }

    pub(super) fn replay_nudge_ms(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_mut() else {
            return;
        };
        if screen.saving || !screen.source_ready {
            return;
        }
        if screen.review_index.is_some() {
            return;
        }
        let base = screen.lap_start_ms.unwrap_or(0);
        screen.set_start_ms(base + delta_ms);
        self.spawn_stills(cx);
        cx.notify();
    }

    fn spawn_stills(&mut self, _cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_ref() else {
            return;
        };
        let Some(range) = screen.trim_range() else {
            if let Some(handle) = self.stills_job.take() {
                handle.cancel();
            }
            return;
        };
        let lap_id = screen.lap_id.clone();
        if let Some(handle) = self.stills_job.take() {
            handle.cancel();
        }
        self.stills_job = Some(start_replay_stills(
            &self.paths.data_dir,
            &lap_id,
            range.start_ms,
            range.end_ms,
        ));
    }

    pub(super) fn handle_replay_event(&mut self, event: ReplayEvent, cx: &mut Context<Self>) {
        match event {
            ReplayEvent::SourcePrepared {
                lap_id,
                duration_ms,
                frame_duration_us,
                frame_times,
                had_clip,
            } => {
                if let Some(screen) = self.replay_screen.as_mut()
                    && screen.lap_id == lap_id
                {
                    screen.on_source_prepared(
                        duration_ms,
                        frame_duration_us,
                        frame_times,
                        had_clip,
                    );
                }
                self.replay_images.clear();
            }
            ReplayEvent::SyncProgress {
                lap_id,
                done,
                total,
            } => {
                if let Some(screen) = self.replay_screen.as_mut()
                    && screen.lap_id == lap_id
                {
                    screen.sync_done = done;
                    screen.sync_total = total;
                }
            }
            ReplayEvent::SyncProbe { lap_id, probe } => {
                if self
                    .replay_screen
                    .as_ref()
                    .is_some_and(|screen| screen.lap_id == lap_id)
                {
                    let clip_ms = probe.clip_ms;
                    if let Some(image) = probe.thumb.clone().and_then(to_render_image) {
                        self.replay_images.thumbs.insert(clip_ms, image);
                    }
                    if let Some(image) = probe.crop.clone().and_then(to_render_image) {
                        self.replay_images.crops.insert(clip_ms, image);
                    }
                    if let Some(screen) = self.replay_screen.as_mut() {
                        screen.probes.push(probe);
                        if screen.sync_total == 0 {
                            screen.sync_total = screen.sync_done.max(1);
                        }
                    }
                }
            }
            ReplayEvent::SyncFinished { lap_id, outcome } => {
                self.replay_job = None;
                if let Some(screen) = self.replay_screen.as_mut()
                    && screen.lap_id == lap_id
                {
                    screen.on_sync_finished(outcome);
                    self.spawn_stills(cx);
                }
            }
            ReplayEvent::Stills { lap_id, start, end } => {
                self.stills_job = None;
                if self
                    .replay_screen
                    .as_ref()
                    .is_some_and(|screen| screen.lap_id == lap_id)
                {
                    self.replay_images.start_still = start.and_then(to_render_image);
                    self.replay_images.end_still = end.and_then(to_render_image);
                }
            }
            ReplayEvent::SaveProgress { lap_id, fraction } => {
                if let Some(screen) = self.replay_screen.as_mut()
                    && screen.lap_id == lap_id
                {
                    screen.save_progress = fraction;
                }
            }
            ReplayEvent::SaveFinished { lap_id, outcome } => {
                self.replay_job = None;
                match outcome {
                    ReplaySaveOutcome::Saved { compact_failed } => {
                        if self
                            .replay_screen
                            .as_ref()
                            .is_some_and(|screen| screen.lap_id == lap_id)
                        {
                            self.close_replay_screen();
                        }
                        let replay_path = self
                            .store
                            .lap_dir(&lap_id)
                            .ok()
                            .map(|dir| dir.join("replay.mp4"));
                        let record = self.store.load(&lap_id);
                        if let Some(player) = self.player.as_mut()
                            && player.lap_id == lap_id
                            && let Some(path) = replay_path
                        {
                            if let Some(record) = record {
                                player.update_record(record);
                            }
                            player.attach_replay(path);
                        }
                        self.refresh_library();
                        if compact_failed {
                            self.set_notice(
                                "Compaction failed. The clip stays uncompressed.",
                                NoticeKind::Info,
                            );
                        } else {
                            self.set_notice("Replay saved", NoticeKind::Success);
                        }
                        self.auto_publish_saved_replay(&lap_id, cx);
                    }
                    ReplaySaveOutcome::Failed { message } => {
                        if let Some(screen) = self.replay_screen.as_mut()
                            && screen.lap_id == lap_id
                        {
                            screen.saving = false;
                            screen.save_progress = 0.0;
                            screen.error = Some(message);
                        }
                    }
                }
            }
            ReplayEvent::Failed { lap_id, message } => {
                self.replay_job = None;
                if let Some(screen) = self.replay_screen.as_mut()
                    && screen.lap_id == lap_id
                {
                    screen.saving = false;
                    screen.error = Some(message);
                } else {
                    self.set_notice(message, NoticeKind::Error);
                }
            }
            ReplayEvent::Cancelled { lap_id } => {
                self.replay_job = None;
                if let Some(screen) = self.replay_screen.as_mut()
                    && screen.lap_id == lap_id
                {
                    screen.saving = false;
                    screen.save_progress = 0.0;
                    screen.error = Some("Replay job cancelled".to_owned());
                }
            }
        }
    }

    pub(super) fn on_replay_import(
        &mut self,
        _: &ReplayImport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_some() {
            return;
        }
        let lap_id = match self.replay_target_lap(cx) {
            Ok(Some(lap_id)) => lap_id,
            Ok(None) | Err(()) => {
                cx.notify();
                return;
            }
        };
        if self.replay_screen.is_none() && self.lap_has_pending(&lap_id) {
            self.resume_replay_for_lap(&lap_id, cx);
        } else if self.replay_screen.is_some() {
            self.pick_replay_source_for_lap(&lap_id, window, cx);
        } else {
            let save = self
                .store
                .summaries(None)
                .into_iter()
                .find(|s| s.lap_id == lap_id);
            let has_replay = save.as_ref().is_some_and(|s| s.has_replay);
            let pending = save.as_ref().is_some_and(|s| s.replay_pending);
            if pending {
                self.resume_replay_for_lap(&lap_id, cx);
            } else {
                let _ = has_replay;
                self.pick_replay_source_for_lap(&lap_id, window, cx);
            }
        }
    }

    pub(super) fn on_replay_retry(
        &mut self,
        _: &ReplayRetry,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.retry_hud_sync(cx);
        }
    }

    pub(super) fn on_replay_manual(
        &mut self,
        _: &ReplayManual,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.start_manual_replay(cx);
        }
    }

    pub(super) fn on_replay_review(
        &mut self,
        _: &ReplayReview,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.open_replay_review(cx);
        }
    }

    pub(super) fn on_replay_advanced(
        &mut self,
        _: &ReplayAdvanced,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.toggle_replay_quality(cx);
        }
    }

    pub(super) fn on_replay_preset(
        &mut self,
        _: &ReplayPresetNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.cycle_replay_preset(cx);
        }
    }

    pub(super) fn on_replay_resolution(
        &mut self,
        _: &ReplayResolutionNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.toggle_replay_resolution(cx);
        }
    }

    pub(super) fn on_replay_codec(
        &mut self,
        _: &ReplayCodecNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.toggle_replay_codec(cx);
        }
    }

    pub(super) fn on_replay_keyframes(
        &mut self,
        _: &ReplayKeyframesNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.cycle_replay_keyframes(cx);
        }
    }

    pub(super) fn on_replay_audio(
        &mut self,
        _: &ReplayAudioNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.cycle_replay_audio(cx);
        }
    }

    pub(super) fn on_replay_discard(
        &mut self,
        _: &ReplayDiscard,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.request_discard_pending(cx);
        }
    }

    pub(super) fn on_replay_save(
        &mut self,
        _: &ReplaySave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::ExportArchive) {
            self.start_export_archive(window, cx);
            return;
        }
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.save_replay_clip(cx);
        }
    }

    pub(super) fn on_replay_primary(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.replay_screen.as_ref() else {
            return;
        };
        if screen.confirming_discard {
            self.confirm_discard_pending(cx);
            return;
        }
        if screen.review_index.is_some() {
            if let Some(screen) = self.replay_screen.as_mut() {
                screen.review_index = None;
            }
            cx.notify();
            return;
        }
        self.save_replay_clip(cx);
    }

    pub(super) fn render_replay_defaults(&self, cx: &mut Context<Self>) -> Div {
        let settings = &self.settings;
        let estimate = estimate_replay_bytes(&settings.replay_profile(), 90_000);
        settings_panel("REPLAY DEFAULTS")
            .child(
                settings_row(
                    "Preset",
                    "Default compression for new replay imports. Overrides in the sync screen apply to one import only.",
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .children(
                            [ReplayPreset::Original, ReplayPreset::Balanced, ReplayPreset::Compact]
                                .into_iter()
                                .map(|preset| {
                                    let id = match preset {
                                        ReplayPreset::Original => "default-preset-original",
                                        ReplayPreset::Balanced => "default-preset-balanced",
                                        ReplayPreset::Compact => "default-preset-compact",
                                    };
                                    segment_button(
                                        id,
                                        preset.label(),
                                        settings.replay_preset == preset,
                                    )
                                    .on_click(cx.listener(move |this, _, _window, cx| {
                                        this.set_default_replay_preset(preset, cx)
                                    }))
                                }),
                        ),
                ),
            )
            .child(
                div()
                    .pb(px(6.))
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child(format!(
                        "{} · about {} for a 90 s lap",
                        preset_caption(settings.replay_preset),
                        format_bytes(estimate.max(0) as u64)
                    )),
            )
            .child(
                settings_row(
                    "Resolution",
                    resolution_caption(settings.replay_resolution),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .children(ReplayResolution::ALL.into_iter().map(|resolution| {
                            let id = match resolution {
                                ReplayResolution::FullHd => "default-res-1080p",
                                ReplayResolution::Hd => "default-res-720p",
                            };
                            segment_button(
                                id,
                                resolution.label(),
                                settings.replay_resolution == resolution,
                            )
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                this.set_default_replay_resolution(resolution, cx)
                            }))
                        })),
                ),
            )
            .child(
                settings_row("Codec", codec_caption(settings.replay_codec)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .children(ReplayCodec::ALL.into_iter().map(|codec| {
                            let id = match codec {
                                ReplayCodec::Hevc => "default-codec-hevc",
                                ReplayCodec::H264 => "default-codec-h264",
                            };
                            segment_button(id, codec.label(), settings.replay_codec == codec)
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.set_default_replay_codec(codec, cx)
                                }))
                        })),
                ),
            )
            .child(
                settings_row("Keyframes", keyframes_caption(settings.replay_keyframes)).child(
                    action_button(
                        "default-keyframes",
                        settings.replay_keyframes.label(),
                        "",
                        false,
                    )
                    .on_click(cx.listener(|this, _, _window, cx| {
                        this.cycle_default_replay_keyframes(cx)
                    })),
                ),
            )
            .child(
                settings_row("Audio", audio_caption(settings.replay_audio)).child(
                    action_button("default-audio", settings.replay_audio.label(), "", false)
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.cycle_default_replay_audio(cx)
                        })),
                ),
            )
    }

    pub(super) fn set_default_replay_preset(
        &mut self,
        preset: ReplayPreset,
        cx: &mut Context<Self>,
    ) {
        self.settings.replay_preset = preset;
        self.save_settings(cx);
        cx.notify();
    }

    pub(super) fn cycle_default_replay_preset(&mut self, cx: &mut Context<Self>) {
        let next = match self.settings.replay_preset {
            ReplayPreset::Original => ReplayPreset::Balanced,
            ReplayPreset::Balanced => ReplayPreset::Compact,
            ReplayPreset::Compact => ReplayPreset::Original,
        };
        self.set_default_replay_preset(next, cx);
    }

    pub(super) fn set_default_replay_resolution(
        &mut self,
        resolution: ReplayResolution,
        cx: &mut Context<Self>,
    ) {
        self.settings.replay_resolution = resolution;
        self.save_settings(cx);
        cx.notify();
    }

    pub(super) fn cycle_default_replay_resolution(&mut self, cx: &mut Context<Self>) {
        let next = match self.settings.replay_resolution {
            ReplayResolution::FullHd => ReplayResolution::Hd,
            ReplayResolution::Hd => ReplayResolution::FullHd,
        };
        self.set_default_replay_resolution(next, cx);
    }

    pub(super) fn set_default_replay_codec(&mut self, codec: ReplayCodec, cx: &mut Context<Self>) {
        self.settings.replay_codec = codec;
        self.save_settings(cx);
        cx.notify();
    }

    pub(super) fn cycle_default_replay_codec(&mut self, cx: &mut Context<Self>) {
        let next = match self.settings.replay_codec {
            ReplayCodec::Hevc => ReplayCodec::H264,
            ReplayCodec::H264 => ReplayCodec::Hevc,
        };
        self.set_default_replay_codec(next, cx);
    }

    pub(super) fn cycle_default_replay_keyframes(&mut self, cx: &mut Context<Self>) {
        self.settings.replay_keyframes = match self.settings.replay_keyframes {
            ReplayKeyframes::Frame => ReplayKeyframes::Fast,
            ReplayKeyframes::Fast => ReplayKeyframes::Standard,
            ReplayKeyframes::Standard => ReplayKeyframes::Sparse,
            ReplayKeyframes::Sparse => ReplayKeyframes::Frame,
        };
        self.save_settings(cx);
        cx.notify();
    }

    pub(super) fn cycle_default_replay_audio(&mut self, cx: &mut Context<Self>) {
        self.settings.replay_audio = match self.settings.replay_audio {
            ReplayAudio::Stereo => ReplayAudio::Mono,
            ReplayAudio::Mono => ReplayAudio::Remove,
            ReplayAudio::Remove => ReplayAudio::Stereo,
        };
        self.save_settings(cx);
        cx.notify();
    }

    pub(super) fn render_player_replay_actions(
        &self,
        player: &PlayerState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lap_id = player.lap_id.clone();
        if player.record.origin == LapOrigin::Fetched {
            let mut row = div().flex().items_center().gap(px(8.)).pt(px(2.));
            let job = self.fetched_replay_job(&lap_id);
            let running = job.is_some_and(|job| job.running);
            if running {
                row = row
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::AMBER))
                            .child(self.fetch_replay_lock_text(&lap_id)),
                    )
                    .child(
                        action_button("cancel-fetched-download", "Cancel", "", false).on_click(
                            cx.listener(|this, _, _window, cx| this.cancel_download_replay(cx)),
                        ),
                    );
            } else if !player.has_replay {
                let download_id = lap_id.clone();
                let retry = job.is_some_and(|job| job.error.is_some() || job.cancelled);
                row = row.child(
                    action_button(
                        "download-fetched-replay",
                        if retry {
                            "Retry download"
                        } else {
                            "Download replay"
                        },
                        "",
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.start_download_replay(&download_id, cx)
                    })),
                );
            }
            let remove_id = lap_id.clone();
            row = row.child(
                action_button("remove-fetched-lap", "Remove from this device", "", false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.request_remove_fetched_lap(&remove_id, window, cx)
                    }),
                ),
            );
            let compare_candidates = self
                .library
                .iter()
                .find(|summary| summary.lap_id == lap_id)
                .map(|primary| {
                    self.library
                        .iter()
                        .filter(|summary| {
                            summary.lap_id != lap_id && summary.can_compare_with(primary)
                        })
                        .count()
                })
                .unwrap_or(0);
            if compare_candidates > 0 {
                row = row.child(
                    action_button("compare-player", "Compare with", "", false).on_click(
                        cx.listener(|this, _, _window, cx| this.start_compare_from_player(cx)),
                    ),
                );
            }
            let _ = window;
            return row;
        }
        let pending = self
            .store
            .lap_dir(&lap_id)
            .map(|dir| dir.join("source.mp4").is_file())
            .unwrap_or(false)
            || self
                .library
                .iter()
                .find(|summary| summary.lap_id == lap_id)
                .is_some_and(|summary| summary.replay_pending);
        let published_state = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .map(|summary| summary.published_state)
            .unwrap_or_default();
        let mut row = div().flex().items_center().gap(px(8.)).pt(px(2.));
        if pending {
            let resume_id = lap_id.clone();
            row = row.child(
                action_button("resume-replay-player", "Resume sync", "R", true).on_click(
                    cx.listener(move |this, _, _window, cx| {
                        this.resume_replay_for_lap(&resume_id, cx)
                    }),
                ),
            );
        }
        if published_state.can(PublishedAction::FetchReplay) && !player.has_replay {
            let job = self.fetched_replay_job(&lap_id);
            if job.is_some_and(|job| job.running) {
                row = row
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::AMBER))
                            .child(self.fetch_replay_lock_text(&lap_id)),
                    )
                    .child(
                        action_button("cancel-own-download", "Cancel", "", false).on_click(
                            cx.listener(|this, _, _window, cx| this.cancel_download_replay(cx)),
                        ),
                    );
            } else {
                let download_id = lap_id.clone();
                let retry = job.is_some_and(|job| job.error.is_some() || job.cancelled);
                row = row.child(
                    action_button(
                        "download-own-replay",
                        if retry {
                            "Retry download"
                        } else {
                            "Download replay"
                        },
                        "",
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.start_download_replay(&download_id, cx)
                    })),
                );
            }
        }
        let label = if player.has_replay {
            "Replace replay"
        } else if pending {
            "Choose another clip"
        } else {
            "Add replay"
        };
        let pick_id = lap_id.clone();
        row = row.child(
            action_button("pick-replay-player", label, "R", false).on_click(cx.listener(
                move |this, _, window, cx| this.pick_replay_source_for_lap(&pick_id, window, cx),
            )),
        );
        if published_state.can(PublishedAction::Publish) {
            let publish_id = lap_id.clone();
            row = row.child(
                action_button("publish-player", "Publish", "", false).on_click(cx.listener(
                    move |this, _, window, cx| this.request_publish_lap(&publish_id, window, cx),
                )),
            );
        }
        if published_state.can(PublishedAction::UploadReplay) && player.has_replay {
            let upload_id = lap_id.clone();
            row = row.child(
                action_button("upload-player-replay", "Upload replay", "", false).on_click(
                    cx.listener(move |this, _, _window, cx| {
                        this.start_upload_replay(&upload_id, None, cx)
                    }),
                ),
            );
        }
        if published_state.can(PublishedAction::Unpublish) {
            let unpublish_id = lap_id.clone();
            row = row.child(
                action_button("unpublish-player", "Unpublish", "", false).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.request_unpublish_lap(unpublish_id.clone(), window, cx)
                    },
                )),
            );
        }
        let compare_candidates = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .map(|primary| {
                self.library
                    .iter()
                    .filter(|summary| summary.lap_id != lap_id && summary.can_compare_with(primary))
                    .count()
            })
            .unwrap_or(0);
        if compare_candidates > 0 {
            row = row.child(
                action_button("compare-player", "Compare with", "", false).on_click(
                    cx.listener(|this, _, _window, cx| this.start_compare_from_player(cx)),
                ),
            );
        }
        if player.has_replay {
            let remove_id = lap_id.clone();
            row = row.child(
                action_button("remove-replay-player", "Remove replay", "", false).on_click(
                    cx.listener(move |this, _, _window, cx| {
                        this.remove_replay_for_lap(&remove_id, cx)
                    }),
                ),
            );
        }
        row
    }

    pub(super) fn render_replay_screen(&self, cx: &mut Context<Self>) -> Div {
        let Some(screen) = self.replay_screen.as_ref() else {
            return div();
        };
        if let Some(index) = screen.review_index {
            return self.render_replay_review(screen, index, cx);
        }
        let source_bytes = self
            .store
            .lap_dir(&screen.lap_id)
            .ok()
            .and_then(|dir| std::fs::metadata(dir.join("source.mp4")).ok())
            .map(|meta| meta.len())
            .unwrap_or(0);
        let (estimated_bytes, original_bytes) = screen.estimates(source_bytes);
        let range = screen.trim_range();
        let check_message = screen.sync_message();
        let profile = screen.profile();
        let saving = screen.saving;
        let auto_sync = screen.auto_sync.clone();
        let probes = &screen.probes;

        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("replay-back")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .w(px(140.))
                            .h(px(30.))
                            .px(px(10.))
                            .rounded_md()
                            .bg(rgb(theme::PANEL_RAISED))
                            .border_1()
                            .border_color(rgb(theme::HAIRLINE))
                            .cursor_pointer()
                            .hover(|style| style.border_color(rgb(theme::MINT)))
                            .text_color(rgb(theme::MUTED))
                            .text_size(px(12.))
                            .on_click(cx.listener(|this, _, _window, cx| this.close_replay_top(cx)))
                            .child("← Back")
                            .child(
                                div()
                                    .ml_auto()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child("Esc"),
                            ),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(26.))
                            .line_height(px(32.))
                            .text_color(rgb(theme::TEXT))
                            .child(if screen.had_clip {
                                "Replace replay"
                            } else {
                                "Add replay"
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child(if screen.record.track_label.trim().is_empty() {
                                "Unknown track".to_owned()
                            } else {
                                screen.record.track_label.clone()
                            })
                            .child("·")
                            .child(format_lap_time(screen.record.lap_time_ms)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(32.))
                            .text_color(rgb(theme::TEXT))
                            .child(format_lap_time(screen.record.lap_time_ms)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::MUTED_DIM))
                            .child(format!(
                                "clip {} · start {}",
                                format_duration_ms(screen.duration_ms),
                                screen
                                    .lap_start_ms
                                    .map(format_duration_ms)
                                    .unwrap_or_else(|| "-".to_owned())
                            )),
                    ),
            );

        let mut body = div()
            .id("replay-body")
            .flex()
            .flex_col()
            .gap(px(12.))
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll();

        if !screen.source_ready {
            body = body.child(
                panel()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child("Preparing the replay"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child("Copying the clip into the lap and reading its frames."),
                    ),
            );
            if let Some(error) = screen.error.as_ref() {
                body = body.child(warning_banner(error.clone()));
            }
        } else {
            body = body.child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(replay_still_pane(
                        "START",
                        range.map(|value| value.start_ms),
                        self.replay_images.start_still.as_ref(),
                    ))
                    .child(replay_still_pane(
                        "END",
                        range.map(|value| value.end_ms),
                        self.replay_images.end_still.as_ref(),
                    )),
            );

            let status = match &auto_sync {
                AutoSyncState::Reading => {
                    let scanned = screen
                        .probes
                        .iter()
                        .filter(|probe| probe.timer_ms.is_some())
                        .count();
                    format!(
                        "Reading the replay · {scanned} of {} frames read",
                        screen.probes.len().max(if screen.sync_total > 0 {
                            screen.sync_total
                        } else {
                            screen.sync_done
                        })
                    )
                }
                AutoSyncState::Hud(outcome) => format!(
                    "{} of {} frames scanned successfully · start {} ms",
                    outcome.inliers, outcome.total, outcome.start_ms
                ),
                AutoSyncState::Failed => {
                    "Could not read the lap timer. Set the start frame manually.".to_owned()
                }
                AutoSyncState::Manual => format!(
                    "Start set manually at {} ms",
                    screen.lap_start_ms.unwrap_or(0)
                ),
            };
            let status_color = match &auto_sync {
                AutoSyncState::Failed => theme::AMBER,
                AutoSyncState::Hud(_) => theme::MINT,
                _ => theme::MUTED,
            };
            let mut status_row = div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(status_color))
                        .child(status),
                );
            if let AutoSyncState::Hud(_) = auto_sync
                && !probes.is_empty()
            {
                status_row = status_row.child(
                    action_button("review-frames", "Review frames", "F", false)
                        .on_click(cx.listener(|this, _, _window, cx| this.open_replay_review(cx))),
                );
            }
            body = body.child(status_row);

            if matches!(auto_sync, AutoSyncState::Reading) && !probes.is_empty() {
                let total = screen.sync_total.max(probes.len()).max(1);
                let percent = (screen.sync_done.min(total) * 100 / total).clamp(0, 100);
                body = body.child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(rgb(theme::BACKGROUND))
                        .child(
                            div()
                                .h(px(6.))
                                .w(relative(percent as f32 / 100.0))
                                .rounded_full()
                                .bg(rgb(theme::MINT)),
                        ),
                );
                body = body.child(self.render_probe_grid(cx));
            }
            if let Some(error) = screen.error.as_ref() {
                body = body.child(warning_banner(error.clone()));
            }
            if let Some(message) = check_message {
                body = body.child(warning_banner(message));
            } else if auto_sync_is_manual(&auto_sync) || matches!(auto_sync, AutoSyncState::Failed)
            {
                body = body.child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(format!(
                            "Frame ruler · start {} · out {} · clip {}",
                            screen
                                .lap_start_ms
                                .map(format_duration_ms)
                                .unwrap_or_else(|| "-".to_owned()),
                            range
                                .map(|value| format_duration_ms(value.end_ms))
                                .unwrap_or_else(|| "-".to_owned()),
                            format_duration_ms(screen.duration_ms)
                        )),
                );
            }

            let manual = protocol_manual_in(screen);
            body = body.child(replay_trim_strip(range, screen.duration_ms, manual));

            body = body.child(self.render_replay_quality(
                screen,
                &profile,
                estimated_bytes,
                original_bytes,
                cx,
            ));

            let mut buttons = div().flex().items_center().gap(px(8.)).flex_wrap();
            if saving {
                buttons = buttons
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .text_color(rgb(theme::MINT))
                            .child(format!(
                                "Saving clip · {}%",
                                (screen.save_progress * 100.0).round() as i32
                            )),
                    )
                    .child(
                        action_button("cancel-save", "Cancel", "Esc", false).on_click(cx.listener(
                            |this, _, _window, cx| {
                                if let Some(handle) = this.replay_job.as_ref() {
                                    handle.cancel();
                                }
                                cx.notify();
                            },
                        )),
                    );
            } else {
                buttons = buttons
                    .child(
                        action_button("retry-hud", "Retry", "T", false)
                            .on_click(cx.listener(|this, _, _window, cx| this.retry_hud_sync(cx))),
                    )
                    .child(
                        action_button("manual-start", "Set start frame manually", "M", false)
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.start_manual_replay(cx)),
                            ),
                    )
                    .child(
                        action_button("discard-clip", "Discard clip", "D", false).on_click(
                            cx.listener(|this, _, _window, cx| this.request_discard_pending(cx)),
                        ),
                    )
                    .child(
                        action_button(
                            "save-clip",
                            "Save clip",
                            mod_shortcut("S"),
                            screen.save_enabled(),
                        )
                        .on_click(cx.listener(|this, _, _window, cx| this.save_replay_clip(cx))),
                    );
                if manual || matches!(auto_sync, AutoSyncState::Failed) {
                    buttons = div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            action_button("step-frame-back", "−1 frame", "←", false).on_click(
                                cx.listener(|this, _, _window, cx| this.replay_step(-1, cx)),
                            ),
                        )
                        .child(
                            action_button("step-frame-forward", "+1 frame", "→", false).on_click(
                                cx.listener(|this, _, _window, cx| this.replay_step(1, cx)),
                            ),
                        )
                        .child(
                            action_button("step-second-back", "−1 s", shift_shortcut("←"), false)
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    this.replay_nudge_ms(-1000, cx)
                                })),
                        )
                        .child(
                            action_button(
                                "step-second-forward",
                                "+1 s",
                                shift_shortcut("→"),
                                false,
                            )
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.replay_nudge_ms(1000, cx)),
                            ),
                        )
                        .child(
                            action_button("discard-clip", "Discard clip", "D", false).on_click(
                                cx.listener(|this, _, _window, cx| {
                                    this.request_discard_pending(cx)
                                }),
                            ),
                        )
                        .child(
                            action_button(
                                "save-clip",
                                "Save clip",
                                mod_shortcut("S"),
                                screen.save_enabled(),
                            )
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.save_replay_clip(cx)),
                            ),
                        );
                }
            }
            body = body.child(buttons);

            if screen.confirming_discard {
                body = body.child(
                    panel()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(15.))
                                .child("Discard this clip?"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(theme::MUTED))
                                .child(if screen.had_clip {
                                    "The copied clip is deleted. The current replay stays attached."
                                } else {
                                    "The copied clip is deleted. The telemetry lap stays."
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(action_button("keep-clip", "Keep", "Esc", false).on_click(
                                    cx.listener(|this, _, _window, cx| {
                                        this.cancel_discard_pending(cx)
                                    }),
                                ))
                                .child(
                                    action_button("confirm-discard", "Discard", "Enter", true)
                                        .on_click(cx.listener(|this, _, _window, cx| {
                                            this.confirm_discard_pending(cx)
                                        })),
                                ),
                        ),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .p(px(24.))
            .gap(px(14.))
            .child(header)
            .child(body)
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child(format!(
                        "←→ frame step · {shift}←→ 1 s · T retry · M manual · F review frames · A quality · P preset · {save} save · Esc back",
                        shift = shift_modifier(),
                        save = mod_shortcut("S")
                    )),
            )
    }

    fn render_probe_grid(&self, cx: &mut Context<Self>) -> Div {
        let Some(screen) = self.replay_screen.as_ref() else {
            return div();
        };
        let _ = cx;
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        for chunk in screen.probes.chunks(5) {
            let mut row = div().flex().items_center().gap(px(6.));
            for probe in chunk {
                let image = self.replay_images.thumbs.get(&probe.clip_ms);
                let mut cell = div()
                    .w(px(128.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .rounded_md()
                    .bg(rgb(theme::BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .overflow_hidden();
                match image {
                    Some(image) => {
                        cell = cell.child(
                            img(ImageSource::Render(Arc::clone(image)))
                                .w_full()
                                .h(px(72.))
                                .object_fit(ObjectFit::Cover),
                        );
                    }
                    None => {
                        cell = cell.child(
                            div()
                                .w_full()
                                .h(px(72.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED_DIM))
                                .child("No frame"),
                        );
                    }
                }
                cell = cell.child(
                    div()
                        .px(px(4.))
                        .pb(px(3.))
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(rgb(if probe.timer_ms.is_some() {
                            theme::MINT
                        } else {
                            theme::MUTED_DIM
                        }))
                        .child(format!(
                            "{} · {}",
                            format_duration_ms(probe.clip_ms),
                            probe
                                .timer_ms
                                .map(format_timer)
                                .unwrap_or_else(|| "-".to_owned())
                        )),
                );
                row = row.child(cell);
            }
            rows.push(row.into_any_element());
        }
        div().flex().flex_col().gap(px(6.)).children(rows)
    }

    fn render_replay_quality(
        &self,
        screen: &ReplayScreenState,
        profile: &ReplayProfile,
        estimated_bytes: i64,
        original_bytes: i64,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = screen.profile_label();
        let mut panel_div = panel().p(px(14.)).flex().flex_col().gap(px(8.)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.))
                                .child("Replay quality"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_family(theme::MONO)
                                .text_color(rgb(theme::MUTED))
                                .child(format!(
                                    "{label} · ≈ {}",
                                    format_bytes(estimated_bytes.max(0) as u64)
                                )),
                        ),
                )
                .child(
                    action_button(
                        "toggle-quality",
                        if screen.quality_expanded {
                            "Hide"
                        } else {
                            "Change"
                        },
                        "A",
                        false,
                    )
                    .on_click(cx.listener(|this, _, _window, cx| this.toggle_replay_quality(cx))),
                ),
        );
        if original_bytes > 0 && estimated_bytes > 0 && estimated_bytes < original_bytes {
            let percent = 100 - estimated_bytes * 100 / original_bytes;
            panel_div =
                panel_div.child(div().text_size(px(11.)).text_color(rgb(theme::MINT)).child(
                    format!(
                        "≈ {} MB · about {percent}% smaller than the trimmed original",
                        (estimated_bytes as f64 / 1_000_000.0).round() as i64
                    ),
                ));
        } else if screen.replay_preset != ReplayPreset::Original && estimated_bytes == 0 {
            panel_div = panel_div.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("Choose a start frame to estimate the clip size"),
            );
        }
        if screen.quality_expanded {
            let caption = preset_caption(screen.replay_preset);
            let mut controls = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .child(
                    div().flex().items_center().gap(px(6.)).children(
                        [
                            ReplayPreset::Original,
                            ReplayPreset::Balanced,
                            ReplayPreset::Compact,
                        ]
                        .into_iter()
                        .map(|preset| {
                            segment_button(
                                match preset {
                                    ReplayPreset::Original => "preset-original",
                                    ReplayPreset::Balanced => "preset-balanced",
                                    ReplayPreset::Compact => "preset-compact",
                                },
                                preset.label(),
                                screen.replay_preset == preset,
                            )
                            .on_click(cx.listener(
                                move |this, _, _window, cx| this.replay_preset_selected(preset, cx),
                            ))
                        }),
                    ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED))
                        .child(caption),
                );
            if screen.replay_preset != ReplayPreset::Original {
                controls = controls
                    .child(replay_quality_row(
                        "Resolution",
                        screen.replay_resolution.label(),
                        resolution_caption(screen.replay_resolution),
                        "res-resolution",
                        cx.listener(|this, _, _window, cx| this.toggle_replay_resolution(cx)),
                    ))
                    .child(replay_quality_row(
                        "Codec",
                        screen.replay_codec.label(),
                        codec_caption(screen.replay_codec),
                        "res-codec",
                        cx.listener(|this, _, _window, cx| this.toggle_replay_codec(cx)),
                    ))
                    .child(replay_quality_row(
                        "Keyframes",
                        screen.replay_keyframes.label(),
                        keyframes_caption(screen.replay_keyframes),
                        "res-keyframes",
                        cx.listener(|this, _, _window, cx| this.cycle_replay_keyframes(cx)),
                    ))
                    .child(replay_quality_row(
                        "Audio",
                        screen.replay_audio.label(),
                        audio_caption(screen.replay_audio),
                        "res-audio",
                        cx.listener(|this, _, _window, cx| this.cycle_replay_audio(cx)),
                    ));
            }
            let _ = profile;
            panel_div = panel_div.child(controls);
        }
        panel_div
    }

    fn replay_preset_selected(&mut self, preset: ReplayPreset, cx: &mut Context<Self>) {
        self.with_replay_quality(cx, |screen| screen.replay_preset = preset);
    }

    fn render_replay_review(
        &self,
        screen: &ReplayScreenState,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let count = screen.probes.len();
        let index = index.min(count.saturating_sub(1));
        let probe = &screen.probes[index];
        let thumb = self.replay_images.thumbs.get(&probe.clip_ms);
        let crop = self.replay_images.crops.get(&probe.clip_ms);
        let implied = probe.timer_ms.map(|timer_ms| {
            HudSync::implied_start_ms(
                HudRead::new(probe.clip_ms, timer_ms),
                screen.record.lap_time_ms,
                screen.span_ms(),
            )
        });
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("review-back")
                            .px(px(10.))
                            .h(px(30.))
                            .flex()
                            .items_center()
                            .rounded_md()
                            .bg(rgb(theme::PANEL_RAISED))
                            .border_1()
                            .border_color(rgb(theme::HAIRLINE))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _window, cx| {
                                if let Some(screen) = this.replay_screen.as_mut() {
                                    screen.review_index = None;
                                    cx.notify();
                                }
                            }))
                            .child("← Review frames"),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child(format!("{} of {}", index + 1, count)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(280.))
                    .rounded_lg()
                    .bg(rgb(theme::BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .overflow_hidden()
                    .child(match thumb {
                        Some(image) => img(ImageSource::Render(Arc::clone(image)))
                            .max_w_full()
                            .max_h_full()
                            .object_fit(ObjectFit::Contain)
                            .into_any_element(),
                        None => div()
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child("No frame for this probe")
                            .into_any_element(),
                    }),
            )
            .child(
                panel()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(crop.map(|crop| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .pb(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child("TIMER"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(34.))
                                    .rounded_md()
                                    .bg(rgb(theme::BACKGROUND))
                                    .overflow_hidden()
                                    .child(
                                        img(ImageSource::Render(Arc::clone(crop)))
                                            .size_full()
                                            .object_fit(ObjectFit::Contain),
                                    ),
                            )
                    }))
                    .child(meta_review_row(
                        "Clip time",
                        format_duration_ms(probe.clip_ms),
                    ))
                    .child(meta_review_row(
                        "Timer read",
                        probe
                            .timer_ms
                            .map(format_timer)
                            .unwrap_or_else(|| "Not read".to_owned()),
                    ))
                    .child(meta_review_row(
                        "Implied start",
                        implied
                            .map(|value| format!("{value} ms"))
                            .unwrap_or_else(|| "-".to_owned()),
                    ))
                    .child(meta_review_row(
                        "Score / margin",
                        format!("{:.2} / {:.2}", probe.score, probe.margin),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        action_button("review-prev", "← Previous", "←", false)
                            .on_click(cx.listener(|this, _, _window, cx| this.replay_step(-1, cx))),
                    )
                    .child(
                        action_button("review-close", "Close", "Esc", false).on_click(cx.listener(
                            |this, _, _window, cx| {
                                if let Some(screen) = this.replay_screen.as_mut() {
                                    screen.review_index = None;
                                    cx.notify();
                                }
                            },
                        )),
                    )
                    .child(
                        action_button("review-next", "Next →", "→", false)
                            .on_click(cx.listener(|this, _, _window, cx| this.replay_step(1, cx))),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .p(px(24.))
            .gap(px(14.))
            .child(
                div()
                    .font_weight(FontWeight::BLACK)
                    .text_size(px(24.))
                    .child("Review frames"),
            )
            .child(body)
    }
}

fn auto_sync_is_manual(state: &AutoSyncState) -> bool {
    matches!(state, AutoSyncState::Manual)
}

fn protocol_manual_in(screen: &ReplayScreenState) -> bool {
    matches!(
        screen.auto_sync,
        AutoSyncState::Manual | AutoSyncState::Failed
    )
}

fn format_duration_ms(ms: i64) -> String {
    let ms = ms.max(0);
    let minutes = ms / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{minutes}:{seconds:02}.{millis:03}")
}

fn warning_banner(text: impl Into<String>) -> Div {
    div()
        .px(px(12.))
        .py(px(8.))
        .rounded_md()
        .bg(theme::tint(0xfbbf24, 0x26))
        .text_size(px(12.))
        .text_color(rgb(theme::AMBER))
        .child(text.into())
}

fn replay_still_pane(
    label: &'static str,
    clip_ms: Option<i64>,
    image: Option<&Arc<gpui::RenderImage>>,
) -> Div {
    let mut pane = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(label),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED))
                        .child(
                            clip_ms
                                .map(format_duration_ms)
                                .unwrap_or_else(|| "-".to_owned()),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(160.))
                .rounded_md()
                .bg(rgb(theme::BACKGROUND))
                .border_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(match image {
                    Some(image) => img(ImageSource::Render(Arc::clone(image)))
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    None => div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED_DIM))
                        .child("Still pending")
                        .into_any_element(),
                }),
        );
    pane = pane.flex_none();
    pane
}

fn replay_quality_row(
    label: &'static str,
    value: &'static str,
    caption: &'static str,
    id: &'static str,
    handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(12.))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED))
                        .child(caption),
                ),
        )
        .child(action_button(id, value, "", false).on_click(handler))
}

fn meta_review_row(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child(label),
        )
        .child(
            div()
                .text_size(px(12.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::TEXT))
                .child(value),
        )
}

fn replay_trim_strip(range: Option<TrimRange>, duration_ms: i64, manual: bool) -> Div {
    let duration = duration_ms.max(1);
    let start_fraction = range
        .map(|value| (value.start_ms as f32 / duration as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let end_fraction = range
        .map(|value| (value.end_ms as f32 / duration as f32).clamp(0.0, 1.0))
        .unwrap_or(1.0);
    let selected = (end_fraction - start_fraction).max(0.0);
    let mut strip = panel()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(if manual { "FRAME RULER" } else { "TRIM STRIP" }),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED))
                        .child(format!(
                            "{} → {} of {}",
                            range
                                .map(|value| format_duration_ms(value.start_ms))
                                .unwrap_or_else(|| "-".to_owned()),
                            range
                                .map(|value| format_duration_ms(value.end_ms))
                                .unwrap_or_else(|| "-".to_owned()),
                            format_duration_ms(duration_ms)
                        )),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(26.))
                .rounded_md()
                .bg(rgb(theme::BACKGROUND))
                .border_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .child(
                    div()
                        .absolute()
                        .top(px(0.))
                        .bottom(px(0.))
                        .left(relative(start_fraction))
                        .w(relative(selected))
                        .bg(theme::tint(0x34d399, 0x40)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(-3.))
                        .bottom(px(-3.))
                        .left(relative(start_fraction))
                        .w(px(2.))
                        .bg(rgb(theme::MINT)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(-3.))
                        .bottom(px(-3.))
                        .left(relative(end_fraction))
                        .w(px(2.))
                        .bg(rgb(theme::AMBER)),
                ),
        );
    strip = strip.child(
        div()
            .flex()
            .justify_between()
            .text_size(px(11.))
            .font_family(theme::MONO)
            .text_color(rgb(theme::MUTED_DIM))
            .child("0:00.000")
            .child(format_duration_ms(duration_ms)),
    );
    strip
}
