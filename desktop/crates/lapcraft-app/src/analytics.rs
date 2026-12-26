use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use lapcraft_storage::Settings;

use crate::net::HttpTransport;

pub const POSTHOG_DEFAULT_HOST: &str = "https://us.i.posthog.com";
pub const POSTHOG_SURFACE: &str = "desktop";
const CRASH_MESSAGE: &str = "panic";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalyticsEvent {
    pub name: String,
    pub properties: BTreeMap<String, String>,
}

pub trait AnalyticsSender: Send + Sync {
    fn send(&self, event: &AnalyticsEvent);
    fn opt_in(&self);
    fn opt_out(&self);
    fn set_internal(&self, internal: bool) {
        let _ = internal;
    }
    fn capture_crash(&self, message: &str) {
        let _ = message;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostHogConfig {
    pub project_key: String,
    pub host: String,
    pub channel: String,
    pub surface: String,
}

impl PostHogConfig {
    pub fn new(
        project_key: impl Into<String>,
        host: impl Into<String>,
        channel: impl Into<String>,
    ) -> Self {
        Self {
            project_key: project_key.into().trim().to_owned(),
            host: normalize_posthog_host(host.into().trim()),
            channel: channel.into(),
            surface: POSTHOG_SURFACE.to_owned(),
        }
    }

    pub fn from_build_env(channel: impl Into<String>) -> Self {
        let project_key = std::env::var("PUBLIC_POSTHOG_KEY")
            .ok()
            .or_else(|| option_env!("PUBLIC_POSTHOG_KEY").map(str::to_owned))
            .unwrap_or_default();
        let host = std::env::var("PUBLIC_POSTHOG_HOST")
            .ok()
            .or_else(|| option_env!("PUBLIC_POSTHOG_HOST").map(str::to_owned))
            .unwrap_or_else(|| POSTHOG_DEFAULT_HOST.to_owned());
        Self::new(project_key, host, channel)
    }

    pub fn capture_url(&self) -> String {
        format!("{}/capture/", self.host.trim_end_matches('/'))
    }

    pub fn has_project_key(&self) -> bool {
        !self.project_key.is_empty()
    }
}

fn normalize_posthog_host(raw: &str) -> String {
    let trimmed = raw.trim_end_matches('/');
    let valid = trimmed.strip_prefix("https://").is_some_and(|host| {
        host.ends_with(".i.posthog.com")
            && host.len() > ".i.posthog.com".len()
            && host.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-')
            })
    });
    if valid {
        trimmed.to_owned()
    } else {
        POSTHOG_DEFAULT_HOST.to_owned()
    }
}

pub struct PostHogSender {
    transport: Arc<dyn HttpTransport>,
    config: PostHogConfig,
    distinct_id: String,
    enabled: Arc<AtomicBool>,
    internal: Arc<AtomicBool>,
}

impl PostHogSender {
    pub fn new(transport: Arc<dyn HttpTransport>, config: PostHogConfig) -> Self {
        Self {
            transport,
            config,
            distinct_id: format!("lapcraft-desktop-{}", uuid::Uuid::new_v4()),
            enabled: Arc::new(AtomicBool::new(false)),
            internal: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn from_build_env(transport: Arc<dyn HttpTransport>, channel: &str) -> Self {
        Self::new(transport, PostHogConfig::from_build_env(channel))
    }

    pub fn config(&self) -> &PostHogConfig {
        &self.config
    }

    fn deliver(&self, event: &str, properties: BTreeMap<String, String>) {
        if !self.enabled.load(Ordering::SeqCst)
            || self.internal.load(Ordering::SeqCst)
            || !self.config.has_project_key()
        {
            return;
        }
        let mut payload_properties = sanitize_properties(properties);
        payload_properties.insert("distinct_id".to_owned(), self.distinct_id.clone());
        payload_properties.insert("surface".to_owned(), self.config.surface.clone());
        payload_properties.insert("channel".to_owned(), self.config.channel.clone());
        let payload = serde_json::json!({
            "api_key": self.config.project_key,
            "event": event,
            "properties": payload_properties,
        });
        let Ok(body) = serde_json::to_string(&payload) else {
            return;
        };
        let url = self.config.capture_url();
        let transport = self.transport.clone();
        let enabled = self.enabled.clone();
        let internal = self.internal.clone();
        std::thread::spawn(move || {
            if enabled.load(Ordering::SeqCst) && !internal.load(Ordering::SeqCst) {
                let _ = transport.post_json(&url, &body);
            }
        });
    }
}

impl AnalyticsSender for PostHogSender {
    fn send(&self, event: &AnalyticsEvent) {
        self.deliver(&event.name, event.properties.clone());
    }

    fn opt_in(&self) {
        self.enabled.store(true, Ordering::SeqCst);
    }

    fn opt_out(&self) {
        self.enabled.store(false, Ordering::SeqCst);
    }

    fn set_internal(&self, internal: bool) {
        self.internal.store(internal, Ordering::SeqCst);
    }

    fn capture_crash(&self, _message: &str) {
        if !self.enabled.load(Ordering::SeqCst) || self.internal.load(Ordering::SeqCst) {
            return;
        }
        let properties = BTreeMap::from([
            ("$exception_message".to_owned(), CRASH_MESSAGE.to_owned()),
            ("$exception_type".to_owned(), "panic".to_owned()),
        ]);
        self.deliver("$exception", properties);
    }
}

static CRASH_SENDER: OnceLock<Mutex<Option<Arc<dyn AnalyticsSender>>>> = OnceLock::new();
static CRASH_HOOK: OnceLock<()> = OnceLock::new();

pub fn install_crash_reporter(sender: Arc<dyn AnalyticsSender>) {
    let slot = CRASH_SENDER.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(sender);
    if CRASH_HOOK.set(()).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let sender = CRASH_SENDER.get().and_then(|slot| {
            slot.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
        });
        if let Some(sender) = sender {
            sender.capture_crash(CRASH_MESSAGE);
        }
        previous(info);
    }));
}

