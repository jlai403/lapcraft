use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_domain::Sample;
use lapcraft_formats::{LapOrigin, LapRecord, PublishedRef, encode_telemetry};
use lapcraft_storage::{
    LapStore, PublishedAction, PublishedDenial, PublishedError, PublishedOwnLap, PublishedState,
    PublishedStatus,
};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-published-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn save_lap(store: &LapStore, id: &str) {
    store
        .save(id, &LapRecord::new("2026-11-22T10:00:00Z", 90_000))
        .unwrap();
}

fn retire_server_id(store: &LapStore, server_id: &str) {
    let holder = "retire-holder";
    if !store.has_lap(holder) {
        save_lap(store, holder);
    }
    store
        .record_published(holder, "acct-a", server_id, None)
        .unwrap();
    store
        .complete_unpublish(holder, "acct-a", server_id)
        .unwrap();
}

fn save_with_ref(
    store: &LapStore,
    id: &str,
    server_id: &str,
    account_id: Option<&str>,
    published_at: Option<&str>,
    origin: LapOrigin,
) {
    store
        .save(
            id,
            &LapRecord {
                origin,
                published: Some(PublishedRef {
                    id: server_id.to_owned(),
                    published_at: published_at.map(str::to_owned),
                    account_id: account_id.map(str::to_owned),
                }),
                ..LapRecord::new("2026-11-22T10:00:00Z", 90_000)
            },
        )
        .unwrap();
}

fn telemetry() -> Vec<u8> {
    encode_telemetry(&[Sample::test_sample(0, 1, 0)])
}

fn fetched_record(server_id: &str) -> LapRecord {
    LapRecord {
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        lap_time_ms: 95_842,
        track_id: "suzuka".to_owned(),
        track_label: "Suzuka Circuit".to_owned(),
        car_code: 3529,
        car_name: "Dallara SF23".to_owned(),
        driver_psn_id: Some("other_driver".to_owned()),
        published: Some(PublishedRef {
            id: server_id.to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: None,
        }),
        ..LapRecord::new("2026-12-11T20:00:00Z", 95_842)
    }
}

const ACTIONS: [PublishedAction; 4] = [
    PublishedAction::Publish,
    PublishedAction::Unpublish,
    PublishedAction::UploadReplay,
    PublishedAction::FetchReplay,
];

fn assert_capabilities(state: PublishedState, expected: [Option<PublishedDenial>; 4]) {
    for (action, denial) in ACTIONS.into_iter().zip(expected) {
        assert_eq!(state.denial(action), denial, "denial for {action:?}");
        assert_eq!(state.can(action), denial.is_none(), "can for {action:?}");
    }
}

fn assert_denied<T: std::fmt::Debug>(result: Result<T, PublishedError>, denial: PublishedDenial) {
    match result {
        Err(error) => {
            assert_eq!(error.denial(), Some(denial));
            assert!(matches!(error, PublishedError::Denied(_)));
        }
        Ok(value) => panic!("expected denial {denial:?} but got {value:?}"),
    }
}

fn summary_for(store: &LapStore, id: &str, account_id: Option<&str>) -> PublishedState {
    store
        .summaries(account_id)
        .into_iter()
        .find(|summary| summary.lap_id == id)
        .unwrap()
        .published_state
}

#[test]
fn summaries_report_account_scoped_published_states() {
    let root = temp_root("summary-states");
    let store = LapStore::new(&root);
    save_lap(&store, "captured");
    store
        .record_published(
            "captured",
            "acct-a",
            "server-captured",
            Some("2026-12-12T00:00:00Z"),
        )
        .unwrap();
    save_with_ref(
        &store,
        "legacy",
        "server-legacy",
        None,
        Some("2026-12-12T00:00:00Z"),
        LapOrigin::Captured,
    );
    store
        .fetch_lap("fetched", &fetched_record("server-fetched"), &telemetry())
        .unwrap();

    let here = summary_for(&store, "captured", Some("acct-a"));
    assert_eq!(here.status(), PublishedStatus::PublishedHere);
    assert!(here.has_published_ref());
    assert!(here.is_published_here());
    assert!(!here.is_published_elsewhere());

    let other = summary_for(&store, "captured", Some("acct-b"));
    assert_eq!(other.status(), PublishedStatus::PublishedElsewhere);
    assert!(other.has_published_ref());
    assert!(!other.is_published_here());
    assert!(other.is_published_elsewhere());

    let legacy = summary_for(&store, "legacy", Some("acct-a"));
    assert_eq!(legacy.status(), PublishedStatus::PublishedElsewhere);
    assert!(legacy.has_published_ref());
    assert!(legacy.is_published_elsewhere());

    let signed_out = summary_for(&store, "captured", None);
    assert_eq!(signed_out.status(), PublishedStatus::PublishedSignedOut);
    assert!(signed_out.has_published_ref());
    assert!(!signed_out.is_published_here());
    assert!(!signed_out.is_published_elsewhere());

    let fetched = summary_for(&store, "fetched", Some("acct-a"));
    assert_eq!(fetched.status(), PublishedStatus::NotPublished);
    assert!(fetched.has_published_ref());
    assert!(!fetched.is_published_here());
    assert!(!fetched.is_published_elsewhere());
}

