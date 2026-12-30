//! Minimal HTTP client for GPUI.
//!
//! GPUI ships a `HttpClient` trait but no concrete implementation unless the
//! consuming application provides one (Zed has its own `reqwest_client`
//! crate). This module wires the `zed-reqwest` fork into the trait and adds
//! redirect, timeout and response-size handling on top of it.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use futures::future::BoxFuture;
use futures::{FutureExt as _, StreamExt as _};
use gpui::http_client::{
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    AsyncBody, HttpClient, RedirectPolicy, Request, RequestTimeout, Response, Url,
};

const MAX_REDIRECTS: usize = 10;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

const DEVICE_HEADERS: [&str; 3] = ["x-hwid", "x-ver-os", "x-device-model"];

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// Reqwest drives its connections on Tokio, while GPUI runs futures on its own
/// executor. Keep a small dedicated runtime alive for HTTP work and spawn every
/// request onto it.
fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("failed to initialize HTTP runtime")
    })
}

/// Task abortion on caller drop, so a timed-out request leaves no detached
/// download behind.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub struct ReqwestClient {
    client: reqwest::Client,
    user_agent: HeaderValue,
    proxy: Option<Url>,
}

impl ReqwestClient {
    pub fn new() -> Self {
        Self::build(reqwest::Client::builder(), None).expect("failed to build HTTP client")
    }

    pub fn through_socks(port: u16) -> reqwest::Result<Self> {
        let proxy_url = format!("socks5h://127.0.0.1:{port}");
        let proxy = reqwest::Proxy::all(&proxy_url)?;
        Self::build(
            reqwest::Client::builder().no_proxy().proxy(proxy),
            proxy_url.parse().ok(),
        )
    }

    fn build(builder: reqwest::ClientBuilder, proxy: Option<Url>) -> reqwest::Result<Self> {
        Ok(Self {
            client: builder
                .connect_timeout(CONNECT_TIMEOUT)
                .redirect_policy(reqwest::redirect::Policy::none())
                .build()?,
            user_agent: HeaderValue::from_static(crate::model::USER_AGENT),
            proxy,
        })
    }
}

impl Default for ReqwestClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClient for ReqwestClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let policy = request
            .extensions()
            .get::<RedirectPolicy>()
            .cloned()
            .unwrap_or_default();
        let timeout = request
            .extensions()
            .get::<RequestTimeout>()
            .map(|timeout| timeout.0)
            .filter(|timeout| !timeout.is_zero())
            .unwrap_or(DEFAULT_REQUEST_TIMEOUT);
        let client = self.client.clone();

        async move {
            let (parts, mut body) = request.into_parts();

            let mut body_bytes = Vec::new();
            futures::AsyncReadExt::read_to_end(&mut body, &mut body_bytes).await?;

            let url: Url = parts.uri.to_string().parse()?;
            let mut task = AbortOnDrop(runtime().spawn(async move {
                tokio::time::timeout(
                    timeout,
                    execute(client, parts.method, parts.headers, url, body_bytes, policy),
                )
                .await
                .map_err(|_| anyhow!("request timed out after {:.1}s", timeout.as_secs_f64()))?
            }));

            let (status, headers, bytes) = (&mut task.0)
                .await
                .map_err(|error| anyhow!("http task failed: {error}"))??;

            let mut response_builder = Response::builder().status(status);
            for (name, value) in headers.iter() {
                response_builder = response_builder.header(name, value);
            }

            Ok(response_builder.body(AsyncBody::from(bytes))?)
        }
        .boxed()
    }

    fn proxy(&self) -> Option<&Url> {
        self.proxy.as_ref()
    }
}

