use keyring::{Entry, Error};
use lapcraft_app::secrets::{SecretError, SecretStore};

mod instance;
mod status_item;
mod update_feed;
mod update_install;

pub use instance::{
    INSTANCE_SEND_RETRY_INTERVAL, INSTANCE_SEND_RETRY_TIMEOUT, InstanceBridge, InstanceCommand,
    InstanceError, SingleInstance,
};
pub use lapcraft_app::secrets::GRIDSTATS_API_KEY;
#[cfg(target_os = "macos")]
pub use status_item::SystemStatusItem;
pub use status_item::{
    ConnectionMenuState, MenuAction, MenuEntry, MenuState, StatusHandler, StatusItem,
    UnavailableStatusItem, system_status_item,
};
pub use update_feed::{
    DownloadedUpdate, MAX_UPDATE_ASSET_BYTES, MAX_UPDATE_FEED_BYTES, UpdateAssetError,
    UpdateDownloadError, UpdateDownloadEvent, UpdateDownloadHandle, UpdateFeed, UpdateFeedError,
    UpdateProgress, UpdateRequest, UpdateResponse, UpdateTransport, UreqUpdateTransport,
    VerifiedAsset, download_update_asset, fetch_and_verify_update, parse_update_feed,
    staged_bundle_sha256, start_update_download, verify_staged_bundle, verify_update_asset_file,
    verify_update_feed,
};
pub use update_install::{
    InstallError, InstallFileOps, InstallOutcome, InstallPlan, InstallPlatform, MacBundleExtractor,
    PACKAGE_MANAGER_ENV, RelaunchCommand, SystemInstallFileOps, SystemMacBundleExtractor,
    clear_staged_update, install_verified_update, install_verified_update_with,
    install_verified_update_with_extractor, recover_interrupted_update,
    recover_interrupted_update_with,
};

pub trait ActivationPolicy: Send + Sync {
    fn set(&self, hide_from_dock: bool);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemActivationPolicy;

impl SystemActivationPolicy {
    pub fn new() -> Self {
        Self
    }

    pub fn noop() -> Self {
        Self
    }
}

impl ActivationPolicy for SystemActivationPolicy {
    fn set(&self, hide_from_dock: bool) {
        #[cfg(target_os = "macos")]
        {
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                return;
            };
            let policy = if hide_from_dock {
                objc2_app_kit::NSApplicationActivationPolicy::Accessory
            } else {
                objc2_app_kit::NSApplicationActivationPolicy::Regular
            };
            let _ =
                objc2_app_kit::NSApplication::sharedApplication(mtm).setActivationPolicy(policy);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = hide_from_dock;
        }
    }
}

pub fn ruler_haptic_tick() {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{
            NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
            NSHapticFeedbackPerformer,
        };
        NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
            NSHapticFeedbackPattern::Alignment,
            NSHapticFeedbackPerformanceTime::Now,
        );
    }
}

pub struct SystemSecretStore {
    service: String,
}

impl SystemSecretStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &str) -> Result<Entry, SecretError> {
        Entry::new(&self.service, key).map_err(Self::unavailable)
    }

    fn unavailable(error: Error) -> SecretError {
        SecretError::Unavailable(error.to_string())
    }
}

impl SecretStore for SystemSecretStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(Self::unavailable(error)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        if value.trim().is_empty() {
            return self.delete(key);
        }
        let entry = self.entry(key)?;
        entry.set_password(value).map_err(Self::unavailable)
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(Self::unavailable(error)),
        }
    }
}

pub fn country_code_from_locale(locale: &str) -> Option<String> {
    let base = locale.trim().split(['.', '@']).next()?.trim();
    if base.is_empty() || base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
        return None;
    }
    let mut parts = base.split(['_', '-']);
    parts.next()?;
    parts
        .find(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase)
}

pub fn device_country_code() -> Option<String> {
    environment_locale()
        .and_then(|locale| country_code_from_locale(&locale))
        .or_else(apple_locale_country)
}

fn environment_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| {
            std::env::var(key)
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
}

#[cfg(target_os = "macos")]
fn apple_locale_country() -> Option<String> {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    country_code_from_locale(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(target_os = "macos"))]
fn apple_locale_country() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::{GRIDSTATS_API_KEY, SystemSecretStore, country_code_from_locale};
    use lapcraft_app::secrets::{SecretError, SecretStore};

    #[test]
    fn locale_country_codes_parse_from_environment_formats() {
        assert_eq!(
            country_code_from_locale("en_US.UTF-8").as_deref(),
            Some("US")
        );
        assert_eq!(country_code_from_locale("ja_JP").as_deref(), Some("JP"));
        assert_eq!(
            country_code_from_locale("de_DE@euro").as_deref(),
            Some("DE")
        );
        assert_eq!(country_code_from_locale("pt-BR").as_deref(), Some("BR"));
        assert_eq!(
            country_code_from_locale("zh-Hant-TW").as_deref(),
            Some("TW")
        );
        assert_eq!(
            country_code_from_locale("en_us.utf8").as_deref(),
            Some("US")
        );
        assert_eq!(
            country_code_from_locale("  fr_CA.UTF-8  ").as_deref(),
            Some("CA")
        );
    }

    #[test]
    fn locales_without_a_country_code_return_none() {
        assert_eq!(country_code_from_locale(""), None);
        assert_eq!(country_code_from_locale("C"), None);
        assert_eq!(country_code_from_locale("C.UTF-8"), None);
        assert_eq!(country_code_from_locale("POSIX"), None);
        assert_eq!(country_code_from_locale("en"), None);
        assert_eq!(country_code_from_locale("en_001"), None);
    }

    #[test]
    fn unavailable_backend_surfaces_unavailable_without_panicking() {
        let service = format!("io.github.jlai403.lapcraft.test.{}", std::process::id());
        let store = SystemSecretStore::new(service);

        match store.get(GRIDSTATS_API_KEY) {
            Ok(None) => {}
            Err(SecretError::Unavailable(message)) => assert!(!message.is_empty()),
            other => panic!("unexpected secret store result: {other:?}"),
        }
    }
}