#[test]
fn persisted_account_id_and_legacy_refs_drive_published_state() {
    let root = temp_root("persisted-account");
    let store = LapStore::new(&root);
    save_with_ref(
        &store,
        "owned",
        "server-owned",
        Some("account-1"),
        Some("2026-11-22T11:00:00Z"),
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "legacy",
        "server-legacy",
        None,
        Some("2026-11-22T11:00:00Z"),
        LapOrigin::Captured,
    );

    assert_eq!(
        store
            .published_state("owned", Some("account-1"))
            .unwrap()
            .status(),
        PublishedStatus::PublishedHere
    );
    assert_eq!(
        store
            .published_state("owned", Some("account-2"))
            .unwrap()
            .status(),
        PublishedStatus::PublishedElsewhere
    );
    assert_eq!(
        store
            .published_state("legacy", Some("account-1"))
            .unwrap()
            .status(),
        PublishedStatus::PublishedElsewhere
    );
    assert_eq!(
        store.published_state("owned", None).unwrap().status(),
        PublishedStatus::PublishedSignedOut
    );
}

#[test]
fn capabilities_follow_account_published_and_fetched_state() {
    let root = temp_root("capabilities");
    let store = LapStore::new(&root);
    save_lap(&store, "captured");
    store
        .record_published("captured", "acct-a", "server-captured", None)
        .unwrap();
    save_lap(&store, "unpublished");
    save_with_ref(
        &store,
        "legacy",
        "server-legacy",
        None,
        None,
        LapOrigin::Captured,
    );
    store
        .fetch_lap("fetched", &fetched_record("server-fetched"), &telemetry())
        .unwrap();

    let own = store.published_state("captured", Some("acct-a")).unwrap();
    assert_eq!(own.status(), PublishedStatus::PublishedHere);
    assert_capabilities(
        own,
        [Some(PublishedDenial::AlreadyPublished), None, None, None],
    );

    let other = store.published_state("captured", Some("acct-b")).unwrap();
    assert_eq!(other.status(), PublishedStatus::PublishedElsewhere);
    assert_capabilities(
        other,
        [
            Some(PublishedDenial::PublishedByAnotherAccount),
            Some(PublishedDenial::PublishedByAnotherAccount),
            Some(PublishedDenial::PublishedByAnotherAccount),
            Some(PublishedDenial::PublishedByAnotherAccount),
        ],
    );

    let legacy = store.published_state("legacy", Some("acct-a")).unwrap();
    assert_eq!(legacy.status(), PublishedStatus::PublishedElsewhere);
    assert_capabilities(
        legacy,
        [
            Some(PublishedDenial::PublishedByAnotherAccount),
            Some(PublishedDenial::PublishedByAnotherAccount),
            Some(PublishedDenial::PublishedByAnotherAccount),
            Some(PublishedDenial::PublishedByAnotherAccount),
        ],
    );

    let signed_out_ref = store.published_state("captured", None).unwrap();
    assert_eq!(signed_out_ref.status(), PublishedStatus::PublishedSignedOut);
    assert_capabilities(
        signed_out_ref,
        [
            Some(PublishedDenial::SignedOut),
            Some(PublishedDenial::SignedOut),
            Some(PublishedDenial::SignedOut),
            Some(PublishedDenial::SignedOut),
        ],
    );

    let unpublished = store
        .published_state("unpublished", Some("acct-a"))
        .unwrap();
    assert_eq!(unpublished.status(), PublishedStatus::NotPublished);
    assert!(!unpublished.has_published_ref());
    assert_capabilities(
        unpublished,
        [
            None,
            Some(PublishedDenial::NotPublished),
            Some(PublishedDenial::NotPublished),
            Some(PublishedDenial::NotPublished),
        ],
    );

    let unpublished_signed_out = store.published_state("unpublished", None).unwrap();
    assert_capabilities(
        unpublished_signed_out,
        [
            Some(PublishedDenial::SignedOut),
            Some(PublishedDenial::SignedOut),
            Some(PublishedDenial::SignedOut),
            Some(PublishedDenial::SignedOut),
        ],
    );

    let fetched = store.published_state("fetched", Some("acct-a")).unwrap();
    assert_eq!(fetched.status(), PublishedStatus::NotPublished);
    assert!(fetched.has_published_ref());
    assert_capabilities(
        fetched,
        [
            Some(PublishedDenial::FetchedReadOnly),
            Some(PublishedDenial::FetchedReadOnly),
            Some(PublishedDenial::FetchedReadOnly),
            None,
        ],
    );

    let fetched_signed_out = store.published_state("fetched", None).unwrap();
    assert_capabilities(
        fetched_signed_out,
        [
            Some(PublishedDenial::FetchedReadOnly),
            Some(PublishedDenial::FetchedReadOnly),
            Some(PublishedDenial::FetchedReadOnly),
            Some(PublishedDenial::SignedOut),
        ],
    );

    let default = PublishedState::default();
    assert_eq!(default.status(), PublishedStatus::NotPublished);
    assert!(!default.has_published_ref());
    for action in ACTIONS {
        assert!(!default.can(action));
    }
    assert_eq!(
        default.denial(PublishedAction::Publish),
        Some(PublishedDenial::SignedOut)
    );
}

