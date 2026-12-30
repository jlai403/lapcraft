use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use lapcraft_app::analytics::{
    AnalyticsEvent, AnalyticsGate, AnalyticsSender, sanitize_properties,
};
use lapcraft_storage::Settings;

#[derive(Default)]
struct FakeSender {
    events: Mutex<Vec<AnalyticsEvent>>,
    internal: Mutex<Vec<bool>>,
    opt_ins: AtomicUsize,
    opt_outs: AtomicUsize,
}

impl FakeSender {
    fn events(&self) -> Vec<AnalyticsEvent> {
        self.events.lock().unwrap().clone()
    }

    fn internal(&self) -> Vec<bool> {
        self.internal.lock().unwrap().clone()
    }

    fn opt_ins(&self) -> usize {
        self.opt_ins.load(Ordering::SeqCst)
    }

    fn opt_outs(&self) -> usize {
        self.opt_outs.load(Ordering::SeqCst)
    }
}

impl AnalyticsSender for FakeSender {
    fn send(&self, event: &AnalyticsEvent) {
        self.events.lock().unwrap().push(event.clone());
    }

    fn opt_in(&self) {
        self.opt_ins.fetch_add(1, Ordering::SeqCst);
    }

    fn opt_out(&self) {
        self.opt_outs.fetch_add(1, Ordering::SeqCst);
    }

    fn set_internal(&self, internal: bool) {
        self.internal.lock().unwrap().push(internal);
    }
}

fn properties(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn no_event_is_sent_or_queued_before_consent() {
    let sender = Arc::new(FakeSender::default());
    let mut settings = Settings::default();
    let mut gate = AnalyticsGate::new(sender.clone(), &settings);

    assert!(!gate.capture("screen_viewed", properties(&[("screen", "library")])));
    assert!(sender.events().is_empty());
    assert!(sender.internal().is_empty());
    assert_eq!(sender.opt_ins(), 0);
    assert_eq!(sender.opt_outs(), 1);
    assert!(!settings.analytics_enabled);

    gate.set_consent(&mut settings, true);
    assert!(settings.analytics_enabled);
    assert!(gate.is_enabled());
    assert_eq!(sender.opt_ins(), 1);
    assert_eq!(sender.internal(), vec![false]);
    assert!(sender.events().is_empty());

    assert!(gate.capture("screen_viewed", properties(&[("screen", "library")])));
    let events = sender.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].name, "screen_viewed");
    assert_eq!(
        events[0].properties,
        BTreeMap::from([("screen".to_owned(), "library".to_owned())])
    );
}

#[test]
fn revoking_consent_stops_future_sends_and_reconsent_opts_back_in() {
    let sender = Arc::new(FakeSender::default());
    let mut settings = Settings::default();
    let mut gate = AnalyticsGate::new(sender.clone(), &settings);
    gate.set_consent(&mut settings, true);
    assert!(gate.capture("screen_viewed", properties(&[("screen", "record")])));
    assert_eq!(sender.opt_ins(), 1);
    assert_eq!(sender.opt_outs(), 1);

    gate.set_consent(&mut settings, false);

    assert!(!settings.analytics_enabled);
    assert!(!gate.is_enabled());
    assert_eq!(sender.opt_outs(), 2);
    assert!(!gate.capture("screen_viewed", properties(&[("screen", "settings")])));
    assert_eq!(sender.events().len(), 1);

    gate.set_consent(&mut settings, false);
    assert_eq!(sender.opt_outs(), 2);

    gate.set_consent(&mut settings, true);
    assert!(settings.analytics_enabled);
    assert!(gate.is_enabled());
    assert_eq!(sender.opt_ins(), 2);
    assert_eq!(sender.internal(), vec![false, false]);
    assert!(gate.capture("screen_viewed", properties(&[("screen", "settings")])));
    assert_eq!(sender.events().len(), 2);
    assert_eq!(sender.events()[1].properties["screen"], "settings");
}

