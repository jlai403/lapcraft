mod support;

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use lapcraft_community::{
    BrowseQuery, ClipDownload, ClipPart, ClipSink, CommunityApi, CommunityError, DownloadResponse,
    HttpCommunityApi, HttpRequest, HttpResponse, HttpTransport, download_clip_to_file, sha256_hex,
};
use lapcraft_formats::EventKind;
use support::{FakeReply, FakeTransport, lap_body_json, sample_record};

struct VecSink {
    bytes: Vec<u8>,
    resets: usize,
}

impl VecSink {
    fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: bytes.to_vec(),
            resets: 0,
        }
    }
}

impl ClipSink for VecSink {
    fn reset(&mut self) -> Result<(), String> {
        self.resets += 1;
        self.bytes.clear();
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

fn api_with(transport: &FakeTransport) -> HttpCommunityApi<FakeTransport> {
    HttpCommunityApi::new("https://api.example.test/", transport.clone(), || {
        Some("token".to_owned())
    })
}

#[test]
fn me_reads_profile_with_bearer_and_trimmed_root() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"id":"a","email":"driver@example.com","psn":"Skino"}"#);
    let api = api_with(&transport);
    let profile = api.me().unwrap();
    assert_eq!(profile.email, "driver@example.com");
    assert_eq!(profile.psn.as_deref(), Some("Skino"));
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(request.url, "https://api.example.test/v1/me");
    assert_eq!(request.header("Accept"), Some("application/json"));
    assert_eq!(request.header("Authorization"), Some("Bearer token"));
    assert_eq!(api.root(), "https://api.example.test");
}

#[test]
fn requests_omit_bearer_when_no_token_is_available() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"id":"a","email":"driver@example.com","psn":null}"#);
    let api = HttpCommunityApi::new(
        "https://api.example.test",
        transport.clone(),
        || -> Option<String> { None },
    );
    api.me().unwrap();
    assert_eq!(transport.last_request().header("Authorization"), None);
}

#[test]
fn token_is_read_per_request() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"id":"a","email":"driver@example.com","psn":null}"#);
    transport.ok(r#"{"id":"a","email":"driver@example.com","psn":"New"}"#);
    let token = Arc::new(Mutex::new(Some("first".to_owned())));
    let token_for_api = token.clone();
    let api = HttpCommunityApi::new("https://api.example.test", transport.clone(), move || {
        token_for_api.lock().unwrap().clone()
    });
    api.me().unwrap();
    *token.lock().unwrap() = Some("second".to_owned());
    let profile = api.me().unwrap();
    assert_eq!(profile.psn.as_deref(), Some("New"));
    let requests = transport.requests();
    assert_eq!(requests[0].header("Authorization"), Some("Bearer first"));
    assert_eq!(requests[1].header("Authorization"), Some("Bearer second"));
}

#[test]
fn request_code_posts_email_and_sign_in_type() {
    let transport = FakeTransport::new();
    transport.ok("{}");
    let api = api_with(&transport);
    api.request_code("driver@example.com").unwrap();
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(
        request.url,
        "https://api.example.test/api/auth/email-otp/send-verification-otp"
    );
    assert_eq!(request.header("Content-Type"), Some("application/json"));
    assert_eq!(request.header("Authorization"), Some("Bearer token"));
    let body = support::json_value(&request.body);
    assert_eq!(body["email"], "driver@example.com");
    assert_eq!(body["type"], "sign-in");
}

#[test]
fn sign_in_reads_set_auth_token_header_or_json_token() {
    let transport = FakeTransport::new();
    transport.auth("header-token");
    transport.ok(r#"{"token":"json-token"}"#);
    let api = api_with(&transport);
    assert_eq!(
        api.sign_in("driver@example.com", "123456").unwrap(),
        "header-token"
    );
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(
        request.url,
        "https://api.example.test/api/auth/sign-in/email-otp"
    );
    let body = support::json_value(&request.body);
    assert_eq!(body["email"], "driver@example.com");
    assert_eq!(body["otp"], "123456");
    assert_eq!(
        api.sign_in("driver@example.com", "654321").unwrap(),
        "json-token"
    );
}

#[test]
fn sign_in_without_token_fails_with_android_message() {
    let transport = FakeTransport::new();
    transport.ok("{}");
    let api = api_with(&transport);
    let error = api.sign_in("driver@example.com", "123456").unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("The server signed in but returned no token.".to_owned())
    );
}

