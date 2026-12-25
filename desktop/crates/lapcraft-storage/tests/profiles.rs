use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_domain::profile::DriverProfile;
use lapcraft_storage::{DriverProfileStore, ProfileBook};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> std::path::PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-profiles-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn profile(psn_id: &str, nickname: &str) -> DriverProfile {
    DriverProfile {
        psn_id: psn_id.to_owned(),
        nickname: nickname.to_owned(),
        country_code: Some("JP".to_owned()),
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(1_798_113_600_000),
        not_found: false,
    }
}

#[test]
fn store_persists_owner_and_profiles_under_config_dir() {
    let config = temp_root("persist");
    let store = DriverProfileStore::new(&config);
    let mut book = store.load();
    assert!(book.owner().is_none());
    book.set_owner(profile("driver_test", "Driver One"));
    book.save(profile("other_driver", "Other Driver"));
    store.save_book(&book).unwrap();

    assert!(config.join("driver-profiles.json").is_file());
    let reloaded = store.load();
    assert_eq!(reloaded.owner().unwrap().psn_id, "driver_test");
    assert_eq!(
        reloaded.profile("OTHER_DRIVER").unwrap().nickname,
        "Other Driver"
    );
    assert_eq!(reloaded.profiles.len(), 2);
}

#[test]
fn owner_set_normalizes_and_ignores_blank_psn() {
    let config = temp_root("owner");
    let store = DriverProfileStore::new(&config);
    let mut book = store.load();
    book.set_owner(DriverProfile {
        psn_id: "  driver_test  ".to_owned(),
        nickname: "  Driver One  ".to_owned(),
        country_code: Some("jp".to_owned()),
        dr: Some(" b ".to_owned()),
        sr: Some(" s ".to_owned()),
        fetched_at_ms: None,
        not_found: false,
    });
    let owner = book.owner().unwrap();
    assert_eq!(owner.psn_id, "driver_test");
    assert_eq!(owner.nickname, "Driver One");
    assert_eq!(owner.country_code.as_deref(), Some("JP"));
    assert_eq!(owner.dr.as_deref(), Some("B"));
    assert_eq!(owner.sr.as_deref(), Some("S"));

    let mut blank = ProfileBook::default();
    blank.set_owner(profile("   ", "Blank"));
    assert!(blank.owner().is_none());
    assert!(blank.profiles.is_empty());

    let mut blank_save = ProfileBook::default();
    blank_save.save(profile("  ", "Blank"));
    assert!(blank_save.profiles.is_empty());
}

#[test]
fn save_merge_preserves_ratings_and_stamp_and_lookup_is_case_insensitive() {
    let mut book = ProfileBook::default();
    book.save(DriverProfile {
        psn_id: "Driver_Test".to_owned(),
        nickname: "Driver One".to_owned(),
        country_code: Some("JP".to_owned()),
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(1_798_113_600_000),
        not_found: true,
    });
    book.save(DriverProfile {
        psn_id: "  driver_test ".to_owned(),
        nickname: " Updated Name ".to_owned(),
        country_code: None,
        dr: None,
        sr: None,
        fetched_at_ms: None,
        not_found: false,
    });
    assert_eq!(book.profiles.len(), 1);
    let saved = book.profile("DRIVER_TEST").unwrap();
    assert_eq!(saved.psn_id, "driver_test");
    assert_eq!(saved.nickname, "Updated Name");
    assert_eq!(saved.dr.as_deref(), Some("B"));
    assert_eq!(saved.sr.as_deref(), Some("S"));
    assert_eq!(saved.fetched_at_ms, Some(1_798_113_600_000));
    assert!(!saved.not_found);
    assert!(book.profile("  ").is_none());
    assert!(book.profile("missing").is_none());
}