#[test]
fn fetch_lap_writes_fetched_lap_and_rejects_retired_ids() {
    let root = temp_root("fetch-lap");
    let store = LapStore::new(&root);
    let record = fetched_record("server-fetched");

    assert!(store.fetch_lap("fetched", &record, &telemetry()).unwrap());
    let loaded = store.load("fetched").unwrap();
    assert_eq!(loaded.origin, LapOrigin::Fetched);
    assert_eq!(loaded.schema_version, 4);
    assert_eq!(loaded.published, record.published);
    assert_eq!(store.read_samples("fetched").unwrap().len(), 1);
    assert!(!store.fetch_lap("fetched", &record, &telemetry()).unwrap());

    retire_server_id(&store, "retired-id");
    assert_denied(
        store.fetch_lap("retired-id", &record, &telemetry()),
        PublishedDenial::PublishedIdRetired,
    );
    assert!(!store.has_lap("retired-id"));

    retire_server_id(&store, "retired-ref");
    assert_denied(
        store.fetch_lap(
            "fetched-retired-ref",
            &fetched_record("retired-ref"),
            &telemetry(),
        ),
        PublishedDenial::PublishedIdRetired,
    );
    assert!(!store.has_lap("fetched-retired-ref"));

    assert!(matches!(
        store.fetch_lap("bad-telemetry", &record, b"not telemetry"),
        Err(PublishedError::Lap(_))
    ));
    assert!(!store.has_lap("bad-telemetry"));
}