#[test]
fn sign_out_posts_to_better_auth_and_maps_errors() {
    let transport = FakeTransport::new();
    transport.empty(200);
    transport.json(401, r#"{"code":"unauthorized"}"#);
    let api = api_with(&transport);
    api.sign_out().unwrap();
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url, "https://api.example.test/api/auth/sign-out");
    assert_eq!(request.header("Authorization"), Some("Bearer token"));
    assert_eq!(api.sign_out().unwrap_err(), CommunityError::Unauthorized);
}

#[test]
fn set_psn_sends_value_and_clears_with_null() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"id":"a","email":"driver@example.com","psn":"Skino2024"}"#);
    transport.ok(r#"{"id":"a","email":"driver@example.com","psn":null}"#);
    let api = api_with(&transport);
    let profile = api.set_psn(Some("Skino2024")).unwrap();
    assert_eq!(profile.psn.as_deref(), Some("Skino2024"));
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "PUT");
    assert_eq!(request.url, "https://api.example.test/v1/me");
    assert_eq!(support::json_value(&request.body)["psn"], "Skino2024");
    let cleared = api.set_psn(None).unwrap();
    assert_eq!(cleared.psn, None);
    assert!(support::json_value(&transport.request(1).body)["psn"].is_null());
}

#[test]
fn settings_get_and_put_round_trip_maps() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"settings":{"imperial_units":"true","chart_window_seconds":"5"}}"#);
    transport.ok(r#"{"settings":{"imperial_units":"false"}}"#);
    let api = api_with(&transport);
    let settings = api.settings().unwrap();
    assert_eq!(
        settings.get("imperial_units").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        settings.get("chart_window_seconds").map(String::as_str),
        Some("5")
    );
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(request.url, "https://api.example.test/v1/me/settings");
    let mut values = BTreeMap::new();
    values.insert("imperial_units".to_owned(), "false".to_owned());
    let updated = api.put_settings(&values).unwrap();
    assert_eq!(updated, values);
    let put = transport.request(1);
    assert_eq!(put.method.as_str(), "PUT");
    assert_eq!(put.url, "https://api.example.test/v1/me/settings");
    assert_eq!(
        support::json_value(&put.body),
        serde_json::json!({"settings": {"imperial_units": "false"}})
    );
}

#[test]
fn browse_sends_all_filters_and_reads_page() {
    let transport = FakeTransport::new();
    transport.ok(
        r#"{"laps":[{"id":"l1","lapTimeMs":95842,"trackId":"suzuka","trackLabel":"Suzuka Circuit","carName":"Dallara SF23","driverPsnId":"Skino","driverCountry":"GB","capturedAt":"2026-12-11T20:00:00.000Z","publishedAt":"2026-12-11T20:00:10.000Z","event":null,"hasClip":false}],"next":"fastest~95842~l1"}"#,
    );
    let api = api_with(&transport);
    let query = BrowseQuery {
        q: "suzuka circuit".to_owned(),
        kind: Some(EventKind::Daily),
        track_id: Some("suzuka".to_owned()),
        car_name: Some("Dallara SF23".to_owned()),
        sort: lapcraft_community::BoardSort::Fastest,
        cursor: Some("fastest~1~l0".to_owned()),
        limit: Some(30),
    };
    let page = api.browse(&query).unwrap();
    assert_eq!(page.laps.len(), 1);
    assert_eq!(page.laps[0].track_label, "Suzuka Circuit");
    assert_eq!(page.laps[0].driver_country.as_deref(), Some("GB"));
    assert_eq!(page.next.as_deref(), Some("fastest~95842~l1"));
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(
        request.url,
        "https://api.example.test/v1/community/laps?q=suzuka+circuit&kind=daily&track=suzuka&car=Dallara+SF23&sort=fastest&cursor=fastest~1~l0&limit=30"
    );
}

#[test]
fn browse_omits_blank_search_and_defaults_sort_to_fastest() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"laps":[],"next":null}"#);
    let api = api_with(&transport);
    let page = api
        .browse(&BrowseQuery {
            q: "   ".to_owned(),
            ..BrowseQuery::default()
        })
        .unwrap();
    assert!(page.laps.is_empty());
    assert_eq!(page.next, None);
    assert_eq!(
        transport.last_request().url,
        "https://api.example.test/v1/community/laps?sort=fastest"
    );
}

