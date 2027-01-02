use super::*;
use gpui::{ClipboardItem, Div, FontWeight, div, px, rgb};
use lapcraft_app::{ReceiveConfig, ensure_receive_token, reset_receive_token};
use qrcode::QrCode;
use qrcode::types::Color as QrColor;

impl AppState {
    pub(super) fn toggle_receive_from_iphone(&mut self, cx: &mut Context<Self>) {
        if self.settings.receive_from_iphone {
            self.settings.receive_from_iphone = false;
            self.receive_runtime.stop();
            self.save_settings(cx);
            self.set_notice("Phone transfer off", NoticeKind::Info);
            cx.notify();
            return;
        }
        let token = match ensure_receive_token(self.secrets.as_ref()) {
            Ok(token) => token,
            Err(error) => {
                self.set_notice(error, NoticeKind::Error);
                cx.notify();
                return;
            }
        };
        self.receive_token = Some(token.clone());
        match self
            .receive_runtime
            .start(ReceiveConfig::new(self.paths.data_dir.clone(), token))
        {
            Ok(()) => {
                self.settings.receive_from_iphone = true;
                self.save_settings(cx);
                self.set_notice(
                    "Phone transfer on. Open Set up to copy the link.",
                    NoticeKind::Success,
                );
            }
            Err(error) => {
                self.set_notice(error, NoticeKind::Error);
            }
        }
        cx.notify();
    }

    pub(super) fn open_phone_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            return;
        }
        self.open_overlay(Overlay::PhoneTransfer, window, cx);
    }

    pub(super) fn copy_phone_link(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.receive_token.clone() else {
            self.set_notice("Set up phone first", NoticeKind::Error);
            cx.notify();
            return;
        };
        let Some(url) = self.receive_runtime.snapshot().receive_url(&token) else {
            self.set_notice("Phone transfer is not running", NoticeKind::Error);
            cx.notify();
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        self.set_notice("Phone link copied", NoticeKind::Success);
        cx.notify();
    }

    pub(super) fn reset_receive_link(&mut self, cx: &mut Context<Self>) {
        let token = match reset_receive_token(self.secrets.as_ref()) {
            Ok(token) => token,
            Err(error) => {
                self.set_notice(error, NoticeKind::Error);
                cx.notify();
                return;
            }
        };
        self.receive_token = Some(token.clone());
        if self.settings.receive_from_iphone
            && let Err(error) = self
                .receive_runtime
                .start(ReceiveConfig::new(self.paths.data_dir.clone(), token))
        {
            self.set_notice(error, NoticeKind::Error);
            cx.notify();
            return;
        }
        self.set_notice(
            "New link ready. Update the link on your phone.",
            NoticeKind::Success,
        );
        cx.notify();
    }

    pub(crate) fn receive_phone_clip(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.is_file() {
            return;
        }
        if let Some(previous) = self.received_clip.take()
            && previous != path
        {
            let _ = std::fs::remove_file(previous);
        }
        self.received_clip = Some(path);
        match self.overlay {
            None => self.open_overlay(Overlay::ReceivedClip, window, cx),
            Some(Overlay::ReceivedClip) => {
                window.focus(&self.overlay_handle, cx);
                cx.notify();
            }
            Some(_) => {
                self.set_notice("Clip received from phone", NoticeKind::Success);
                cx.notify();
            }
        }
    }

    pub(super) fn attach_received_clip(
        &mut self,
        lap_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.received_clip.take() else {
            return;
        };
        self.received_clip_in_use = Some(path.clone());
        if self.overlay == Some(Overlay::ReceivedClip) {
            self.close_overlay(window, cx);
        }
        self.start_replay_import_with_screen(lap_id, path, cx);
        cx.notify();
    }

    pub(super) fn discard_received_clip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.received_clip.take() {
            let _ = std::fs::remove_file(path);
        }
        if self.overlay == Some(Overlay::ReceivedClip) {
            self.close_overlay(window, cx);
        }
        self.set_notice("Clip discarded", NoticeKind::Info);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn has_received_clip_prompt(&self) -> bool {
        self.overlay == Some(Overlay::ReceivedClip) && self.received_clip.is_some()
    }

    pub(super) fn finish_received_clip_import(&mut self) {
        if let Some(path) = self.received_clip_in_use.take() {
            let _ = std::fs::remove_file(path);
        }
    }

    pub(super) fn render_phone_transfer(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let snapshot = self.receive_runtime.snapshot();
        let token = self.receive_token.as_deref();
        let receive_url = token.and_then(|token| snapshot.receive_url(token));
        let setup_url = token.and_then(|token| snapshot.setup_url(token));
        let mut panel = overlay_shell("phone-transfer-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child("Set up phone"),
            );
        if !self.settings.receive_from_iphone || !snapshot.running || receive_url.is_none() {
            let message = snapshot.error.unwrap_or_else(|| {
                "Turn on Receive from phone in Settings to show its link.".to_owned()
            });
            panel = panel
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(theme::MUTED))
                        .child(message),
                )
                .child(div().flex().justify_end().child(
                    action_button("phone-transfer-close", "Close", "Esc", false).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                ));
            return panel;
        }
        let setup_url = setup_url.unwrap_or_default();
        let receive_url = receive_url.unwrap_or_default();
        panel
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(rgb(theme::MUTED))
                    .child("Scan the code with Camera to open the setup page on your phone, or copy the phone link. Both devices need the same Wi-Fi."),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .child(render_phone_qr(&setup_url))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child("PHONE LINK"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(theme::TEXT))
                                    .child(receive_url),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        action_button("phone-transfer-copy", "Copy link", "", true)
                                            .on_click(cx.listener(|this, _, _window, cx| {
                                                this.copy_phone_link(cx)
                                            })),
                                    )
                                    .child(
                                        action_button(
                                            "phone-transfer-reset",
                                            "New link",
                                            "",
                                            false,
                                        )
                                        .on_click(cx.listener(|this, _, _window, cx| {
                                            this.reset_receive_link(cx)
                                        })),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(phone_section_label("IPHONE SHORTCUT"))
                    .child(phone_step("1. Open Shortcuts and create a new shortcut."))
                    .child(phone_step(
                        "2. Open Details and turn on Show in Share Sheet. Allow Media and Files.",
                    ))
                    .child(phone_step(
                        "3. Add Get Contents of URL, paste the phone link and set Method to PUT.",
                    ))
                    .child(phone_step(
                        "4. Set Request Body to File and choose Shortcut Input.",
                    ))
                    .child(phone_step("5. Name the shortcut Send to LapCraft."))
                    .child(
                        div()
                            .pt(px(6.))
                            .child(phone_section_label("ANDROID")),
                    )
                    .child(phone_step(
                        "1. Share a clip to LapCraft, then tap Send above the laps.",
                    ))
                    .child(phone_step("2. Paste the phone link and tap Send."))
                    .child(
                        div()
                            .pt(px(4.))
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("If this computer's network address changes, copy the link again."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(
                        action_button("phone-transfer-done", "Close", "Esc", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlay(window, cx)
                            })),
                    ),
            )
    }

    pub(super) fn render_received_clip(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let local_laps = self
            .library
            .iter()
            .filter(|lap| lap.origin != LapOrigin::Fetched)
            .cloned()
            .collect::<Vec<_>>();
        let laps = sort_summaries(&local_laps, LibrarySort::Newest);
        let mut panel = overlay_shell("received-clip-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child("Choose a lap"),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(theme::MUTED))
                    .child("Clip received from phone. Pick the lap it belongs to."),
            );
        if laps.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(theme::MUTED))
                    .child("No laps yet. Capture a lap first, then attach this replay."),
            );
        }
        for (index, lap) in laps.iter().enumerate() {
            let lap_id = lap.lap_id.clone();
            let action = received_clip_action(lap.has_replay, lap.replay_pending);
            let details = received_lap_details(lap);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .p(px(14.))
                    .rounded_lg()
                    .bg(rgb(theme::PANEL_RAISED))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(18.))
                                    .child(format_lap_time(lap.lap_time_ms)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::MUTED))
                                    .child(details),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child(format_date(&lap.created_at)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child(action.status),
                            ),
                    )
                    .child(
                        action_button(("received-clip-action", index), action.label, "", true)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.attach_received_clip(&lap_id, window, cx);
                            })),
                    ),
            );
        }
        panel.child(div().flex().justify_end().child(
            action_button("received-clip-discard", "Discard clip", "Esc", false).on_click(
                cx.listener(|this, _, window, cx| {
                    this.discard_received_clip(window, cx);
                }),
            ),
        ))
    }
}

