use std::fmt;
use std::io::Read;
use std::time::Duration;

pub const USER_AGENT: &str = "LapCraft/0.1 (+https://github.com/jlai403/lapcraft)";

const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub url: String,
    pub bearer: Option<String>,
    pub accept: &'static str,
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpRequest")
            .field("url", &self.url)
            .field("bearer", &self.bearer.as_ref().map(|_| "[redacted]"))
            .field("accept", &self.accept)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

pub trait HttpTransport: Send + Sync {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String>;

    fn post_json(&self, url: &str, body: &str) -> Result<HttpResponse, String> {
        let _ = (url, body);
        Err("HTTP POST is not available".to_owned())
    }
}

pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    pub fn new() -> Self {
        Self { agent: agent() }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(TIMEOUT)
        .timeout_read(TIMEOUT)
        .user_agent(USER_AGENT)
        .build()
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpTransport for UreqTransport {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let mut outgoing = self.agent.get(&request.url).set("Accept", request.accept);
        if let Some(token) = &request.bearer {
            let header = format!("Bearer {token}");
            outgoing = outgoing.set("Authorization", &header);
        }
        match outgoing.call() {
            Ok(response) => read_response(response),
            Err(ureq::Error::Status(_, response)) => read_response(response),
            Err(ureq::Error::Transport(error)) => Err(error.to_string()),
        }
    }

    fn post_json(&self, url: &str, body: &str) -> Result<HttpResponse, String> {
        let result = self
            .agent
            .post(url)
            .set("Content-Type", "application/json")
            .send_string(body);
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
        };
        read_response(response)
    }
}

fn read_response(response: ureq::Response) -> Result<HttpResponse, String> {
    let status = response.status();
    let body = response.into_string().map_err(|error| error.to_string())?;
    Ok(HttpResponse { status, body })
}

pub struct UreqCommunityTransport {
    agent: ureq::Agent,
}

impl UreqCommunityTransport {
    pub fn new() -> Self {
        Self { agent: agent() }
    }
}

impl Default for UreqCommunityTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl lapcraft_community::HttpTransport for UreqCommunityTransport {
    fn send(
        &self,
        request: &lapcraft_community::HttpRequest,
    ) -> Result<lapcraft_community::HttpResponse, String> {
        let mut outgoing = self.agent.request(request.method.as_str(), &request.url);
        for (name, value) in &request.headers {
            outgoing = outgoing.set(name, value);
        }
        let result = if request.method == lapcraft_community::HttpMethod::Get {
            outgoing.call()
        } else {
            outgoing.send_bytes(&request.body)
        };
        finish(result)
    }

    fn send_stream(
        &self,
        request: &lapcraft_community::HttpRequest,
        body: &mut dyn std::io::Read,
    ) -> Result<lapcraft_community::HttpResponse, String> {
        let mut outgoing = self.agent.request(request.method.as_str(), &request.url);
        for (name, value) in &request.headers {
            outgoing = outgoing.set(name, value);
        }
        finish(outgoing.send(body))
    }

    fn download(
        &self,
        request: &lapcraft_community::HttpRequest,
    ) -> Result<lapcraft_community::DownloadResponse, String> {
        let mut outgoing = self.agent.request(request.method.as_str(), &request.url);
        for (name, value) in &request.headers {
            outgoing = outgoing.set(name, value);
        }
        let response = match outgoing.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
        };
        Ok(lapcraft_community::DownloadResponse {
            status: response.status(),
            headers: response_headers(&response),
            body: Box::new(CommunityBody(response.into_reader())),
        })
    }
}

struct CommunityBody(Box<dyn std::io::Read + Send + Sync>);

impl std::io::Read for CommunityBody {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

fn finish(
    result: Result<ureq::Response, ureq::Error>,
) -> Result<lapcraft_community::HttpResponse, String> {
    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
    };
    let status = response.status();
    let headers = response_headers(&response);
    let mut body = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut body)
        .map_err(|error| error.to_string())?;
    Ok(lapcraft_community::HttpResponse {
        status,
        headers,
        body,
    })
}

fn response_headers(response: &ureq::Response) -> std::collections::BTreeMap<String, String> {
    let mut headers = std::collections::BTreeMap::new();
    for name in response.headers_names() {
        if let Some(value) = response.header(&name) {
            headers.insert(name, value.to_owned());
        }
    }
    headers
}
