use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::http_client::{AsyncBody, HttpClient, HttpRequestExt as _, RedirectPolicy, Request};
use gpui::{ClipboardItem, Context, Image, Window};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::app::{FlareVpnApp, Tab, ToastKind};
use crate::settings;

pub const API_BASE: &str = "https://api.flarev.net/v1";
pub const BOT_USERNAME: &str = "flarevbot";
pub const SPARK_RATE_USD: f64 = 3.5;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const AUTH_POLL_INTERVAL: Duration = Duration::from_secs(3);
const AUTH_POLL_ATTEMPTS: usize = 60;
const SYNC_INTERVAL: Duration = Duration::from_secs(20);
const SAMPLE_INTERVAL_MS: i64 = 45_000;
const MAX_TRAFFIC_POINTS: usize = 1440;
const TRAFFIC_RETENTION_MS: i64 = 30 * 24 * 60 * 60 * 1000;

pub const COINS: [(&str, &str); 3] = [
    ("usdt_trc20", "USDT (TRC20)"),
    ("ltc", "Litecoin"),
    ("btc", "Bitcoin"),
];

pub fn coin_packages(coin: &str) -> &'static [u32] {
    match coin {
        "usdt_trc20" => &[300, 600, 900],
        "btc" => &[200, 400, 850],
        _ => &[100, 500, 1000],
    }
}

pub fn sparks_price(sparks: u32) -> f64 {
    sparks as f64 / 100.0 * SPARK_RATE_USD
}

#[derive(Clone, Debug)]
pub struct ApiError {
    pub status: Option<u16>,
    pub message: String,
}

impl ApiError {
    fn transport(message: impl Into<String>) -> Self {
        Self {
            status: None,
            message: message.into(),
        }
    }
}

type Api<T> = Result<T, ApiError>;

#[derive(Deserialize)]
struct ErrorDetail {
    #[serde(default)]
    detail: Option<String>,
}

async fn request<T: serde::de::DeserializeOwned>(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<String>,
) -> Api<T> {
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("{API_BASE}{path}"))
        .header("Accept", "application/json")
        .header("User-Agent", crate::model::USER_AGENT)
        .follow_redirects(RedirectPolicy::NoFollow);
    if let Some(token) = token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }
    let body = body.unwrap_or_default();
    if !body.is_empty() {
        builder = builder.header("Content-Type", "application/json; charset=utf-8");
    }
    let request = builder
        .body(AsyncBody::from(body))
        .map_err(|error| ApiError::transport(error.to_string()))?;

    let response = futures::future::select(
        Box::pin(client.send(request)),
        Box::pin(executor.timer(REQUEST_TIMEOUT)),
    )
    .await;
    let response = match response {
        futures::future::Either::Left((response, _)) => {
            response.map_err(|error| ApiError::transport(error.to_string()))?
        }
        futures::future::Either::Right(_) => return Err(ApiError::transport("timeout")),
    };

    let status = response.status();
    let mut bytes = Vec::new();
    futures::AsyncReadExt::read_to_end(&mut response.into_body(), &mut bytes)
        .await
        .map_err(|error| ApiError::transport(error.to_string()))?;
    let text = String::from_utf8_lossy(&bytes);

    if !status.is_success() {
        let detail = serde_json::from_str::<ErrorDetail>(&text)
            .ok()
            .and_then(|detail| detail.detail)
            .filter(|detail| !detail.trim().is_empty())
            .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
        return Err(ApiError {
            status: Some(status.as_u16()),
            message: detail,
        });
    }

    serde_json::from_str::<T>(&text).map_err(|error| ApiError::transport(error.to_string()))
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SubInfo {
    #[serde(default)]
    pub keys: Option<Vec<KeyInfo>>,
    #[serde(default)]
    pub balance: i64,
    #[serde(default)]
    pub has_telegram: bool,
}

