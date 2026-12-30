use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use lapcraft_domain::events::{CachedEvent, EventKind};
use serde::{Deserialize, Serialize};

pub const GRIDSTATS_TTL_MS: i64 = 12 * 60 * 60 * 1000;
pub const POLYPHONY_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const EVENT_HISTORY_MS: i64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventCacheFile {
    pub gridstats_fetched_at_ms: i64,
    pub polyphony_fetched_at_ms: i64,
    pub polyphony_folder: i32,
    pub events: Vec<CachedEvent>,
}

impl EventCacheFile {
    pub fn last_fetched_at_ms(&self) -> i64 {
        self.gridstats_fetched_at_ms
            .max(self.polyphony_fetched_at_ms)
    }
}

pub struct EventCacheStore {
    cache_dir: PathBuf,
}

impl EventCacheStore {
    pub fn new(cache_dir: &Path) -> Self {
        Self {
            cache_dir: cache_dir.to_path_buf(),
        }
    }

    pub fn load(&self) -> EventCacheFile {
        fs::read_to_string(self.cache_path())
            .ok()
            .and_then(|text| serde_json::from_str::<EventCacheFile>(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, cache: &EventCacheFile) -> io::Result<()> {
        let text = serde_json::to_string(cache).map_err(io::Error::other)?;
        super::store::write_atomic(&self.cache_path(), text.as_bytes())
    }

    pub fn events(&self) -> Vec<CachedEvent> {
        self.load().events
    }

    pub fn is_gridstats_stale(&self, now_ms: i64) -> bool {
        let cache = self.load();
        now_ms - cache.gridstats_fetched_at_ms > GRIDSTATS_TTL_MS
            || cache.events.iter().any(|event| {
                event.source == "gridstats"
                    && event.kind == EventKind::Daily
                    && event.laps.is_none()
            })
    }

    pub fn is_polyphony_stale(&self, now_ms: i64, folder: i32) -> bool {
        let cache = self.load();
        cache.polyphony_folder != folder
            || now_ms - cache.polyphony_fetched_at_ms > POLYPHONY_TTL_MS
    }

    pub fn replace_gridstats(
        &self,
        events: &[CachedEvent],
        now_ms: i64,
    ) -> io::Result<EventCacheFile> {
        let current = self.load();
        let fresh_ids: BTreeSet<&str> = events.iter().map(|event| event.id.as_str()).collect();
        let horizon = now_ms - EVENT_HISTORY_MS;
        let kept = current.events.into_iter().filter(|event| {
            if event.source != "gridstats" {
                return true;
            }
            if fresh_ids.contains(event.id.as_str()) {
                return false;
            }
            event.end_ms >= horizon
        });
        let updated = EventCacheFile {
            gridstats_fetched_at_ms: now_ms,
            events: kept.chain(events.iter().cloned()).collect(),
            ..current
        };
        self.save(&updated)?;
        Ok(updated)
    }

    pub fn replace_polyphony(
        &self,
        events: &[CachedEvent],
        now_ms: i64,
        folder: i32,
    ) -> io::Result<EventCacheFile> {
        let current = self.load();
        let kept = current
            .events
            .into_iter()
            .filter(|event| event.source != "polyphony-cdn");
        let updated = EventCacheFile {
            polyphony_fetched_at_ms: now_ms,
            polyphony_folder: folder,
            events: kept.chain(events.iter().cloned()).collect(),
            ..current
        };
        self.save(&updated)?;
        Ok(updated)
    }

    fn cache_path(&self) -> PathBuf {
        self.cache_dir.join("events").join("events.json")
    }
}