#[test]
fn browse_encodes_kind_and_newest_sort() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"laps":[],"next":null}"#);
    let api = api_with(&transport);
    api.browse(&BrowseQuery {
        kind: Some(EventKind::Championship),
        sort: lapcraft_community::BoardSort::Newest,
        ..BrowseQuery::default()
    })
    .unwrap();
    assert_eq!(
        transport.last_request().url,
        "https://api.example.test/v1/community/laps?kind=championship&sort=newest"
    );
}

#[test]
fn create_draft_maps_record_and_treats_conflict_as_idempotent_success() {
    let transport = FakeTransport::new();
    transport.json(201, r#"{"id":"lap-1"}"#);
    transport.json(409, r#"{"code":"conflict","current":"draft"}"#);
    let api = api_with(&transport);
    let record = sample_record();
    api.create_draft(&record, "lap-1").unwrap();
    api.create_draft(&record, "lap-1").unwrap();
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url, "https://api.example.test/v1/laps");
    let body = support::json_value(&request.body);
    assert_eq!(body["id"], "lap-1");
    assert_eq!(body["trackId"], "suzuka");
    assert_eq!(body["tyre"], "RS");
}

#[test]
fn create_draft_maps_validation_refusal() {
    let transport = FakeTransport::new();
    transport.json(
        400,
        r#"{"code":"invalid_request","fields":[{"field":"trackId","code":"too_long"}]}"#,
    );
    let api = api_with(&transport);
    let error = api.create_draft(&sample_record(), "lap-1").unwrap_err();
    assert!(matches!(
        error,
        CommunityError::Validation { ref fields, .. } if fields[0].field == "trackId"
    ));
    assert_eq!(error.display_message(), "The lap data was rejected.");
}

#[test]
fn upload_telemetry_sends_octets_and_tick_window_only_when_present() {
    let transport = FakeTransport::new();
    transport.ok("{}");
    transport.ok("{}");
    let api = api_with(&transport);
    let mut record = sample_record();
    api.upload_telemetry(&record, "lap-1", &[0x47, 0x37])
        .unwrap();
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "PUT");
    assert_eq!(
        request.url,
        "https://api.example.test/v1/laps/lap-1/telemetry?startTickNanos=1000&endTickNanos=95843000000"
    );
    assert_eq!(
        request.header("Content-Type"),
        Some("application/octet-stream")
    );
    assert_eq!(request.body, vec![0x47, 0x37]);
    record.end_tick_nanos = record.start_tick_nanos;
    api.upload_telemetry(&record, "lap-1", &[1]).unwrap();
    assert_eq!(
        transport.request(1).url,
        "https://api.example.test/v1/laps/lap-1/telemetry"
    );
}

#[test]
fn publish_posts_and_reads_published_lap() {
    let transport = FakeTransport::new();
    let body = lap_body_json("lap-1", "2026-12-12T00:00:00Z", &"a".repeat(64), 10);
    transport.ok(body);
    let api = api_with(&transport);
    let published = api.publish("lap-1").unwrap();
    assert_eq!(published.id, "lap-1");
    assert_eq!(
        published.published_at.as_deref(),
        Some("2026-12-12T00:00:00Z")
    );
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(
        request.url,
        "https://api.example.test/v1/laps/lap-1/publish"
    );
    assert_eq!(request.header("Content-Type"), Some("application/json"));
    assert_eq!(support::json_value(&request.body), serde_json::json!({}));
}

#[test]
fn fetch_metadata_and_publish_status_read_lap() {
    let transport = FakeTransport::new();
    let body = lap_body_json("lap-1", "2026-12-12T00:00:00Z", &"a".repeat(64), 10);
    transport.ok(body.clone());
    transport.ok(body);
    let api = api_with(&transport);
    let metadata = api.fetch_metadata("lap-1").unwrap();
    assert_eq!(metadata.id, "lap-1");
    assert_eq!(metadata.state, "published");
    assert_eq!(metadata.telemetry.unwrap().bytes, 10);
    assert_eq!(transport.request(0).method.as_str(), "GET");
    assert_eq!(
        transport.request(0).url,
        "https://api.example.test/v1/laps/lap-1"
    );
    let status = api.publish_status("lap-1").unwrap();
    assert_eq!(status.published_at.as_deref(), Some("2026-12-12T00:00:00Z"));
    assert_eq!(
        transport.request(1).url,
        "https://api.example.test/v1/laps/lap-1"
    );
}

