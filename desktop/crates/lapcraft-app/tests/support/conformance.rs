use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex};

use lapcraft_app::UreqCommunityTransport;
use lapcraft_community::{
    AccountProfile, BoardLap, BoardPage, BoardSort, BrowseQuery, CommunityApi, CommunityError,
    FetchedLap, HttpCommunityApi, download_clip_to_file,
};
use lapcraft_formats::{EventTag, LapOrigin};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::temp_file_path;

#[derive(Clone, Debug, Deserialize)]
pub struct ConformanceStep {
    #[serde(rename = "as")]
    pub actor: String,
    pub call: String,
    #[serde(default)]
    pub args: Map<String, Value>,
    pub expect: Value,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConformanceCase {
    pub id: String,
    pub steps: Vec<ConformanceStep>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AccountHandle {
    pub id: String,
    pub email: String,
    pub psn: Option<String>,
    pub token: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConformanceLapHandle {
    pub id: String,
    pub owner_id: String,
    pub state: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConformanceStart {
    pub actors: BTreeMap<String, AccountHandle>,
    pub laps: BTreeMap<String, ConformanceLapHandle>,
}

#[derive(Clone, Debug)]
pub struct ConformanceHarness {
    base: String,
    agent: ureq::Agent,
}

impl ConformanceHarness {
    pub fn new(base: String) -> Self {
        let base = base.trim().trim_end_matches('/').to_owned();
        Self {
            base,
            agent: ureq::AgentBuilder::new().build(),
        }
    }

    pub fn cases(&self) -> Vec<ConformanceCase> {
        let response = self.get("/__test/conformance");
        let cases = response
            .get("cases")
            .unwrap_or_else(|| panic!("conformance response missing cases"));
        serde_json::from_value(cases.clone())
            .unwrap_or_else(|error| panic!("bad conformance cases: {error}"))
    }

    pub fn start(&self, case_id: &str) -> ConformanceStart {
        let response = self.post("/__test/conformance/start", &json!({ "id": case_id }));
        serde_json::from_value(response)
            .unwrap_or_else(|error| panic!("bad conformance start for {case_id}: {error}"))
    }

    pub fn otp(&self, email: &str) -> String {
        let response = self.get(&format!("/__test/otp?email={}", encode_query(email)));
        response
            .get("otp")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| panic!("no otp for {email}"))
    }

    pub fn reset(&self) {
        self.post("/__test/reset", &json!({}));
    }

    pub fn create_account(&self, input: Value) -> AccountHandle {
        let response = self.post("/__test/accounts", &input);
        serde_json::from_value(response)
            .unwrap_or_else(|error| panic!("bad account response: {error}"))
    }

    fn get(&self, path: &str) -> Value {
        let url = format!("{}{path}", self.base);
        let result = self.agent.get(&url).call();
        decode_response("GET", path, result)
    }

    fn post(&self, path: &str, body: &Value) -> Value {
        let url = format!("{}{path}", self.base);
        let result = self
            .agent
            .post(&url)
            .set("Content-Type", "application/json")
            .send_string(&body.to_string());
        decode_response("POST", path, result)
    }
}

fn decode_response(method: &str, path: &str, result: Result<ureq::Response, ureq::Error>) -> Value {
    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            panic!("{method} {path} failed: {status} {text}");
        }
        Err(ureq::Error::Transport(error)) => panic!("{method} {path} failed: {error}"),
    };
    let text = response
        .into_string()
        .unwrap_or_else(|error| panic!("{method} {path} unreadable: {error}"));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{method} {path} bad json: {error}: {text}"))
}

pub struct ConformanceSession {
    base: String,
    harness: ConformanceHarness,
    start: ConformanceStart,
    tokens: BTreeMap<String, Arc<Mutex<Option<String>>>>,
}

impl ConformanceSession {
    pub fn new(base: String, harness: ConformanceHarness, start: ConformanceStart) -> Self {
        let base = base.trim().trim_end_matches('/').to_owned();
        let tokens = start
            .actors
            .iter()
            .map(|(actor, handle)| (actor.clone(), Arc::new(Mutex::new(handle.token.clone()))))
            .collect();
        Self {
            base,
            harness,
            start,
            tokens,
        }
    }

    pub fn execute(&self, step: &ConformanceStep) -> Value {
        let api = self.api(&step.actor);
        match step.call.as_str() {
            "me" => settled(api.me(), profile_json),
            "setPsn" => {
                let psn = nullable_string(&step.args, "psn");
                settled(api.set_psn(psn.as_deref()), profile_json)
            }
            "putSettings" => {
                let settings = settings_arg(&step.args);
                settled(api.put_settings(&settings), settings_json)
            }
            "settings" => settled(api.settings(), settings_json),
            "browse" => {
                let query = BrowseQuery {
                    q: required_string(&step.args, "q").to_owned(),
                    sort: board_sort(required_string(&step.args, "sort")),
                    ..BrowseQuery::default()
                };
                settled(api.browse(&query), board_page_json)
            }
            "ownLaps" => settled(api.own_laps(None), board_page_json),
            "fetch" => {
                let lap_id = self.lap_id(&step.args);
                settled(api.fetch(&lap_id), fetched_lap_json)
            }
            "downloadClip" => {
                let lap_id = self.lap_id(&step.args);
                self.download_clip(&api, &lap_id)
            }
            "emailCodeSignIn" => self.email_code_sign_in(&step.actor, &api, step),
            other => panic!("unsupported conformance action {other}"),
        }
    }

