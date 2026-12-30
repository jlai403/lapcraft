use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_app::Catalog;
use lapcraft_app::events::{
    auto_tag_lap, event_suggestions, refresh_events, repair_championship_tags, repair_daily_tags,
};
use lapcraft_app::net::{HttpRequest, HttpResponse, HttpTransport};
use lapcraft_domain::events::{CachedEvent, EventKind, EventTag};
use lapcraft_formats::{LapRecord, TyreCompound};
use lapcraft_storage::{EventCacheFile, EventCacheStore, LapStore, Settings};

const NOW_MS: i64 = 1_794_916_800_000;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;
const CDN_BASE: &str = "https://static.gt7.game.gran-turismo.com/championship/seasons";

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct FakeTransport {
    requests: Mutex<Vec<HttpRequest>>,
    responses: Mutex<VecDeque<Result<HttpResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: impl IntoIterator<Item = Result<HttpResponse, String>>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into_iter().collect()),
        }
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }

    fn urls(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .map(|request| request.url)
            .collect()
    }
}

impl HttpTransport for FakeTransport {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("unexpected request".to_owned()))
    }
}

fn response(status: u16, body: &str) -> Result<HttpResponse, String> {
    Ok(HttpResponse {
        status,
        body: body.to_owned(),
    })
}

fn ok(body: &str) -> Result<HttpResponse, String> {
    response(200, body)
}

fn temp_root(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-events-refresh-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn cached_event(id: &str, kind: EventKind, label: &str, start_ms: i64, end_ms: i64) -> CachedEvent {
    CachedEvent {
        id: id.to_owned(),
        kind,
        label: label.to_owned(),
        series: None,
        round: None,
        car_class: None,
        track_name: None,
        owner_car_name: None,
        start_ms,
        end_ms,
        source: "gridstats".to_owned(),
        fetched_at_ms: 0,
        laps: None,
        tyre_family: None,
        tyre_compounds: Vec::new(),
        cars: Vec::new(),
    }
}

fn save_lap_with_event(store: &LapStore, id: &str, captured_at: &str, event: Option<EventTag>) {
    let record = LapRecord {
        event,
        ..LapRecord::new(captured_at, 90_000)
    };
    store.save(id, &record).unwrap();
}

const NORTH_AMERICA_R4: &str = r#"{
    "result": [{
        "championship_title_map": {"GB": "World Series 2026 - Exhibition 3"},
        "season_title_map": {"GB": "Manufacturers Cup"},
        "season_id": 1801,
        "series_id": 22,
        "rounds": [{
            "round_id": 4,
            "car_class": "CAR_CLASS_GR3",
            "start_date": "2026-11-21T15:00:00Z",
            "end_date": "2026-11-22T04:59:59Z"
        }]
    }]
}"#;

const THIS_WEEK_DAILY_C: &str = r#"{
    "data": [{
        "race_type": "C",
        "track_name": "Suzuka Circuit",
        "begin_date": "2026-11-16 00:00:00",
        "car_class": "Gr.4",
        "laps": "3",
        "raw_payload": {"regulation": {"tire": "Racing", "required_compounds": ["Soft"]}},
        "meta_car": {"name": "BRZ GT300 '21"},
        "other_cars": [{"name": "WRX STI"}]
    }]
}"#;

