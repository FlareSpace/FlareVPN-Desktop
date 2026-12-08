use std::sync::Arc;
use std::time::Duration;

use gpui::http_client::{AsyncBody, HttpClient, HttpRequestExt as _, RedirectPolicy, Request};
use serde::Deserialize;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub struct TrafficApi {
    pub port: u16,
    pub secret: String,
}

#[derive(Deserialize)]
struct Connections {
    #[serde(rename = "downloadTotal")]
    download_total: u64,
    #[serde(rename = "uploadTotal")]
    upload_total: u64,
}

pub async fn totals(client: Arc<dyn HttpClient>, api: &TrafficApi) -> Option<(u64, u64)> {
    let request = Request::builder()
        .method("GET")
        .uri(format!("http://127.0.0.1:{}/connections", api.port))
        .header("Authorization", format!("Bearer {}", api.secret))
        .follow_redirects(RedirectPolicy::NoFollow)
        .timeout(REQUEST_TIMEOUT)
        .body(AsyncBody::empty())
        .ok()?;
    let response = client.send(request).await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    futures::AsyncReadExt::read_to_end(&mut response.into_body(), &mut body)
        .await
        .ok()?;
    let connections: Connections = serde_json::from_slice(&body).ok()?;
    Some((connections.download_total, connections.upload_total))
}

pub fn speed_text(bytes_per_second: u64) -> String {
    format!("{:.2}", bytes_per_second as f64 / 1_048_576.0)
}
