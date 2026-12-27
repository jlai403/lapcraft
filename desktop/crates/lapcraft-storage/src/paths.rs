use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

pub fn default_paths() -> AppPaths {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let app_id = "io.github.jlai403.lapcraft.preview";
    if cfg!(target_os = "macos") {
        let support = home.join("Library").join("Application Support");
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
        AppPaths {
            data_dir: local.join("LapCraft").join("Preview"),
            config_dir: app_data.join("LapCraft").join("Preview"),
            cache_dir: local.join("LapCraft").join("Preview").join("cache"),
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
        AppPaths {
            data_dir: data_home.join("lapcraft-preview"),
            config_dir: config_home.join("lapcraft-preview"),
            cache_dir: cache_home.join("lapcraft-preview"),
        }
    }
}