#[test]
fn internal_marker_suppresses_product_reporting_and_waits_for_consent_for_sender() {
    let sender = Arc::new(FakeSender::default());
    let mut settings = Settings::default();
    let mut gate = AnalyticsGate::new(sender.clone(), &settings);

    gate.set_internal(&mut settings, true);
    assert_eq!(settings.analytics_internal, Some(true));
    assert!(sender.internal().is_empty());

    gate.set_consent(&mut settings, true);
    assert_eq!(sender.internal(), vec![true]);
    assert!(!gate.capture("screen_viewed", properties(&[("screen", "library")])));
    assert!(sender.events().is_empty());

    gate.set_internal(&mut settings, false);
    assert_eq!(settings.analytics_internal, Some(false));
    assert_eq!(sender.internal(), vec![true, false]);
    assert!(gate.capture("screen_viewed", properties(&[("screen", "library")])));
    assert_eq!(sender.events().len(), 1);

    gate.set_internal(&mut settings, true);
    assert!(!gate.capture("lap_saved", properties(&[("track", "Suzuka")])));
    assert_eq!(sender.events().len(), 1);
}

#[test]
fn initial_enabled_settings_apply_opt_in_and_internal_state() {
    let settings = Settings {
        analytics_enabled: true,
        analytics_internal: Some(false),
        ..Settings::default()
    };
    let sender = Arc::new(FakeSender::default());
    let gate = AnalyticsGate::new(sender.clone(), &settings);

    assert!(gate.is_enabled());
    assert_eq!(sender.opt_ins(), 1);
    assert_eq!(sender.opt_outs(), 0);
    assert_eq!(sender.internal(), vec![false]);
    assert!(gate.capture("screen_viewed", properties(&[("screen", "library")])));
    assert_eq!(sender.events().len(), 1);
}

#[test]
fn internal_gate_started_from_settings_never_sends() {
    let settings = Settings {
        analytics_enabled: true,
        analytics_internal: Some(true),
        ..Settings::default()
    };
    let sender = Arc::new(FakeSender::default());
    let gate = AnalyticsGate::new(sender.clone(), &settings);
    assert!(!gate.capture("screen_viewed", properties(&[("screen", "library")])));
    assert!(sender.events().is_empty());
}

#[test]
fn payloads_exclude_secrets_paths_and_personal_values() {
    let sender = Arc::new(FakeSender::default());
    let settings = Settings {
        analytics_enabled: true,
        ..Settings::default()
    };
    let gate = AnalyticsGate::new(sender.clone(), &settings);

    gate.capture(
        "screen_viewed",
        properties(&[
            ("screen", "library"),
            ("section", "laps"),
            ("account_email", "driver@example.com"),
            ("email", "driver@example.com"),
            ("psn_id", "driver_one"),
            ("ps5_ip", "192.168.1.50"),
            ("clip", "clip.mp4"),
            ("telemetry", "samples"),
            ("path", "/Users/driver/lap.mp4"),
            ("file_name", "lap.mp4"),
            ("note", "see /Users/driver/lap.mp4"),
            ("contact", "driver@example.com"),
            ("windows", "C:\\Users\\driver\\lap.mp4"),
            ("detail", "laps/lap-id/replay.mp4"),
            ("gridstats_key", "secret"),
        ]),
    );

    let events = sender.events();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].properties,
        BTreeMap::from([
            ("screen".to_owned(), "library".to_owned()),
            ("section".to_owned(), "laps".to_owned()),
        ])
    );
    let sanitized = sanitize_properties(properties(&[
        ("track", "Suzuka Circuit"),
        ("driver", "driver_one"),
        ("empty", ""),
        ("note_ip", "192.168.1.50"),
        ("note_bearer", "Bearer token_test_value"),
    ]));
    assert_eq!(sanitized.len(), 2);
    assert!(!sanitized.contains_key("driver"));
    assert!(!sanitized.contains_key("note_ip"));
    assert!(!sanitized.contains_key("note_bearer"));
    assert_eq!(
        sanitized.get("track").map(String::as_str),
        Some("Suzuka Circuit")
    );
}

struct FakePostTransport {
    posts: Mutex<Vec<(String, String)>>,
}

