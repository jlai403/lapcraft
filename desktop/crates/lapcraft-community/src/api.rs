use std::collections::BTreeMap;
use std::fmt;
use std::io::{Cursor, Read};
use std::sync::Arc;

use lapcraft_formats::{EventKind, LapRecord};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::auth::{OTP_PATH, SIGN_IN_PATH, SIGN_OUT_PATH, extract_auth_token};
use crate::download::{ClipDownload, ClipSink};
use crate::dto::{
    AccountBody, AccountProfile, BoardPage, BoardResponse, BoardSort, ClipCompleteBody, ClipPart,
    ClipPartBody, ClipReceiptBody, ClipStartBody, ClipTicket, ClipTicketBody, FieldIssue, LapBody,
    LapMetadata, OtpBody, PsnBody, SettingsBody, SettingsResponse, SignInBody, draft_body,
};
use crate::error::CommunityError;
use crate::fetch::{FetchedLap, fetch_lap};
use crate::publish::{PublishKey, PublishedLap, publish_lap, valid_lap_id};

const JSON: &str = "application/json";
const OCTETS: &str = "application/octet-stream";
const MP4: &str = "video/mp4";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Delete,
}

impl HttpMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut headers = BTreeMap::new();
        for (name, value) in &self.headers {
            if name.eq_ignore_ascii_case("authorization") {
                headers.insert(name.clone(), "[redacted]".to_owned());
            } else {
                headers.insert(name.clone(), value.clone());
            }
        }
        formatter
            .debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

impl HttpRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub struct DownloadResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Box<dyn Read + Send>,
}

impl DownloadResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub trait HttpTransport: Send + Sync {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String>;

    fn send_stream(
        &self,
        request: &HttpRequest,
        body: &mut dyn Read,
    ) -> Result<HttpResponse, String> {
        let mut bytes = Vec::new();
        body.read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        let mut buffered = request.clone();
        buffered.body = bytes;
        self.send(&buffered)
    }

