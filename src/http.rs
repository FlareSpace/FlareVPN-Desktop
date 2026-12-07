//! Minimal HTTP client for GPUI.
//!
//! GPUI ships a `HttpClient` trait but no concrete implementation unless the
//! consuming application provides one (Zed has its own `reqwest_client`
//! crate). The subscription importer only needs plain requests, so this module
//! wires `zed-reqwest` (already pulled in by `gpui_http_client`) into the
//! trait.

use std::sync::{Arc, OnceLock};

use futures::future::BoxFuture;
use futures::FutureExt as _;
use gpui::http_client::{
    http::HeaderValue, AsyncBody, HttpClient, RedirectPolicy, Request, Response, Url,
};

const MAX_REDIRECTS: usize = 10;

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

pub struct ReqwestClient {
    client: reqwest::Client,
    user_agent: HeaderValue,
}

impl ReqwestClient {
    pub fn new() -> Self {
        Self::build(reqwest::Client::builder()).expect("failed to build HTTP client")
    }

    pub fn through_socks(port: u16) -> reqwest::Result<Self> {
        let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}"))?;
        Self::build(reqwest::Client::builder().no_proxy().proxy(proxy))
    }

    fn build(builder: reqwest::ClientBuilder) -> reqwest::Result<Self> {
        Ok(Self {
            client: builder.build()?,
            user_agent: HeaderValue::from_static(crate::model::USER_AGENT),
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
        let has_device_headers = ["x-hwid", "x-ver-os", "x-device-model"]
            .iter()
            .any(|header| request.headers().contains_key(*header));
        let redirect = match policy {
            RedirectPolicy::FollowAll if has_device_headers => {
                reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() >= MAX_REDIRECTS {
                        return attempt.error("Too many redirects");
                    }
                    if attempt
                        .previous()
                        .first()
                        .is_some_and(|url| url.origin() != attempt.url().origin())
                    {
                        return attempt.stop();
                    }
                    attempt.follow()
                })
            }
            RedirectPolicy::NoFollow => reqwest::redirect::Policy::none(),
            RedirectPolicy::FollowLimit(limit) => {
                reqwest::redirect::Policy::limited(limit as usize)
            }
            RedirectPolicy::FollowAll => reqwest::redirect::Policy::limited(MAX_REDIRECTS),
        };
        let client = self.client.clone();

        async move {
            let (parts, mut body) = request.into_parts();

            let mut body_bytes = Vec::new();
            futures::AsyncReadExt::read_to_end(&mut body, &mut body_bytes).await?;

            let method = reqwest::Method::from_bytes(parts.method.as_str().as_bytes())?;
            let mut builder = client
                .request(method, parts.uri.to_string())
                .redirect_policy(redirect);

            for (name, value) in parts.headers.iter() {
                builder = builder.header(name, value);
            }

            let request = builder.body(body_bytes);

            let (status, headers, bytes) = runtime()
                .spawn(async move {
                    let response = request.send().await?;
                    let status = response.status();
                    let headers = response.headers().clone();
                    let bytes = response.bytes().await?;
                    Ok::<_, reqwest::Error>((status, headers, bytes))
                })
                .await
                .map_err(|error| anyhow::anyhow!(error))??;

            let mut response_builder = Response::builder().status(status);
            for (name, value) in headers.iter() {
                response_builder = response_builder.header(name, value);
            }

            Ok(response_builder.body(AsyncBody::from(bytes))?)
        }
        .boxed()
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }
}

pub fn client() -> Arc<dyn HttpClient> {
    Arc::new(ReqwestClient::new())
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use futures::AsyncReadExt as _;
    use gpui::http_client::{AsyncBody, HttpClient as _};

    use super::ReqwestClient;

    #[test]
    fn fetches_a_plain_http_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = stream.read(&mut request).unwrap();
            assert!(request[..read].starts_with(b"GET /sub.txt HTTP/1.1"));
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
        let mut body = Vec::new();
        futures::executor::block_on(response.into_body().read_to_end(&mut body)).unwrap();
        assert_eq!(body, b"payload");
        server.join().unwrap();
    }
}