pub struct AnalyticsGate {
    sender: Arc<dyn AnalyticsSender>,
    enabled: bool,
    internal: bool,
}

impl AnalyticsGate {
    pub fn new(sender: Arc<dyn AnalyticsSender>, settings: &Settings) -> Self {
        let enabled = settings.analytics_enabled;
        let internal = settings.analytics_internal.unwrap_or(false);
        if enabled {
            sender.opt_in();
            sender.set_internal(internal);
        } else {
            sender.opt_out();
        }
        Self {
            sender,
            enabled,
            internal,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_internal(&self) -> bool {
        self.internal
    }

    pub fn set_consent(&mut self, settings: &mut Settings, enabled: bool) {
        settings.analytics_enabled = enabled;
        let was_enabled = self.enabled;
        self.enabled = enabled;
        if enabled {
            self.sender.opt_in();
            self.sender.set_internal(self.internal);
        } else if was_enabled {
            self.sender.opt_out();
        }
    }

    pub fn set_internal(&mut self, settings: &mut Settings, internal: bool) {
        settings.analytics_internal = Some(internal);
        self.internal = internal;
        if self.enabled {
            self.sender.set_internal(internal);
        }
    }

    pub fn capture(
        &self,
        name: &str,
        properties: impl IntoIterator<Item = (String, String)>,
    ) -> bool {
        if !self.enabled || self.internal {
            return false;
        }
        let event = AnalyticsEvent {
            name: name.to_owned(),
            properties: sanitize_properties(properties),
        };
        self.sender.send(&event);
        true
    }
}

pub fn sanitize_properties(
    properties: impl IntoIterator<Item = (String, String)>,
) -> BTreeMap<String, String> {
    properties
        .into_iter()
        .filter(|(key, value)| !forbidden_key(key) && !sensitive_value(value))
        .collect()
}

fn forbidden_key(key: &str) -> bool {
    let lower = key.trim().to_ascii_lowercase();
    if lower == "ip" || lower == "psn" || lower == "url" || lower == "uri" {
        return true;
    }
    [
        "email",
        "psn",
        "telemetry",
        "clip",
        "path",
        "file",
        "token",
        "secret",
        "ps5",
        "gridstats",
        "address",
        "account",
        "driver",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn sensitive_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.contains('@') && trimmed.contains('.') {
        return true;
    }
    if trimmed.split_whitespace().any(looks_like_path) {
        return true;
    }
    if looks_like_ipv4(trimmed) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("bearer ") || lower.starts_with("token ")
}

fn looks_like_ipv4(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && part.parse::<u8>().is_ok()
        })
}

fn looks_like_path(value: &str) -> bool {
    if value.contains('/') || value.contains('\\') {
        return true;
    }
    if value.len() >= 3 && value.as_bytes().get(1) == Some(&b':') {
        let bytes = value.as_bytes();
        if bytes[0].is_ascii_alphabetic() && matches!(bytes[2], b'\\' | b'/') {
            return true;
        }
    }
    false
}