#[test]
fn unpublish_deletes_and_treats_not_found_as_success() {
    let transport = FakeTransport::new();
    transport.empty(204);
    transport.json(404, r#"{"code":"not_found"}"#);
    let api = api_with(&transport);
    api.unpublish("lap-1").unwrap();
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "DELETE");
    assert_eq!(request.url, "https://api.example.test/v1/laps/lap-1");
    api.unpublish("lap-1").unwrap();
}

#[test]
fn unpublish_maps_other_refusals() {
    let transport = FakeTransport::new();
    transport.json(401, "");
    let api = api_with(&transport);
    assert_eq!(
        api.unpublish("lap-1").unwrap_err(),
        CommunityError::Unauthorized
    );
}

#[test]
fn clip_endpoints_send_paths_bodies_and_stream_parts() {
    let transport = FakeTransport::new();
    transport.json(
        201,
        r#"{"uploadId":"u 1","partBytes":8388608,"maxBytes":524288000}"#,
    );
    transport.ok(r#"{"partNumber":1,"etag":"etag-1"}"#);
    transport.ok(r#"{"bytes":3}"#);
    let api = api_with(&transport);

    let ticket = api.begin_clip("lap-1", 1234).unwrap();
    assert_eq!(ticket.upload_id, "u 1");
    assert_eq!(ticket.part_bytes, 8_388_608);
    assert_eq!(ticket.max_bytes, 524_288_000);
    let begin = transport.request(0);
    assert_eq!(begin.method.as_str(), "POST");
    assert_eq!(begin.url, "https://api.example.test/v1/laps/lap-1/clip");
    assert_eq!(
        support::json_value(&begin.body),
        serde_json::json!({"bytes": 1234})
    );

    let part = api.put_clip_part("lap-1", "u 1", 1, 0, &[1, 2, 3]).unwrap();
    assert_eq!(
        part,
        ClipPart {
            part_number: 1,
            etag: "etag-1".to_owned(),
        }
    );
    let put = transport.request(1);
    assert_eq!(put.method.as_str(), "PUT");
    assert_eq!(
        put.url,
        "https://api.example.test/v1/laps/lap-1/clip/parts/1?uploadId=u+1"
    );
    assert_eq!(put.header("Content-Type"), Some("application/octet-stream"));
    assert_eq!(put.header("Content-Length"), Some("3"));
    assert_eq!(transport.streamed(), vec![vec![1, 2, 3]]);

    let receipt = api.complete_clip("lap-1", "u 1", &[part], 3).unwrap();
    assert_eq!(receipt, 3);
    let complete = transport.request(2);
    assert_eq!(complete.method.as_str(), "POST");
    assert_eq!(
        complete.url,
        "https://api.example.test/v1/laps/lap-1/clip/complete"
    );
    let body = support::json_value(&complete.body);
    assert_eq!(body["uploadId"], "u 1");
    assert_eq!(body["bytes"], 3);
    assert_eq!(body["parts"][0]["partNumber"], 1);
    assert_eq!(body["parts"][0]["etag"], "etag-1");
}

#[test]
fn download_clip_writes_full_body_and_reports_progress() {
    let transport = FakeTransport::new();
    transport.download(FakeReply::download(
        200,
        &[("Content-Length", "10")],
        "clip-bytes",
    ));
    let api = api_with(&transport);
    let mut sink = VecSink::new(&[]);
    let mut progress = Vec::new();
    let receipt = api
        .download_clip("lap-1", 0, &mut sink, &mut |written, total| {
            progress.push((written, total));
        })
        .unwrap();
    assert_eq!(
        receipt,
        ClipDownload {
            written: 10,
            total_bytes: Some(10),
            resumed: false,
        }
    );
    assert_eq!(sink.bytes, b"clip-bytes");
    assert_eq!(sink.resets, 0);
    assert_eq!(progress, vec![(10, 10)]);
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(request.url, "https://api.example.test/v1/laps/lap-1/clip");
    assert_eq!(request.header("Accept"), Some("video/mp4"));
    assert_eq!(request.header("Authorization"), Some("Bearer token"));
    assert_eq!(request.header("Range"), None);
}

#[test]
fn download_clip_resumes_with_range_header_and_cumulative_progress() {
    let transport = FakeTransport::new();
    transport.download(FakeReply::download(
        206,
        &[("Content-Range", "bytes 4-9/10")],
        "bytes!",
    ));
    let api = api_with(&transport);
    let mut sink = VecSink::new(b"clip");
    let mut progress = Vec::new();
    let receipt = api
        .download_clip("lap-1", 4, &mut sink, &mut |downloaded, total| {
            progress.push((downloaded, total));
        })
        .unwrap();
    assert_eq!(
        receipt,
        ClipDownload {
            written: 6,
            total_bytes: Some(10),
            resumed: true,
        }
    );
    assert_eq!(sink.bytes, b"clipbytes!");
    assert_eq!(sink.resets, 0);
    assert_eq!(progress, vec![(10, 10)]);
    assert_eq!(transport.last_request().header("Range"), Some("bytes=4-"));
}

#[test]
fn download_clip_rejects_mismatched_or_missing_content_range() {
    let transport = FakeTransport::new();
    transport.download(FakeReply::download(
        206,
        &[("Content-Range", "bytes 2-7/10")],
        "bytes!",
    ));
    transport.download(FakeReply::download(206, &[], "bytes!"));
    let api = api_with(&transport);
    let mut sink = VecSink::new(b"clip");
    let mut progress = Vec::new();
    let error = api
        .download_clip("lap-1", 4, &mut sink, &mut |downloaded, total| {
            progress.push((downloaded, total));
        })
        .unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("The server returned an invalid replay range.".to_owned())
    );
    assert_eq!(sink.bytes, b"clip");
    assert_eq!(sink.resets, 0);
    assert!(progress.is_empty());
    let error = api
        .download_clip("lap-1", 4, &mut sink, &mut |downloaded, total| {
            progress.push((downloaded, total));
        })
        .unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("The server returned an invalid replay range.".to_owned())
    );
    assert_eq!(sink.bytes, b"clip");
    assert!(progress.is_empty());
}