struct ReceivedClipAction {
    label: &'static str,
    status: &'static str,
}

fn received_clip_action(has_replay: bool, replay_pending: bool) -> ReceivedClipAction {
    if has_replay {
        ReceivedClipAction {
            label: "Replace",
            status: "Replaces current replay",
        }
    } else if replay_pending {
        ReceivedClipAction {
            label: "Replace",
            status: "Replaces the pending import",
        }
    } else {
        ReceivedClipAction {
            label: "Attach",
            status: "No replay",
        }
    }
}

fn received_lap_details(lap: &LapSummary) -> String {
    let track = if lap.track_label.trim().is_empty() {
        "Unknown track"
    } else {
        lap.track_label.as_str()
    };
    let car = lap.car_name.trim();
    let driver = lap
        .driver_psn_id
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    [Some(track), (!car.is_empty()).then_some(car), driver]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn phone_section_label(text: &'static str) -> Div {
    div()
        .text_size(px(11.))
        .font_family(theme::MONO)
        .text_color(rgb(theme::MUTED_DIM))
        .child(text)
}

fn phone_step(text: &'static str) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(rgb(theme::TEXT))
        .child(text)
}

fn render_phone_qr(url: &str) -> Div {
    let Ok(code) = QrCode::new(url.as_bytes()) else {
        return div()
            .size(px(160.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(rgb(theme::PANEL_RAISED))
            .text_size(px(11.))
            .text_color(rgb(theme::MUTED))
            .child("QR unavailable");
    };
    let width = code.width();
    let colors = code.to_colors();
    let mut grid = div()
        .flex_none()
        .flex()
        .flex_col()
        .p(px(8.))
        .rounded_md()
        .bg(rgb(0xffffff));
    for row in 0..width {
        let mut line = div().flex();
        for column in 0..width {
            let dark = colors[row * width + column] == QrColor::Dark;
            line = line.child(div().w(px(4.)).h(px(4.)).bg(rgb(if dark {
                0x05080a
            } else {
                0xffffff
            })));
        }
        grid = grid.child(line);
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn received_clip_actions_match_replay_state() {
        let attach = received_clip_action(false, false);
        assert_eq!(attach.label, "Attach");
        assert_eq!(attach.status, "No replay");
        let replace = received_clip_action(true, false);
        assert_eq!(replace.label, "Replace");
        assert_eq!(replace.status, "Replaces current replay");
        let pending = received_clip_action(false, true);
        assert_eq!(pending.label, "Replace");
        assert_eq!(pending.status, "Replaces the pending import");
    }
}