#[test]
fn restore_own_lap_writes_captured_lap_and_is_idempotent() {
    let root = temp_root("restore-own");
    let store = LapStore::new(&root);
    let record = fetched_record("server-1");

    assert!(
        store
            .restore_own_lap("server-1", &record, &telemetry(), "acct-a")
            .unwrap()
    );
    let loaded = store.load("server-1").unwrap();
    assert_eq!(loaded.origin, LapOrigin::Captured);
    assert_eq!(loaded.schema_version, 4);
    assert_eq!(
        loaded.published,
        Some(PublishedRef {
            id: "server-1".to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        })
    );
    assert_eq!(store.read_samples("server-1").unwrap().len(), 1);
    assert_eq!(
        store.find_own_local("server-1", "acct-a").as_deref(),
        Some("server-1")
    );
    assert_eq!(store.find_own_local("server-1", "acct-b"), None);

    save_lap(&store, "local-other-id");
    store
        .record_published("local-other-id", "acct-a", "server-2", None)
        .unwrap();
    assert_eq!(
        store.find_own_local("server-2", "acct-a").as_deref(),
        Some("local-other-id")
    );
    assert_eq!(store.find_own_local("server-2", "acct-b"), None);

    let replacement = encode_telemetry(&[
        Sample::test_sample(0, 2, 0),
        Sample::test_sample(1_000_000_000, 3, 0),
    ]);
    assert!(
        !store
            .restore_own_lap("server-1", &record, &replacement, "acct-a")
            .unwrap()
    );
    assert_eq!(store.read_samples("server-1").unwrap().len(), 1);

    assert_denied(
        store.restore_own_lap("server-3", &fetched_record("server-3"), &telemetry(), ""),
        PublishedDenial::SignedOut,
    );
    assert_denied(
        store.restore_own_lap(
            "../bad",
            &fetched_record("server-x"),
            &telemetry(),
            "acct-a",
        ),
        PublishedDenial::InvalidPublishedId,
    );
    retire_server_id(&store, "server-retired");
    assert_denied(
        store.restore_own_lap(
            "server-retired",
            &fetched_record("server-retired"),
            &telemetry(),
            "acct-a",
        ),
        PublishedDenial::PublishedIdRetired,
    );
    assert!(!store.has_lap("server-retired"));
}

#[test]
fn own_local_by_server_id_maps_only_own_captured_laps() {
    let root = temp_root("own-local-map");
    let store = LapStore::new(&root);
    save_with_ref(
        &store,
        "own-a",
        "server-a",
        Some("acct-a"),
        None,
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "own-b",
        "server-b",
        Some("acct-b"),
        None,
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "legacy",
        "server-legacy",
        None,
        None,
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "fetched",
        "server-fetched",
        Some("acct-a"),
        None,
        LapOrigin::Fetched,
    );
    save_lap(&store, "unpublished");

    let map = store.own_local_by_server_id("acct-a");
    assert_eq!(map.len(), 1);
    assert_eq!(map.get("server-a").map(String::as_str), Some("own-a"));
    assert!(!map.contains_key("server-b"));
    assert!(!map.contains_key("server-legacy"));
    assert!(!map.contains_key("server-fetched"));
    assert!(store.own_local_by_server_id("").is_empty());
}

#[test]
fn record_published_sets_account_and_rejects_stale_results() {
    let root = temp_root("record-published");
    let store = LapStore::new(&root);
    save_lap(&store, "lap-1");

    let published = store
        .record_published("lap-1", "acct-a", "server-1", Some("2026-12-12T00:00:00Z"))
        .unwrap();
    assert_eq!(published.schema_version, 4);
    assert_eq!(
        published.published,
        Some(PublishedRef {
            id: "server-1".to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        })
    );
    assert_eq!(store.load("lap-1").unwrap().published, published.published);

    let repeated = store
        .record_published("lap-1", "acct-a", "server-1", Some("2026-12-12T00:00:00Z"))
        .unwrap();
    assert_eq!(repeated.published, published.published);

    assert_denied(
        store.record_published("lap-1", "acct-b", "server-2", None),
        PublishedDenial::PublishedByAnotherAccount,
    );
    assert_eq!(store.load("lap-1").unwrap().published, published.published);

    assert_denied(
        store.record_published("lap-1", "acct-a", "server-other", None),
        PublishedDenial::AlreadyPublished,
    );
    assert_eq!(store.load("lap-1").unwrap().published, published.published);

    save_with_ref(
        &store,
        "legacy",
        "server-legacy",
        None,
        None,
        LapOrigin::Captured,
    );
    assert_denied(
        store.record_published("legacy", "acct-a", "server-legacy", None),
        PublishedDenial::PublishedByAnotherAccount,
    );
    assert_eq!(
        store
            .load("legacy")
            .unwrap()
            .published
            .as_ref()
            .unwrap()
            .account_id,
        None
    );

    retire_server_id(&store, "server-retired");
    save_lap(&store, "lap-3");
    assert_denied(
        store.record_published("lap-3", "acct-a", "server-retired", None),
        PublishedDenial::PublishedIdRetired,
    );
    assert_eq!(store.load("lap-3").unwrap().published, None);

    assert_denied(
        store.record_published("missing", "acct-a", "server-4", None),
        PublishedDenial::MissingLap,
    );
    save_with_ref(
        &store,
        "fetched",
        "server-fetched",
        None,
        None,
        LapOrigin::Fetched,
    );
    assert_denied(
        store.record_published("fetched", "acct-a", "server-5", None),
        PublishedDenial::FetchedReadOnly,
    );
}