#[test]
fn download_clip_finalizes_resume_when_complete_temp_gets_416() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let target = std::env::temp_dir().join(format!(
        "lapcraft-community-416-{}-{nanos}-replay.mp4",
        std::process::id()
    ));
    let temp = PathBuf::from(format!("{}.tmp", target.display()));
    let backup = PathBuf::from(format!("{}.bak", target.display()));
    fs::write(&temp, b"abcdef").unwrap();
    fs::write(&target, b"old").unwrap();
    let transport = FakeTransport::new();
    transport.download(FakeReply::download(
        416,
        &[("Content-Range", "bytes */6")],
        "",
    ));
    let api = api_with(&transport);
    let bytes = download_clip_to_file(&api, "lap-1", &target, true, &mut |_, _| {}).unwrap();
    assert_eq!(bytes, 6);
    assert_eq!(fs::read(&target).unwrap(), b"abcdef");
    assert!(!temp.exists());
    assert!(!backup.exists());
    assert_eq!(transport.last_request().header("Range"), Some("bytes=6-"));
    let _ = fs::remove_file(&target);
    let _ = fs::remove_file(&temp);
    let _ = fs::remove_file(&backup);
}

#[test]
fn download_clip_reports_mid_stream_read_failure() {
    struct ChunkThenError {
        first: Option<Vec<u8>>,
        error: Option<String>,
    }

    impl Read for ChunkThenError {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if let Some(first) = self.first.take() {
                let count = first.len().min(buffer.len());
                buffer[..count].copy_from_slice(&first[..count]);
                if count < first.len() {
                    self.first = Some(first[count..].to_vec());
                }
                return Ok(count);
            }
            if let Some(error) = self.error.take() {
                return Err(io::Error::other(error));
            }
            Ok(0)
        }
    }

    struct FailingDownloadTransport;

    impl HttpTransport for FailingDownloadTransport {
        fn send(&self, _request: &HttpRequest) -> Result<HttpResponse, String> {
            Err("not used".to_owned())
        }

        fn download(&self, _request: &HttpRequest) -> Result<DownloadResponse, String> {
            let mut headers = BTreeMap::new();
            headers.insert("Content-Length".to_owned(), "10".to_owned());
            Ok(DownloadResponse {
                status: 200,
                headers,
                body: Box::new(ChunkThenError {
                    first: Some(b"abc".to_vec()),
                    error: Some("connection reset".to_owned()),
                }),
            })
        }
    }

    let api = HttpCommunityApi::new("https://api.example.test", FailingDownloadTransport, || {
        Some("token".to_owned())
    });
    let mut sink = VecSink::new(&[]);
    let mut progress = Vec::new();
    let error = api
        .download_clip("lap-1", 0, &mut sink, &mut |downloaded, total| {
            progress.push((downloaded, total));
        })
        .unwrap_err();
    assert_eq!(
        error,
        CommunityError::Unavailable("connection reset".to_owned())
    );
    assert_eq!(sink.bytes, b"abc");
    assert_eq!(sink.resets, 0);
    assert_eq!(progress, vec![(3, 10)]);
}

