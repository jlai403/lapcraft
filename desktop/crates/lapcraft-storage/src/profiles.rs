use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use lapcraft_domain::profile::{DriverProfile, merge_profile, valid_archive_profile};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProfileBook {
    pub owner_psn: Option<String>,
    pub profiles: Vec<DriverProfile>,
}

impl ProfileBook {
    pub fn owner(&self) -> Option<DriverProfile> {
        let psn_id = self.owner_psn.as_deref()?.trim();
        if psn_id.is_empty() {
            return None;
        }
        Some(
            self.profile(psn_id)
                .cloned()
                .unwrap_or_else(|| DriverProfile {
                    psn_id: psn_id.to_owned(),
                    nickname: psn_id.to_owned(),
                    country_code: None,
                    dr: None,
                    sr: None,
                    fetched_at_ms: None,
                    not_found: false,
                }),
        )
    }

    pub fn set_owner(&mut self, profile: DriverProfile) {
        let normalized = profile.normalized();
        if normalized.psn_id.is_empty() {
            return;
        }
        let psn_id = normalized.psn_id.clone();
        self.save(normalized);
        self.owner_psn = Some(psn_id);
    }

    pub fn profile(&self, psn_id: &str) -> Option<&DriverProfile> {
        let key = psn_id.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        self.profiles
            .iter()
            .find(|profile| same_psn(&profile.psn_id, &key))
    }

    pub fn save(&mut self, profile: DriverProfile) {
        let normalized = profile.normalized();
        if normalized.psn_id.is_empty() {
            return;
        }
        let index = self
            .profiles
            .iter()
            .position(|existing| same_psn(&existing.psn_id, &normalized.psn_id));
        let merged = match index {
            Some(index) => merge_profile(Some(&self.profiles[index]), normalized),
            None => merge_profile(None, normalized),
        };
        match index {
            Some(index) => self.profiles[index] = merged,
            None => self.profiles.push(merged),
        }
    }

    pub fn remove(&mut self, psn_id: &str) {
        let target = psn_id.trim();
        if target.is_empty() {
            return;
        }
        self.profiles
            .retain(|profile| !same_psn(&profile.psn_id, target));
        if self
            .owner_psn
            .as_deref()
            .is_some_and(|owner| same_psn(owner, target))
        {
            self.owner_psn = None;
        }
    }

    pub fn profiles_sorted(&self) -> Vec<DriverProfile> {
        let mut profiles = self.profiles.clone();
        profiles.sort_by_key(|profile| profile.nickname.to_lowercase());
        profiles
    }

    pub fn import_profiles(&mut self, profiles: &[DriverProfile]) -> usize {
        let mut imported = 0;
        for profile in profiles {
            if !valid_archive_profile(profile) {
                continue;
            }
            self.save(profile.clone());
            imported += 1;
        }
        imported
    }

    pub fn export_json(&self) -> Option<String> {
        if self.profiles.is_empty() {
            return None;
        }
        serde_json::to_string(&self.profiles).ok()
    }
}

fn same_psn(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

pub struct DriverProfileStore {
    config_dir: PathBuf,
}

impl DriverProfileStore {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            config_dir: config_dir.to_path_buf(),
        }
    }

    pub fn load(&self) -> ProfileBook {
        fs::read_to_string(self.book_path())
            .ok()
            .and_then(|text| serde_json::from_str::<ProfileBook>(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_book(&self, book: &ProfileBook) -> io::Result<()> {
        let text = serde_json::to_string_pretty(book).map_err(io::Error::other)?;
        super::store::write_atomic(&self.book_path(), text.as_bytes())
    }

    fn book_path(&self) -> PathBuf {
        self.config_dir.join("driver-profiles.json")
    }
}
