use lapcraft_app::secrets::{GRIDSTATS_API_KEY, MemorySecretStore, SecretError, SecretStore};

#[test]
fn memory_store_gets_sets_and_deletes() {
    let store = MemorySecretStore::new();
    assert_eq!(store.get(GRIDSTATS_API_KEY).unwrap(), None);

    store.set(GRIDSTATS_API_KEY, "key_test_value").unwrap();
    assert_eq!(
        store.get(GRIDSTATS_API_KEY).unwrap().as_deref(),
        Some("key_test_value")
    );

    store.delete(GRIDSTATS_API_KEY).unwrap();
    assert_eq!(store.get(GRIDSTATS_API_KEY).unwrap(), None);
    store.delete(GRIDSTATS_API_KEY).unwrap();
}

#[test]
fn blank_set_deletes_the_value() {
    let store = MemorySecretStore::new();
    store.set(GRIDSTATS_API_KEY, "key_test_value").unwrap();

    store.set(GRIDSTATS_API_KEY, "   ").unwrap();

    assert_eq!(store.get(GRIDSTATS_API_KEY).unwrap(), None);
}

#[test]
fn failing_store_returns_unavailable_and_stores_nothing() {
    let store = MemorySecretStore::failing();

    let error = store.set(GRIDSTATS_API_KEY, "key_test_value").unwrap_err();

    assert!(matches!(error, SecretError::Unavailable(_)));
    assert_eq!(store.get(GRIDSTATS_API_KEY).unwrap(), None);
}

#[test]
fn failure_switch_controls_unavailable_writes() {
    let working = MemorySecretStore::with_failing(false);
    working.set(GRIDSTATS_API_KEY, "key_test_value").unwrap();
    assert_eq!(
        working.get(GRIDSTATS_API_KEY).unwrap().as_deref(),
        Some("key_test_value")
    );

    let failing = MemorySecretStore::with_failing(true);
    assert!(matches!(
        failing
            .set(GRIDSTATS_API_KEY, "key_test_value")
            .unwrap_err(),
        SecretError::Unavailable(_)
    ));
    assert_eq!(failing.get(GRIDSTATS_API_KEY).unwrap(), None);
}

#[test]
fn secret_error_maps_messages_to_display_text() {
    let unavailable = SecretError::Unavailable("no credential service".into());
    let failed = SecretError::Failed("update rejected".into());

    assert!(unavailable.to_string().contains("no credential service"));
    assert!(failed.to_string().contains("update rejected"));
}