#[test]
fn invalid_server_ids_are_rejected_before_transport() {
    let transport = FakeTransport::new();
    let api = api_with(&transport);
    let invalid = "lap/../escape";
    let record = sample_record();
    assert!(api.create_draft(&record, invalid).is_err());
    assert!(api.upload_telemetry(&record, invalid, &[1]).is_err());
    assert!(api.publish(invalid).is_err());
    assert!(api.fetch_metadata(invalid).is_err());
    assert!(api.fetch_telemetry(invalid).is_err());
    assert!(api.begin_clip(invalid, 1).is_err());
    assert!(api.put_clip_part(invalid, "upload-1", 1, 0, &[1]).is_err());
    assert!(api.complete_clip(invalid, "upload-1", &[], 0).is_err());
    let mut sink = VecSink::new(&[]);
    assert!(
        api.download_clip(invalid, 0, &mut sink, &mut |_, _| {})
            .is_err()
    );
    assert!(api.unpublish(invalid).is_err());
    assert_eq!(
        api.fetch_metadata(invalid).unwrap_err(),
        CommunityError::Failed("The lap id is not valid.".to_owned())
    );
    assert!(transport.requests().is_empty());
}

#[test]
fn download_clip_resets_sink_when_server_ignores_range() {
    let transport = FakeTransport::new();
    transport.download(FakeReply::download(
        200,
        &[("Content-Length", "10")],
        "clip-bytes",
    ));
    let api = api_with(&transport);
    let mut sink = VecSink::new(b"clip");
    let receipt = api
        .download_clip("lap-1", 4, &mut sink, &mut |_, _| {})
        .unwrap();
    assert_eq!(
        receipt,
        ClipDownload {
            written: 10,
            total_bytes: Some(10),
            resumed: false,
        }
    );
    assert_eq!(sink.bytes, b"clip-bytes");
    assert_eq!(sink.resets, 1);
    assert_eq!(transport.last_request().header("Range"), Some("bytes=4-"));
}