impl FakePostTransport {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            posts: Mutex::new(Vec::new()),
        })
    }

    fn posts(&self) -> Vec<(String, String)> {
        self.posts.lock().unwrap().clone()
    }

    fn wait_for(&self, count: usize) -> Vec<(String, String)> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let posts = self.posts();
            if posts.len() >= count || std::time::Instant::now() >= deadline {
                return posts;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

impl lapcraft_app::HttpTransport for FakePostTransport {
    fn get(
        &self,
        _request: &lapcraft_app::HttpRequest,
    ) -> Result<lapcraft_app::HttpResponse, String> {
        Err("unused".to_owned())
    }

    fn post_json(&self, url: &str, body: &str) -> Result<lapcraft_app::HttpResponse, String> {
        self.posts
            .lock()
            .unwrap()
            .push((url.to_owned(), body.to_owned()));
        Ok(lapcraft_app::HttpResponse {
            status: 200,
            body: "{}".to_owned(),
        })
    }
}

#[test]
fn posthog_sender_has_no_queue_before_opt_in_and_respects_consent_internal_and_sanitization() {
    use lapcraft_app::{PostHogConfig, PostHogSender};

    let transport = FakePostTransport::new();
    let config = PostHogConfig::new(
        "phc_test_project_key_1234567890",
        "https://us.i.posthog.com/",
        "preview",
    );
    assert_eq!(config.host, "https://us.i.posthog.com");
    assert_eq!(config.capture_url(), "https://us.i.posthog.com/capture/");
    let sender = PostHogSender::new(transport.clone(), config);
    let event = AnalyticsEvent {
        name: "screen_viewed".to_owned(),
        properties: BTreeMap::from([
            ("screen".to_owned(), "library".to_owned()),
            ("email".to_owned(), "driver@example.com".to_owned()),
            ("psn_id".to_owned(), "driver_one".to_owned()),
            ("note".to_owned(), "see /Users/driver/lap.mp4".to_owned()),
        ]),
    };
    sender.send(&event);
    assert!(transport.posts().is_empty());

    sender.opt_in();
    sender.send(&event);
    let posts = transport.wait_for(1);
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].0, "https://us.i.posthog.com/capture/");
    let body: serde_json::Value = serde_json::from_str(&posts[0].1).unwrap();
    assert_eq!(body["api_key"], "phc_test_project_key_1234567890");
    assert_eq!(body["event"], "screen_viewed");
    assert_eq!(body["properties"]["surface"], "desktop");
    assert_eq!(body["properties"]["channel"], "preview");
    assert_eq!(body["properties"]["screen"], "library");
    assert!(body["properties"]["distinct_id"].as_str().is_some());
    assert!(body["properties"].get("email").is_none());
    assert!(body["properties"].get("psn_id").is_none());
    assert!(body["properties"].get("note").is_none());

    sender.opt_out();
    sender.send(&event);
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(transport.posts().len(), 1);

    sender.opt_in();
    sender.set_internal(true);
    sender.send(&event);
    sender.capture_crash("boom /Users/driver/secret");
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(transport.posts().len(), 1);

    sender.set_internal(false);
    sender.capture_crash(
        "token_test_value driver_one 192.168.1.50 driver@example.com /Users/driver/secret Bearer secret",
    );
    let posts = transport.wait_for(2);
    assert_eq!(posts.len(), 2);
    let body: serde_json::Value = serde_json::from_str(&posts[1].1).unwrap();
    assert_eq!(body["event"], "$exception");
    assert_eq!(body["properties"]["$exception_type"], "panic");
    assert_eq!(body["properties"]["$exception_message"], "panic");
    let raw = &posts[1].1;
    for secret in [
        "token_test_value",
        "driver_one",
        "192.168.1.50",
        "driver@example.com",
        "/Users/driver/secret",
        "Bearer secret",
    ] {
        assert!(!raw.contains(secret), "crash payload leaked {secret}");
    }
}

#[test]
fn posthog_config_rejects_invalid_host_and_handles_missing_project_key() {
    use lapcraft_app::{PostHogConfig, PostHogSender};

    let config = PostHogConfig::new("", "https://evil.example.com", "preview");
    assert_eq!(config.host, lapcraft_app::POSTHOG_DEFAULT_HOST);
    assert!(!config.has_project_key());
    let transport = FakePostTransport::new();
    let sender = PostHogSender::new(transport.clone(), config);
    sender.opt_in();
    sender.send(&AnalyticsEvent {
        name: "screen_viewed".to_owned(),
        properties: BTreeMap::new(),
    });
    sender.capture_crash("boom");
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(transport.posts().is_empty());
}