#[test]
fn record_published_same_ref_upgrades_v3_record_to_v4() {
    let root = temp_root("record-published-v3");
    let dir = root.join("laps/lap-v3");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("lap.json"),
        r#"{
            "schemaVersion": 3,
            "capturedAt": "2026-11-22T10:00:00Z",
            "lapTimeMs": 90000,
            "published": {
                "id": "server-1",
                "publishedAt": "2026-11-22T11:00:00Z",
                "accountId": "acct-a"
            }
        }"#,
    )
    .unwrap();
    let store = LapStore::new(&root);
    assert_eq!(store.load("lap-v3").unwrap().schema_version, 3);

    let recorded = store
        .record_published("lap-v3", "acct-a", "server-1", Some("2026-11-22T11:00:00Z"))
        .unwrap();
    assert_eq!(recorded.schema_version, 4);
    assert_eq!(store.load("lap-v3").unwrap().schema_version, 4);
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("lap.json")).unwrap()).unwrap();
    assert_eq!(raw["schemaVersion"], 4);
}

#[test]
fn complete_unpublish_clears_ref_retires_id_and_revalidates() {
    let root = temp_root("complete-unpublish");
    let store = LapStore::new(&root);
    save_lap(&store, "lap-1");
    let published = store
        .record_published("lap-1", "acct-a", "server-1", Some("2026-12-12T00:00:00Z"))
        .unwrap();

    assert_denied(
        store.complete_unpublish("lap-1", "acct-b", "server-1"),
        PublishedDenial::PublishedByAnotherAccount,
    );
    assert_denied(
        store.complete_unpublish("lap-1", "acct-a", "server-other"),
        PublishedDenial::NotPublished,
    );
    assert_eq!(store.load("lap-1").unwrap().published, published.published);
    assert!(!store.is_published_id_retired("server-1"));

    save_lap(&store, "lap-2");
    assert_denied(
        store.complete_unpublish("lap-2", "acct-a", "server-1"),
        PublishedDenial::NotPublished,
    );
    assert_eq!(store.load("lap-2").unwrap().published, None);

    assert_denied(
        store.complete_unpublish("missing", "acct-a", "server-1"),
        PublishedDenial::MissingLap,
    );

    save_with_ref(
        &store,
        "fetched",
        "server-fetched",
        Some("acct-a"),
        None,
        LapOrigin::Fetched,
    );
    assert_denied(
        store.complete_unpublish("fetched", "acct-a", "server-fetched"),
        PublishedDenial::FetchedReadOnly,
    );

    let cleared = store
        .complete_unpublish("lap-1", "acct-a", "server-1")
        .unwrap();
    assert_eq!(cleared.published, None);
    assert_eq!(cleared.schema_version, 4);
    assert_eq!(store.load("lap-1").unwrap().published, None);
    assert!(store.is_published_id_retired("server-1"));
    assert_eq!(store.retired_published_ids(), vec!["server-1".to_owned()]);

    let reopened = LapStore::new(&root);
    assert_eq!(reopened.load("lap-1").unwrap().published, None);
    assert!(reopened.is_published_id_retired("server-1"));
}

