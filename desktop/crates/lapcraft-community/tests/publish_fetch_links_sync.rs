mod support;

use std::collections::BTreeMap;
use std::sync::Mutex;

use lapcraft_community::dto::LapBody;
use lapcraft_community::{
    AccountProfile, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipSink, ClipTicket,
    CommunityApi, CommunityError, FieldIssue, LapMetadata, PublishKey, PublishedLap,
    extract_lap_id, parse_community_link, pull_settings, push_settings, sha256_hex, valid_lap_id,
    validate_settings,
};
use lapcraft_formats::{LapOrigin, LapRecord, PublishedRef};
use support::{lap_body_json, sample_record};

struct FlowState {
    calls: Vec<String>,
    create_conflict: bool,
    telemetry_conflict: bool,
    publish_conflict: bool,
    metadata: LapMetadata,
    telemetry: Vec<u8>,
    settings: BTreeMap<String, String>,
}

struct FlowApi {
    state: Mutex<FlowState>,
}

impl FlowApi {
    fn new(metadata: LapMetadata, telemetry: Vec<u8>) -> Self {
        Self {
            state: Mutex::new(FlowState {
                calls: Vec::new(),
                create_conflict: false,
                telemetry_conflict: false,
                publish_conflict: false,
                metadata,
                telemetry,
                settings: BTreeMap::new(),
            }),
        }
    }

    fn published_metadata(state: &str, published_at: Option<&str>) -> LapMetadata {
        let mut body = support::json_value(
            lap_body_json(
                "lap-12345678",
                published_at.unwrap_or("2026-12-12T00:00:00Z"),
                &"0".repeat(64),
                0,
            )
            .as_bytes(),
        );
        body["state"] = serde_json::Value::String(state.to_owned());
        if published_at.is_none() {
            body["publishedAt"] = serde_json::Value::Null;
        }
        serde_json::from_value::<LapBody>(body).unwrap().metadata()
    }

    fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    fn set_create_conflict(&self) {
        self.state.lock().unwrap().create_conflict = true;
    }

    fn set_telemetry_conflict(&self) {
        self.state.lock().unwrap().telemetry_conflict = true;
    }

    fn set_publish_conflict(&self) {
        self.state.lock().unwrap().publish_conflict = true;
    }

    fn set_status(&self, state: &str) {
        self.state.lock().unwrap().metadata =
            Self::published_metadata(state, Some("2026-12-12T00:00:00Z"));
    }

    fn set_settings(&self, settings: BTreeMap<String, String>) {
        self.state.lock().unwrap().settings = settings;
    }
}

impl CommunityApi for FlowApi {
    fn request_code(&self, _email: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn sign_in(&self, _email: &str, _code: &str) -> Result<String, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn set_psn(&self, _psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("settings".to_owned());
        Ok(state.settings.clone())
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        self.state
            .lock()
            .unwrap()
            .calls
            .push("put_settings".to_owned());
        Ok(values.clone())
    }

    fn browse(&self, _query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn create_draft(&self, _record: &LapRecord, server_id: &str) -> Result<(), CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("draft:{server_id}"));
        if state.create_conflict {
            return Err(CommunityError::Refused {
                code: "conflict".to_owned(),
                reason: None,
            });
        }
        Ok(())
    }

    fn upload_telemetry(
        &self,
        _record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError> {
        let mut state = self.state.lock().unwrap();
        state
            .calls
            .push(format!("telemetry:{server_id}:{}", bytes.len()));
        if state.telemetry_conflict {
            return Err(CommunityError::Refused {
                code: "conflict".to_owned(),
                reason: None,
            });
        }
        Ok(())
    }

    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("publish:{server_id}"));
        if state.publish_conflict {
            return Err(CommunityError::Refused {
                code: "conflict".to_owned(),
                reason: None,
            });
        }
        Ok(PublishedLap {
            id: server_id.to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        })
    }

    fn fetch_metadata(&self, _server_id: &str) -> Result<LapMetadata, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("status".to_owned());
        Ok(state.metadata.clone())
    }

    fn fetch_telemetry(&self, _server_id: &str) -> Result<Vec<u8>, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("telemetry_bytes".to_owned());
        Ok(state.telemetry.clone())
    }

    fn begin_clip(&self, _server_id: &str, _bytes: u64) -> Result<ClipTicket, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn put_clip_part(
        &self,
        _server_id: &str,
        _upload_id: &str,
        _part_number: u32,
        _offset: u64,
        _bytes: &[u8],
    ) -> Result<ClipPart, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn complete_clip(
        &self,
        _server_id: &str,
        _upload_id: &str,
        _parts: &[ClipPart],
        _bytes: u64,
    ) -> Result<u64, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn download_clip(
        &self,
        _server_id: &str,
        _offset: u64,
        _sink: &mut dyn ClipSink,
        _on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn unpublish(&self, _server_id: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }
}