#[test]
fn force_refresh_fetches_cdn_then_gridstats_and_owner_feeds() {
    let root = temp_root("force-order");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let transport = FakeTransport::new([
        ok(r#"{"result":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"results":[]}"#),
        ok(r#"{"results":[]}"#),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        Some("driver_test"),
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert!(result.grid_stats_written);
    assert_eq!(result.polyphony_count, 0);
    assert_eq!(result.grid_stats_count, 0);
    assert!(result.errors.is_empty());

    let requests = transport.requests();
    assert_eq!(requests.len(), 6);
    assert_eq!(
        requests[0].url,
        "https://static.gt7.game.gran-turismo.com/championship/seasons/6/active.json"
    );
    assert_eq!(requests[0].bearer, None);
    assert_eq!(requests[0].accept, "application/json");
    let expected = [
        "https://gt-gridstats.com/api/dailies/this-week",
        "https://gt-gridstats.com/api/dailies/next-week",
        "https://gt-gridstats.com/api/tt-live",
        "https://gt-gridstats.com/api/daily-live/driver_test",
        "https://gt-gridstats.com/api/tt-live/driver_test",
    ];
    for (request, url) in requests[1..].iter().zip(expected) {
        assert_eq!(request.url, url);
        assert_eq!(request.bearer.as_deref(), Some("key_test"));
        assert_eq!(request.accept, "application/json");
    }

    let loaded = cache.load();
    assert_eq!(loaded.polyphony_fetched_at_ms, NOW_MS);
    assert_eq!(loaded.gridstats_fetched_at_ms, NOW_MS);
    assert_eq!(loaded.polyphony_folder, 6);
    assert!(loaded.events.is_empty());
}

#[test]
fn background_refresh_without_event_tags_does_not_fetch() {
    let root = temp_root("background");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let transport = FakeTransport::new([]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        Some("driver_test"),
        NOW_MS,
        false,
        6,
    );

    assert!(!result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(result.polyphony_count, 0);
    assert_eq!(result.grid_stats_count, 0);
    assert!(result.errors.is_empty());
    assert!(transport.requests().is_empty());
    assert_eq!(cache.load(), EventCacheFile::default());
}

#[test]
fn enabled_refresh_skips_fresh_feeds_and_blank_key() {
    let root = temp_root("fresh");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: NOW_MS - 13 * HOUR_MS,
            polyphony_fetched_at_ms: NOW_MS,
            polyphony_folder: 4,
            events: Vec::new(),
        })
        .unwrap();
    let settings = Settings {
        event_tags: true,
        ..Settings::default()
    };
    let transport = FakeTransport::new([]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &settings,
        Some("   "),
        None,
        NOW_MS,
        false,
        4,
    );

    assert!(!result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert!(result.errors.is_empty());
    assert!(transport.requests().is_empty());
}

#[test]
fn enabled_refresh_fetches_stale_polyphony_and_skips_gridstats_without_key() {
    let root = temp_root("stale-polyphony");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: NOW_MS,
            polyphony_fetched_at_ms: NOW_MS - DAY_MS - 1,
            polyphony_folder: 4,
            events: Vec::new(),
        })
        .unwrap();
    let settings = Settings {
        event_tags: true,
        ..Settings::default()
    };
    let transport = FakeTransport::new([ok(r#"{"result":[]}"#)]);

    let result = refresh_events(
        &transport, &cache, &store, &settings, None, None, NOW_MS, false, 4,
    );

    assert!(result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert!(result.errors.is_empty());
    assert_eq!(transport.urls(), vec![format!("{CDN_BASE}/4/active.json")]);
}

#[test]
fn folder_change_refreshes_fresh_polyphony() {
    let root = temp_root("folder-change");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: NOW_MS,
            polyphony_fetched_at_ms: NOW_MS,
            polyphony_folder: 2,
            events: Vec::new(),
        })
        .unwrap();
    let settings = Settings {
        event_tags: true,
        ..Settings::default()
    };
    let transport = FakeTransport::new([ok(r#"{"result":[]}"#)]);

    let result = refresh_events(
        &transport, &cache, &store, &settings, None, None, NOW_MS, false, 4,
    );

    assert!(result.polyphony_written);
    assert_eq!(cache.load().polyphony_folder, 4);
    assert_eq!(transport.urls(), vec![format!("{CDN_BASE}/4/active.json")]);
}

#[test]
fn stale_gridstats_refresh_fetches_three_feeds_and_owner() {
    let root = temp_root("stale-gridstats");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: NOW_MS - 12 * HOUR_MS - 1,
            polyphony_fetched_at_ms: NOW_MS,
            polyphony_folder: 4,
            events: Vec::new(),
        })
        .unwrap();
    let settings = Settings {
        event_tags: true,
        ..Settings::default()
    };
    let transport = FakeTransport::new([
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"results":[]}"#),
        ok(r#"{"results":[]}"#),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &settings,
        Some("key_test"),
        Some("driver_test"),
        NOW_MS,
        false,
        4,
    );

    assert!(!result.polyphony_written);
    assert!(result.grid_stats_written);
    assert_eq!(
        transport.urls(),
        vec![
            "https://gt-gridstats.com/api/dailies/this-week",
            "https://gt-gridstats.com/api/dailies/next-week",
            "https://gt-gridstats.com/api/tt-live",
            "https://gt-gridstats.com/api/daily-live/driver_test",
            "https://gt-gridstats.com/api/tt-live/driver_test",
        ]
    );
}

#[test]
fn unavailable_cdn_preserves_cache_and_lap_tags() {
    let root = temp_root("cdn-unavailable");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let original = EventCacheFile {
        gridstats_fetched_at_ms: 100,
        polyphony_fetched_at_ms: 200,
        polyphony_folder: 2,
        events: vec![
            cached_event("champ-old", EventKind::Championship, "Old", 0, 1_000),
            cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000),
        ],
    };
    cache.save(&original).unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([response(404, "")]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        None,
        None,
        NOW_MS,
        true,
        6,
    );

    assert_eq!(result.errors, vec!["CDN: unavailable"]);
    assert!(!result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(cache.load(), original);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
    assert_eq!(transport.urls(), vec![format!("{CDN_BASE}/6/active.json")]);
}

#[test]
fn unavailable_gridstats_preserves_cache_and_tags() {
    let root = temp_root("gridstats-unavailable");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let old_gridstats = cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000);
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: 100,
            polyphony_fetched_at_ms: 200,
            polyphony_folder: 2,
            events: vec![old_gridstats.clone()],
        })
        .unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([
        ok(r#"{"result":[]}"#),
        response(404, ""),
        response(404, ""),
        response(404, ""),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        None,
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(result.errors, vec!["GridStats: unavailable"]);
    assert_eq!(cache.load().events, vec![old_gridstats]);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
}

#[test]
fn transport_errors_report_feed_messages_and_preserve_cache() {
    let root = temp_root("transport-errors");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let original = EventCacheFile {
        gridstats_fetched_at_ms: 100,
        polyphony_fetched_at_ms: 200,
        polyphony_folder: 2,
        events: vec![cached_event(
            "daily-old",
            EventKind::Daily,
            "Old daily",
            0,
            1_000,
        )],
    };
    cache.save(&original).unwrap();
    let cdn_transport = FakeTransport::new([Err("offline".to_owned())]);

    let cdn_result = refresh_events(
        &cdn_transport,
        &cache,
        &store,
        &Settings::default(),
        None,
        None,
        NOW_MS,
        true,
        6,
    );

    assert_eq!(cdn_result.errors, vec!["CDN: offline"]);
    assert!(!cdn_result.polyphony_written);
    assert_eq!(cache.load(), original);

    let gridstats_transport =
        FakeTransport::new([ok(r#"{"result":[]}"#), Err("timed out".to_owned())]);

    let gridstats_result = refresh_events(
        &gridstats_transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        Some("driver_test"),
        NOW_MS,
        true,
        6,
    );

    assert_eq!(gridstats_result.errors, vec!["GridStats: timed out"]);
    assert!(gridstats_result.polyphony_written);
    assert!(!gridstats_result.grid_stats_written);
    let loaded = cache.load();
    assert_eq!(loaded.events, original.events);
    assert_eq!(loaded.gridstats_fetched_at_ms, 100);
}

#[test]
fn cdn_refresh_repairs_championship_tags() {
    let root = temp_root("repair-championship");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let old_window = (1_795_248_000_000, 1_795_298_399_000);
    let new_window = (1_795_273_200_000, 1_795_323_599_000);
    let old_remap = EventTag {
        id: "champ-22-1800-r4".to_owned(),
        kind: EventKind::Championship,
        label: "World Series 2026 - Exhibition 3 · R4".to_owned(),
        series: Some("Manufacturers Cup".to_owned()),
        round: Some(4),
        car_class: None,
        auto: true,
        start_ms: Some(old_window.0),
        end_ms: Some(old_window.1),
    };
    let old_relabel = EventTag {
        id: "champ-22-1801-r4".to_owned(),
        kind: EventKind::Championship,
        label: "World Series 2026 - Exhibition 3 · R4".to_owned(),
        series: Some("Manufacturers Cup".to_owned()),
        round: Some(4),
        car_class: None,
        auto: true,
        start_ms: Some(old_window.0),
        end_ms: Some(old_window.1),
    };
    let manual = EventTag {
        id: "champ-22-1800-r4".to_owned(),
        kind: EventKind::Championship,
        label: "My manual race".to_owned(),
        series: Some("Manufacturers Cup".to_owned()),
        round: Some(4),
        car_class: None,
        auto: false,
        start_ms: Some(old_window.0),
        end_ms: Some(old_window.1),
    };
    let other_round = EventTag {
        id: "champ-22-1800-r5".to_owned(),
        kind: EventKind::Championship,
        label: "Other round".to_owned(),
        series: Some("Manufacturers Cup".to_owned()),
        round: Some(5),
        car_class: None,
        auto: true,
        start_ms: Some(old_window.0),
        end_ms: Some(old_window.1),
    };
    let captured = "2026-11-21T18:00:00Z";
    save_lap_with_event(&store, "remap", captured, Some(old_remap));
    save_lap_with_event(&store, "relabel", captured, Some(old_relabel));
    save_lap_with_event(&store, "manual", captured, Some(manual.clone()));
    save_lap_with_event(&store, "other-round", captured, Some(other_round.clone()));
    let transport = FakeTransport::new([ok(NORTH_AMERICA_R4)]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        None,
        None,
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert_eq!(result.polyphony_count, 1);
    assert!(result.errors.is_empty());
    let expected = EventTag {
        id: "champ-22-1801-r4".to_owned(),
        kind: EventKind::Championship,
        label: "Manufacturers Cup 2026 - Exhibition 3 · R4".to_owned(),
        series: Some("Manufacturers Cup".to_owned()),
        round: Some(4),
        car_class: Some("Gr.3".to_owned()),
        auto: true,
        start_ms: Some(new_window.0),
        end_ms: Some(new_window.1),
    };
    assert_eq!(store.load("remap").unwrap().event, Some(expected.clone()));
    assert_eq!(store.load("relabel").unwrap().event, Some(expected));
    assert_eq!(store.load("manual").unwrap().event, Some(manual));
    assert_eq!(store.load("other-round").unwrap().event, Some(other_round));

    assert!(!repair_championship_tags(&store, &cache.events()));

    let direct_root = temp_root("repair-championship-direct");
    let direct_store = LapStore::new(direct_root.join("laps"));
    let direct_tag = EventTag {
        id: "champ-22-1800-r4".to_owned(),
        kind: EventKind::Championship,
        label: "World Series 2026 - Exhibition 3 · R4".to_owned(),
        series: Some("Manufacturers Cup".to_owned()),
        round: Some(4),
        car_class: None,
        auto: true,
        start_ms: Some(old_window.0),
        end_ms: Some(old_window.1),
    };
    save_lap_with_event(&direct_store, "direct", captured, Some(direct_tag));
    let cached = cache.events();
    assert!(repair_championship_tags(&direct_store, &cached));
    assert!(!repair_championship_tags(&direct_store, &cached));
}

#[test]
fn gridstats_refresh_repairs_daily_tags() {
    let root = temp_root("repair-daily");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let legacy_start = 1_794_787_200_000;
    let legacy_end = 1_795_391_999_000;
    let corrected_start = 1_794_812_400_000;
    let corrected_end = 1_795_417_199_000;
    let legacy_auto = EventTag {
        id: "daily-Daily Race C-2026-11-16 00:00:00".to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race C · W47".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: true,
        start_ms: Some(legacy_start),
        end_ms: Some(legacy_end),
    };
    let outside_auto = EventTag {
        id: "daily-Daily Race C-2026-11-23 00:00:00".to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race C · W48".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: true,
        start_ms: Some(1_795_392_000_000),
        end_ms: Some(1_795_996_799_000),
    };
    let outside_manual = EventTag {
        id: "daily-Daily Race A-2026-11-16 00:00:00".to_owned(),
        kind: EventKind::Daily,
        label: "My daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(legacy_start),
        end_ms: Some(legacy_end),
    };
    let current_manual = EventTag {
        id: "daily-Daily Race B-2026-11-16 00:00:00".to_owned(),
        kind: EventKind::Daily,
        label: "Current daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(corrected_start),
        end_ms: Some(corrected_end),
    };
    save_lap_with_event(
        &store,
        "legacy-auto",
        "2026-11-17T07:35:27Z",
        Some(legacy_auto),
    );
    save_lap_with_event(
        &store,
        "outside-auto",
        "2026-11-23T01:00:00Z",
        Some(outside_auto),
    );
    save_lap_with_event(
        &store,
        "outside-manual",
        "2026-11-16T01:00:00Z",
        Some(outside_manual),
    );
    save_lap_with_event(
        &store,
        "current-manual",
        "2026-11-17T07:35:27Z",
        Some(current_manual.clone()),
    );
    let transport = FakeTransport::new([
        ok(r#"{"result":[]}"#),
        ok(THIS_WEEK_DAILY_C),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        None,
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert!(result.grid_stats_written);
    assert_eq!(result.grid_stats_count, 1);
    assert!(result.errors.is_empty());
    let repaired_auto = store.load("legacy-auto").unwrap().event.unwrap();
    assert!(repaired_auto.auto);
    assert_eq!(repaired_auto.start_ms, Some(corrected_start));
    assert_eq!(repaired_auto.end_ms, Some(corrected_end));
    assert_eq!(store.load("outside-auto").unwrap().event, None);
    let repaired_manual = store.load("outside-manual").unwrap().event.unwrap();
    assert!(!repaired_manual.auto);
    assert_eq!(repaired_manual.label, "My daily");
    assert_eq!(repaired_manual.start_ms, Some(corrected_start));
    assert_eq!(repaired_manual.end_ms, Some(corrected_end));
    assert_eq!(
        store.load("current-manual").unwrap().event,
        Some(current_manual)
    );

    let direct_root = temp_root("repair-daily-direct");
    let direct_store = LapStore::new(direct_root.join("laps"));
    let direct_tag = EventTag {
        id: "daily-Daily Race C-2026-11-16 00:00:00".to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race C · W47".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: true,
        start_ms: Some(legacy_start),
        end_ms: Some(legacy_end),
    };
    save_lap_with_event(
        &direct_store,
        "direct",
        "2026-11-17T07:35:27Z",
        Some(direct_tag),
    );
    assert!(repair_daily_tags(
        &direct_store,
        &direct_store.summaries(None)
    ));
    assert!(!repair_daily_tags(
        &direct_store,
        &direct_store.summaries(None)
    ));
}

#[test]
fn auto_tag_returns_none_when_disabled_empty_or_ambiguous() {
    let catalog = Catalog::new();
    let root = temp_root("auto-tag-none");
    let store = LapStore::new(root.join("laps"));
    let mut record = LapRecord::new("2026-11-17T12:00:00Z", 90_000);
    record.car_code = 24;
    record.car_name = "Nissan 180SX Type X '96".to_owned();
    record.track_label = "Suzuka Circuit".to_owned();
    record.tyre = Some(TyreCompound::RacingSoft);
    record.lap_count = 1;
    store.save("lap-1", &record).unwrap();
    let cache = EventCacheStore::new(&root.join("cache"));
    let event = matched_event("daily-Daily Race C-2026-11-16 00:00:00");
    cache
        .save(&EventCacheFile {
            events: vec![event.clone(), matched_event("daily-second")],
            ..EventCacheFile::default()
        })
        .unwrap();

    let disabled = auto_tag_lap(
        &store,
        "lap-1",
        24,
        "Suzuka Circuit",
        NOW_MS,
        1,
        Some(TyreCompound::RacingSoft),
        &catalog,
        &cache,
        false,
    );
    let ambiguous = auto_tag_lap(
        &store,
        "lap-1",
        24,
        "Suzuka Circuit",
        NOW_MS,
        1,
        Some(TyreCompound::RacingSoft),
        &catalog,
        &cache,
        true,
    );

    assert_eq!(disabled, None);
    assert_eq!(ambiguous, None);
    assert_eq!(store.load("lap-1").unwrap().event, None);

    let empty_cache = EventCacheStore::new(&root.join("empty-cache"));
    let empty = auto_tag_lap(
        &store,
        "lap-1",
        24,
        "Suzuka Circuit",
        NOW_MS,
        1,
        Some(TyreCompound::RacingSoft),
        &catalog,
        &empty_cache,
        true,
    );
    assert_eq!(empty, None);
    assert_eq!(store.load("lap-1").unwrap().event, None);
    assert_eq!(event.id, "daily-Daily Race C-2026-11-16 00:00:00");
}

#[test]
fn auto_tag_saves_unique_strong_match() {
    let catalog = Catalog::new();
    let root = temp_root("auto-tag-match");
    let store = LapStore::new(root.join("laps"));
    let mut record = LapRecord::new("2026-11-17T12:00:00Z", 90_000);
    record.car_code = 24;
    record.car_name = "Nissan 180SX Type X '96".to_owned();
    record.track_label = "Suzuka Circuit".to_owned();
    record.tyre = Some(TyreCompound::RacingSoft);
    record.lap_count = 1;
    store.save("lap-1", &record).unwrap();
    let cache = EventCacheStore::new(&root.join("cache"));
    let event = matched_event("daily-Daily Race C-2026-11-16 00:00:00");
    cache
        .save(&EventCacheFile {
            events: vec![event.clone()],
            ..EventCacheFile::default()
        })
        .unwrap();

    let tag = auto_tag_lap(
        &store,
        "lap-1",
        24,
        "Suzuka Circuit",
        NOW_MS,
        1,
        Some(TyreCompound::RacingSoft),
        &catalog,
        &cache,
        true,
    )
    .unwrap();

    assert_eq!(tag.id, event.id);
    assert_eq!(tag.kind, EventKind::Daily);
    assert_eq!(tag.label, event.label);
    assert!(tag.auto);
    assert_eq!(tag.start_ms, Some(event.start_ms));
    assert_eq!(tag.end_ms, Some(event.end_ms));
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
}

#[test]
fn suggestions_merge_library_tags_and_rank_active_windows_first() {
    let catalog = Catalog::new();
    let root = temp_root("suggestions");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let created_at_ms = NOW_MS;
    let cached = CachedEvent {
        track_name: Some("Suzuka Circuit".to_owned()),
        car_class: Some("Gr.N".to_owned()),
        cars: vec!["Nissan 180SX Type X '96".to_owned()],
        start_ms: created_at_ms + 2 * HOUR_MS,
        end_ms: created_at_ms + 4 * HOUR_MS,
        ..matched_event("daily-cached")
    };
    cache
        .save(&EventCacheFile {
            events: vec![cached.clone()],
            ..EventCacheFile::default()
        })
        .unwrap();
    let manual = EventTag {
        id: "manual-old".to_owned(),
        kind: EventKind::Championship,
        label: "Suzuka Spring Cup".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(created_at_ms - HOUR_MS),
        end_ms: Some(created_at_ms + HOUR_MS),
    };
    save_lap_with_event(
        &store,
        "history-1",
        "2026-11-17T11:30:00Z",
        Some(manual.clone()),
    );
    save_lap_with_event(
        &store,
        "history-duplicate",
        "2026-11-17T11:15:00Z",
        Some(manual.clone()),
    );
    let duplicate_cached = EventTag {
        id: cached.id.clone(),
        kind: cached.kind,
        label: cached.label.clone(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(cached.start_ms),
        end_ms: Some(cached.end_ms),
    };
    save_lap_with_event(
        &store,
        "history-cached",
        "2026-11-17T11:45:00Z",
        Some(duplicate_cached),
    );
    let windowless = EventTag {
        id: "manual-windowless".to_owned(),
        kind: EventKind::Championship,
        label: "No window".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: None,
        end_ms: None,
    };
    save_lap_with_event(
        &store,
        "history-windowless",
        "2026-11-17T12:30:00Z",
        Some(windowless),
    );

    let suggestions = event_suggestions(
        &store,
        24,
        "Suzuka Circuit",
        created_at_ms,
        1,
        None,
        &catalog,
        &cache,
    );

    assert_eq!(suggestions.len(), 2);
    assert_eq!(suggestions[0].event.id, "manual-old");
    assert_eq!(suggestions[0].event.source, "library");
    assert_eq!(suggestions[0].event.fetched_at_ms, 0);
    assert_eq!(suggestions[0].event.start_ms, manual.start_ms.unwrap());
    assert_eq!(suggestions[0].event.end_ms, manual.end_ms.unwrap());
    assert_eq!(suggestions[0].event.label, manual.label);
    assert_eq!(suggestions[1].event.id, "daily-cached");
}

#[test]
fn malformed_cdn_body_preserves_cache_and_lap_tags() {
    let root = temp_root("malformed-cdn");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let original = EventCacheFile {
        gridstats_fetched_at_ms: 100,
        polyphony_fetched_at_ms: 200,
        polyphony_folder: 6,
        events: vec![
            cached_event("champ-old", EventKind::Championship, "Old", 0, 1_000),
            cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000),
        ],
    };
    cache.save(&original).unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([ok("{broken")]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        None,
        None,
        NOW_MS,
        true,
        6,
    );

    assert_eq!(result.errors, vec!["CDN: unavailable"]);
    assert!(!result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(cache.load(), original);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
    assert_eq!(transport.urls(), vec![format!("{CDN_BASE}/6/active.json")]);
}

#[test]
fn malformed_gridstats_body_preserves_cache_and_tags() {
    let root = temp_root("malformed-gridstats");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let old_gridstats = cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000);
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: 100,
            polyphony_fetched_at_ms: 200,
            polyphony_folder: 6,
            events: vec![old_gridstats.clone()],
        })
        .unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([
        ok(r#"{"result":[]}"#),
        ok("{broken"),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        None,
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(result.errors, vec!["GridStats: unavailable"]);
    assert_eq!(cache.load().events, vec![old_gridstats]);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
}

#[test]
fn cdn_object_without_result_preserves_cache_and_lap_tags() {
    let root = temp_root("cdn-missing-result");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let original = EventCacheFile {
        gridstats_fetched_at_ms: 100,
        polyphony_fetched_at_ms: 200,
        polyphony_folder: 6,
        events: vec![
            cached_event("champ-old", EventKind::Championship, "Old", 0, 1_000),
            cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000),
        ],
    };
    cache.save(&original).unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([ok(r#"{"error":"maintenance"}"#)]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        None,
        None,
        NOW_MS,
        true,
        6,
    );

    assert_eq!(result.errors, vec!["CDN: unavailable"]);
    assert!(!result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(cache.load(), original);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
}

#[test]
fn gridstats_object_without_data_preserves_cache_and_tags() {
    let root = temp_root("gridstats-missing-data");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let old_gridstats = cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000);
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: 100,
            polyphony_fetched_at_ms: 200,
            polyphony_folder: 6,
            events: vec![old_gridstats.clone()],
        })
        .unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([
        ok(r#"{"result":[]}"#),
        ok(r#"{"error":"maintenance"}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        None,
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(result.errors, vec!["GridStats: unavailable"]);
    assert_eq!(cache.load().events, vec![old_gridstats]);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
}

#[test]
fn gridstats_owner_object_without_results_preserves_cache_and_tags() {
    let root = temp_root("gridstats-owner-missing-results");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let old_gridstats = cached_event("daily-old", EventKind::Daily, "Old daily", 0, 1_000);
    cache
        .save(&EventCacheFile {
            gridstats_fetched_at_ms: 100,
            polyphony_fetched_at_ms: 200,
            polyphony_folder: 6,
            events: vec![old_gridstats.clone()],
        })
        .unwrap();
    let tag = EventTag {
        id: "daily-old".to_owned(),
        kind: EventKind::Daily,
        label: "Old daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(0),
        end_ms: Some(1_000),
    };
    save_lap_with_event(&store, "lap-1", "2026-11-17T12:00:00Z", Some(tag.clone()));
    let transport = FakeTransport::new([
        ok(r#"{"result":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"data":[]}"#),
        ok(r#"{"error":"maintenance"}"#),
        ok(r#"{"results":[]}"#),
    ]);

    let result = refresh_events(
        &transport,
        &cache,
        &store,
        &Settings::default(),
        Some("key_test"),
        Some("driver_test"),
        NOW_MS,
        true,
        6,
    );

    assert!(result.polyphony_written);
    assert!(!result.grid_stats_written);
    assert_eq!(result.errors, vec!["GridStats: unavailable"]);
    assert_eq!(cache.load().events, vec![old_gridstats]);
    assert_eq!(store.load("lap-1").unwrap().event, Some(tag));
}

#[test]
fn auto_tag_preserves_existing_lap_event() {
    let catalog = Catalog::new();
    let root = temp_root("auto-tag-preserve");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let event = matched_event("daily-Daily Race C-2026-11-16 00:00:00");
    cache
        .save(&EventCacheFile {
            events: vec![event],
            ..EventCacheFile::default()
        })
        .unwrap();
    let manual = EventTag {
        id: "manual-existing".to_owned(),
        kind: EventKind::Championship,
        label: "My manual event".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: None,
        end_ms: None,
    };
    save_lap_with_event(
        &store,
        "lap-1",
        "2026-11-17T12:00:00Z",
        Some(manual.clone()),
    );

    let tag = auto_tag_lap(
        &store,
        "lap-1",
        24,
        "Suzuka Circuit",
        NOW_MS,
        1,
        Some(TyreCompound::RacingSoft),
        &catalog,
        &cache,
        true,
    );

    assert_eq!(tag, None);
    assert_eq!(store.load("lap-1").unwrap().event, Some(manual));
}

#[test]
fn suggestions_keep_active_library_tag_before_five_event_truncation() {
    let catalog = Catalog::new();
    let root = temp_root("suggestions-truncation");
    let store = LapStore::new(root.join("laps"));
    let cache = EventCacheStore::new(&root.join("cache"));
    let mut cached_events = Vec::new();
    for index in 0..6 {
        let start_ms = NOW_MS + (index + 1) * HOUR_MS;
        cached_events.push(CachedEvent {
            track_name: Some("Suzuka Circuit".to_owned()),
            car_class: Some("Gr.N".to_owned()),
            cars: vec!["Nissan 180SX Type X '96".to_owned()],
            start_ms,
            end_ms: start_ms + HOUR_MS,
            ..matched_event(&format!("cached-{index}"))
        });
    }
    cache
        .save(&EventCacheFile {
            events: cached_events,
            ..EventCacheFile::default()
        })
        .unwrap();
    let manual = EventTag {
        id: "manual-first".to_owned(),
        kind: EventKind::Championship,
        label: "Suzuka Spring Cup".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: Some(NOW_MS - HOUR_MS),
        end_ms: Some(NOW_MS + HOUR_MS),
    };
    save_lap_with_event(
        &store,
        "history-1",
        "2026-11-17T11:30:00Z",
        Some(manual.clone()),
    );

    let suggestions = event_suggestions(
        &store,
        24,
        "Suzuka Circuit",
        NOW_MS,
        1,
        None,
        &catalog,
        &cache,
    );

    assert_eq!(suggestions.len(), 5);
    assert_eq!(suggestions[0].event.id, "manual-first");
    assert_eq!(suggestions[0].event.source, "library");
    assert_eq!(suggestions[0].event.start_ms, manual.start_ms.unwrap());
    assert_eq!(suggestions[0].event.end_ms, manual.end_ms.unwrap());
    assert!(
        suggestions[1..]
            .iter()
            .all(|suggestion| suggestion.event.id != "manual-first")
    );
}

fn matched_event(id: &str) -> CachedEvent {
    CachedEvent {
        id: id.to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race C · W47".to_owned(),
        series: None,
        round: None,
        car_class: Some("Gr.N".to_owned()),
        track_name: Some("Suzuka Circuit".to_owned()),
        owner_car_name: None,
        start_ms: 1_794_812_400_000,
        end_ms: 1_795_417_199_000,
        source: "gridstats".to_owned(),
        fetched_at_ms: 0,
        laps: None,
        tyre_family: Some("Racing".to_owned()),
        tyre_compounds: vec!["Soft".to_owned()],
        cars: vec!["Nissan 180SX Type X '96".to_owned()],
    }
}
