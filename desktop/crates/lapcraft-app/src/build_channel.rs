use lapcraft_storage::{AppPaths, default_paths};

pub use lapcraft_storage::BuildChannel;

pub const STABLE_API_BASE: &str = "https://api.lapcraft.jlai.ca";
pub const PREVIEW_API_BASE: &str = "https://preview.api.lapcraft.jlai.ca";

#[cfg(target_os = "macos")]
pub const STABLE_UPDATE_FEED_URL: &str = "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-macos-aarch64.json";
#[cfg(target_os = "macos")]
pub const PREVIEW_UPDATE_FEED_URL: &str = "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-macos-aarch64.json";

#[cfg(target_os = "linux")]
pub const STABLE_UPDATE_FEED_URL: &str = "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-linux-x86_64.json";
#[cfg(target_os = "linux")]
pub const PREVIEW_UPDATE_FEED_URL: &str = "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-linux-x86_64.json";

#[cfg(target_os = "windows")]
pub const STABLE_UPDATE_FEED_URL: &str = "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-windows-x86_64.json";
#[cfg(target_os = "windows")]
pub const PREVIEW_UPDATE_FEED_URL: &str = "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-windows-x86_64.json";

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub const STABLE_UPDATE_FEED_URL: &str =
    "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest.json";
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub const PREVIEW_UPDATE_FEED_URL: &str =
    "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildInfo {
    pub channel: BuildChannel,
    pub app_id: &'static str,
    pub app_name: &'static str,
    pub data_dir_name: &'static str,
    pub api_base: &'static str,
    pub update_feed_url: &'static str,
    pub version: &'static str,
    pub build_number: u64,
    pub public_key_b64: &'static str,
}

impl BuildInfo {
    pub fn current() -> Self {
        Self::for_channel(BuildChannel::current())
    }

    pub fn for_channel(channel: BuildChannel) -> Self {
        let (api_base, update_feed_url) = match channel {
            BuildChannel::Preview => (PREVIEW_API_BASE, PREVIEW_UPDATE_FEED_URL),
            BuildChannel::Stable => (STABLE_API_BASE, STABLE_UPDATE_FEED_URL),
        };
        Self {
            channel,
            app_id: channel.app_id(),
            app_name: channel.app_name(),
            data_dir_name: channel.data_dir_name(),
            api_base,
            update_feed_url,
            version: env!("CARGO_PKG_VERSION"),
            build_number: build_number(),
            public_key_b64: option_env!("LAPCRAFT_UPDATE_PUBLIC_KEY")
                .map(str::trim)
                .unwrap_or(""),
        }
    }

    pub fn paths(&self) -> AppPaths {
        default_paths(self.channel)
    }

    pub fn update_key_configured(&self) -> bool {
        !self.public_key_b64.is_empty()
    }
}

fn build_number() -> u64 {
    match option_env!("LAPCRAFT_BUILD_NUMBER") {
        Some(value) => value.trim().parse().unwrap_or_else(|_| {
            panic!("LAPCRAFT_BUILD_NUMBER must be an unsigned integer, got {value}")
        }),
        None => 0,
    }
}
