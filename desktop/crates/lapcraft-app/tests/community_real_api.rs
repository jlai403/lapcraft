use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use lapcraft_app::UreqCommunityTransport;
use lapcraft_community::{
    AccountProfile, BoardSort, BrowseQuery, CommunityApi, HttpCommunityApi, download_clip_to_file,
};
use serde_json::{Map, Value, json};

struct TestApi {
    base: String,
    agent: ureq::Agent,
}

impl TestApi {
    fn new(base: String) -> Self {
        Self {
            base: base.trim().trim_end_matches('/').to_owned(),
            agent: ureq::AgentBuilder::new().build(),
        }
    }

    fn post(&self, path: &str, body: &Value) -> Value {
        let response = self
            .agent
            .post(&format!("{}{}", self.base, path))
            .set("Content-Type", "application/json")
            .send_string(&body.to_string())
            .unwrap_or_else(|error| panic!("POST {path} failed: {error}"));
        let text = response.into_string().unwrap();
        serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("POST {path} bad json: {error}: {text}"))
    }

    fn get(&self, path: &str) -> Value {
        let response = self
            .agent
            .get(&format!("{}{}", self.base, path))
            .call()
            .unwrap_or_else(|error| panic!("GET {path} failed: {error}"));
        let text = response.into_string().unwrap();
        serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("GET {path} bad json: {error}: {text}"))
    }

    fn reset(&self) {
        self.post("/__test/reset", &json!({}));
    }

    fn account(&self) -> AccountBuilder {
        AccountBuilder::new()
    }

    fn published_lap(&self) -> LapBuilder {
        LapBuilder::new().state("published").checked("ok")
    }

    fn seed(&self, accounts: Vec<AccountBuilder>, laps: Vec<LapBuilder>) -> SeedResult {
        let accounts: Vec<Value> = accounts
            .into_iter()
            .map(|builder| Value::Object(builder.body))
            .collect();
        let laps: Vec<Value> = laps
            .into_iter()
            .map(|builder| Value::Object(builder.body))
            .collect();
        let response = self.post(
            "/__test/seed",
            &json!({ "accounts": accounts, "laps": laps }),
        );
        let accounts = response["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|account| AccountHandle {
                id: account["id"].as_str().unwrap().to_owned(),
                email: account["email"].as_str().unwrap().to_owned(),
                psn: account["psn"].as_str().map(str::to_owned),
                token: account["token"].as_str().map(str::to_owned),
            })
            .collect();
        SeedResult { accounts }
    }

    fn otp(&self, email: &str) -> String {
        let encoded = email.replace('@', "%40");
        let response = self.get(&format!("/__test/otp?email={encoded}"));
        response["otp"].as_str().unwrap().to_owned()
    }
}

struct AccountBuilder {
    body: Map<String, Value>,
}

impl AccountBuilder {
    fn new() -> Self {
        Self { body: Map::new() }
    }

    fn id(mut self, value: &str) -> Self {
        self.body.insert("id".to_owned(), json!(value));
        self
    }

    fn email(mut self, value: &str) -> Self {
        self.body.insert("email".to_owned(), json!(value));
        self
    }

    fn psn(mut self, value: &str) -> Self {
        self.body.insert("psn".to_owned(), json!(value));
        self
    }

    fn token(mut self, value: &str) -> Self {
        self.body.insert("sessionToken".to_owned(), json!(value));
        self.body
            .insert("lastLoginAt".to_owned(), json!("2026-12-19T12:15:00.000Z"));
        self
    }
}

struct LapBuilder {
    body: Map<String, Value>,
}

impl LapBuilder {
    fn new() -> Self {
        Self { body: Map::new() }
    }

    fn id(mut self, value: &str) -> Self {
        self.body.insert("id".to_owned(), json!(value));
        self
    }

    fn owner(mut self, value: &str) -> Self {
        self.body.insert("ownerId".to_owned(), json!(value));
        self
    }

    fn state(mut self, value: &str) -> Self {
        self.body.insert("state".to_owned(), json!(value));
        self
    }

    fn checked(mut self, value: &str) -> Self {
        self.body.insert("checked".to_owned(), json!(value));
        self
    }

    fn time(mut self, value: i32) -> Self {
        self.body.insert("lapTimeMs".to_owned(), json!(value));
        self
    }

    fn track(mut self, id: &str, label: &str) -> Self {
        self.body.insert("trackId".to_owned(), json!(id));
        self.body.insert("trackLabel".to_owned(), json!(label));
        self
    }

    fn car(mut self, code: i32, name: &str) -> Self {
        self.body.insert("carCode".to_owned(), json!(code));
        self.body.insert("carName".to_owned(), json!(name));
        self
    }

    fn driver(mut self, psn: &str, country: &str) -> Self {
        self.body.insert("driverPsnId".to_owned(), json!(psn));
        self.body.insert("driverCountry".to_owned(), json!(country));
        self
    }

    fn telemetry(mut self, content: &str) -> Self {
        self.body.insert(
            "telemetry".to_owned(),
            json!({ "bytes": content, "sampleCount": 12 }),
        );
        self
    }

    fn clip(mut self, content: &str) -> Self {
        self.body
            .insert("clip".to_owned(), json!({ "bytes": content }));
        self
    }
}