#[test]
fn reconcile_own_laps_binds_only_listed_refs() {
    let root = temp_root("reconcile");
    let store = LapStore::new(&root);
    save_with_ref(
        &store,
        "legacy-listed",
        "server-listed",
        None,
        Some("2026-12-10T00:00:00Z"),
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "own-listed",
        "server-own",
        Some("acct-a"),
        Some("2026-12-10T00:00:00Z"),
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "other-listed",
        "server-other",
        Some("acct-b"),
        Some("2026-12-10T00:00:00Z"),
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "legacy-missing",
        "server-missing",
        None,
        Some("2026-12-10T00:00:00Z"),
        LapOrigin::Captured,
    );
    save_with_ref(
        &store,
        "fetched-listed",
        "server-fetched",
        None,
        Some("2026-12-10T00:00:00Z"),
        LapOrigin::Fetched,
    );
    save_lap(&store, "unpublished");

    let own_laps = vec![
        PublishedOwnLap {
            id: "server-listed".to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        },
        PublishedOwnLap {
            id: "server-own".to_owned(),
            published_at: Some("2026-12-13T00:00:00Z".to_owned()),
        },
        PublishedOwnLap {
            id: "server-other".to_owned(),
            published_at: Some("2026-12-14T00:00:00Z".to_owned()),
        },
        PublishedOwnLap {
            id: "server-fetched".to_owned(),
            published_at: Some("2026-12-15T00:00:00Z".to_owned()),
        },
    ];
    assert_eq!(store.reconcile_own_laps("acct-a", &own_laps), 2);

    let legacy = store.load("legacy-listed").unwrap();
    assert_eq!(legacy.schema_version, 4);
    assert_eq!(
        legacy.published,
        Some(PublishedRef {
            id: "server-listed".to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        })
    );
    assert_eq!(
        store
            .published_state("legacy-listed", Some("acct-a"))
            .unwrap()
            .status(),
        PublishedStatus::PublishedHere
    );

    let own = store.load("own-listed").unwrap();
    assert_eq!(
        own.published,
        Some(PublishedRef {
            id: "server-own".to_owned(),
            published_at: Some("2026-12-13T00:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        })
    );

    let other = store.load("other-listed").unwrap();
    assert_eq!(
        other.published,
        Some(PublishedRef {
            id: "server-other".to_owned(),
            published_at: Some("2026-12-10T00:00:00Z".to_owned()),
            account_id: Some("acct-b".to_owned()),
        })
    );

    let missing = store.load("legacy-missing").unwrap();
    assert_eq!(
        missing.published,
        Some(PublishedRef {
            id: "server-missing".to_owned(),
            published_at: Some("2026-12-10T00:00:00Z".to_owned()),
            account_id: None,
        })
    );

    let fetched = store.load("fetched-listed").unwrap();
    assert_eq!(fetched.origin, LapOrigin::Fetched);
    assert_eq!(fetched.published.as_ref().unwrap().account_id, None);
    assert_eq!(
        fetched.published.as_ref().unwrap().published_at.as_deref(),
        Some("2026-12-10T00:00:00Z")
    );
    assert_eq!(store.load("unpublished").unwrap().published, None);

    assert_eq!(store.reconcile_own_laps("acct-a", &own_laps), 0);
}

#[test]
fn published_transitions_preserve_record_and_retired_file_shapes() {
    let root = temp_root("file-shapes");
    let store = LapStore::new(&root);
    save_lap(&store, "lap-1");
    store
        .record_published("lap-1", "acct-a", "server-1", Some("2026-12-12T00:00:00Z"))
        .unwrap();

    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("laps/lap-1/lap.json")).unwrap())
            .unwrap();
    assert_eq!(raw["schemaVersion"], 4);
    let mut keys: Vec<&str> = raw
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "brakeBalance",
            "capturedAt",
            "carCode",
            "carName",
            "circuitId",
            "circuitLabel",
            "driverCountry",
            "driverPsnId",
            "endTickNanos",
            "event",
            "lapCount",
            "lapTimeMs",
            "lapTimeSource",
            "leadInMs",
            "origin",
            "published",
            "sampleRateHz",
            "schemaVersion",
            "startTickNanos",
            "tcs",
            "tyre",
        ]
    );
    let mut published_keys: Vec<&str> = raw["published"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    published_keys.sort();
    assert_eq!(published_keys, vec!["accountId", "id", "publishedAt"]);
    assert_eq!(raw["published"]["id"], "server-1");
    assert_eq!(raw["published"]["publishedAt"], "2026-12-12T00:00:00Z");
    assert_eq!(raw["published"]["accountId"], "acct-a");

    let summary = store.summary_with_account("lap-1", Some("acct-a")).unwrap();
    let summary_json = serde_json::to_value(&summary).unwrap();
    assert!(summary_json.get("published").is_none());
    assert!(summary_json.get("published_here").is_none());
    assert!(summary_json.get("published_elsewhere").is_none());
    assert!(summary_json.get("publishedState").is_none());

    store
        .complete_unpublish("lap-1", "acct-a", "server-1")
        .unwrap();
    let retired: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("retired-published.json")).unwrap())
            .unwrap();
    let retired_list = retired.as_array().unwrap();
    assert_eq!(retired_list.len(), 1);
    assert!(retired_list.iter().all(serde_json::Value::is_string));
    assert_eq!(retired_list[0], "server-1");
}