async fn execute(
    client: reqwest::Client,
    mut method: Method,
    mut headers: HeaderMap,
    mut url: Url,
    mut body: Vec<u8>,
    policy: RedirectPolicy,
) -> Result<(StatusCode, HeaderMap, Vec<u8>)> {
    let redirect_limit = match policy {
        RedirectPolicy::NoFollow => 0,
        RedirectPolicy::FollowLimit(limit) => limit as usize,
        RedirectPolicy::FollowAll => MAX_REDIRECTS,
    };
    let origin = url.origin();
    let mut redirects = 0;

    loop {
        let method_bytes = method.as_str().as_bytes();
        let mut builder = client
            .request(reqwest::Method::from_bytes(method_bytes)?, url.clone())
            .redirect_policy(reqwest::redirect::Policy::none());

        for (name, value) in headers.iter() {
            if name == header::HOST || name == header::CONTENT_LENGTH {
                continue;
            }
            builder = builder.header(name, value);
        }

        let response = builder.body(body.clone()).send().await?;
        let status = response.status();

        if !is_redirect(status) {
            return finish(response).await;
        }
        if redirect_limit == 0 {
            return finish(response).await;
        }
        if redirects >= redirect_limit {
            bail!("too many redirects");
        }

        let Some(location) = response
            .headers()
            .get(header::LOCATION)
            .and_then(|location| location.to_str().ok())
        else {
            return finish(response).await;
        };
        let next = url
            .join(location)
            .map_err(|error| anyhow!("invalid redirect location: {error}"))?;
        if !matches!(next.scheme(), "http" | "https") {
            bail!("refusing redirect to unsupported scheme {}", next.scheme());
        }

        if next.origin() != origin {
            strip_sensitive_headers(&mut headers);
        }

        let next_method = redirect_method(&method, status);
        if next_method == Method::GET && method != Method::GET {
            body.clear();
            headers.remove(header::CONTENT_TYPE);
            headers.remove(header::CONTENT_ENCODING);
            headers.remove(header::CONTENT_LENGTH);
        }

        method = next_method;
        url = next;
        redirects += 1;
    }
}

async fn finish(response: reqwest::Response) -> Result<(StatusCode, HeaderMap, Vec<u8>)> {
    let status = response.status();
    let headers = response.headers().clone();
    let body = read_body(response).await?;
    Ok((status, headers, body))
}

async fn read_body(response: reqwest::Response) -> Result<Vec<u8>> {
    if let Some(length) = response.content_length() {
        if length > MAX_RESPONSE_BYTES as u64 {
            bail!("response body of {length} bytes exceeds the {MAX_RESPONSE_BYTES} byte limit");
        }
    }

    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            bail!("response body exceeds the {MAX_RESPONSE_BYTES} byte limit");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn is_redirect(status: StatusCode) -> bool {
    matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308)
}

fn redirect_method(method: &Method, status: StatusCode) -> Method {
    match status.as_u16() {
        303 => Method::GET,
        301 | 302 if method != Method::GET && method != Method::HEAD => Method::GET,
        _ => method.clone(),
    }
}

fn strip_sensitive_headers(headers: &mut HeaderMap) {
    for name in DEVICE_HEADERS {
        headers.remove(name);
    }
    headers.remove(header::AUTHORIZATION);
    headers.remove(header::COOKIE);
    headers.remove(header::PROXY_AUTHORIZATION);
}

pub fn client() -> Arc<dyn HttpClient> {
    Arc::new(ReqwestClient::new())
}

pub async fn get_bytes(url: &str, user_agent: &str, accept: Option<&str>, timeout: Duration) -> Result<Vec<u8>> {
    let url: Url = url.parse()?;
    let user_agent = user_agent.to_owned();
    let accept = accept.map(str::to_owned);

    let mut task = AbortOnDrop(runtime().spawn(async move {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect_policy(reqwest::redirect::Policy::none())
            .build()?;

        let mut headers = HeaderMap::new();
        headers.insert(header::USER_AGENT, HeaderValue::from_str(&user_agent)?);
        if let Some(accept) = accept {
            headers.insert(header::ACCEPT, HeaderValue::from_str(&accept)?);
        }

        let (status, _, bytes) = tokio::time::timeout(
            timeout,
            execute(client, Method::GET, headers, url, Vec::new(), RedirectPolicy::FollowAll),
        )
        .await
        .map_err(|_| anyhow!("request timed out after {:.1}s", timeout.as_secs_f64()))??;

        if !status.is_success() {
            bail!("HTTP {}", status.as_u16());
        }
        Ok::<_, anyhow::Error>(bytes)
    }));

    (&mut task.0)
        .await
        .map_err(|error| anyhow!("http task failed: {error}"))?
}