fn telemetry_metadata(telemetry: &[u8]) -> LapMetadata {
    let raw = lap_body_json(
        "lap-12345678",
        "2026-12-12T00:00:00Z",
        &sha256_hex(telemetry),
        telemetry.len() as u64,
    );
    serde_json::from_str::<LapBody>(&raw).unwrap().metadata()
}

#[test]
fn links_extract_ids_from_links_and_safe_segments() {
    assert_eq!(
        extract_lap_id("https://lapcraft.jlai.ca/l/lap-1234abcd-0000").as_deref(),
        Some("lap-1234abcd-0000")
    );
    assert_eq!(
        extract_lap_id("  lap-1234abcd-0000  ").as_deref(),
        Some("lap-1234abcd-0000")
    );
    assert_eq!(extract_lap_id("safe_lap-1").as_deref(), Some("safe_lap-1"));
    assert_eq!(
        extract_lap_id("see lap-abcdefgh later").as_deref(),
        Some("lap-abcdefgh")
    );
    assert_eq!(extract_lap_id(""), None);
    assert_eq!(extract_lap_id("   "), None);
    assert_eq!(extract_lap_id("../lap-1234abcd-0000"), None);
    assert_eq!(extract_lap_id("https://example.com/../etc"), None);
    assert_eq!(extract_lap_id("-bad"), None);
    assert_eq!(extract_lap_id("has/slash"), None);
}

#[test]
fn community_links_require_supported_hosts_and_lap_path() {
    let link = parse_community_link("https://lapcraft.jlai.ca/l/lap-1234abcd-0000").unwrap();
    assert_eq!(link.lap_id, "lap-1234abcd-0000");
    assert_eq!(link.url, "https://lapcraft.jlai.ca/l/lap-1234abcd-0000");
    assert_eq!(
        parse_community_link("https://app.lapcraft.jlai.ca/l/lap-1234abcd-0000?x=1#top")
            .unwrap()
            .lap_id,
        "lap-1234abcd-0000"
    );
    assert_eq!(
        parse_community_link("https://preview.app.lapcraft.jlai.ca/l/lap-1234abcd-0000")
            .unwrap()
            .lap_id,
        "lap-1234abcd-0000"
    );
    assert!(parse_community_link("https://preview.lapcraft.jlai.ca/l/lap-1234abcd-0000").is_none());
    assert!(parse_community_link("").is_none());
    assert!(parse_community_link("lap-1234abcd-0000").is_none());
    assert!(parse_community_link("https://example.com/l/lap-1234abcd-0000").is_none());
    assert!(parse_community_link("http://lapcraft.jlai.ca/l/lap-1234abcd-0000").is_none());
    assert!(parse_community_link("ftp://lapcraft.jlai.ca/l/lap-1234abcd-0000").is_none());
    assert!(parse_community_link("https://lapcraft.jlai.ca/other/lap-1234abcd-0000").is_none());
    assert!(parse_community_link("https://lapcraft.jlai.ca/l/../etc").is_none());
    assert!(parse_community_link("https://lapcraft.jlai.ca/l/").is_none());
    assert!(parse_community_link("https://lapcraft.jlai.ca/l/lap-1234abcd-0000/").is_none());
    assert!(parse_community_link("https://user@lapcraft.jlai.ca/l/lap-1234abcd-0000").is_none());
}