    fn download(&self, request: &HttpRequest) -> Result<DownloadResponse, String> {
        let response = self.send(request)?;
        Ok(DownloadResponse {
            status: response.status,
            headers: response.headers,
            body: Box::new(Cursor::new(response.body)),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowseQuery {
    pub q: String,
    pub kind: Option<EventKind>,
    pub track_id: Option<String>,
    pub car_name: Option<String>,
    pub sort: BoardSort,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

impl Default for BrowseQuery {
    fn default() -> Self {
        Self {
            q: String::new(),
            kind: None,
            track_id: None,
            car_name: None,
            sort: BoardSort::Fastest,
            cursor: None,
            limit: None,
        }
    }
}

pub trait CommunityApi: Send + Sync {
    fn request_code(&self, email: &str) -> Result<(), CommunityError>;
    fn sign_in(&self, email: &str, code: &str) -> Result<String, CommunityError>;
    fn sign_out(&self) -> Result<(), CommunityError>;

    fn sign_out_with_token(&self, token: &str) -> Result<(), CommunityError> {
        let _ = token;
        self.sign_out()
    }
    fn me(&self) -> Result<AccountProfile, CommunityError>;
    fn set_psn(&self, psn: Option<&str>) -> Result<AccountProfile, CommunityError>;
    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError>;
    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError>;
    fn browse(&self, query: &BrowseQuery) -> Result<BoardPage, CommunityError>;
    fn own_laps(&self, cursor: Option<&str>) -> Result<BoardPage, CommunityError> {
        let _ = cursor;
        Err(CommunityError::Failed(
            "Own laps are not supported.".to_owned(),
        ))
    }
    fn own_laps_with_limit(
        &self,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<BoardPage, CommunityError> {
        let _ = limit;
        self.own_laps(cursor)
    }
    fn create_draft(&self, record: &LapRecord, server_id: &str) -> Result<(), CommunityError>;
    fn upload_telemetry(
        &self,
        record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError>;
    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError>;
    fn fetch_metadata(&self, server_id: &str) -> Result<LapMetadata, CommunityError>;
    fn fetch_telemetry(&self, server_id: &str) -> Result<Vec<u8>, CommunityError>;
    fn begin_clip(&self, server_id: &str, bytes: u64) -> Result<ClipTicket, CommunityError>;
    fn put_clip_part(
        &self,
        server_id: &str,
        upload_id: &str,
        part_number: u32,
        offset: u64,
        bytes: &[u8],
    ) -> Result<ClipPart, CommunityError>;
    fn complete_clip(
        &self,
        server_id: &str,
        upload_id: &str,
        parts: &[ClipPart],
        bytes: u64,
    ) -> Result<u64, CommunityError>;
    fn download_clip(
        &self,
        server_id: &str,
        offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError>;
    fn unpublish(&self, server_id: &str) -> Result<(), CommunityError>;

    fn publish_status(&self, server_id: &str) -> Result<LapMetadata, CommunityError> {
        self.fetch_metadata(server_id)
    }

    fn fetch(&self, server_id: &str) -> Result<FetchedLap, CommunityError> {
        fetch_lap(self, server_id)
    }

    fn publish_lap(
        &self,
        record: &LapRecord,
        key: &PublishKey,
        telemetry: &[u8],
    ) -> Result<PublishedLap, CommunityError> {
        publish_lap(self, record, key, telemetry)
    }
}

pub struct HttpCommunityApi<T: HttpTransport> {
    root: String,
    transport: T,
    token: Arc<dyn Fn() -> Option<String> + Send + Sync>,
}

impl<T: HttpTransport> HttpCommunityApi<T> {
    pub fn new(
        base_url: impl Into<String>,
        transport: T,
        token: impl Fn() -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        let root = base_url.into().trim().trim_end_matches('/').to_owned();
        Self {
            root,
            transport,
            token: Arc::new(token),
        }
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.root)
    }

    fn request(
        &self,
        method: HttpMethod,
        path: &str,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
        accept: &str,
    ) -> HttpRequest {
        self.request_with_token(method, path, body, content_type, accept, (self.token)())
    }

    fn request_with_token(
        &self,
        method: HttpMethod,
        path: &str,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
        accept: &str,
        token: Option<String>,
    ) -> HttpRequest {
        let mut headers = BTreeMap::new();
        headers.insert("Accept".to_owned(), accept.to_owned());
        if let Some(content_type) = content_type {
            headers.insert("Content-Type".to_owned(), content_type.to_owned());
        }
        if let Some(token) = token {
            headers.insert("Authorization".to_owned(), format!("Bearer {token}"));
        }
        HttpRequest {
            method,
            url: self.url(path),
            headers,
            body: body.unwrap_or_default(),
        }
    }

    fn send_request(&self, request: &HttpRequest) -> Result<HttpResponse, CommunityError> {
        self.transport
            .send(request)
            .map_err(CommunityError::unavailable)
    }

    fn send_stream_request(
        &self,
        request: &HttpRequest,
        body: &mut dyn Read,
    ) -> Result<HttpResponse, CommunityError> {
        self.transport
            .send_stream(request, body)
            .map_err(CommunityError::unavailable)
    }

    fn ensure_ok(&self, response: &HttpResponse) -> Result<(), CommunityError> {
        if (200..300).contains(&response.status) {
            return Ok(());
        }
        Err(CommunityError::from_response(
            response.status,
            &response.body,
        ))
    }

    fn decode<D: DeserializeOwned>(
        &self,
        response: &HttpResponse,
        unreadable: &str,
    ) -> Result<D, CommunityError> {
        serde_json::from_slice::<D>(&response.body)
            .map_err(|_| CommunityError::Failed(unreadable.to_owned()))
    }

    fn json_body<B: Serialize>(&self, value: &B) -> Result<Vec<u8>, CommunityError> {
        serde_json::to_vec(value).map_err(|error| CommunityError::Failed(error.to_string()))
    }

    fn send_json<B: Serialize>(
        &self,
        method: HttpMethod,
        path: &str,
        body: &B,
    ) -> Result<HttpResponse, CommunityError> {
        let bytes = self.json_body(body)?;
        let request = self.request(method, path, Some(bytes), Some(JSON), JSON);
        self.send_request(&request)
    }

    fn send_empty(
        &self,
        method: HttpMethod,
        path: &str,
        accept: &str,
    ) -> Result<HttpResponse, CommunityError> {
        let request = self.request(method, path, None, None, accept);
        self.send_request(&request)
    }

    fn own_laps_path(&self, cursor: Option<&str>, limit: Option<u32>) -> String {
        let mut params = Vec::new();
        if let Some(cursor) = cursor {
            params.push(format!("cursor={}", encode_query(cursor)));
        }
        if let Some(limit) = limit {
            params.push(format!("limit={limit}"));
        }
        if params.is_empty() {
            "/v1/me/laps".to_owned()
        } else {
            format!("/v1/me/laps?{}", params.join("&"))
        }
    }

    fn browsed(&self, query: &BrowseQuery) -> String {
        let mut params = Vec::new();
        if !query.q.trim().is_empty() {
            params.push(format!("q={}", encode_query(query.q.trim())));
        }
        if let Some(kind) = query.kind {
            params.push(format!("kind={}", kind.wire()));
        }
        if let Some(track_id) = &query.track_id {
            params.push(format!("track={}", encode_query(track_id)));
        }
        if let Some(car_name) = &query.car_name {
            params.push(format!("car={}", encode_query(car_name)));
        }
        params.push(format!("sort={}", query.sort.wire()));
        if let Some(cursor) = &query.cursor {
            params.push(format!("cursor={}", encode_query(cursor)));
        }
        if let Some(limit) = query.limit {
            params.push(format!("limit={limit}"));
        }
        format!("/v1/community/laps?{}", params.join("&"))
    }
}

impl<T: HttpTransport> CommunityApi for HttpCommunityApi<T> {
    fn request_code(&self, email: &str) -> Result<(), CommunityError> {
        let body = OtpBody::sign_in(email);
        let response = self.send_json(HttpMethod::Post, OTP_PATH, &body)?;
        self.ensure_ok(&response)
    }

    fn sign_in(&self, email: &str, code: &str) -> Result<String, CommunityError> {
        let body = SignInBody {
            email: email.to_owned(),
            otp: code.to_owned(),
        };
        let response = self.send_json(HttpMethod::Post, SIGN_IN_PATH, &body)?;
        self.ensure_ok(&response)?;
        extract_auth_token(&response.headers, &response.body).ok_or_else(|| {
            CommunityError::Failed("The server signed in but returned no token.".to_owned())
        })
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        let body = serde_json::json!({});
        let response = self.send_json(HttpMethod::Post, SIGN_OUT_PATH, &body)?;
        self.ensure_ok(&response)
    }

    fn sign_out_with_token(&self, token: &str) -> Result<(), CommunityError> {
        let body = serde_json::json!({});
        let bytes = self.json_body(&body)?;
        let request = self.request_with_token(
            HttpMethod::Post,
            SIGN_OUT_PATH,
            Some(bytes),
            Some(JSON),
            JSON,
            Some(token.to_owned()),
        );
        let response = self.send_request(&request)?;
        self.ensure_ok(&response)
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        let response = self.send_empty(HttpMethod::Get, "/v1/me", JSON)?;
        self.ensure_ok(&response)?;
        let body: AccountBody =
            self.decode(&response, "The server returned an unreadable account.")?;
        Ok(body.profile())
    }

    fn set_psn(&self, psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        let body = PsnBody {
            psn: psn.map(str::to_owned),
        };
        let response = self.send_json(HttpMethod::Put, "/v1/me", &body)?;
        self.ensure_ok(&response)?;
        let body: AccountBody =
            self.decode(&response, "The server returned an unreadable account.")?;
        Ok(body.profile())
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        let response = self.send_empty(HttpMethod::Get, "/v1/me/settings", JSON)?;
        self.ensure_ok(&response)?;
        let body: SettingsResponse =
            self.decode(&response, "The server returned unreadable settings.")?;
        Ok(body.settings)
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        let body = SettingsBody {
            settings: values.clone(),
        };
        let response = self.send_json(HttpMethod::Put, "/v1/me/settings", &body)?;
        self.ensure_ok(&response)?;
        let body: SettingsResponse =
            self.decode(&response, "The server returned unreadable settings.")?;
        Ok(body.settings)
    }

    fn browse(&self, query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        let path = self.browsed(query);
        let response = self.send_empty(HttpMethod::Get, &path, JSON)?;
        self.ensure_ok(&response)?;
        let body: BoardResponse =
            self.decode(&response, "The server returned an unreadable board.")?;
        Ok(body.page())
    }

    fn own_laps(&self, cursor: Option<&str>) -> Result<BoardPage, CommunityError> {
        self.own_laps_with_limit(cursor, None)
    }

    fn own_laps_with_limit(
        &self,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<BoardPage, CommunityError> {
        if let Some(limit) = limit
            && !(1..=50).contains(&limit)
        {
            return Err(CommunityError::Validation {
                fields: vec![FieldIssue {
                    field: "limit".to_owned(),
                    code: "invalid".to_owned(),
                }],
                reason: None,
            });
        }
        let path = self.own_laps_path(cursor, limit);
        let response = self.send_empty(HttpMethod::Get, &path, JSON)?;
        self.ensure_ok(&response)?;
        let body: BoardResponse =
            self.decode(&response, "The server returned an unreadable board.")?;
        Ok(body.page())
    }

    fn create_draft(&self, record: &LapRecord, server_id: &str) -> Result<(), CommunityError> {
        let server_id = valid_server_id(server_id)?;
        let body = draft_body(record, server_id);
        let response = self.send_json(HttpMethod::Post, "/v1/laps", &body)?;
        if (200..300).contains(&response.status) || response.status == 409 {
            return Ok(());
        }
        Err(CommunityError::from_response(
            response.status,
            &response.body,
        ))
    }

    fn upload_telemetry(
        &self,
        record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError> {
        let segment = lap_segment(server_id)?;
        let mut path = format!("/v1/laps/{segment}/telemetry");
        if record.end_tick_nanos > record.start_tick_nanos {
            path.push_str(&format!(
                "?startTickNanos={}&endTickNanos={}",
                record.start_tick_nanos, record.end_tick_nanos
            ));
        }
        let request = self.request(
            HttpMethod::Put,
            &path,
            Some(bytes.to_vec()),
            Some(OCTETS),
            JSON,
        );
        let response = self.send_request(&request)?;
        self.ensure_ok(&response)
    }

    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError> {
        let body = serde_json::json!({});
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}/publish");
        let response = self.send_json(HttpMethod::Post, &path, &body)?;
        self.ensure_ok(&response)?;
        let lap: LapBody = self.decode(&response, "The server returned an unreadable lap.")?;
        Ok(PublishedLap {
            id: lap.id,
            published_at: lap.published_at,
        })
    }

    fn fetch_metadata(&self, server_id: &str) -> Result<LapMetadata, CommunityError> {
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}");
        let response = self.send_empty(HttpMethod::Get, &path, JSON)?;
        self.ensure_ok(&response)?;
        let lap: LapBody = self.decode(&response, "The server returned an unreadable lap.")?;
        Ok(lap.metadata())
    }

    fn fetch_telemetry(&self, server_id: &str) -> Result<Vec<u8>, CommunityError> {
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}/telemetry");
        let response = self.send_empty(HttpMethod::Get, &path, OCTETS)?;
        self.ensure_ok(&response)?;
        Ok(response.body)
    }

    fn begin_clip(&self, server_id: &str, bytes: u64) -> Result<ClipTicket, CommunityError> {
        let body = ClipStartBody { bytes };
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}/clip");
        let response = self.send_json(HttpMethod::Post, &path, &body)?;
        self.ensure_ok(&response)?;
        let ticket: ClipTicketBody =
            self.decode(&response, "The server returned an unreadable upload.")?;
        Ok(ClipTicket {
            upload_id: ticket.upload_id,
            part_bytes: ticket.part_bytes,
            max_bytes: ticket.max_bytes,
        })
    }

    fn put_clip_part(
        &self,
        server_id: &str,
        upload_id: &str,
        part_number: u32,
        _offset: u64,
        bytes: &[u8],
    ) -> Result<ClipPart, CommunityError> {
        let segment = lap_segment(server_id)?;
        let path = format!(
            "/v1/laps/{segment}/clip/parts/{part_number}?uploadId={}",
            encode_query(upload_id)
        );
        let mut request =
            self.request(HttpMethod::Put, &path, Some(Vec::new()), Some(OCTETS), JSON);
        request
            .headers
            .insert("Content-Length".to_owned(), bytes.len().to_string());
        let mut body = Cursor::new(bytes);
        let response = self.send_stream_request(&request, &mut body)?;
        self.ensure_ok(&response)?;
        let part: ClipPartBody =
            self.decode(&response, "The server returned an unreadable upload part.")?;
        Ok(ClipPart {
            part_number: part.part_number,
            etag: part.etag,
        })
    }

    fn complete_clip(
        &self,
        server_id: &str,
        upload_id: &str,
        parts: &[ClipPart],
        bytes: u64,
    ) -> Result<u64, CommunityError> {
        let body = ClipCompleteBody {
            upload_id: upload_id.to_owned(),
            bytes,
            parts: parts
                .iter()
                .map(|part| ClipPartBody {
                    part_number: part.part_number,
                    etag: part.etag.clone(),
                })
                .collect(),
        };
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}/clip/complete");
        let response = self.send_json(HttpMethod::Post, &path, &body)?;
        self.ensure_ok(&response)?;
        let receipt: ClipReceiptBody =
            self.decode(&response, "The server returned an unreadable clip.")?;
        Ok(receipt.bytes)
    }

    fn download_clip(
        &self,
        server_id: &str,
        offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}/clip");
        let mut request = self.request(HttpMethod::Get, &path, None, None, MP4);
        if offset > 0 {
            request
                .headers
                .insert("Range".to_owned(), format!("bytes={offset}-"));
        }
        let mut response = self
            .transport
            .download(&request)
            .map_err(CommunityError::unavailable)?;
        if response.status == 416
            && offset > 0
            && response
                .header("Content-Range")
                .and_then(parse_unsatisfied_total)
                == Some(offset)
        {
            return Ok(ClipDownload {
                written: 0,
                total_bytes: Some(offset),
                resumed: true,
            });
        }
        if !(200..300).contains(&response.status) {
            let mut body = Vec::new();
            let _ = (&mut response.body)
                .take(1024 * 1024)
                .read_to_end(&mut body);
            return Err(CommunityError::from_response(response.status, &body));
        }
        let content_range = if response.status == 206 {
            let Some(range) = response
                .header("Content-Range")
                .and_then(parse_content_range)
            else {
                return Err(CommunityError::Failed(
                    "The server returned an invalid replay range.".to_owned(),
                ));
            };
            if range.start != offset {
                return Err(CommunityError::Failed(
                    "The server returned an invalid replay range.".to_owned(),
                ));
            }
            Some(range)
        } else {
            None
        };
        let resumed = offset > 0 && response.status == 206;
        if offset > 0 && !resumed {
            sink.reset().map_err(CommunityError::Failed)?;
        }
        let total_bytes = total_bytes_of(
            &response,
            offset,
            resumed,
            content_range.and_then(|r| r.total),
        );
        let mut buffer = vec![0u8; 64 * 1024];
        let mut written = 0u64;
        loop {
            let read = response
                .body
                .read(&mut buffer)
                .map_err(|error| CommunityError::unavailable(error.to_string()))?;
            if read == 0 {
                break;
            }
            sink.write(&buffer[..read])
                .map_err(CommunityError::Failed)?;
            written += read as u64;
            let downloaded = if resumed {
                offset.saturating_add(written)
            } else {
                written
            };
            on_progress(downloaded, total_bytes.unwrap_or(0));
        }
        Ok(ClipDownload {
            written,
            total_bytes,
            resumed,
        })
    }

    fn unpublish(&self, server_id: &str) -> Result<(), CommunityError> {
        let segment = lap_segment(server_id)?;
        let path = format!("/v1/laps/{segment}");
        let response = self.send_empty(HttpMethod::Delete, &path, JSON)?;
        if (200..300).contains(&response.status) || response.status == 404 {
            return Ok(());
        }
        Err(CommunityError::from_response(
            response.status,
            &response.body,
        ))
    }
}

struct ContentRange {
    start: u64,
    total: Option<u64>,
}

fn parse_content_range(value: &str) -> Option<ContentRange> {
    let (unit, rest) = value.trim().split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = rest.trim().split_once('/')?;
    let (start, end) = range.trim().split_once('-')?;
    let start = start.trim().parse::<u64>().ok()?;
    let end = end.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    let total = if total.trim() == "*" {
        None
    } else {
        Some(total.trim().parse::<u64>().ok()?)
    };
    if let Some(total) = total
        && end >= total
    {
        return None;
    }
    Some(ContentRange { start, total })
}

fn parse_unsatisfied_total(value: &str) -> Option<u64> {
    let (unit, rest) = value.trim().split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = rest.trim().split_once('/')?;
    if range.trim() != "*" {
        return None;
    }
    total.trim().parse::<u64>().ok()
}

fn total_bytes_of(
    response: &DownloadResponse,
    offset: u64,
    resumed: bool,
    content_range_total: Option<u64>,
) -> Option<u64> {
    if content_range_total.is_some() {
        return content_range_total;
    }
    let length = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok());
    match (length, resumed) {
        (Some(length), true) => Some(offset.saturating_add(length)),
        (Some(length), false) => Some(length),
        (None, _) => None,
    }
}

fn valid_server_id(server_id: &str) -> Result<&str, CommunityError> {
    if valid_lap_id(server_id) {
        Ok(server_id)
    } else {
        Err(CommunityError::Failed(
            "The lap id is not valid.".to_owned(),
        ))
    }
}

fn lap_segment(server_id: &str) -> Result<String, CommunityError> {
    Ok(encode_path_segment(valid_server_id(server_id)?))
}

fn encode_path_segment(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(*byte as char);
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

fn encode_query(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' | b'~' => {
                encoded.push(*byte as char);
            }
            b' ' => encoded.push('+'),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}
