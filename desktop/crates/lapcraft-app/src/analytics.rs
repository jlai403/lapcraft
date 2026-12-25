use std::collections::BTreeMap;
use std::sync::Arc;

use lapcraft_storage::Settings;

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
    trimmed.split_whitespace().any(looks_like_path)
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