pub async fn download_to_file(
    url: &str,
    user_agent: &str,
    destination: std::path::PathBuf,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    on_progress: impl Fn(u64, u64) + Send + 'static,
) -> Result<()> {
    use std::io::Write;
    use std::sync::atomic::Ordering;

    let url: Url = url.parse()?;
    let user_agent = user_agent.to_owned();

    let mut task = AbortOnDrop(runtime().spawn(async move {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect_policy(reqwest::redirect::Policy::none())
            .build()?;

        let mut current = url;
        let mut redirects = 0usize;
        let response = loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            let response = client
                .request(reqwest::Method::GET, current.clone())
                .redirect_policy(reqwest::redirect::Policy::none())
                .header(header::USER_AGENT, &user_agent)
                .send()
                .await?;
            let status = response.status();
            if !is_redirect(status) {
                break response;
            }
            if redirects >= MAX_REDIRECTS {
                bail!("too many redirects");
            }
            let Some(location) = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
            else {
                break response;
            };
            let next = current
                .join(location)
                .map_err(|error| anyhow!("invalid redirect location: {error}"))?;
            if !matches!(next.scheme(), "http" | "https") {
                bail!("refusing redirect to unsupported scheme {}", next.scheme());
            }
            current = next;
            redirects += 1;
        };

        if !response.status().is_success() {
            bail!("HTTP {}", response.status().as_u16());
        }

        let total = response.content_length().unwrap_or(0);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(&destination)?;
        let mut stream = response.bytes_stream();
        let mut downloaded = 0u64;
        let mut last_report = std::time::Instant::now();
        on_progress(0, total);

        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                drop(file);
                let _ = std::fs::remove_file(&destination);
                bail!("cancelled");
            }
            let chunk = chunk?;
            file.write_all(&chunk)?;
            downloaded += chunk.len() as u64;
            if last_report.elapsed() >= Duration::from_millis(60) {
                on_progress(downloaded, total);
                last_report = std::time::Instant::now();
            }
        }
        file.flush()?;
        on_progress(downloaded, total.max(downloaded));
        Ok::<_, anyhow::Error>(())
    }));

    (&mut task.0)
        .await
        .map_err(|error| anyhow!("download task failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use futures::AsyncReadExt as _;
    use gpui::http_client::{
        AsyncBody, HttpClient as _, HttpRequestExt as _, RedirectPolicy, Request,
    };

    use super::{ReqwestClient, MAX_RESPONSE_BYTES};

    fn serve_once(
        handler: impl FnOnce(TcpStream) + Send + 'static,
    ) -> (SocketAddr, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handler(stream);
        });
        (address, server)
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut request = [0u8; 4096];
        let read = stream.read(&mut request).unwrap();
        String::from_utf8_lossy(&request[..read]).to_ascii_lowercase()
    }

    fn get(uri: String, policy: RedirectPolicy, headers: &[(&str, &str)]) -> Request<AsyncBody> {
        let mut builder = Request::builder()
            .method("GET")
            .uri(uri)
            .follow_redirects(policy);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(AsyncBody::empty()).unwrap()
    }

    fn body_of(response: gpui::http_client::Response<AsyncBody>) -> Vec<u8> {
        let mut body = Vec::new();
        futures::executor::block_on(response.into_body().read_to_end(&mut body)).unwrap();
        body
    }

    #[test]
    fn fetches_a_plain_http_response() {
        let (address, server) = serve_once(|mut stream| {
            assert!(read_request(&mut stream).starts_with("get /sub.txt "));
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 7\r\n\r\npayload",
                )
                .unwrap();
        });

        let client = ReqwestClient::new();
        let response = futures::executor::block_on(client.get(
            &format!("http://{address}/sub.txt"),
            AsyncBody::empty(),
            true,
        ))
        .expect("request should succeed");

        assert_eq!(response.status(), 200);
        assert_eq!(body_of(response), b"payload");
        server.join().unwrap();
    }

    #[test]
    fn redirect_keeps_device_headers_on_the_same_origin() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            stream
                .write_all(
                    b"HTTP/1.1 302 Found\r\nlocation: /final\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                )
                .unwrap();
            drop(stream);

            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            assert!(request.starts_with("get /final "));
            assert!(request.contains("x-hwid: test-hwid"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nsame")
                .unwrap();
        });

        let client = ReqwestClient::new();
        let request = get(
            format!("http://{address}/start"),
            RedirectPolicy::FollowAll,
            &[("x-hwid", "test-hwid"), ("x-ver-os", "Linux")],
        );
        let response = futures::executor::block_on(client.send(request)).expect("redirect follows");

        assert_eq!(response.status(), 200);
        assert_eq!(body_of(response), b"same");
        server.join().unwrap();
    }

    #[test]
    fn redirect_strips_device_headers_when_the_origin_changes() {
        let (final_address, target) = serve_once(|mut stream| {
            let request = read_request(&mut stream);
            assert!(!request.contains("x-hwid"));
            assert!(!request.contains("x-ver-os"));
            assert!(!request.contains("x-device-model"));
            assert!(!request.contains("authorization"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nfinal")
                .unwrap();
        });
        let (address, source) = serve_once(move |mut stream| {
            read_request(&mut stream);
            let response = format!(
                "HTTP/1.1 302 Found\r\nlocation: http://{final_address}/sub\r\ncontent-length: 0\r\n\r\n"
            );
            stream.write_all(response.as_bytes()).unwrap();
        });

        let client = ReqwestClient::new();
        let request = get(
            format!("http://{address}/start"),
            RedirectPolicy::FollowAll,
            &[
                ("x-hwid", "test-hwid"),
                ("x-ver-os", "Linux"),
                ("x-device-model", "Laptop"),
                ("authorization", "Bearer secret"),
            ],
        );
        let response = futures::executor::block_on(client.send(request)).expect("redirect follows");

        assert_eq!(response.status(), 200);
        assert_eq!(body_of(response), b"final");
        source.join().unwrap();
        target.join().unwrap();
    }

    #[test]
    fn no_follow_returns_the_redirect_response() {
        let (address, server) = serve_once(|mut stream| {
            read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 302 Found\r\nlocation: /final\r\ncontent-length: 0\r\n\r\n")
                .unwrap();
        });

        let client = ReqwestClient::new();
        let request = get(
            format!("http://{address}/start"),
            RedirectPolicy::NoFollow,
            &[],
        );
        let response = futures::executor::block_on(client.send(request)).expect("request succeeds");

        assert_eq!(response.status(), 302);
        server.join().unwrap();
    }

    #[test]
    fn honors_the_request_timeout() {
        let (address, server) = serve_once(|mut stream| {
            read_request(&mut stream);
            std::thread::sleep(Duration::from_millis(700));
        });

        let client = ReqwestClient::new();
        let request = Request::builder()
            .method("GET")
            .uri(format!("http://{address}/slow"))
            .timeout(Duration::from_millis(100))
            .body(AsyncBody::empty())
            .unwrap();

        let started = Instant::now();
        let error = match futures::executor::block_on(client.send(request)) {
            Ok(_) => panic!("request should time out"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("timed out"));
        assert!(started.elapsed() < Duration::from_millis(500));
        server.join().unwrap();
    }

    #[test]
    fn rejects_responses_over_the_size_limit() {
        let (address, server) = serve_once(move |mut stream| {
            read_request(&mut stream);
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n",
                MAX_RESPONSE_BYTES + 1
            );
            stream.write_all(response.as_bytes()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
        });

        let client = ReqwestClient::new();
        let error = match futures::executor::block_on(client.get(
            &format!("http://{address}/huge"),
            AsyncBody::empty(),
            false,
        )) {
            Ok(_) => panic!("oversized response should be rejected"),
            Err(error) => error,
        };

        assert!(error.to_string().contains("exceeds"));
        server.join().unwrap();
    }

    #[test]
    fn decodes_gzip_responses() {
        const GZIP_PAYLOAD: [u8; 27] = [
            0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0xff, 0x2b, 0x48, 0xac, 0xcc,
            0xc9, 0x4f, 0x4c, 0x01, 0x00, 0x15, 0x6a, 0x2c, 0x42, 0x07, 0x00, 0x00, 0x00,
        ];

        let (address, server) = serve_once(|mut stream| {
            let request = read_request(&mut stream);
            assert!(request.contains("accept-encoding:"));
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-encoding: gzip\r\ncontent-length: {}\r\n\r\n",
                GZIP_PAYLOAD.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            stream.write_all(&GZIP_PAYLOAD).unwrap();
        });

        let client = ReqwestClient::new();
        let response = futures::executor::block_on(client.get(
            &format!("http://{address}/sub.txt"),
            AsyncBody::empty(),
            false,
        ))
        .expect("request succeeds");

        assert_eq!(body_of(response), b"payload");
        server.join().unwrap();
    }
}