#[test]
fn publish_key_generates_safe_ids_and_validates_existing_ones() {
    let key = PublishKey::generate();
    assert!(key.as_str().starts_with("lap-"));
    assert!(valid_lap_id(key.as_str()));
    let parsed: PublishKey = "lap-existing-12345678".parse().unwrap();
    assert_eq!(parsed.as_str(), "lap-existing-12345678");
    assert!(PublishKey::from_id("a/b").is_err());
    assert!(!valid_lap_id(""));
    assert!(!valid_lap_id("."));
    assert!(!valid_lap_id("a..b"));
    assert!(!valid_lap_id("has space"));
    assert!(!valid_lap_id(&"a".repeat(65)));
    assert!(valid_lap_id(&"a".repeat(64)));
}

#[test]
fn create_and_telemetry_conflicts_recheck_stored_state_and_continue() {
    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    api.set_create_conflict();
    api.set_status("stored");
    let key = PublishKey::from_id("lap-12345678").unwrap();
    let published = api
        .publish_lap(&sample_record(), &key, b"telemetry")
        .unwrap();
    assert_eq!(published.id, "lap-12345678");
    assert_eq!(
        api.calls(),
        vec![
            "draft:lap-12345678",
            "status",
            "telemetry:lap-12345678:9",
            "publish:lap-12345678",
        ]
    );

    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    api.set_telemetry_conflict();
    api.set_status("stored");
    let published = api
        .publish_lap(&sample_record(), &key, b"telemetry")
        .unwrap();
    assert_eq!(published.id, "lap-12345678");
    assert_eq!(
        api.calls(),
        vec![
            "draft:lap-12345678",
            "telemetry:lap-12345678:9",
            "status",
            "publish:lap-12345678",
        ]
    );
}

#[test]
fn publish_lap_runs_draft_telemetry_and_publish_with_same_key() {
    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    let key = PublishKey::from_id("lap-12345678").unwrap();
    let record = sample_record();
    let published = api.publish_lap(&record, &key, b"telemetry").unwrap();
    assert_eq!(published.id, "lap-12345678");
    assert_eq!(
        published.published_at.as_deref(),
        Some("2026-12-12T00:00:00Z")
    );
    assert_eq!(
        api.calls(),
        vec![
            "draft:lap-12345678",
            "telemetry:lap-12345678:9",
            "publish:lap-12345678",
        ]
    );
}

#[test]
fn publish_rejects_fetched_and_already_published_laps_before_network() {
    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    let key = PublishKey::from_id("lap-12345678").unwrap();
    let mut fetched = sample_record();
    fetched.origin = LapOrigin::Fetched;
    let error = api.publish_lap(&fetched, &key, b"telemetry").unwrap_err();
    assert_eq!(
        error,
        CommunityError::Refused {
            code: "forbidden".to_owned(),
            reason: None,
        }
    );
    assert_eq!(error.display_message(), "This account may not do that.");

    let mut published = sample_record();
    published.published = Some(PublishedRef {
        id: "lap-old".to_owned(),
        published_at: None,
        account_id: None,
    });
    let error = api.publish_lap(&published, &key, b"telemetry").unwrap_err();
    assert_eq!(error.code(), Some("conflict"));

    let error = api.publish_lap(&sample_record(), &key, b"").unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("This lap has no telemetry to publish.".to_owned())
    );

    let mut invalid = sample_record();
    invalid.captured_at = "not a timestamp".to_owned();
    let error = api.publish_lap(&invalid, &key, b"telemetry").unwrap_err();
    assert!(matches!(error, CommunityError::Validation { .. }));
    assert!(api.calls().is_empty());
}

#[test]
fn retrying_publish_resolves_conflict_through_publish_status() {
    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    api.set_telemetry_conflict();
    api.set_status("published");
    let key = PublishKey::from_id("lap-12345678").unwrap();
    let published = api
        .publish_lap(&sample_record(), &key, b"telemetry")
        .unwrap();
    assert_eq!(published.id, "lap-12345678");
    assert_eq!(
        api.calls(),
        vec!["draft:lap-12345678", "telemetry:lap-12345678:9", "status",]
    );

    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    api.set_publish_conflict();
    api.set_status("published");
    let published = api
        .publish_lap(&sample_record(), &key, b"telemetry")
        .unwrap();
    assert_eq!(published.id, "lap-12345678");
    assert_eq!(
        api.calls(),
        vec![
            "draft:lap-12345678",
            "telemetry:lap-12345678:9",
            "publish:lap-12345678",
            "status",
        ]
    );

    let api = FlowApi::new(telemetry_metadata(b"telemetry"), b"telemetry".to_vec());
    api.set_publish_conflict();
    api.set_status("stored");
    let error = api
        .publish_lap(&sample_record(), &key, b"telemetry")
        .unwrap_err();
    assert_eq!(error.code(), Some("conflict"));
}

