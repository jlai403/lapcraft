#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};

use lapcraft_community::{DownloadResponse, HttpRequest, HttpResponse, HttpTransport};
use lapcraft_formats::{EventKind, EventTag, LapRecord, TyreCompound};

pub fn sample_record() -> LapRecord {
    LapRecord {
        schema_version: 3,
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        lap_time_ms: 95_842,
        lap_time_source: lapcraft_formats::LapTimeSource::Reported,
        track_id: "suzuka".to_owned(),
        track_label: "Suzuka Circuit".to_owned(),
        car_code: 3529,
        car_name: "Dallara SF23".to_owned(),
        start_tick_nanos: 1_000,
        end_tick_nanos: 95_843_000_000,
        sample_rate_hz: 60,
        lead_in_ms: 0,
        driver_psn_id: Some("driver_one".to_owned()),
        driver_country: Some("GB".to_owned()),
        event: Some(EventTag {
            id: "daily-1".to_owned(),
            kind: EventKind::Daily,
            label: "Daily Race A".to_owned(),
            series: None,
            round: None,
            car_class: None,
            auto: false,
            start_ms: Some(1_700_000_000_000),
            end_ms: Some(1_700_003_600_000),
        }),
        tyre: Some(TyreCompound::RacingSoft),
        tcs: Some(2),
        brake_balance: Some(-1),
        lap_count: 0,
        origin: lapcraft_formats::LapOrigin::Captured,
        published: None,
    }
}

pub fn lap_body_json(
    id: &str,
    published_at: &str,
    telemetry_sha: &str,
    telemetry_bytes: u64,
) -> String {
    format!(
        r#"{{"id":"{id}","state":"published","check":{{"status":"ok"}},"lapTimeMs":95842,"spanMs":95842,"sampleRateHz":60,"trackId":"suzuka","trackLabel":"Suzuka Circuit","carCode":3529,"carName":"Dallara SF23","driverPsnId":"other_driver","driverCountry":"JP","capturedAt":"2026-12-11T20:00:00.000Z","tyre":"RS","tcs":2,"brakeBalance":-1,"event":{{"id":"daily-1","kind":"daily","label":"Daily Race A","startMs":1700000000000,"endMs":1700003600000}},"telemetry":{{"sha256":"{telemetry_sha}","bytes":{telemetry_bytes}}},"publishedAt":"{published_at}"}}"#
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeReply {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl FakeReply {
    pub fn json(status: u16, body: impl Into<String>) -> Self {
        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_owned(), "application/json".to_owned());
        Self {
            status,
            headers,
            body: body.into().into_bytes(),
        }
    }

    pub fn ok(body: impl Into<String>) -> Self {
        Self::json(200, body)
    }

    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: BTreeMap::new(),
            body: Vec::new(),
        }
    }

    pub fn auth(token: &str) -> Self {
        let mut reply = Self::json(200, "{}");
        reply
            .headers
            .insert("set-auth-token".to_owned(), token.to_owned());
        reply
    }

    pub fn download(status: u16, headers: &[(&str, &str)], body: impl AsRef<[u8]>) -> Self {
        let headers = headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Self {
            status,
            headers,
            body: body.as_ref().to_vec(),
        }
    }
}

#[derive(Default)]
struct TransportState {
    replies: VecDeque<Result<FakeReply, String>>,
    requests: Vec<HttpRequest>,
    streamed: Vec<Vec<u8>>,
}

#[derive(Clone, Default)]
pub struct FakeTransport {
    state: Arc<Mutex<TransportState>>,
}

impl FakeTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reply(&self, reply: FakeReply) {
        self.state.lock().unwrap().replies.push_back(Ok(reply));
    }

    pub fn json(&self, status: u16, body: impl Into<String>) {
        self.reply(FakeReply::json(status, body));
    }

    pub fn ok(&self, body: impl Into<String>) {
        self.json(200, body);
    }

    pub fn empty(&self, status: u16) {
        self.reply(FakeReply::empty(status));
    }

    pub fn auth(&self, token: &str) {
        self.reply(FakeReply::auth(token));
    }

    pub fn download(&self, reply: FakeReply) {
        self.reply(reply);
    }

    pub fn fail(&self, message: &str) {
        self.state
            .lock()
            .unwrap()
            .replies
            .push_back(Err(message.to_owned()));
    }

    pub fn requests(&self) -> Vec<HttpRequest> {
        self.state.lock().unwrap().requests.clone()
    }

    pub fn request(&self, index: usize) -> HttpRequest {
        self.state.lock().unwrap().requests[index].clone()
    }

    pub fn last_request(&self) -> HttpRequest {
        let state = self.state.lock().unwrap();
        state.requests.last().unwrap().clone()
    }

    pub fn streamed(&self) -> Vec<Vec<u8>> {
        self.state.lock().unwrap().streamed.clone()
    }

    fn next_reply(&self) -> Result<FakeReply, String> {
        self.state
            .lock()
            .unwrap()
            .replies
            .pop_front()
            .unwrap_or_else(|| Err("no fake reply queued".to_owned()))
    }
}

impl HttpTransport for FakeTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.state.lock().unwrap().requests.push(request.clone());
        let reply = self.next_reply()?;
        Ok(HttpResponse {
            status: reply.status,
            headers: reply.headers,
            body: reply.body,
        })
    }

    fn send_stream(
        &self,
        request: &HttpRequest,
        body: &mut dyn Read,
    ) -> Result<HttpResponse, String> {
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 3];
        loop {
            let read = body.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&buffer[..read]);
        }
        let mut stored = request.clone();
        stored.body = bytes.clone();
        {
            let mut state = self.state.lock().unwrap();
            state.requests.push(stored);
            state.streamed.push(bytes);
        }
        let reply = self.next_reply()?;
        Ok(HttpResponse {
            status: reply.status,
            headers: reply.headers,
            body: reply.body,
        })
    }

    fn download(&self, request: &HttpRequest) -> Result<DownloadResponse, String> {
        self.state.lock().unwrap().requests.push(request.clone());
        let reply = self.next_reply()?;
        Ok(DownloadResponse {
            status: reply.status,
            headers: reply.headers,
            body: Box::new(Cursor::new(reply.body)),
        })
    }
}

pub fn json_value(bytes: &[u8]) -> serde_json::Value {
    serde_json::from_slice(bytes).unwrap()
}