#[test]
fn profiles_sort_by_nickname_case_insensitively() {
    let mut book = ProfileBook::default();
    book.save(profile("zeta", "beta"));
    book.save(profile("alpha", "Alpha"));
    book.save(profile("gamma", "Gamma"));
    let names: Vec<String> = book
        .profiles_sorted()
        .into_iter()
        .map(|item| item.nickname)
        .collect();
    assert_eq!(names, vec!["Alpha", "beta", "Gamma"]);
}

#[test]
fn remove_clears_matching_owner_and_leaves_lap_files_untouched() {
    let root = temp_root("remove");
    let config = root.join("config");
    let laps = root.join("laps");
    fs::create_dir_all(laps.join("lap-1")).unwrap();
    fs::write(
        laps.join("lap-1/lap.json"),
        b"{\"driverPsnId\":\"driver_test\"}",
    )
    .unwrap();
    fs::write(laps.join("lap-1/replay.mp4"), b"video").unwrap();

    let store = DriverProfileStore::new(&config);
    let mut book = store.load();
    book.set_owner(profile("Driver_Test", "Driver One"));
    book.save(profile("other_driver", "Other Driver"));
    store.save_book(&book).unwrap();

    book.remove("driver_test");
    store.save_book(&book).unwrap();
    let reloaded = store.load();
    assert!(reloaded.owner().is_none());
    assert!(reloaded.profile("driver_test").is_none());
    assert!(reloaded.profile("other_driver").is_some());
    assert_eq!(reloaded.profiles.len(), 1);

    assert_eq!(
        fs::read(laps.join("lap-1/lap.json")).unwrap(),
        b"{\"driverPsnId\":\"driver_test\"}"
    );
    assert_eq!(fs::read(laps.join("lap-1/replay.mp4")).unwrap(), b"video");
}

#[test]
fn removing_non_owner_keeps_owner() {
    let mut book = ProfileBook::default();
    book.set_owner(profile("driver_test", "Driver One"));
    book.save(profile("other_driver", "Other Driver"));
    book.remove("other_driver");
    assert_eq!(book.owner().unwrap().psn_id, "driver_test");
}

#[test]
fn import_skips_invalid_entries_and_export_omits_owner_and_key() {
    let mut book = ProfileBook::default();
    book.set_owner(profile("driver_test", "Driver One"));
    let imported = book.import_profiles(&[
        profile("valid_driver", "Valid Driver"),
        DriverProfile {
            psn_id: "   ".to_owned(),
            ..profile("blank", "Blank")
        },
        DriverProfile {
            psn_id: "lower_country".to_owned(),
            country_code: Some("jp".to_owned()),
            ..profile("lower_country", "Lower Country")
        },
        DriverProfile {
            psn_id: "long_rating".to_owned(),
            dr: Some("ABCD".to_owned()),
            ..profile("long_rating", "Long Rating")
        },
        DriverProfile {
            psn_id: "no_ratings".to_owned(),
            country_code: None,
            dr: None,
            sr: None,
            fetched_at_ms: None,
            ..profile("no_ratings", "No Ratings")
        },
    ]);
    assert_eq!(imported, 2);
    assert!(book.profile("valid_driver").is_some());
    assert!(book.profile("no_ratings").is_some());
    assert!(book.profile("lower_country").is_none());
    assert!(book.profile("long_rating").is_none());

    let exported = book.export_json().unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&exported).unwrap();
    let items = parsed.as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|item| item.get("ownerPsn").is_none()));
    assert!(items.iter().all(|item| item.get("owner_psn").is_none()));
    for forbidden in ["ownerPsn", "owner_psn", "apiKey", "api_key", "gridstats"] {
        assert!(!exported.contains(forbidden), "unexpected {forbidden}");
    }

    let empty = ProfileBook::default();
    assert_eq!(empty.export_json(), None);
}

#[test]
fn corrupt_book_file_loads_as_empty_book() {
    let config = temp_root("corrupt");
    fs::write(config.join("driver-profiles.json"), b"{broken").unwrap();
    let book = DriverProfileStore::new(&config).load();
    assert!(book.owner_psn.is_none());
    assert!(book.profiles.is_empty());
}