#[test]
fn fetch_returns_record_with_fetched_origin() {
    let telemetry = b"telemetry".to_vec();
    let api = FlowApi::new(telemetry_metadata(&telemetry), telemetry.clone());
    let fetched = api.fetch("lap-12345678").unwrap();
    assert_eq!(fetched.id, "lap-12345678");
    assert_eq!(fetched.telemetry, telemetry);
    assert_eq!(fetched.record.origin, LapOrigin::Fetched);
    assert_eq!(
        fetched.record.published.as_ref().unwrap().id,
        "lap-12345678"
    );
}

#[test]
fn settings_validation_matches_server_bounds() {
    let mut valid = BTreeMap::new();
    valid.insert("imperial_units".to_owned(), "true".to_owned());
    valid.insert("chart.window_seconds_v2".to_owned(), "5".to_owned());
    assert_eq!(validate_settings(&valid), Ok(()));
    assert!(lapcraft_community::settings_issues(&valid).is_empty());

    let mut too_many = BTreeMap::new();
    for index in 0..65 {
        too_many.insert(format!("key{index}"), "v".to_owned());
    }
    let issues = lapcraft_community::settings_issues(&too_many);
    assert!(
        issues
            .iter()
            .any(|issue| issue.field == "settings" && issue.code == "too_many")
    );

    let mut invalid_key = BTreeMap::new();
    invalid_key.insert("Imperial".to_owned(), "true".to_owned());
    assert_eq!(
        validate_settings(&invalid_key).unwrap_err(),
        vec![FieldIssue {
            field: "Imperial".to_owned(),
            code: "invalid_key".to_owned(),
        }]
    );
    let mut hyphen_key = BTreeMap::new();
    hyphen_key.insert("a-b".to_owned(), "1".to_owned());
    assert_eq!(validate_settings(&hyphen_key).unwrap_err()[0].field, "a-b");
    let long_key = format!("a{}", "b".repeat(48));
    let mut too_long_key = BTreeMap::new();
    too_long_key.insert(long_key.clone(), "1".to_owned());
    assert_eq!(
        validate_settings(&too_long_key).unwrap_err()[0].field,
        long_key
    );

    let mut long_value = BTreeMap::new();
    long_value.insert("a".to_owned(), "x".repeat(257));
    assert_eq!(
        validate_settings(&long_value).unwrap_err(),
        vec![FieldIssue {
            field: "a".to_owned(),
            code: "too_long".to_owned(),
        }]
    );

    let mut too_large = BTreeMap::new();
    for index in 0..60 {
        too_large.insert(format!("key{index}"), "x".repeat(100));
    }
    assert!(
        validate_settings(&too_large)
            .unwrap_err()
            .iter()
            .any(|issue| issue.field == "settings" && issue.code == "too_large")
    );
}

#[test]
fn settings_helpers_pull_and_push_through_api_and_validate_before_push() {
    let api = FlowApi::new(telemetry_metadata(b"t"), b"t".to_vec());
    let mut remote = BTreeMap::new();
    remote.insert("imperial_units".to_owned(), "true".to_owned());
    api.set_settings(remote.clone());
    assert_eq!(pull_settings(&api).unwrap(), remote);
    let mut values = BTreeMap::new();
    values.insert("imperial_units".to_owned(), "false".to_owned());
    assert_eq!(push_settings(&api, &values).unwrap(), values);
    assert_eq!(
        api.calls(),
        vec!["settings".to_owned(), "put_settings".to_owned()]
    );

    let mut invalid = BTreeMap::new();
    invalid.insert("Bad-Key".to_owned(), "1".to_owned());
    let error = push_settings(&api, &invalid).unwrap_err();
    assert!(matches!(error, CommunityError::Validation { .. }));
    assert_eq!(error.display_message(), "The lap data was rejected.");
    assert_eq!(api.calls().len(), 2);
}
