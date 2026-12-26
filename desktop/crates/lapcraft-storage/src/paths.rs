use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildChannel {
    Preview,
    Stable,
}

impl BuildChannel {
    pub fn current() -> Self {
        match option_env!("LAPCRAFT_CHANNEL") {
            None => Self::Preview,
            Some(value) => Self::from_env_value(value).unwrap_or_else(|| {
                panic!("LAPCRAFT_CHANNEL must be preview or stable, got {value}")
            }),
        }
    }

    pub fn from_env_value(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "preview" => Some(Self::Preview),
            "stable" => Some(Self::Stable),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Stable => "stable",
        }
    }

    pub const fn app_id(self) -> &'static str {
        match self {
            Self::Preview => "io.github.jlai403.lapcraft.preview",
            Self::Stable => "io.github.jlai403.lapcraft",
        }
    }

    pub const fn app_name(self) -> &'static str {
        match self {
            Self::Preview => "LapCraft Preview",
            Self::Stable => "LapCraft",
        }
    }

    pub const fn data_dir_name(self) -> &'static str {
        match self {
            Self::Preview => "lapcraft-preview",
            Self::Stable => "lapcraft",
        }
    }
}

impl std::fmt::Display for BuildChannel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

pub fn default_paths(channel: BuildChannel) -> AppPaths {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        let support = home.join("Library").join("Application Support");
        let app_id = channel.app_id();
        AppPaths {
            data_dir: support.join(app_id),
            config_dir: support.join(app_id),
            cache_dir: home.join("Library").join("Caches").join(app_id),
        }
    } else if cfg!(target_os = "windows") {
        let app_data = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"));
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Local"));
        let dir_name = if channel == BuildChannel::Preview {
            local.join("LapCraft").join("Preview")
        } else {
            local.join("LapCraft")
        };
        let config_name = if channel == BuildChannel::Preview {
            app_data.join("LapCraft").join("Preview")
        } else {
            app_data.join("LapCraft")
        };
        AppPaths {
            data_dir: dir_name.clone(),
            config_dir: config_name,
            cache_dir: dir_name.join("cache"),
        }
    } else {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("share"));
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let cache_home = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache"));
        let dir_name = channel.data_dir_name();
        AppPaths {
            data_dir: data_home.join(dir_name),
            config_dir: config_home.join(dir_name),
            cache_dir: cache_home.join(dir_name),
        }
    }
}