    fn api(&self, actor: &str) -> HttpCommunityApi<UreqCommunityTransport> {
        let token = self
            .tokens
            .get(actor)
            .cloned()
            .unwrap_or_else(|| panic!("unknown conformance actor {actor}"));
        HttpCommunityApi::new(
            self.base.clone(),
            UreqCommunityTransport::new(),
            move || token.lock().unwrap().clone(),
        )
    }

    fn download_clip(&self, api: &HttpCommunityApi<UreqCommunityTransport>, lap_id: &str) -> Value {
        let directory = temp_file_path("conformance-clip");
        fs::create_dir_all(&directory).unwrap();
        let target = directory.join("clip.mp4");
        let result = download_clip_to_file(api, lap_id, &target, false, &mut |_, _| {});
        let observed = settled(result, Value::from);
        let _ = fs::remove_dir_all(&directory);
        observed
    }

    fn email_code_sign_in(
        &self,
        actor: &str,
        api: &HttpCommunityApi<UreqCommunityTransport>,
        step: &ConformanceStep,
    ) -> Value {
        let email = required_string(&step.args, "email");
        if let Err(error) = api.request_code(email) {
            return error_json(&error);
        }
        let code = self.harness.otp(email);
        match api.sign_in(email, &code) {
            Ok(token) => {
                let cell = self
                    .tokens
                    .get(actor)
                    .unwrap_or_else(|| panic!("unknown conformance actor {actor}"));
                *cell.lock().unwrap() = Some(token);
                json!({ "ok": true })
            }
            Err(error) => error_json(&error),
        }
    }

    fn lap_id(&self, args: &Map<String, Value>) -> String {
        let handle = required_string(args, "lap");
        self.start
            .laps
            .get(handle)
            .unwrap_or_else(|| panic!("unknown conformance lap {handle}"))
            .id
            .clone()
    }
}

fn settled<T>(result: Result<T, CommunityError>, on_ok: impl FnOnce(T) -> Value) -> Value {
    match result {
        Ok(value) => json!({ "ok": on_ok(value) }),
        Err(error) => error_json(&error),
    }
}

fn error_json(error: &CommunityError) -> Value {
    match error.code() {
        Some(code) => json!({ "refused": { "code": code } }),
        None => json!({ "failed": true }),
    }
}

fn profile_json(profile: AccountProfile) -> Value {
    json!({
        "id": profile.id,
        "email": profile.email,
        "psn": profile.psn,
    })
}

fn settings_json(settings: BTreeMap<String, String>) -> Value {
    json!(settings)
}

fn board_page_json(page: BoardPage) -> Value {
    let laps: Vec<Value> = page.laps.into_iter().map(board_lap_json).collect();
    json!({ "laps": laps, "next": page.next })
}

fn board_lap_json(lap: BoardLap) -> Value {
    json!({
        "id": lap.id,
        "lapTimeMs": lap.lap_time_ms,
        "trackId": lap.track_id,
        "trackLabel": lap.track_label,
        "carName": lap.car_name,
        "driverPsnId": lap.driver_psn_id,
        "driverCountry": lap.driver_country,
        "capturedAt": lap.captured_at,
        "publishedAt": lap.published_at,
        "event": lap.event.map(event_json),
        "hasClip": lap.has_clip,
    })
}

fn event_json(event: EventTag) -> Value {
    json!({
        "id": event.id,
        "kind": event.kind.wire(),
        "label": event.label,
        "startMs": event.start_ms,
        "endMs": event.end_ms,
    })
}

fn fetched_lap_json(lap: FetchedLap) -> Value {
    let telemetry = String::from_utf8_lossy(&lap.telemetry).into_owned();
    json!({
        "id": lap.id,
        "trackLabel": lap.record.track_label,
        "driverPsnId": lap.record.driver_psn_id,
        "origin": origin_wire(lap.record.origin),
        "telemetry": telemetry,
    })
}

fn origin_wire(origin: LapOrigin) -> &'static str {
    match origin {
        LapOrigin::Captured => "captured",
        LapOrigin::Fetched => "fetched",
    }
}

fn required_string<'a>(args: &'a Map<String, Value>, name: &str) -> &'a str {
    let value = args
        .get(name)
        .unwrap_or_else(|| panic!("missing argument {name}"));
    value
        .as_str()
        .unwrap_or_else(|| panic!("argument {name} must be a string"))
}

fn nullable_string(args: &Map<String, Value>, name: &str) -> Option<String> {
    let value = args
        .get(name)
        .unwrap_or_else(|| panic!("missing argument {name}"));
    if value.is_null() {
        None
    } else {
        Some(
            value
                .as_str()
                .unwrap_or_else(|| panic!("argument {name} must be a string or null"))
                .to_owned(),
        )
    }
}

fn settings_arg(args: &Map<String, Value>) -> BTreeMap<String, String> {
    let value = args
        .get("settings")
        .unwrap_or_else(|| panic!("missing argument settings"));
    let object = value
        .as_object()
        .unwrap_or_else(|| panic!("argument settings must be an object"));
    object
        .iter()
        .map(|(key, value)| {
            let text = value
                .as_str()
                .unwrap_or_else(|| panic!("setting {key} must be a string"));
            (key.clone(), text.to_owned())
        })
        .collect()
}

fn board_sort(wire: &str) -> BoardSort {
    match wire {
        "fastest" => BoardSort::Fastest,
        "newest" => BoardSort::Newest,
        other => panic!("unsupported board sort {other}"),
    }
}

fn encode_query(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(*byte));
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}