#[test]
fn download_clip_maps_error_without_touching_sink() {
    let transport = FakeTransport::new();
    transport.json(404, r#"{"code":"not_found"}"#);
    let api = api_with(&transport);
    let mut sink = VecSink::new(b"existing");
    let error = api
        .download_clip("lap-1", 0, &mut sink, &mut |_, _| {})
        .unwrap_err();
    assert_eq!(error, CommunityError::NotFound);
    assert_eq!(sink.bytes, b"existing");
    assert_eq!(sink.resets, 0);
}

#[test]
fn error_mapping_matches_android_codes_and_messages() {
    let transport = FakeTransport::new();
    transport.empty(401);
    transport.json(403, r#"{"code":"account_suspended"}"#);
    transport.json(404, r#"{"code":"not_found"}"#);
    transport.json(
        400,
        r#"{"code":"invalid_request","fields":[{"field":"body","code":"invalid_json"}]}"#,
    );
    transport.json(422, r#"{"code":"bad_telemetry","reason":"bad_magic"}"#);
    transport.json(429, r#"{"code":"rate_limited","retryAfterSec":30}"#);
    transport.json(418, r#"{"code":"teapot"}"#);
    transport.empty(500);
    let api = api_with(&transport);

    let unauthorized = api.me().unwrap_err();
    assert_eq!(unauthorized, CommunityError::Unauthorized);
    assert_eq!(
        unauthorized.display_message(),
        "Sign in to the community again."
    );

    let suspended = api.me().unwrap_err();
    assert_eq!(suspended, CommunityError::AccountSuspended);
    assert_eq!(suspended.display_message(), "This account is suspended.");

    let not_found = api.me().unwrap_err();
    assert_eq!(not_found, CommunityError::NotFound);
    assert_eq!(not_found.display_message(), "That lap is not available.");

    let validation = api.me().unwrap_err();
    assert_eq!(
        validation,
        CommunityError::Validation {
            fields: vec![lapcraft_community::FieldIssue {
                field: "body".to_owned(),
                code: "invalid_json".to_owned(),
            }],
            reason: None,
        }
    );
    assert_eq!(validation.display_message(), "The lap data was rejected.");

    let telemetry = api.me().unwrap_err();
    assert_eq!(telemetry.code(), Some("bad_telemetry"));
    assert_eq!(
        telemetry.display_message(),
        "The telemetry did not pass the check, so the lap is unlisted."
    );
    assert_eq!(
        telemetry,
        CommunityError::Refused {
            code: "bad_telemetry".to_owned(),
            reason: Some("bad_magic".to_owned()),
        }
    );

    let rate_limited = api.me().unwrap_err();
    assert_eq!(
        rate_limited.display_message(),
        "Too many requests. Wait a minute."
    );

    let unknown = api.me().unwrap_err();
    assert_eq!(unknown.code(), Some("teapot"));
    assert_eq!(
        unknown.display_message(),
        "The community refused the request (teapot)."
    );

    let internal = api.me().unwrap_err();
    assert_eq!(internal.code(), Some("internal"));
    assert_eq!(
        internal.display_message(),
        "The community refused the request (internal)."
    );
}

#[test]
fn transport_failures_are_unavailable_errors() {
    let transport = FakeTransport::new();
    transport.fail("connection refused");
    transport.fail("");
    let api = api_with(&transport);
    let first = api.me().unwrap_err();
    assert_eq!(
        first,
        CommunityError::Unavailable("connection refused".to_owned())
    );
    assert_eq!(first.display_message(), "connection refused");
    let second = api.me().unwrap_err();
    assert_eq!(
        second,
        CommunityError::Unavailable(
            "Could not reach the community. Check the server address.".to_owned()
        )
    );
}

#[test]
fn fetch_verifies_size_checksum_and_maps_record() {
    let telemetry = b"telemetry-bytes".to_vec();
    let digest = sha256_hex(&telemetry);
    let transport = FakeTransport::new();
    transport.ok(lap_body_json(
        "lap-12345678",
        "2026-12-12T00:00:00Z",
        &digest,
        telemetry.len() as u64,
    ));
    transport.reply(FakeReply::json(
        200,
        String::from_utf8(telemetry.clone()).unwrap(),
    ));
    let api = api_with(&transport);
    let fetched = api.fetch("lap-12345678").unwrap();
    assert_eq!(fetched.id, "lap-12345678");
    assert_eq!(fetched.telemetry, telemetry);
    assert_eq!(fetched.record.origin, lapcraft_formats::LapOrigin::Fetched);
    assert_eq!(fetched.record.track_label, "Suzuka Circuit");
    assert_eq!(
        transport.request(0).url,
        "https://api.example.test/v1/laps/lap-12345678"
    );
    assert_eq!(
        transport.request(1).url,
        "https://api.example.test/v1/laps/lap-12345678/telemetry"
    );
    assert_eq!(
        transport.request(1).header("Accept"),
        Some("application/octet-stream")
    );
}

#[test]
fn fetch_reports_missing_telemetry_size_and_checksum_failures() {
    let transport = FakeTransport::new();
    let mut missing = support::json_value(
        lap_body_json("lap-1", "2026-12-12T00:00:00Z", &"a".repeat(64), 10).as_bytes(),
    );
    missing["telemetry"] = serde_json::Value::Null;
    transport.ok(missing.to_string());
    let api = api_with(&transport);
    let error = api.fetch("lap-1").unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("This lap has no telemetry.".to_owned())
    );

    transport.ok(lap_body_json(
        "lap-1",
        "2026-12-12T00:00:00Z",
        &"a".repeat(64),
        99,
    ));
    transport.reply(FakeReply::json(200, "0123456789"));
    let error = api.fetch("lap-1").unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("The telemetry size does not match the server's record.".to_owned())
    );

    transport.ok(lap_body_json(
        "lap-1",
        "2026-12-12T00:00:00Z",
        &"a".repeat(64),
        10,
    ));
    transport.reply(FakeReply::json(200, "0123456789"));
    let error = api.fetch("lap-1").unwrap_err();
    assert_eq!(
        error,
        CommunityError::Failed("The telemetry did not match its checksum.".to_owned())
    );
}

struct SendOnlyTransport {
    requests: Mutex<Vec<lapcraft_community::HttpRequest>>,
}

impl HttpTransport for SendOnlyTransport {
    fn send(
        &self,
        request: &lapcraft_community::HttpRequest,
    ) -> Result<lapcraft_community::HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(lapcraft_community::HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: b"{}".to_vec(),
        })
    }
}

#[test]
fn default_transport_stream_buffers_body_into_send() {
    let transport = SendOnlyTransport {
        requests: Mutex::new(Vec::new()),
    };
    let request = lapcraft_community::HttpRequest {
        method: lapcraft_community::HttpMethod::Put,
        url: "https://api.example.test/upload".to_owned(),
        headers: BTreeMap::new(),
        body: Vec::new(),
    };
    let mut body = std::io::Cursor::new(b"part".to_vec());
    let response = transport.send_stream(&request, &mut body).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(transport.requests.lock().unwrap()[0].body, b"part");
}

#[test]
fn sign_out_with_token_uses_snapshot_token() {
    let transport = FakeTransport::new();
    transport.empty(200);
    let api = HttpCommunityApi::new("https://api.example.test/", transport.clone(), || None);
    api.sign_out_with_token("snapshot-token").unwrap();
    let request = transport.request(0);
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url, "https://api.example.test/api/auth/sign-out");
    assert_eq!(
        request.header("Authorization"),
        Some("Bearer snapshot-token")
    );
}

#[test]
fn own_laps_reads_a_page_without_a_cursor() {
    let transport = FakeTransport::new();
    transport.ok(
        r#"{"laps":[{"id":"l1","lapTimeMs":95842,"trackId":"suzuka","trackLabel":"Suzuka Circuit","carName":"Dallara SF23","driverPsnId":"Skino","driverCountry":"GB","capturedAt":"2026-12-11T20:00:00.000Z","publishedAt":"2026-12-11T20:00:10.000Z","event":null,"hasClip":false}],"next":null}"#,
    );
    let api = api_with(&transport);
    let page = api.own_laps(None).unwrap();
    assert_eq!(page.laps.len(), 1);
    assert_eq!(page.laps[0].id, "l1");
    assert_eq!(
        page.laps[0].published_at.as_deref(),
        Some("2026-12-11T20:00:10.000Z")
    );
    assert_eq!(page.next, None);
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(request.url, "https://api.example.test/v1/me/laps");
    assert_eq!(request.header("Authorization"), Some("Bearer token"));
    assert_eq!(request.header("Accept"), Some("application/json"));
}

#[test]
fn own_laps_sends_cursor_and_preserves_tilde() {
    let transport = FakeTransport::new();
    transport.ok(r#"{"laps":[],"next":"2026-12-11T20:00:10.000Z~l1"}"#);
    let api = api_with(&transport);
    let next = "2026-12-11T20:00:10.000Z~l1";
    let page = api.own_laps(Some(next)).unwrap();
    assert_eq!(page.next.as_deref(), Some(next));
    let request = transport.last_request();
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(
        request.url,
        "https://api.example.test/v1/me/laps?cursor=2026-12-11T20%3A00%3A10.000Z~l1"
    );

    transport.ok(r#"{"laps":[],"next":null}"#);
    api.own_laps_with_limit(Some(next), Some(50)).unwrap();
    assert_eq!(
        transport.last_request().url,
        "https://api.example.test/v1/me/laps?cursor=2026-12-11T20%3A00%3A10.000Z~l1&limit=50"
    );
}

#[test]
fn own_laps_maps_unauthorized_and_suspension() {
    let transport = FakeTransport::new();
    transport.json(401, r#"{"code":"unauthorized"}"#);
    transport.json(403, r#"{"code":"account_suspended"}"#);
    let api = api_with(&transport);
    assert_eq!(
        api.own_laps(None).unwrap_err(),
        CommunityError::Unauthorized
    );
    assert_eq!(
        api.own_laps(None).unwrap_err(),
        CommunityError::AccountSuspended
    );
}

#[test]
fn own_laps_limit_is_range_checked_before_the_request() {
    let transport = FakeTransport::new();
    let api = api_with(&transport);
    for limit in [0, 51, u32::MAX] {
        let error = api.own_laps_with_limit(None, Some(limit)).unwrap_err();
        assert_eq!(
            error,
            CommunityError::Validation {
                fields: vec![lapcraft_community::FieldIssue {
                    field: "limit".to_owned(),
                    code: "invalid".to_owned(),
                }],
                reason: None,
            }
        );
    }
    assert!(transport.requests().is_empty());
}
