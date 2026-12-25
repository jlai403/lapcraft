use serde::{Deserialize, Serialize};

pub const SUPPORTED_LINK_HOSTS: [&str; 4] = [
    "lapcraft.jlai.ca",
    "app.lapcraft.jlai.ca",
    "preview.lapcraft.jlai.ca",
    "preview.app.lapcraft.jlai.ca",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityLink {
    pub lap_id: String,
    pub url: String,
}

pub fn extract_lap_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.contains("..") {
        return None;
    }
    if let Some(id) = find_lap_id(trimmed) {
        return Some(id);
    }
    if safe_segment(trimmed) {
        return Some(trimmed.to_owned());
    }
    None
}

pub fn parse_community_link(input: &str) -> Option<CommunityLink> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (scheme, rest) = trimmed.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') {
        return None;
    }
    let host = authority.to_ascii_lowercase();
    if !SUPPORTED_LINK_HOSTS.contains(&host.as_str()) {
        return None;
    }
    let after_authority = &rest[authority_end..];
    let path = after_authority.split(['?', '#']).next().unwrap_or_default();
    let id = path.strip_prefix("/l/")?;
    if id.is_empty() || id.contains('/') || !safe_segment(id) {
        return None;
    }
    Some(CommunityLink {
        lap_id: id.to_owned(),
        url: trimmed.to_owned(),
    })
}

fn safe_segment(value: &str) -> bool {
    if value.is_empty() || value.len() > 64 || value.contains("..") {
        return false;
    }
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn find_lap_id(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        if &bytes[index..index + 4] == b"lap-" {
            let mut end = index + 4;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-') {
                end += 1;
            }
            if end - (index + 4) >= 8 {
                return Some(value[index..end].to_owned());
            }
        }
        index += 1;
    }
    None
}