impl SubInfo {
    pub fn keys(&self) -> &[KeyInfo] {
        self.keys.as_deref().unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct KeyInfo {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub expires_at: String,
    #[serde(default)]
    pub devices: Option<Vec<DeviceInfo>>,
    #[serde(default)]
    pub sub_link: Option<String>,
    #[serde(default)]
    pub ip_limit: Option<i32>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub used_traffic: Option<u64>,
    #[serde(default)]
    pub data_limit: Option<u64>,
}

impl KeyInfo {
    pub fn is_active(&self) -> bool {
        self.status.eq_ignore_ascii_case("active") && days_left(&self.expires_at) > 0
    }

    pub fn devices(&self) -> &[DeviceInfo] {
        self.devices.as_deref().unwrap_or_default()
    }

    pub fn device_limit(&self) -> i32 {
        self.ip_limit.unwrap_or(5).clamp(1, 999)
    }

    pub fn name_or_default(&self, index: usize) -> String {
        self.name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Key {}", index + 1))
    }

    pub fn used(&self) -> u64 {
        self.used_traffic.unwrap_or(0)
    }

    pub fn limit(&self) -> u64 {
        self.data_limit.unwrap_or(0)
    }

    pub fn traffic_fraction(&self) -> Option<f32> {
        let limit = self.limit();
        if limit == 0 {
            return None;
        }
        Some((self.used() as f64 / limit as f64).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DeviceInfo {
    #[serde(default)]
    pub hwid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub os_version: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

impl DeviceInfo {
    pub fn title(&self) -> &str {
        let name = self.name.trim();
        if name.is_empty() {
            &self.hwid
        } else {
            name
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
struct AuthInit {
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    bot_url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct AuthStatus {
    #[serde(default)]
    status: String,
    #[serde(default)]
    token: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct AnonymousAccount {
    #[serde(default)]
    auth_key: String,
    #[serde(default)]
    token: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct CreateKeyResponse {
    #[serde(default)]
    status: String,
    #[serde(default)]
    balance: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Invoice {
    #[serde(default)]
    pub tx_uuid: String,
    #[serde(default)]
    pub address_in: String,
    #[serde(default)]
    pub coin_amount: f64,
    #[serde(default)]
    pub usd_amount: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct PaymentStatus {
    #[serde(default)]
    status: String,
}

async fn api_init_auth(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
) -> Api<AuthInit> {
    request(
        client,
        executor,
        "POST",
        "/auth/init",
        None,
        Some("{}".into()),
    )
    .await
}

async fn api_auth_status(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    uuid: &str,
    token: Option<&str>,
) -> Api<AuthStatus> {
    request(
        client,
        executor,
        "GET",
        &format!("/auth/status?uuid={uuid}"),
        token,
        None,
    )
    .await
}

async fn api_create_anonymous(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
) -> Api<AnonymousAccount> {
    request(
        client,
        executor,
        "POST",
        "/auth/anonymous/create",
        None,
        Some("{}".into()),
    )
    .await
}

async fn api_login_anonymous(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    auth_key: &str,
) -> Api<AuthStatus> {
    request(
        client,
        executor,
        "POST",
        "/auth/anonymous/login",
        None,
        Some(json!({ "auth_key": auth_key }).to_string()),
    )
    .await
}

async fn api_sub_info(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
) -> Api<SubInfo> {
    request(client, executor, "GET", "/sub/info", Some(token), None).await
}

async fn api_create_key(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
) -> Api<CreateKeyResponse> {
    request(
        client,
        executor,
        "POST",
        "/sub/create",
        Some(token),
        Some("{}".into()),
    )
    .await
}

async fn api_rename_key(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
    sub_id: i32,
    name: &str,
) -> Api<serde_json::Value> {
    let body = json!({ "sub_id": sub_id, "name": name }).to_string();
    request(
        client,
        executor,
        "POST",
        "/sub/rename",
        Some(token),
        Some(body),
    )
    .await
}

async fn api_delete_key(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
    sub_id: i32,
) -> Api<serde_json::Value> {
    request(
        client,
        executor,
        "DELETE",
        &format!("/sub/{sub_id}"),
        Some(token),
        None,
    )
    .await
}

async fn api_revoke_key(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
    sub_id: i32,
) -> Api<serde_json::Value> {
    request(
        client,
        executor,
        "POST",
        &format!("/sub/{sub_id}/revoke"),
        Some(token),
        Some("{}".into()),
    )
    .await
}

async fn api_remove_device(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
    hwid: &str,
) -> Api<serde_json::Value> {
    request(
        client,
        executor,
        "DELETE",
        &format!("/sub/device/{hwid}"),
        Some(token),
        None,
    )
    .await
}

async fn api_create_payment(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
    coin: &str,
    qty: u32,
) -> Api<Invoice> {
    let body = json!({ "type": "topup", "coin": coin, "qty": qty }).to_string();
    request(
        client,
        executor,
        "POST",
        "/payment/cryptapi/create",
        Some(token),
        Some(body),
    )
    .await
}

async fn api_payment_status(
    client: Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    token: &str,
    tx_uuid: &str,
) -> Api<PaymentStatus> {
    request(
        client,
        executor,
        "GET",
        &format!("/payment/cryptapi/status/{tx_uuid}"),
        Some(token),
        None,
    )
    .await
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthStep {
    #[default]
    Choice,
    Waiting,
    Created,
    Login,
}

#[derive(Default)]
pub struct AuthState {
    pub step: AuthStep,
    pub busy: bool,
    pub error: Option<String>,
    pub generated_key: Option<String>,
    pub reveal: bool,
    pub poll_uuid: Option<String>,
    pub bot_url: Option<String>,
    pub poll_gen: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MgmtDialog {
    AddKey,
    RenameKey(i32),
    RevokeKey(i32),
    DeleteKey(i32),
    Devices(i32),
    TopUp,
    Logout,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TopUpStep {
    #[default]
    Choose,
    Invoice,
    Done,
}

#[derive(Default)]
pub struct TopUpState {
    pub step: TopUpStep,
    pub coin: Option<&'static str>,
    pub qty: Option<u32>,
    pub busy: bool,
    pub error: Option<String>,
    pub invoice: Option<Invoice>,
    pub qr: Option<Arc<Image>>,
    pub poll_gen: u64,
}

pub struct ManagementState {
    pub info: Option<SubInfo>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    pub last_sync: Option<Instant>,
    pub auth: AuthState,
    pub dialog: Option<MgmtDialog>,
    pub busy: bool,
    pub topup: TopUpState,
    pub traffic: TrafficHistory,
    sync_gen: u64,
}

impl ManagementState {
    pub fn new() -> Self {
        Self {
            info: None,
            loading: false,
            loaded: false,
            error: None,
            last_sync: None,
            auth: AuthState::default(),
            dialog: None,
            busy: false,
            topup: TopUpState::default(),
            traffic: TrafficHistory::load(),
            sync_gen: 0,
        }
    }

    fn reset_account(&mut self) {
        let traffic = std::mem::take(&mut self.traffic);
        *self = Self::new();
        self.traffic = traffic;
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrafficHistory {
    #[serde(default)]
    points: Vec<TrafficPoint>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrafficPoint {
    at: i64,
    #[serde(default)]
    keys: BTreeMap<i32, u64>,
}

impl TrafficHistory {
    pub fn load() -> Self {
        let Some(path) = history_path() else {
            return Self::default();
        };
        std::fs::read_to_string(path)
            .ok()
            .and_then(|contents| serde_json::from_str(&contents).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = history_path() else {
            return;
        };
        if let Ok(contents) = serde_json::to_string(self) {
            let _ = crate::storage::write_atomic(&path, &contents);
        }
    }

    fn record(&mut self, keys: &[KeyInfo]) -> bool {
        if keys.is_empty() {
            return false;
        }
        let now = now_ms();
        let used: BTreeMap<i32, u64> = keys.iter().map(|key| (key.id, key.used())).collect();
        match self.points.last_mut() {
            Some(last) if now - last.at < SAMPLE_INTERVAL_MS => {
                last.at = now;
                last.keys = used;
            }
            _ => self.points.push(TrafficPoint {
                at: now,
                keys: used,
            }),
        }
        let cutoff = now - TRAFFIC_RETENTION_MS;
        self.points.retain(|point| point.at >= cutoff);
        if self.points.len() > MAX_TRAFFIC_POINTS {
            let excess = self.points.len() - MAX_TRAFFIC_POINTS;
            self.points.drain(..excess);
        }
        true
    }

    pub fn recent(&self, limit: usize) -> &[TrafficPoint] {
        let start = self.points.len().saturating_sub(limit);
        &self.points[start..]
    }
}

pub fn point_timestamp(point: &TrafficPoint) -> i64 {
    point.at
}

pub fn point_value(point: &TrafficPoint, key_id: i32) -> Option<u64> {
    point.keys.get(&key_id).copied()
}

pub fn point_total(point: &TrafficPoint) -> u64 {
    point.keys.values().sum()
}

fn history_path() -> Option<std::path::PathBuf> {
    Some(settings::data_dir()?.join("traffic-history.json"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_usd(value: f64) -> String {
    format!("${value:.2}")
}

pub fn format_date(value: &str) -> String {
    parse_timestamp(value)
        .and_then(|timestamp| chrono::DateTime::from_timestamp(timestamp, 0))
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%d.%m.%Y")
                .to_string()
        })
        .unwrap_or_else(|| value.to_string())
}

pub fn clock_label(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub fn days_left(expires_at: &str) -> i64 {
    let Some(expires) = parse_timestamp(expires_at) else {
        return 0;
    };
    let remaining = expires - chrono::Utc::now().timestamp();
    (remaining / 86_400).max(0)
}

pub fn account_days(keys: &[KeyInfo]) -> i64 {
    keys.iter()
        .filter(|key| key.is_active())
        .map(|key| days_left(&key.expires_at))
        .sum()
}

fn parse_timestamp(value: &str) -> Option<i64> {
    if let Ok(date) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(date.timestamp());
    }
    let trimmed = value.trim().trim_end_matches('Z');
    let base = trimmed.split('.').next().unwrap_or(trimmed);
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(date) = chrono::NaiveDateTime::parse_from_str(base, format) {
            return Some(date.and_utc().timestamp());
        }
    }
    for format in ["%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(date) = chrono::NaiveDateTime::parse_from_str(base, format) {
            return Some(date.and_utc().timestamp());
        }
    }
    chrono::NaiveDate::parse_from_str(base, "%Y-%m-%d")
        .ok()
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|date| date.and_utc().timestamp())
}

pub fn mask_key(key: &str) -> String {
    let parts: Vec<&str> = key.split('-').collect();
    if parts.len() >= 4 {
        format!("{}-{}-••••-••••", parts[0], parts[1])
    } else if key.len() > 8 {
        format!("{}••••", &key[..key.len() - 4])
    } else {
        key.to_string()
    }
}

pub fn device_icon(os_version: Option<&str>) -> &'static str {
    match os_version.unwrap_or_default().to_ascii_lowercase() {
        os if os.contains("android") => "icons/management.svg",
        os if os.contains("ios") || os.contains("mac") || os.contains("iphone") => {
            "obsidian/route.svg"
        }
        os if os.contains("windows") => "obsidian/plug.svg",
        os if os.contains("linux") => "obsidian/tunnel.svg",
        _ => "obsidian/settings.svg",
    }
}

impl FlareVpnApp {
    pub fn mgmt_logged_in(&self) -> bool {
        self.settings.jwt_token.is_some()
    }

    pub fn mgmt_keys(&self) -> &[KeyInfo] {
        self.mgmt
            .info
            .as_ref()
            .map(SubInfo::keys)
            .unwrap_or_default()
    }

    pub fn mgmt_on_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab != Tab::Management {
            return;
        }
        if self.mgmt_logged_in() {
            if self.mgmt.info.is_none() && !self.mgmt.loading {
                self.mgmt_sync(false, cx);
            }
        } else {
            self.mgmt.loaded = true;
        }
    }

    pub fn mgmt_tick(&mut self, cx: &mut Context<Self>) {
        if !self.settings_open || self.active_tab != Tab::Management {
            return;
        }
        if !self.mgmt_logged_in() || self.mgmt.loading {
            return;
        }
        let due = self
            .mgmt
            .last_sync
            .map_or(true, |synced| synced.elapsed() >= SYNC_INTERVAL);
        if due {
            self.mgmt_sync(false, cx);
        }
    }

    pub fn mgmt_sync(&mut self, announce: bool, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            self.mgmt.info = None;
            self.mgmt.loaded = true;
            cx.notify();
            return;
        };
        if self.mgmt.loading {
            return;
        }
        self.mgmt.loading = true;
        self.mgmt.sync_gen = self.mgmt.sync_gen.wrapping_add(1);
        let generation = self.mgmt.sync_gen;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_sub_info(client, executor, &token).await;
            let _ = this.update(cx, |app, cx| {
                if app.mgmt.sync_gen != generation {
                    return;
                }
                app.mgmt.loading = false;
                match result {
                    Ok(info) => app.mgmt_receive(info, cx),
                    Err(error) => app.mgmt_fail(error, announce, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn mgmt_receive(&mut self, info: SubInfo, cx: &mut Context<Self>) {
        if info.has_telegram && self.settings.anonymous_session {
            self.settings.anonymous_session = false;
            settings::save(&self.settings);
        }
        self.mgmt.loaded = true;
        self.mgmt.error = None;
        self.mgmt.last_sync = Some(Instant::now());
        if self.mgmt.traffic.record(info.keys()) {
            self.mgmt.traffic.save();
        }
        self.mgmt.info = Some(info);
        cx.notify();
    }

    fn mgmt_fail(&mut self, error: ApiError, announce: bool, cx: &mut Context<Self>) {
        if error.status == Some(401) {
            self.settings.jwt_token = None;
            self.settings.anonymous_session = false;
            self.settings.account_key = None;
            settings::save(&self.settings);
            self.mgmt.reset_account();
            self.mgmt.loaded = true;
            let message = self.strings().mgmt.session_expired.to_string();
            self.mgmt.auth.error = Some(message.clone());
            self.show_toast(ToastKind::Warning, message, cx);
            cx.notify();
            return;
        }

        if self.mgmt.info.is_none() {
            self.mgmt.loaded = true;
            self.mgmt.error = Some(error.message);
        } else if announce {
            self.show_toast(ToastKind::Error, error.message, cx);
        }
        cx.notify();
    }

    pub fn mgmt_logout(&mut self, cx: &mut Context<Self>) {
        self.settings.jwt_token = None;
        self.settings.anonymous_session = false;
        self.settings.account_key = None;
        settings::save(&self.settings);
        self.mgmt.reset_account();
        self.mgmt.loaded = true;
        cx.notify();
    }

    pub fn mgmt_refresh(&mut self, cx: &mut Context<Self>) {
        self.mgmt_sync(true, cx);
    }

    pub fn mgmt_cancel_auth(&mut self, cx: &mut Context<Self>) {
        let auth = &mut self.mgmt.auth;
        auth.poll_gen = auth.poll_gen.wrapping_add(1);
        auth.step = AuthStep::Choice;
        auth.busy = false;
        auth.error = None;
        auth.poll_uuid = None;
        auth.bot_url = None;
        cx.notify();
    }

    pub fn mgmt_reopen_bot(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.mgmt.auth.bot_url.clone() {
            cx.open_url(&url);
        }
    }

    pub fn mgmt_start_telegram(&mut self, bind: bool, cx: &mut Context<Self>) {
        if self.mgmt.auth.busy {
            return;
        }
        let auth = &mut self.mgmt.auth;
        auth.step = AuthStep::Waiting;
        auth.busy = true;
        auth.error = None;
        auth.poll_uuid = None;
        auth.poll_gen = auth.poll_gen.wrapping_add(1);
        let generation = auth.poll_gen;

        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        let bind_token = if bind {
            self.settings.jwt_token.clone()
        } else {
            None
        };

        cx.spawn(async move |this, cx| {
            let init = match api_init_auth(client.clone(), executor.clone()).await {
                Ok(init) => init,
                Err(_) => {
                    let _ = this.update(cx, |app, cx| {
                        if app.mgmt.auth.poll_gen != generation {
                            return;
                        }
                        let message = app.strings().mgmt.auth_error.to_string();
                        app.mgmt_auth_failed(message, cx);
                    });
                    return;
                }
            };

            let uuid = init.uuid.clone();
            let active = this
                .update(cx, |app, cx| {
                    if app.mgmt.auth.poll_gen != generation {
                        return false;
                    }
                    cx.open_url(&init.bot_url);
                    app.mgmt.auth.busy = false;
                    app.mgmt.auth.poll_uuid = Some(init.uuid.clone());
                    app.mgmt.auth.bot_url = Some(init.bot_url.clone());
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !active {
                return;
            }

            for _ in 0..AUTH_POLL_ATTEMPTS {
                executor.timer(AUTH_POLL_INTERVAL).await;
                let waiting = this
                    .update(cx, |app, _| {
                        app.mgmt.auth.poll_gen == generation
                            && app.mgmt.auth.step == AuthStep::Waiting
                    })
                    .unwrap_or(false);
                if !waiting {
                    return;
                }

                match api_auth_status(
                    client.clone(),
                    executor.clone(),
                    &uuid,
                    bind_token.as_deref(),
                )
                .await
                {
                    Ok(status) if status.status == "completed" => {
                        if let Some(token) = status.token {
                            let _ = this.update(cx, |app, cx| {
                                if app.mgmt.auth.poll_gen == generation {
                                    app.mgmt_auth_complete(token, bind, cx);
                                }
                            });
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(error) if error.status == Some(409) => {
                        let _ = this.update(cx, |app, cx| {
                            if app.mgmt.auth.poll_gen != generation {
                                return;
                            }
                            let message = app.strings().mgmt.auth_conflict.to_string();
                            app.mgmt_auth_failed(message, cx);
                        });
                        return;
                    }
                    Err(_) => {}
                }
            }

            let _ = this.update(cx, |app, cx| {
                if app.mgmt.auth.poll_gen != generation {
                    return;
                }
                let message = app.strings().mgmt.auth_timeout.to_string();
                app.mgmt_auth_failed(message, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn mgmt_auth_complete(&mut self, token: String, bind: bool, cx: &mut Context<Self>) {
        self.settings.jwt_token = Some(token);
        self.settings.anonymous_session = false;
        settings::save(&self.settings);

        let auth = &mut self.mgmt.auth;
        auth.step = AuthStep::Choice;
        auth.busy = false;
        auth.error = None;
        auth.poll_uuid = None;
        auth.bot_url = None;
        auth.poll_gen = auth.poll_gen.wrapping_add(1);

        self.mgmt.info = None;
        self.mgmt.loaded = false;
        self.mgmt.last_sync = None;

        let message = if bind {
            self.strings().mgmt.account_linked
        } else {
            self.strings().mgmt.auth_success
        };
        self.show_toast(ToastKind::Success, message, cx);
        self.mgmt_sync(false, cx);
    }

    fn mgmt_auth_failed(&mut self, message: String, cx: &mut Context<Self>) {
        let auth = &mut self.mgmt.auth;
        auth.busy = false;
        auth.step = AuthStep::Choice;
        auth.error = Some(message);
        auth.poll_uuid = None;
        auth.bot_url = None;
        auth.poll_gen = auth.poll_gen.wrapping_add(1);
        cx.notify();
    }

    pub fn mgmt_create_account(&mut self, cx: &mut Context<Self>) {
        if self.mgmt.auth.busy {
            return;
        }
        let auth = &mut self.mgmt.auth;
        auth.step = AuthStep::Created;
        auth.busy = true;
        auth.error = None;
        auth.generated_key = None;
        auth.reveal = false;

        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_create_anonymous(client, executor).await;
            let _ = this.update(cx, |app, cx| match result {
                Ok(account) if !account.token.is_empty() && !account.auth_key.is_empty() => {
                    app.settings.jwt_token = Some(account.token);
                    app.settings.anonymous_session = true;
                    app.settings.account_key = Some(account.auth_key.clone());
                    settings::save(&app.settings);

                    let auth = &mut app.mgmt.auth;
                    auth.busy = false;
                    auth.error = None;
                    auth.generated_key = Some(account.auth_key.clone());
                    auth.reveal = false;
                    app.mgmt.info = None;
                    app.mgmt.loaded = false;
                    app.mgmt.last_sync = None;

                    cx.write_to_clipboard(ClipboardItem::new_string(account.auth_key));
                    cx.notify();
                    app.mgmt_sync(false, cx);
                }
                Ok(_) => {
                    let message = app.strings().mgmt.auth_error.to_string();
                    app.mgmt_auth_failed(message, cx);
                }
                Err(_) => {
                    let message = app.strings().mgmt.auth_error.to_string();
                    app.mgmt_auth_failed(message, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_login_with_key(&mut self, cx: &mut Context<Self>) {
        if self.mgmt.auth.busy {
            return;
        }
        let key = self.input("mgmt_key").read(cx).value().trim().to_string();
        if key.is_empty() {
            self.mgmt.auth.error = Some(self.strings().mgmt.key_placeholder.to_string());
            cx.notify();
            return;
        }

        self.mgmt.auth.busy = true;
        self.mgmt.auth.error = None;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_login_anonymous(client, executor, &key).await;
            let _ = this.update(cx, |app, cx| match result {
                Ok(status) if status.status == "completed" => {
                    if let Some(token) = status.token {
                        app.settings.jwt_token = Some(token);
                        app.settings.anonymous_session = true;
                        app.settings.account_key = Some(key.clone());
                        settings::save(&app.settings);

                        let auth = &mut app.mgmt.auth;
                        auth.busy = false;
                        auth.step = AuthStep::Choice;
                        auth.error = None;
                        auth.poll_uuid = None;
                        auth.poll_gen = auth.poll_gen.wrapping_add(1);
                        app.mgmt.info = None;
                        app.mgmt.loaded = false;
                        app.mgmt.last_sync = None;

                        let message = app.strings().mgmt.auth_success.to_string();
                        app.show_toast(ToastKind::Success, message, cx);
                        app.mgmt_sync(false, cx);
                    } else {
                        let message = app.strings().mgmt.invalid_key.to_string();
                        app.mgmt_auth_failed(message, cx);
                    }
                }
                Ok(_) => {
                    let message = app.strings().mgmt.invalid_key.to_string();
                    app.mgmt_auth_failed(message, cx);
                }
                Err(error) => {
                    let message = if error.status == Some(404) {
                        app.strings().mgmt.invalid_key.to_string()
                    } else {
                        app.strings().mgmt.auth_error.to_string()
                    };
                    app.mgmt_auth_failed(message, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_open_dialog(
        &mut self,
        dialog: MgmtDialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let MgmtDialog::RenameKey(id) = dialog {
            let name = self
                .mgmt_keys()
                .iter()
                .position(|key| key.id == id)
                .map(|index| self.mgmt_keys()[index].name_or_default(index))
                .unwrap_or_default();
            let state = self.input("mgmt_rename").clone();
            state.update(cx, |state, cx| state.set_value(name, window, cx));
            state.update(cx, |state, cx| state.focus(window, cx));
        }
        if dialog == MgmtDialog::TopUp {
            self.mgmt.topup = TopUpState::default();
        }
        self.mgmt.dialog = Some(dialog);
        cx.notify();
    }

    pub fn mgmt_close_dialog(&mut self, cx: &mut Context<Self>) {
        self.mgmt.dialog = None;
        let topup = &mut self.mgmt.topup;
        topup.poll_gen = topup.poll_gen.wrapping_add(1);
        cx.notify();
    }

    pub fn mgmt_create_key(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            return;
        };
        if self.mgmt.busy {
            return;
        }
        self.mgmt.busy = true;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_create_key(client, executor, &token).await;
            let _ = this.update(cx, |app, cx| {
                app.mgmt.busy = false;
                match result {
                    Ok(response) if response.status == "success" => {
                        app.mgmt.dialog = None;
                        if let Some(info) = app.mgmt.info.as_mut() {
                            info.balance = response.balance;
                        }
                        let message = app.strings().mgmt.key_created.to_string();
                        app.show_toast(ToastKind::Success, message, cx);
                        app.mgmt_sync(false, cx);
                    }
                    Ok(_) => {
                        let message = app.strings().mgmt.key_create_failed.to_string();
                        app.show_toast(ToastKind::Error, message, cx);
                        cx.notify();
                    }
                    Err(error) if error.status == Some(402) => {
                        let message = app.strings().mgmt.add_key_low_balance.to_string();
                        app.show_toast(ToastKind::Error, message, cx);
                        cx.notify();
                    }
                    Err(error) => {
                        app.show_toast(ToastKind::Error, error.message, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_rename_key(&mut self, id: i32, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            return;
        };
        let name = self
            .input("mgmt_rename")
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() || self.mgmt.busy {
            return;
        }
        self.mgmt.busy = true;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_rename_key(client, executor, &token, id, &name).await;
            let _ = this.update(cx, |app, cx| {
                app.mgmt.busy = false;
                match result {
                    Ok(_) => {
                        app.mgmt.dialog = None;
                        app.mgmt_sync(false, cx);
                    }
                    Err(error) => {
                        app.show_toast(ToastKind::Error, error.message, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_delete_key(&mut self, id: i32, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            return;
        };
        if self.mgmt.busy {
            return;
        }
        self.mgmt.busy = true;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_delete_key(client, executor, &token, id).await;
            let _ = this.update(cx, |app, cx| {
                app.mgmt.busy = false;
                match result {
                    Ok(_) => {
                        app.mgmt.dialog = None;
                        let message = app.strings().mgmt.key_deleted.to_string();
                        app.show_toast(ToastKind::Success, message, cx);
                        app.mgmt_sync(false, cx);
                    }
                    Err(error) => {
                        app.show_toast(ToastKind::Error, error.message, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_revoke_key(&mut self, id: i32, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            return;
        };
        if self.mgmt.busy {
            return;
        }
        self.mgmt.busy = true;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_revoke_key(client, executor, &token, id).await;
            let _ = this.update(cx, |app, cx| {
                app.mgmt.busy = false;
                match result {
                    Ok(_) => {
                        app.mgmt.dialog = None;
                        let message = app.strings().mgmt.link_revoked.to_string();
                        app.show_toast(ToastKind::Success, message, cx);
                        app.mgmt_sync(false, cx);
                    }
                    Err(error) => {
                        app.show_toast(ToastKind::Error, error.message, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_remove_device(&mut self, hwid: String, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            return;
        };
        if self.mgmt.busy {
            return;
        }
        self.mgmt.busy = true;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_remove_device(client, executor, &token, &hwid).await;
            let _ = this.update(cx, |app, cx| {
                app.mgmt.busy = false;
                match result {
                    Ok(_) => {
                        let message = app.strings().mgmt.device_removed.to_string();
                        app.show_toast(ToastKind::Success, message, cx);
                        app.mgmt_sync(false, cx);
                    }
                    Err(error) => {
                        app.show_toast(ToastKind::Error, error.message, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn mgmt_topup_coin(&mut self, coin: &'static str, cx: &mut Context<Self>) {
        let topup = &mut self.mgmt.topup;
        topup.coin = Some(coin);
        topup.qty = None;
        topup.error = None;
        cx.notify();
    }

    pub fn mgmt_topup_qty(&mut self, qty: u32, cx: &mut Context<Self>) {
        let topup = &mut self.mgmt.topup;
        topup.qty = Some(qty);
        topup.error = None;
        cx.notify();
    }

    pub fn mgmt_topup_pay(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.settings.jwt_token.clone() else {
            return;
        };
        let Some(coin) = self.mgmt.topup.coin else {
            return;
        };
        let Some(qty) = self.mgmt.topup.qty else {
            return;
        };
        if self.mgmt.topup.busy {
            return;
        }
        self.mgmt.topup.busy = true;
        self.mgmt.topup.error = None;
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = api_create_payment(client, executor, &token, coin, qty).await;
            let _ = this.update(cx, |app, cx| {
                app.mgmt.topup.busy = false;
                match result {
                    Ok(invoice) => {
                        let topup = &mut app.mgmt.topup;
                        topup.qr = crate::share::qr_image(&invoice.address_in);
                        topup.invoice = Some(invoice);
                        topup.step = TopUpStep::Invoice;
                        topup.poll_gen = topup.poll_gen.wrapping_add(1);
                        let generation = topup.poll_gen;
                        cx.notify();
                        app.mgmt_poll_invoice(token, generation, cx);
                    }
                    Err(error) => {
                        app.mgmt.topup.error = Some(error.message);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn mgmt_poll_invoice(&mut self, token: String, generation: u64, cx: &mut Context<Self>) {
        let Some(tx_uuid) = self
            .mgmt
            .topup
            .invoice
            .as_ref()
            .map(|invoice| invoice.tx_uuid.clone())
        else {
            return;
        };
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| loop {
            executor.timer(Duration::from_secs(5)).await;
            let active = this
                .update(cx, |app, _| {
                    app.mgmt.topup.poll_gen == generation
                        && app.mgmt.topup.step == TopUpStep::Invoice
                })
                .unwrap_or(false);
            if !active {
                return;
            }
            let Ok(status) =
                api_payment_status(client.clone(), executor.clone(), &token, &tx_uuid).await
            else {
                continue;
            };
            if status.status == "completed" {
                let _ = this.update(cx, |app, cx| {
                    if app.mgmt.topup.poll_gen != generation {
                        return;
                    }
                    app.mgmt.topup.step = TopUpStep::Done;
                    app.mgmt.topup.poll_gen = app.mgmt.topup.poll_gen.wrapping_add(1);
                    let message = app.strings().mgmt.topup_done_title.to_string();
                    app.show_toast(ToastKind::Success, message, cx);
                    app.mgmt_sync(false, cx);
                });
                return;
            }
        })
        .detach();
    }

    pub fn mgmt_copy(&mut self, text: String, message: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(ToastKind::Success, message.to_string(), cx);
        cx.notify();
    }

    pub fn mgmt_open_bot(&mut self, start: &str, cx: &mut Context<Self>) {
        cx.open_url(&format!("tg://resolve?domain={BOT_USERNAME}&start={start}"));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_traffic_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(50 * 1024 * 1024), "50.0 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn parses_backend_timestamps() {
        assert!(parse_timestamp("2027-01-02T03:04:05").is_some());
        assert!(parse_timestamp("2027-01-02T03:04:05.123456").is_some());
        assert!(parse_timestamp("2027-01-02T03:04:05Z").is_some());
        assert_eq!(days_left("not-a-date"), 0);
    }

    #[test]
    fn masks_account_keys() {
        assert_eq!(mask_key("ABCD-EFGH-IJKL-MNOP"), "ABCD-EFGH-••••-••••");
    }

    #[test]
    fn records_traffic_samples() {
        let mut history = TrafficHistory::default();
        let keys = vec![KeyInfo {
            id: 7,
            used_traffic: Some(1024),
            ..Default::default()
        }];

        assert!(history.record(&keys));
        assert_eq!(history.recent(5).len(), 1);
        assert_eq!(point_value(&history.recent(5)[0], 7), Some(1024));
        assert_eq!(point_total(&history.recent(5)[0]), 1024);
    }

    #[test]
    fn totals_days_across_active_keys() {
        let expires = |days: i64| {
            (chrono::Utc::now() + chrono::Duration::days(days) + chrono::Duration::hours(1))
                .to_rfc3339()
        };
        let keys = vec![
            KeyInfo {
                id: 1,
                status: "active".into(),
                expires_at: expires(10),
                ..Default::default()
            },
            KeyInfo {
                id: 2,
                status: "active".into(),
                expires_at: expires(20),
                ..Default::default()
            },
            KeyInfo {
                id: 3,
                status: "paused".into(),
                expires_at: expires(30),
                ..Default::default()
            },
        ];

        assert_eq!(account_days(&keys), 30);
    }

    #[test]
    fn computes_key_usage_fraction() {
        let key = KeyInfo {
            used_traffic: Some(5 * 1024 * 1024),
            data_limit: Some(10 * 1024 * 1024),
            ..Default::default()
        };

        let fraction = key.traffic_fraction().expect("limited key");
        assert!((fraction - 0.5).abs() < 0.001);
        assert!(KeyInfo::default().traffic_fraction().is_none());
    }
}
