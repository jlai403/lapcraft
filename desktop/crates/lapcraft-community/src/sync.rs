use std::collections::BTreeMap;

use crate::api::CommunityApi;
use crate::dto::FieldIssue;
use crate::error::CommunityError;

pub type SettingsMap = BTreeMap<String, String>;

pub const MAX_SETTING_KEYS: usize = 64;
pub const MAX_SETTING_KEY_LENGTH: usize = 48;
pub const MAX_SETTING_VALUE_LENGTH: usize = 256;
pub const MAX_SETTING_BYTES: usize = 16 * 1024;

pub fn settings_issues(values: &SettingsMap) -> Vec<FieldIssue> {
    let mut issues = Vec::new();
    if values.len() > MAX_SETTING_KEYS {
        issues.push(FieldIssue {
            field: "settings".to_owned(),
            code: "too_many".to_owned(),
        });
    }
    let mut bytes = 0usize;
    for (key, value) in values {
        if key.len() > MAX_SETTING_KEY_LENGTH || !valid_setting_key(key) {
            issues.push(FieldIssue {
                field: key.clone(),
                code: "invalid_key".to_owned(),
            });
        }
        let value_length = utf16_len(value);
        if value_length > MAX_SETTING_VALUE_LENGTH {
            issues.push(FieldIssue {
                field: key.clone(),
                code: "too_long".to_owned(),
            });
        }
        bytes += utf16_len(key) + value_length;
    }
    if bytes * 3 > MAX_SETTING_BYTES {
        issues.push(FieldIssue {
            field: "settings".to_owned(),
            code: "too_large".to_owned(),
        });
    }
    issues
}

pub fn validate_settings(values: &SettingsMap) -> Result<(), Vec<FieldIssue>> {
    let issues = settings_issues(values);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

pub fn pull_settings(api: &dyn CommunityApi) -> Result<SettingsMap, CommunityError> {
    api.settings()
}

pub fn push_settings(
    api: &dyn CommunityApi,
    values: &SettingsMap,
) -> Result<SettingsMap, CommunityError> {
    if let Err(fields) = validate_settings(values) {
        return Err(CommunityError::Validation {
            fields,
            reason: None,
        });
    }
    api.put_settings(values)
}

fn valid_setting_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    bytes.all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.')
    })
}

fn utf16_len(value: &str) -> usize {
    value.chars().map(|character| character.len_utf16()).sum()
}