struct AccountHandle {
    id: String,
    email: String,
    psn: Option<String>,
    token: Option<String>,
}

struct SeedResult {
    accounts: Vec<AccountHandle>,
}

fn test_base_url() -> Option<String> {
    let value = std::env::var("LAPCRAFT_TEST_API_URL").ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}

fn temp_dir(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("lapcraft-{name}-{stamp}"))
}

#[test]
fn profile_settings_board_fetch_and_clip_run_against_real_api() {
    let Some(base) = test_base_url() else {
        return;
    };
    let fixtures = TestApi::new(base.clone());
    fixtures.reset();
    let seeded = fixtures.seed(
        vec![
            fixtures
                .account()
                .id("acct-owner")
                .email("owner@example.com")
                .psn("Owner_One")
                .token("token-owner"),
            fixtures
                .account()
                .id("acct-rival")
                .email("rival@example.com")
                .psn("Rival_One")
                .token("token-rival"),
        ],
        vec![
            fixtures
                .published_lap()
                .id("lap-rival")
                .owner("acct-rival")
                .time(95_842)
                .track("suzuka", "Suzuka Circuit")
                .car(3529, "Dallara SF23")
                .driver("Rival_One", "JP")
                .telemetry("gt7lap-telemetry")
                .clip("replay-bytes"),
        ],
    );
    let owner = &seeded.accounts[0];
    let rival = &seeded.accounts[1];
    let owner_token = owner.token.clone().unwrap();
    let rival_token = rival.token.clone().unwrap();
    let api = HttpCommunityApi::new(base.clone(), UreqCommunityTransport::new(), move || {
        Some(owner_token.clone())
    });

    let profile = api.me().unwrap();
    assert_eq!(
        profile,
        AccountProfile {
            id: owner.id.clone(),
            email: owner.email.clone(),
            psn: owner.psn.clone(),
        }
    );
    let updated = api.set_psn(Some("Owner_New")).unwrap();
    assert_eq!(updated.psn.as_deref(), Some("Owner_New"));
    let mut settings = BTreeMap::new();
    settings.insert("imperial_units".to_owned(), "true".to_owned());
    assert_eq!(api.put_settings(&settings).unwrap(), settings);
    assert_eq!(api.settings().unwrap(), settings);

    let board = api
        .browse(&BrowseQuery {
            q: "suzuka".to_owned(),
            sort: BoardSort::Fastest,
            ..BrowseQuery::default()
        })
        .unwrap();
    let row = board.laps.first().expect("board row");
    assert_eq!(row.id, "lap-rival");
    assert_eq!(row.track_label, "Suzuka Circuit");
    assert_eq!(row.driver_psn_id.as_deref(), Some("Rival_One"));
    assert_eq!(row.driver_country.as_deref(), Some("JP"));
    assert!(row.has_clip);

    let rival_api = HttpCommunityApi::new(base.clone(), UreqCommunityTransport::new(), move || {
        Some(rival_token.clone())
    });
    assert_eq!(rival.id, "acct-rival");
    let own = rival_api.own_laps(None).unwrap();
    assert_eq!(own.laps.len(), 1);
    assert_eq!(own.laps[0].id, "lap-rival");

    let metadata = api.fetch_metadata("lap-rival").unwrap();
    assert_eq!(metadata.track_label, "Suzuka Circuit");
    assert_eq!(
        api.fetch_telemetry("lap-rival").unwrap(),
        b"gt7lap-telemetry"
    );
    let fetched = api.fetch("lap-rival").unwrap();
    assert_eq!(fetched.id, "lap-rival");
    assert_eq!(fetched.telemetry, b"gt7lap-telemetry");
    assert_eq!(fetched.record.driver_psn_id.as_deref(), Some("Rival_One"));
    assert_eq!(fetched.record.origin, lapcraft_formats::LapOrigin::Fetched);

    let root = temp_dir("real-api-clip");
    fs::create_dir_all(&root).unwrap();
    let clip = root.join("replay.mp4");
    let mut progress = |_written: u64, _total: u64| {};
    let bytes = download_clip_to_file(&api, "lap-rival", &clip, false, &mut progress).unwrap();
    assert_eq!(bytes, 12);
    assert_eq!(fs::read_to_string(&clip).unwrap(), "replay-bytes");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn email_code_sign_in_works_against_real_api() {
    let Some(base) = test_base_url() else {
        return;
    };
    let fixtures = TestApi::new(base.clone());
    fixtures.reset();
    fixtures.seed(
        vec![
            fixtures
                .account()
                .id("acct-otp")
                .email("otp@example.com")
                .psn("Otp_Driver"),
        ],
        vec![],
    );
    let anonymous = HttpCommunityApi::new(base.clone(), UreqCommunityTransport::new(), || None);
    anonymous.request_code("otp@example.com").unwrap();
    let code = fixtures.otp("otp@example.com");
    let token = anonymous.sign_in("otp@example.com", &code).unwrap();
    let signed_in = HttpCommunityApi::new(base, UreqCommunityTransport::new(), move || {
        Some(token.clone())
    });
    let profile = signed_in.me().unwrap();
    assert_eq!(profile.id, "acct-otp");
    assert_eq!(profile.email, "otp@example.com");
    assert_eq!(profile.psn.as_deref(), Some("Otp_Driver"));
}
