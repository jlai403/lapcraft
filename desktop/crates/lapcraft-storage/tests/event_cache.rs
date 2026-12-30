use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_domain::events::{CachedEvent, EventKind};
use lapcraft_storage::{EventCacheFile, EventCacheStore};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> std::path::PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-events-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn event(id: &str, source: &str, end_ms: i64) -> CachedEvent {
    CachedEvent {
        id: id.to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race A".to_owned(),
        series: None,
        round: None,
        car_class: None,
        track_name: None,
        owner_car_name: None,
        start_ms: end_ms - 3_600_000,
        end_ms,
        source: source.to_owned(),
        fetched_at_ms: 0,
        laps: None,
        tyre_family: None,
        tyre_compounds: Vec::new(),
        cars: Vec::new(),
    }
}

fn daily_with_laps(id: &str, laps: Option<i32>) -> CachedEvent {
    CachedEvent {
        laps,
        ..event(id, "gridstats", 2_000)
    }
}

const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;
const NOW_MS: i64 = 1_800_000_000_000;

#[test]
fn cache_file_round_trips_camel_case_fields_at_events_json_path() {
    let cache_dir = temp_root("path");
    let store = EventCacheStore::new(&cache_dir);
    let cache = EventCacheFile {
        gridstats_fetched_at_ms: 1_000,
        polyphony_fetched_at_ms: 2_000,
        polyphony_folder: 3,
        events: vec![event("daily-1", "gridstats", NOW_MS)],
    };
    store.save(&cache).unwrap();
    assert!(cache_dir.join("events/events.json").is_file());
    let raw = fs::read_to_string(cache_dir.join("events/events.json")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["gridstatsFetchedAtMs"], 1_000);
    assert_eq!(parsed["polyphonyFetchedAtMs"], 2_000);
    assert_eq!(parsed["polyphonyFolder"], 3);
    assert!(parsed["events"].is_array());
    assert_eq!(parsed["events"][0]["id"], "daily-1");
    assert_eq!(parsed["events"][0]["kind"], "daily");
    assert_eq!(parsed["events"][0]["startMs"], NOW_MS - 3_600_000);

    let loaded = store.load();
    assert_eq!(loaded, cache);
    assert_eq!(loaded.last_fetched_at_ms(), 2_000);
    assert_eq!(store.events().len(), 1);
}

#[test]
fn missing_or_corrupt_cache_file_loads_empty() {
    let cache_dir = temp_root("corrupt");
    let store = EventCacheStore::new(&cache_dir);
    assert_eq!(store.load(), EventCacheFile::default());
    fs::create_dir_all(cache_dir.join("events")).unwrap();
    fs::write(cache_dir.join("events/events.json"), b"{broken").unwrap();
    assert_eq!(store.load(), EventCacheFile::default());
    assert!(store.events().is_empty());
}

#[test]
fn replace_gridstats_drops_old_gridstats_and_keeps_polyphony_and_recent() {
    let cache_dir = temp_root("replace-gridstats");
    let store = EventCacheStore::new(&cache_dir);
    let old = event("old", "gridstats", NOW_MS - 30 * DAY_MS - 1);
    let boundary = event("boundary", "gridstats", NOW_MS - 30 * DAY_MS);
    let replaced = event("replace", "gridstats", NOW_MS - DAY_MS);
    let polyphony = event("schedule", "polyphony-cdn", NOW_MS - 400 * DAY_MS);
    store
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: 10,
            polyphony_fetched_at_ms: 20,
            polyphony_folder: 4,
            events: vec![old, boundary, replaced, polyphony],
        })
        .unwrap();

    let updated = store
        .replace_gridstats(
            &[
                event("replace", "gridstats", NOW_MS),
                event("new", "gridstats", NOW_MS),
            ],
            NOW_MS,
        )
        .unwrap();
    assert_eq!(updated.gridstats_fetched_at_ms, NOW_MS);
    assert_eq!(updated.polyphony_fetched_at_ms, 20);
    assert_eq!(updated.polyphony_folder, 4);
    let ids: Vec<&str> = updated.events.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, vec!["boundary", "schedule", "replace", "new"]);
    assert_eq!(store.load(), updated);
}

#[test]
fn replace_polyphony_keeps_gridstats_and_replaces_polyphony() {
    let cache_dir = temp_root("replace-polyphony");
    let store = EventCacheStore::new(&cache_dir);
    store
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: 10,
            polyphony_fetched_at_ms: 20,
            polyphony_folder: 4,
            events: vec![
                event("daily-1", "gridstats", NOW_MS),
                event("old-schedule", "polyphony-cdn", NOW_MS),
            ],
        })
        .unwrap();

    let updated = store
        .replace_polyphony(&[event("new-schedule", "polyphony-cdn", NOW_MS)], NOW_MS, 7)
        .unwrap();
    assert_eq!(updated.gridstats_fetched_at_ms, 10);
    assert_eq!(updated.polyphony_fetched_at_ms, NOW_MS);
    assert_eq!(updated.polyphony_folder, 7);
    let ids: Vec<&str> = updated.events.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, vec!["daily-1", "new-schedule"]);
    assert_eq!(store.load(), updated);
}

#[test]
fn staleness_uses_twelve_hour_gridstats_and_missing_daily_laps() {
    let cache_dir = temp_root("stale-gridstats");
    let store = EventCacheStore::new(&cache_dir);
    assert!(store.is_gridstats_stale(NOW_MS));

    let fresh = EventCacheFile {
        gridstats_fetched_at_ms: NOW_MS - 12 * HOUR_MS,
        ..EventCacheFile::default()
    };
    store.save(&fresh).unwrap();
    assert!(!store.is_gridstats_stale(NOW_MS));
    store
        .replace_gridstats(&[daily_with_laps("complete", Some(3))], NOW_MS)
        .unwrap();
    assert!(!store.is_gridstats_stale(NOW_MS));

    store
        .replace_gridstats(&[daily_with_laps("missing-laps", None)], NOW_MS)
        .unwrap();
    assert!(store.is_gridstats_stale(NOW_MS));

    let time_trial = CachedEvent {
        kind: EventKind::TimeTrial,
        ..daily_with_laps("tt", None)
    };
    store.replace_gridstats(&[time_trial], NOW_MS).unwrap();
    assert!(!store.is_gridstats_stale(NOW_MS));
    assert!(store.is_gridstats_stale(NOW_MS + 12 * HOUR_MS + 1));
}

#[test]
fn staleness_uses_twenty_four_hour_polyphony_and_folder_mismatch() {
    let cache_dir = temp_root("stale-polyphony");
    let store = EventCacheStore::new(&cache_dir);
    assert!(store.is_polyphony_stale(NOW_MS, 1));

    store
        .replace_polyphony(&[], NOW_MS - 24 * HOUR_MS, 1)
        .unwrap();
    assert!(!store.is_polyphony_stale(NOW_MS, 1));
    assert!(store.is_polyphony_stale(NOW_MS, 2));
    assert!(store.is_polyphony_stale(NOW_MS + 1, 1));
}
