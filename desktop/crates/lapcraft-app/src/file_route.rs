use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRoute {
    Archive(PathBuf),
    ReplayVideo(PathBuf),
    Unsupported(PathBuf),
    Missing(PathBuf),
}

impl FileRoute {
    pub fn into_path(self) -> PathBuf {
        match self {
            Self::Archive(path)
            | Self::ReplayVideo(path)
            | Self::Unsupported(path)
            | Self::Missing(path) => path,
        }
    }
}

pub fn classify_path(path: &Path) -> FileRoute {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("zip") => classify_supported(path, FileRoute::Archive),
        Some("mp4" | "mov" | "m4v") => classify_supported(path, FileRoute::ReplayVideo),
        _ => FileRoute::Unsupported(path.to_path_buf()),
    }
}

fn classify_supported(path: &Path, route: fn(PathBuf) -> FileRoute) -> FileRoute {
    if path.is_file() {
        route(path.to_path_buf())
    } else if path.exists() {
        FileRoute::Unsupported(path.to_path_buf())
    } else {
        FileRoute::Missing(path.to_path_buf())
    }
}

pub fn classify_urls(urls: &[String]) -> Vec<FileRoute> {
    urls.iter()
        .filter_map(|url| {
            let path = file_url_path(url)?;
            Some(classify_path(&path))
        })
        .collect()
}

fn file_url_path(url: &str) -> Option<PathBuf> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("file://") {
        return None;
    }
    let rest = &trimmed["file://".len()..];
    let rest = if rest.starts_with('/') {
        rest
    } else {
        let lower_rest = rest.to_ascii_lowercase();
        if lower_rest.starts_with("localhost/") {
            &rest["localhost".len()..]
        } else {
            return None;
        }
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let decoded = percent_decode(rest.as_bytes())?;
    let path = path_from_bytes(decoded)?;
    if path.as_os_str().is_empty() {
        return None;
    }
    Some(path)
}

fn percent_decode(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = *bytes.get(index + 1)?;
            let low = *bytes.get(index + 2)?;
            decoded.push((hex_value(high)? << 4) | hex_value(low)?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    Some(decoded)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    Some(PathBuf::from(OsString::from_vec(bytes)))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    Some(PathBuf::from(String::from_utf8(bytes).ok()?))
}
