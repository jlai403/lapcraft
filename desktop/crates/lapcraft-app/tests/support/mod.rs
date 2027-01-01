#![allow(dead_code)]

pub mod conformance;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn conformance_base_url() -> Option<String> {
    let value = std::env::var("LAPCRAFT_TEST_API_URL").ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}

pub fn temp_file_path(name: &str) -> PathBuf {
    let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("lapcraft-{name}-{}-{id}", std::process::id()))
}
