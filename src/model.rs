//! Subscription/profile model and import parsing.
//!
//! This mirrors the behaviour of the Tauri implementation closely enough for
//! the home screen: proxy links (vless://, hy2://, ...) are grouped into a
//! virtual "Server list" subscription, while HTTP(S) links are fetched and
//! parsed as subscription files.
//!
//! The heavy sing-box conversion that the Tauri backend performs is not needed
//! yet: the GPUI client only stores what the list and the TCP ping require.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose;
use base64::Engine as _;
use futures::channel::mpsc;
use futures::{AsyncReadExt as _, StreamExt as _};
use gpui::http_client::{
    http::HeaderMap, AsyncBody, HttpClient, HttpRequestExt as _, RedirectPolicy,
};
use gpui::SharedString;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::storage;

pub const VIRTUAL_SOURCE: &str = "clipboard";

pub const JSON_PROFILE_URI: &str = "internal://json";

pub const USER_AGENT: &str = "Happ/3.21.1";

const ANONYMOUS_OS: &str = "Flare VPN OS";

const ANONYMOUS_MODEL: &str = "Flare VPN Client";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub protocol: String,
    /// Host used for TCP ping. Kept separately because JSON profiles do not have
    /// a proxy URI to parse.
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub server_description: String,
    #[serde(default)]
    pub config_json: String,
    /// Cached list label; JSON configs are expensive to parse on every render.
    #[serde(skip)]
    pub(crate) display: OnceLock<SharedString>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub url_or_base64: String,
    #[serde(default)]
    pub custom_name: bool,
    pub profiles: Vec<Profile>,
    #[serde(default = "missing_subscription_metadata")]
    pub upload: i64,
    #[serde(default = "missing_subscription_metadata")]
    pub download: i64,
    #[serde(default = "missing_subscription_metadata")]
    pub total: i64,
    #[serde(default = "missing_subscription_metadata")]
    pub expire: i64,
    #[serde(default)]
    pub update_interval: i64,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub support_url: String,
    #[serde(default)]
    pub web_page_url: String,
}

fn missing_subscription_metadata() -> i64 {
    -1
}

impl Subscription {
    pub fn is_virtual(&self) -> bool {
        self.url_or_base64 == VIRTUAL_SOURCE
    }

    pub fn is_http(&self) -> bool {
        let url = self.url_or_base64.trim().to_ascii_lowercase();
        url.starts_with("http://") || url.starts_with("https://")
    }
}

#[derive(Clone, Debug, Default)]
pub struct ParsedSubscription {
    pub name: String,
    pub profiles: Vec<Profile>,
    pub upload: i64,
    pub download: i64,
    pub total: i64,
    pub expire: i64,
    pub update_interval: i64,
    pub description: String,
    pub support_url: String,
    pub web_page_url: String,
}

impl ParsedSubscription {
    fn clipboard(name: impl Into<String>, profiles: Vec<Profile>) -> Self {
        Self {
            name: name.into(),
            profiles,
            upload: -1,
            download: -1,
            total: -1,
            expire: -1,
            ..Default::default()
        }
    }
}

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:x}{counter:x}")
}

pub fn is_http_url(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    text.starts_with("http://") || text.starts_with("https://")
}

pub fn is_proxy_uri(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    const SCHEMES: [&str; 13] = [
        "vless://",
        "vmess://",
        "trojan://",
        "ss://",
        "shadowsocks://",
        "hysteria://",
        "hy://",
        "hysteria2://",
        "hy2://",
        "wireguard://",
        "wg://",
        "tuic://",
        "socks://",
    ];
    SCHEMES.iter().any(|scheme| text.starts_with(scheme))
}

pub fn parse_text(text: &str) -> Result<ParsedSubscription, String> {
    let parsed = parse_text_inner(text)?;
    // eager label warmup, so JSON config parsing stays off the render path
    for profile in &parsed.profiles {
        let _ = profile_display(profile);
    }
    Ok(parsed)
}

fn parse_text_inner(text: &str) -> Result<ParsedSubscription, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Clipboard is empty".to_string());
    }

    let lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();

    if lines.len() > 1
        && lines
            .iter()
            .all(|line| is_proxy_uri(line) || line.starts_with('{'))
    {
        let profiles = parse_lines(&lines);
        if profiles.is_empty() {
            return Err("No valid profiles found".to_string());
        }
        return Ok(ParsedSubscription::clipboard("Imported Profiles", profiles));
    }

    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let profile = profile_from_json(trimmed)
            .ok_or_else(|| "Could not parse the JSON profile".to_string())?;
        let name = profile.name.clone();
        return Ok(ParsedSubscription::clipboard(name, vec![profile]));
    }

    if is_proxy_uri(trimmed) {
        let profile = profile_from_uri(trimmed)?;
        let name = profile.name.clone();
        return Ok(ParsedSubscription::clipboard(name, vec![profile]));
    }

    let decoded = decode_base64_robust(trimmed);
    let decoded = decoded.trim();
    if decoded != trimmed {
        if let Some(profiles) = profiles_from_json_array(decoded) {
            return Ok(ParsedSubscription::clipboard("Imported Profiles", profiles));
        }

        if decoded.starts_with('{') && decoded.ends_with('}') {
            if let Some(profile) = profile_from_json(decoded) {
                let name = profile.name.clone();
                return Ok(ParsedSubscription::clipboard(name, vec![profile]));
            }
        }

        let decoded_lines: Vec<&str> = decoded
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let profiles = parse_lines(&decoded_lines);
        if !profiles.is_empty() {
            return Ok(ParsedSubscription::clipboard("Imported Profiles", profiles));
        }
    }

    Err("Invalid input: not a URI, JSON, base64 list or subscription URL".to_string())
}

pub async fn fetch_subscription(
    client: std::sync::Arc<dyn HttpClient>,
    executor: gpui::BackgroundExecutor,
    url: &str,
    settings: &crate::settings::AppSettings,
) -> Result<ParsedSubscription, String> {
    let user_agent = settings.user_agent.trim();
    let hwid = if settings.send_hwid {
        settings.subscription_device_id
    } else {
        settings.anonymous_device_id
    }
    .map(|id| id.to_string());
    let request_url = match &hwid {
        Some(hwid) => subscription_url_with_hwid(url, hwid),
        None => url.to_owned(),
    };

    let mut request = gpui::http_client::Request::builder()
        .method("GET")
        .uri(request_url)
        .header(
            "User-Agent",
            if user_agent.is_empty() {
                USER_AGENT
            } else {
                user_agent
            },
        )
        .header("Accept", "*/*")
        .follow_redirects(RedirectPolicy::FollowAll);
    if let Some(hwid) = &hwid {
        request = request.header("x-hwid", hwid.clone());
    }
    let os = if settings.send_os {
        match std::env::consts::OS {
            "linux" => "Linux",
            "windows" => "Windows",
            "macos" => "macOS",
            other => other,
        }
    } else {
        ANONYMOUS_OS
    };
    request = request.header("x-ver-os", os);
    let model = if settings.send_model {
        subscription_device_model()
    } else {
        ANONYMOUS_MODEL
    };
    request = request.header("x-device-model", model);
    let request = request
        .body(AsyncBody::empty())
        .map_err(|error| error.to_string())?;
    let timeout = Duration::from_secs(settings.update_timeout as u64);

    let response = futures::future::select(
        Box::pin(client.send(request)),
        // The snapshot releases replaced the standalone `gpui::Timer` with a
        // timer task on the background executor.
        Box::pin(executor.timer(timeout)),
    )
    .await;

    let response = match response {
        futures::future::Either::Left((response, _)) => {
            response.map_err(|error| error.to_string())?
        }
        futures::future::Either::Right(_) => return Err("Request timed out".to_string()),
    };

    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }

    let headers = response.headers().clone();
    let mut body = Vec::new();
    response
        .into_body()
        .read_to_end(&mut body)
        .await
        .map_err(|error| error.to_string())?;
    let body = String::from_utf8_lossy(&body).to_string();

    parse_subscription_response(url, &headers, &body)
}

fn subscription_url_with_hwid(url: &str, hwid: &str) -> String {
    let (base, fragment) = match url.split_once('#') {
        Some((base, fragment)) => (base, Some(fragment)),
        None => (url, None),
    };
    let separator = if base.contains('?') { '&' } else { '?' };
    let mut result = format!("{base}{separator}hwid={hwid}");
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(fragment);
    }
    result
}

fn subscription_device_model() -> &'static str {
    static MODEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| {
        device_model()
            .map(|model| model.trim().to_owned())
            .filter(|model| {
                !model.is_empty() && gpui::http_client::http::HeaderValue::from_str(model).is_ok()
            })
            .unwrap_or_else(|| format!("{} {}", std::env::consts::OS, std::env::consts::ARCH))
    })
}

fn device_model() -> Option<String> {
    #[cfg(target_os = "linux")]
    return std::fs::read_to_string("/sys/devices/virtual/dmi/id/product_name").ok();

    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.model"])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let output = std::process::Command::new("reg.exe")
            .args([
                "query",
                r"HKLM\HARDWARE\DESCRIPTION\System\BIOS",
                "/v",
                "SystemProductName",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        text.lines()
            .find_map(|line| line.split_once("REG_SZ").map(|(_, model)| model.to_owned()))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    None
}

fn parse_subscription_response(
    url: &str,
    headers: &HeaderMap,
    body: &str,
) -> Result<ParsedSubscription, String> {
    let mut name = url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_else(|| "Subscription".to_string());

    if let Some(value) = header_str(headers, "profile-title") {
        name = decode_subscription_name(value);
    } else if let Some(value) = header_str(headers, "content-disposition") {
        if let Some(name_start) = value.find("filename*=") {
            let value = &value[name_start + 10..];
            if let Some(separator) = value.find("''") {
                name = decode_subscription_name(&value[separator + 2..]);
            }
        } else if let Some(name_start) = value.find("filename=") {
            name = decode_subscription_name(
                value[name_start + 9..].trim_matches('"').trim_matches('\''),
            );
        }
    }

    let mut update_interval = 0;
    for header in [
        "profile-update-interval",
        "subscription-update-interval",
        "update-interval",
        "interval-update",
    ] {
        if let Some(value) = header_str(headers, header) {
            update_interval = parse_interval_to_seconds(value);
            if update_interval > 0 {
                break;
            }
        }
    }

    let mut upload = -1;
    let mut download = -1;
    let mut total = -1;
    let mut expire = -1;

    if let Some(value) = header_str(headers, "subscription-userinfo") {
        for part in value.split(';') {
            let mut pair = part.splitn(2, '=');
            let Some(key) = pair.next() else { continue };
            let Some(value) = pair.next() else { continue };
            let Ok(value) = value.trim().parse::<i64>() else {
                continue;
            };
            match key.trim().to_ascii_lowercase().as_str() {
                "upload" => upload = value,
                "download" => download = value,
                "total" => total = value,
                "expire" => expire = value,
                _ => {}
            }
        }
    }

    let mut description_parts = Vec::new();
    for header in [
        "announce",
        "profile-description",
        "profile-message",
        "description",
    ] {
        if let Some(value) = header_str(headers, header) {
            let decoded = decode_subscription_name(value);
            if !decoded.is_empty() {
                description_parts.push(decoded);
            }
        }
    }

    let (body_title, body_interval, profiles) = parse_subscription_body(body)?;
    if let Some(title) = body_title {
        let decoded = decode_subscription_name(&title);
        if !decoded.is_empty() {
            name = decoded;
        }
    }
    if update_interval == 0 && body_interval > 0 {
        update_interval = body_interval;
    }

    Ok(ParsedSubscription {
        name,
        profiles,
        upload,
        download,
        total,
        expire,
        update_interval,
        description: description_parts.join("\n"),
        support_url: header_str(headers, "support-url")
            .unwrap_or_default()
            .to_string(),
        web_page_url: header_str(headers, "profile-web-page-url")
            .unwrap_or_default()
            .to_string(),
    })
}

fn parse_subscription_body(body: &str) -> Result<(Option<String>, i64, Vec<Profile>), String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("Subscription response is empty".to_string());
    }

    if trimmed.starts_with('[') {
        if let Some(profiles) = profiles_from_json_array(trimmed) {
            return Ok((None, 0, profiles));
        }
    }

    let decoded = decode_base64_robust(trimmed);
    let decoded = decoded.trim();
    let candidate = if decoded != trimmed
        && (decoded.contains("://") || decoded.starts_with('[') || decoded.starts_with('{'))
    {
        decoded
    } else {
        trimmed
    };

    if candidate.starts_with('[') {
        if let Some(profiles) = profiles_from_json_array(candidate) {
            return Ok((None, 0, profiles));
        }
    }

    let mut title = None;
    let mut interval = 0;
    let mut profile_lines = Vec::new();

    for raw_line in candidate.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(value) = metadata_value(
            line,
            &["profile-title", "subscription-name", "profile-name"],
        ) {
            if title.is_none() {
                title = Some(value);
            }
            continue;
        }

        if let Some(value) = metadata_value(
            line,
            &[
                "profile-update-interval",
                "subscription-update-interval",
                "update-interval",
                "interval-update",
            ],
        ) {
            if interval == 0 {
                interval = parse_interval_to_seconds(&value);
            }
            continue;
        }

        profile_lines.push(line);
    }

    let profiles = parse_lines(&profile_lines);
    if profiles.is_empty() {
        return Err("No profiles found in subscription".to_string());
    }

    Ok((title, interval, profiles))
}

/// `key: value` or `key=value`, optionally prefixed with a comment marker.
fn metadata_value(line: &str, keys: &[&str]) -> Option<String> {
    let line = line
        .trim_start_matches(|ch: char| ch == '#' || ch == '/' || ch == ';' || ch.is_whitespace());
    let (key, value) = line.split_once([':', '='])?;
    let key = key.trim().to_ascii_lowercase();
    if keys.iter().any(|candidate| *candidate == key) {
        let value = value.trim();
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    } else {
        None
    }
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn profiles_from_json_array(text: &str) -> Option<Vec<Profile>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let items = value.as_array()?;
    let mut profiles = Vec::new();

    for item in items {
        match item {
            Value::String(uri) => {
                let uri = uri.trim();
                if is_proxy_uri(uri) {
                    if let Ok(profile) = profile_from_uri(uri) {
                        profiles.push(profile);
                    }
                } else if uri.starts_with('{') {
                    if let Some(profile) = profile_from_json(uri) {
                        profiles.push(profile);
                    }
                }
            }
            Value::Object(_) => {
                let text = item.to_string();
                if let Some(profile) = profile_from_json(&text) {
                    profiles.push(profile);
                }
            }
            _ => {}
        }
    }

    if profiles.is_empty() {
        None
    } else {
        Some(profiles)
    }
}

fn parse_lines(lines: &[&str]) -> Vec<Profile> {
    let mut profiles = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with('{') {
            if let Some(profile) = profile_from_json(line) {
                profiles.push(profile);
            }
            continue;
        }

        if !is_proxy_uri(line) {
            continue;
        }

        if let Ok(mut profile) = profile_from_uri(line) {
            if profile.name.is_empty() || profile.name == "URI Profile" {
                profile.name = format!("Profile {}", index + 1);
            }
            profiles.push(profile);
        }
    }

    profiles
}

pub fn profile_from_uri(uri: &str) -> Result<Profile, String> {
    let uri = uri.trim();
    let scheme = uri
        .split_once("://")
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .ok_or_else(|| "Not a proxy URI".to_string())?;

    match scheme.as_str() {
        "vmess" => profile_from_vmess(uri),
        "ss" | "shadowsocks" => {
            profile_from_shadowsocks(uri).or_else(|_| profile_from_generic(uri, &scheme))
        }
        _ => profile_from_generic(uri, &scheme),
    }
}

fn profile_from_generic(uri: &str, scheme: &str) -> Result<Profile, String> {
    let (server, port) = if matches!(scheme, "hy" | "hysteria" | "hy2" | "hysteria2") {
        let outbound = crate::parser::uri::parse_single_uri_to_xray(uri)?;
        let settings = &outbound["settings"];
        let server = settings["address"]
            .as_str()
            .unwrap_or_default()
            .trim_matches(['[', ']']);
        (
            server.to_owned(),
            value_as_port(&settings["port"]).unwrap_or(443),
        )
    } else {
        parse_host_port(uri)
            .ok_or_else(|| "Could not parse server address from the link".to_string())?
    };

    Ok(Profile {
        id: new_id(),
        name: uri_name(uri),
        uri: uri.to_string(),
        protocol: protocol_from_scheme(scheme),
        server,
        port,
        server_description: "URI Profile".to_string(),
        config_json: String::new(),
        display: OnceLock::new(),
    })
}

fn profile_from_vmess(uri: &str) -> Result<Profile, String> {
    let payload = uri
        .split_once("://")
        .map(|(_, payload)| payload)
        .ok_or_else(|| "Not a vmess link".to_string())?;
    let payload = payload.split('#').next().unwrap_or(payload);
    let decoded = decode_base64_robust(payload);
    let value: Value =
        serde_json::from_str(&decoded).map_err(|_| "Invalid vmess payload".to_string())?;

    let server = value
        .get("add")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let port = value.get("port").and_then(value_as_port).unwrap_or(0);
    if server.is_empty() || port == 0 {
        return Err("Invalid vmess server address".to_string());
    }

    let name = value
        .get("ps")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("VMess")
        .to_string();

    Ok(Profile {
        id: new_id(),
        name,
        uri: uri.to_string(),
        protocol: "vmess".to_string(),
        server,
        port,
        server_description: "URI Profile".to_string(),
        config_json: String::new(),
        display: OnceLock::new(),
    })
}

fn profile_from_shadowsocks(uri: &str) -> Result<Profile, String> {
    let rest = uri
        .split_once("://")
        .map(|(_, rest)| rest)
        .ok_or_else(|| "Not a shadowsocks link".to_string())?;
    let rest = rest.split('#').next().unwrap_or(rest);
    let rest = rest.split('?').next().unwrap_or(rest);

    let authority = if let Some((_, authority)) = rest.rsplit_once('@') {
        authority.to_string()
    } else {
        // Legacy form: ss://base64(method:password@host:port)
        let decoded = decode_base64_robust(rest);
        match decoded.trim().rsplit_once('@') {
            Some((_, authority)) => authority.to_string(),
            None => return Err("Invalid shadowsocks link".to_string()),
        }
    };

    let (server, port) = parse_authority(&authority)
        .ok_or_else(|| "Could not parse shadowsocks server address".to_string())?;

    Ok(Profile {
        id: new_id(),
        name: uri_name(uri),
        uri: uri.to_string(),
        protocol: "shadowsocks".to_string(),
        server,
        port,
        server_description: "URI Profile".to_string(),
        config_json: String::new(),
        display: OnceLock::new(),
    })
}

/// JSON profile parsing (sing-box or Xray). The original JSON is kept so it can
/// be handed to the backend later.
pub fn profile_from_json(text: &str) -> Option<Profile> {
    let value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    if object.is_empty() {
        return None;
    }

    let config = value
        .get("config")
        .filter(|nested| {
            nested.is_object()
                && value.get("outbounds").is_none()
                && value.get("endpoints").is_none()
                && value.get("type").is_none()
                && value.get("protocol").is_none()
        })
        .unwrap_or(&value);
    let outbound = primary_outbound(config);

    let mut server = outbound
        .get("server")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut port = outbound
        .get("server_port")
        .or_else(|| outbound.get("port"))
        .and_then(value_as_port)
        .unwrap_or(0);

    if server.is_empty() || port == 0 {
        if let Some(settings) = outbound.get("settings") {
            let entry = settings["vnext"]
                .get(0)
                .or_else(|| settings["servers"].get(0))
                .unwrap_or(settings);
            server = entry["address"].as_str().unwrap_or(&server).to_owned();
            port = entry.get("port").and_then(value_as_port).unwrap_or(port);
        }
    }

    let protocol = outbound
        .get("type")
        .or_else(|| outbound.get("protocol"))
        .and_then(Value::as_str)
        .unwrap_or("json")
        .to_string();

    let name = config
        .get("remarks")
        .or_else(|| object.get("remarks"))
        .or_else(|| object.get("name"))
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .or_else(|| tag_name(config))
        .or_else(|| tag_name(outbound))
        .or_else(|| {
            outbound
                .get("server")
                .and_then(Value::as_str)
                .filter(|server| !server.is_empty())
        })
        .unwrap_or("JSON Profile")
        .to_string();

    Some(Profile {
        id: new_id(),
        name,
        uri: JSON_PROFILE_URI.to_string(),
        protocol,
        server,
        port,
        server_description: "JSON Profile".to_string(),
        config_json: text.to_string(),
        display: OnceLock::new(),
    })
}

fn primary_outbound(value: &Value) -> &Value {
    let Some(outbounds) = value.get("outbounds").and_then(Value::as_array) else {
        return value;
    };
    outbounds
        .iter()
        .find(|outbound| {
            outbound.get("server").is_some()
                || outbound.get("settings").is_some_and(|settings| {
                    settings.get("vnext").is_some()
                        || settings.get("servers").is_some()
                        || settings.get("address").is_some()
                })
        })
        .or_else(|| outbounds.first())
        .unwrap_or(value)
}

fn tag_name(value: &Value) -> Option<&str> {
    value
        .get("tag")
        .and_then(Value::as_str)
        .filter(|tag| !tag.is_empty() && *tag != "proxy" && *tag != "direct")
}

fn value_as_port(value: &Value) -> Option<u16> {
    value
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .or_else(|| value.as_str().and_then(|port| port.parse().ok()))
}

fn protocol_from_scheme(scheme: &str) -> String {
    match scheme.to_ascii_lowercase().as_str() {
        "ss" | "shadowsocks" => "shadowsocks",
        "hy" | "hysteria" => "hysteria",
        "hy2" | "hysteria2" => "hysteria2",
        "wg" | "wireguard" => "wireguard",
        other => other,
    }
    .to_string()
}

pub fn protocol_base(protocol: &str) -> String {
    if protocol.is_empty() {
        return "Unknown".to_string();
    }

    let lower = protocol.to_ascii_lowercase();
    if lower.contains("vless") {
        "VLESS".to_string()
    } else if lower.contains("vmess") {
        "VMess".to_string()
    } else if lower.contains("trojan") {
        "Trojan".to_string()
    } else if lower.contains("shadowsocks") || lower == "ss" {
        "Shadowsocks".to_string()
    } else if lower.contains("hysteria") || lower.contains("hy2") {
        "Hysteria 2".to_string()
    } else {
        protocol.to_ascii_uppercase()
    }
}

/// Label shown under the profile name, mirroring `getProtocolDisplay` from the
/// Tauri frontend: `VLESS / TCP / REALITY`, with `| JSON` for raw configs.
/// Parsing of `config_json` happens once per profile because the label is
/// requested for every row on every frame and for every search keystroke.
pub fn profile_display(profile: &Profile) -> SharedString {
    profile
        .display
        .get_or_init(|| SharedString::new(compute_profile_display(profile)))
        .clone()
}

fn compute_profile_display(profile: &Profile) -> String {
    let base = protocol_base(&profile.protocol);
    let is_json = !profile.config_json.is_empty()
        && (profile.uri.is_empty() || profile.uri == JSON_PROFILE_URI);

    let mut transport = String::new();
    let mut security = String::new();

    if is_json {
        if let Ok(value) = serde_json::from_str::<Value>(&profile.config_json) {
            let outbound = primary_outbound(&value);
            let stream = outbound.get("streamSettings");

            transport = outbound
                .get("transport")
                .and_then(|transport| transport.get("type"))
                .or_else(|| stream.and_then(|stream| stream.get("network")))
                .and_then(Value::as_str)
                .unwrap_or("TCP")
                .to_ascii_uppercase();
            normalize_transport(&mut transport);

            if let Some(tls) = outbound.get("tls") {
                if tls
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    let reality = tls
                        .get("reality")
                        .and_then(|reality| reality.get("enabled"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    security = if reality { "REALITY" } else { "TLS" }.to_string();
                }
            } else if let Some(sec) = stream
                .and_then(|stream| stream.get("security"))
                .and_then(Value::as_str)
            {
                if sec.eq_ignore_ascii_case("reality") {
                    security = "REALITY".to_string();
                } else if sec.eq_ignore_ascii_case("tls") {
                    security = "TLS".to_string();
                }
            }
        }
    } else if !profile.uri.is_empty() {
        if base == "VMess" {
            if let Some(payload) = profile.uri.split_once("://").map(|(_, payload)| payload) {
                let payload = payload.split('#').next().unwrap_or(payload);
                let decoded = decode_base64_robust(payload);
                if let Ok(value) = serde_json::from_str::<Value>(&decoded) {
                    transport = value
                        .get("net")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_uppercase();
                    normalize_transport(&mut transport);
                    if value.get("tls").and_then(Value::as_str) == Some("tls") {
                        security = "TLS".to_string();
                    }
                }
            }
        } else if let Some((_, query)) = profile.uri.split_once('?') {
            let query = query.split('#').next().unwrap_or(query);
            for part in query.split('&') {
                let (key, value) = part.split_once('=').unwrap_or((part, ""));
                match key {
                    "type" => {
                        transport = value.to_ascii_uppercase();
                        normalize_transport(&mut transport);
                    }
                    "security" => security = value.to_ascii_uppercase(),
                    _ => {}
                }
            }
        }
    }

    if base == "Hysteria 2" {
        security = "TLS".to_string();
    }

    let mut parts = vec![base];
    if !transport.is_empty() {
        parts.push(transport);
    }
    if !security.is_empty() {
        parts.push(security);
    }

    let mut display = parts.join(" / ");
    if is_json {
        display.push_str(" | JSON");
    }
    display
}

fn normalize_transport(transport: &mut String) {
    match transport.as_str() {
        "GRPC" => *transport = "gRPC".to_string(),
        "HTTPUPGRADE" => *transport = "HTTPUpgrade".to_string(),
        _ => {}
    }
}

fn uri_name(uri: &str) -> String {
    match uri.split_once('#') {
        Some((_, fragment)) if !fragment.is_empty() => {
            let name = percent_decode(fragment);
            if name.trim().is_empty() {
                "URI Profile".to_string()
            } else {
                name
            }
        }
        _ => "URI Profile".to_string(),
    }
}

fn parse_host_port(uri: &str) -> Option<(String, u16)> {
    let rest = uri.split_once("://")?.1;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let authority = rest.rsplit('@').next().unwrap_or(rest);
    parse_authority(authority)
}

fn parse_authority(authority: &str) -> Option<(String, u16)> {
    let authority = authority.split('/').next().unwrap_or(authority);

    if let Some(rest) = authority.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        let port = rest.strip_prefix(':')?.parse().ok()?;
        if host.is_empty() || port == 0 {
            return None;
        }
        return Some((host.to_string(), port));
    }

    let (host, port) = authority.rsplit_once(':')?;
    let port = port.parse().ok()?;
    if host.is_empty() || port == 0 {
        return None;
    }
    Some((host.to_string(), port))
}

fn decode_base64_robust(text: &str) -> String {
    let clean_text: String = text
        .chars()
        .filter(|ch| {
            ch.is_ascii_alphanumeric()
                || *ch == '+'
                || *ch == '/'
                || *ch == '='
                || *ch == '-'
                || *ch == '_'
        })
        .collect();

    let mut padded_text = clean_text.clone();
    let padding = padded_text.len() % 4;
    if padding > 0 {
        for _ in 0..(4 - padding) {
            padded_text.push('=');
        }
    }

    let try_decode = |text: &str| -> Option<String> {
        for engine in [
            &general_purpose::STANDARD,
            &general_purpose::STANDARD_NO_PAD,
            &general_purpose::URL_SAFE,
            &general_purpose::URL_SAFE_NO_PAD,
        ] {
            if let Ok(bytes) = engine.decode(text) {
                if let Ok(text) = String::from_utf8(bytes) {
                    return Some(text);
                }
            }
        }
        None
    };

    if let Some(text) = try_decode(&padded_text) {
        return text;
    }
    if let Some(text) = try_decode(&clean_text) {
        return text;
    }

    text.to_string()
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                decoded.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }

    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_subscription_name(value: &str) -> String {
    let trimmed = value.trim();
    if !trimmed.to_ascii_lowercase().starts_with("base64:") {
        if trimmed.contains('%') {
            let decoded = percent_decode(trimmed);
            if !decoded.trim().is_empty() {
                return decoded.trim().to_string();
            }
        }
        return trimmed.to_string();
    }

    let encoded = &trimmed[7..];
    let decoded = decode_base64_robust(encoded);
    if decoded != encoded {
        decoded.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_interval_to_seconds(value: &str) -> i64 {
    let value = value.trim();
    if let Ok(hours) = value.parse::<f64>() {
        if hours <= 240.0 {
            return (hours * 3600.0) as i64;
        }
        return hours as i64;
    }

    let lowercase = value.to_ascii_lowercase();
    let number: String = value
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == '.')
        .collect();
    let Ok(number) = number.parse::<f64>() else {
        return 0;
    };

    if lowercase.contains('h') || lowercase.contains('ч') {
        (number * 3600.0) as i64
    } else if lowercase.contains('m') || lowercase.contains('м') {
        (number * 60.0) as i64
    } else if lowercase.contains('d') || lowercase.contains('д') {
        (number * 86400.0) as i64
    } else {
        number as i64
    }
}

/// Profile id reuse on refresh so ping results and selections survive.
pub fn merge_profiles(existing: &[Profile], fresh: Vec<Profile>) -> Vec<Profile> {
    let mut taken = vec![false; existing.len()];
    let mut by_uri: HashMap<&str, VecDeque<usize>> = HashMap::new();
    let mut by_json_name: HashMap<&str, VecDeque<usize>> = HashMap::new();
    let mut by_name_server: HashMap<String, VecDeque<usize>> = HashMap::new();

    for (index, profile) in existing.iter().enumerate() {
        if profile.uri == JSON_PROFILE_URI {
            by_json_name
                .entry(profile.name.as_str())
                .or_default()
                .push_back(index);
        } else if !profile.uri.is_empty() {
            by_uri
                .entry(profile.uri.as_str())
                .or_default()
                .push_back(index);
        }
        by_name_server
            .entry(pair_key(&profile.name, &profile.server))
            .or_default()
            .push_back(index);
    }

    fresh
        .into_iter()
        .map(|mut profile| {
            let by_uri_match = if profile.uri == JSON_PROFILE_URI {
                take_free(by_json_name.get_mut(profile.name.as_str()), &taken)
            } else if !profile.uri.is_empty() {
                take_free(by_uri.get_mut(profile.uri.as_str()), &taken)
            } else {
                None
            };
            let pair_key = pair_key(&profile.name, &profile.server);
            let by_pair_match = take_free(by_name_server.get_mut(pair_key.as_str()), &taken);

            match (by_uri_match, by_pair_match) {
                (Some(left), Some(right)) => {
                    let index = left.min(right);
                    taken[index] = true;
                    profile.id = existing[index].id.clone();
                }
                (Some(index), None) | (None, Some(index)) => {
                    taken[index] = true;
                    profile.id = existing[index].id.clone();
                }
                (None, None) => {
                    if profile.id.is_empty() {
                        profile.id = new_id();
                    }
                }
            }
            profile
        })
        .collect()
}

fn pair_key(name: &str, server: &str) -> String {
    let mut key = String::with_capacity(name.len() + server.len() + 1);
    key.push_str(name);
    key.push('\0');
    key.push_str(server);
    key
}

/// Earliest still-unused index in a per-key queue; consumed entries are dropped
/// so repeated lookups stay linear on large duplicate groups.
fn take_free(queue: Option<&mut VecDeque<usize>>, taken: &[bool]) -> Option<usize> {
    let queue = queue?;
    while let Some(&index) = queue.front() {
        if taken[index] {
            queue.pop_front();
        } else {
            return Some(index);
        }
    }
    None
}

pub fn traffic_remaining(upload: i64, download: i64, total: i64) -> (String, String, f32) {
    if total <= 0 {
        return (
            "—".into(),
            if total == 0 {
                "∞".into()
            } else {
                "—".into()
            },
            0.,
        );
    }
    let (total_amount, total_unit) = byte_amount(total as u64);
    let limit = format!("{total_amount} {total_unit}");
    if upload < 0 || download < 0 {
        return ("—".into(), limit, 0.);
    }
    let remaining = total.saturating_sub(upload.saturating_add(download)).max(0);
    let remaining_text = if remaining == 0 {
        "0".into()
    } else {
        let (amount, unit) = byte_amount(remaining as u64);
        if unit == total_unit {
            amount
        } else {
            format!("{amount} {unit}")
        }
    };
    (remaining_text, limit, remaining as f32 / total as f32)
}

fn byte_amount(bytes: u64) -> (String, &'static str) {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    let amount = if unit == 0 {
        bytes.to_string()
    } else {
        format!("{value:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    (amount, UNITS[unit])
}

pub fn format_interval(seconds: i64) -> String {
    if seconds <= 0 {
        return "—".to_string();
    }
    if seconds >= 3600 {
        format!("{} h", seconds / 3600)
    } else {
        format!("{} m", (seconds / 60).max(1))
    }
}

/// Expiry dates are stored as Unix seconds. A compact civil-date conversion
/// avoids pulling in a date-time dependency for a single label.
pub fn format_expiry(timestamp: i64) -> String {
    if timestamp <= 0 {
        return "—".to_string();
    }

    let days = timestamp.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{day:02}.{month:02}.{year:04}")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant's `civil_from_days` algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

fn storage_path() -> Option<PathBuf> {
    Some(crate::settings::data_dir()?.join("subscriptions.json"))
}

pub fn load_subscriptions() -> Vec<Subscription> {
    let Some(path) = storage_path() else {
        return Vec::new();
    };
    let Ok(contents) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    if contents.trim().is_empty() {
        return Vec::new();
    }
    match serde_json::from_str(&contents) {
        Ok(subscriptions) => subscriptions,
        Err(_) => {
            storage::backup_corrupt(&path);
            Vec::new()
        }
    }
}

/// Off-thread writer for `subscriptions.json`. Snapshots are queued as
/// serialized text; the worker drains the queue and writes only the newest one,
/// so bursts of edits collapse into a single disk write.
pub struct SubscriptionStore {
    sender: mpsc::UnboundedSender<String>,
    writer: Arc<WriterShared>,
}

impl SubscriptionStore {
    pub fn new(executor: gpui::BackgroundExecutor) -> Self {
        let (sender, receiver) = mpsc::unbounded();
        let writer = Arc::new(WriterShared {
            pending: Mutex::new(None),
            write_lock: Mutex::new(()),
            closed: AtomicBool::new(false),
            path: storage_path(),
        });
        let writer_task = writer.clone();
        executor
            .spawn(async move { write_snapshots(receiver, writer_task).await })
            .detach();
        Self { sender, writer }
    }

    pub fn save(&self, subscriptions: &[Subscription]) {
        let Ok(contents) = serde_json::to_string_pretty(subscriptions) else {
            return;
        };
        *self.writer.pending.lock().unwrap() = Some(contents.clone());
        let _ = self.sender.unbounded_send(contents);
    }

    /// Synchronous flush of the newest snapshot, used on shutdown. Setting the
    /// closed flag first makes any writer task that resumes later skip its
    /// queued snapshot, so the flushed one stays on disk.
    pub fn flush(&self) {
        self.writer.flush();
    }
}

struct WriterShared {
    pending: Mutex<Option<String>>,
    write_lock: Mutex<()>,
    closed: AtomicBool,
    path: Option<PathBuf>,
}

impl WriterShared {
    fn write(&self, contents: &str) -> bool {
        let _guard = self.write_lock.lock().unwrap();
        if self.closed.load(Ordering::SeqCst) {
            return false;
        }
        write_snapshot(self.path.as_deref(), contents);
        let mut pending = self.pending.lock().unwrap();
        if pending.as_deref() == Some(contents) {
            *pending = None;
        }
        true
    }

    fn flush(&self) {
        let _guard = self.write_lock.lock().unwrap();
        self.closed.store(true, Ordering::SeqCst);
        let snapshot = self.pending.lock().unwrap().take();
        if let Some(contents) = snapshot {
            write_snapshot(self.path.as_deref(), &contents);
        }
    }
}

async fn write_snapshots(mut receiver: mpsc::UnboundedReceiver<String>, writer: Arc<WriterShared>) {
    while let Some(first) = receiver.next().await {
        let mut latest = first;
        while let Ok(next) = receiver.try_recv() {
            latest = next;
        }
        if !writer.write(&latest) {
            break;
        }
    }
}

fn write_snapshot(path: Option<&Path>, contents: &str) {
    let Some(path) = path else {
        return;
    };
    let _ = storage::write_atomic_durable(path, contents);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_subscription_with_missing_metadata() {
        let subscription: Subscription = serde_json::from_str(
            r#"{"id":"sub","name":"Example","url_or_base64":"https://example.invalid","profiles":[],"upload":0}"#,
        )
        .unwrap();

        assert_eq!(subscription.upload, 0);
        assert_eq!(subscription.download, -1);
        assert_eq!(subscription.total, -1);
        assert_eq!(subscription.expire, -1);
        assert_eq!(subscription.update_interval, 0);
    }

    #[test]
    fn parses_vless_link() {
        let parsed = parse_text(
            "vless://11111111-2222-3333-4444-555555555555@example.com:443?security=tls#My%20Server",
        )
        .expect("vless should parse");

        assert_eq!(parsed.profiles.len(), 1);
        let profile = &parsed.profiles[0];
        assert_eq!(profile.name, "My Server");
        assert_eq!(profile.protocol, "vless");
        assert_eq!(profile.server, "example.com");
        assert_eq!(profile.port, 443);
    }

    #[test]
    fn parses_hysteria2_link() {
        let parsed = parse_text("hy2://secret@example.org:8443#Fast").expect("hy2 should parse");
        let profile = &parsed.profiles[0];
        assert_eq!(profile.protocol, "hysteria2");
        assert_eq!(profile.server, "example.org");
        assert_eq!(profile.port, 8443);
        assert_eq!(profile.name, "Fast");
    }

    #[test]
    fn parses_shadowsocks_link() {
        let parsed = parse_text("ss://YWVzLTI1Ni1nY206cGFzcw==@1.2.3.4:8388#SS")
            .expect("shadowsocks should parse");
        let profile = &parsed.profiles[0];
        assert_eq!(profile.protocol, "shadowsocks");
        assert_eq!(profile.server, "1.2.3.4");
        assert_eq!(profile.port, 8388);
    }

    #[test]
    fn parses_multiple_links() {
        let parsed =
            parse_text("vless://uuid@one.example:443#One\nhy2://pass@two.example:8443#Two")
                .expect("multiple links should parse");

        assert_eq!(parsed.profiles.len(), 2);
        assert_eq!(parsed.profiles[0].server, "one.example");
        assert_eq!(parsed.profiles[1].server, "two.example");
    }

    #[test]
    fn parses_base64_list() {
        let source = "vless://uuid@one.example:443#One";
        let encoded = general_purpose::STANDARD.encode(source);
        let parsed = parse_text(&encoded).expect("base64 list should parse");

        assert_eq!(parsed.profiles.len(), 1);
        assert_eq!(parsed.profiles[0].name, "One");
    }

    #[test]
    fn parses_subscription_body_with_metadata() {
        let body = "# profile-title: My VPN\n# profile-update-interval: 12\nvless://uuid@one.example:443#One";
        let (title, interval, profiles) = parse_subscription_body(body).expect("body should parse");

        assert_eq!(title.as_deref(), Some("My VPN"));
        assert_eq!(interval, 12 * 3600);
        assert_eq!(profiles.len(), 1);
    }

    #[test]
    fn refresh_keeps_matching_profile_ids() {
        let mut existing = parse_text("vless://uuid@one.example:443#One")
            .unwrap()
            .profiles;
        existing[0].id = "stable-id".to_string();

        let fresh = parse_text("vless://uuid@one.example:443#One")
            .unwrap()
            .profiles;
        let merged = merge_profiles(&existing, fresh);

        assert_eq!(merged[0].id, "stable-id");
    }

    fn test_profile(id: &str, name: &str, uri: &str, server: &str) -> Profile {
        Profile {
            id: id.to_owned(),
            name: name.to_owned(),
            uri: uri.to_owned(),
            server: server.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn merge_reuses_the_earliest_matching_id() {
        let existing = vec![
            test_profile("pair", "Alpha", "vless://one", "a.example"),
            test_profile("uri", "Beta", "vless://two", "b.example"),
        ];
        let fresh = vec![test_profile("", "Alpha", "vless://two", "a.example")];

        let merged = merge_profiles(&existing, fresh);

        assert_eq!(merged[0].id, "pair");
    }

    #[test]
    fn merge_matches_json_profiles_by_name() {
        let existing = vec![test_profile(
            "json-id",
            "Alpha",
            JSON_PROFILE_URI,
            "a.example",
        )];
        let fresh = vec![test_profile("", "Alpha", JSON_PROFILE_URI, "b.example")];

        let merged = merge_profiles(&existing, fresh);

        assert_eq!(merged[0].id, "json-id");
    }

    #[test]
    fn merge_hands_out_duplicate_ids_in_pool_order() {
        let existing = vec![
            test_profile("first", "Same", "", "same.example"),
            test_profile("second", "Same", "", "same.example"),
        ];
        let fresh = vec![
            test_profile("", "Same", "", "same.example"),
            test_profile("", "Same", "", "same.example"),
        ];

        let merged = merge_profiles(&existing, fresh);

        assert_eq!(merged[0].id, "first");
        assert_eq!(merged[1].id, "second");
    }

    #[test]
    fn store_writes_only_the_newest_queued_snapshot() {
        let path = std::env::temp_dir().join(format!("flarevpn-store-{}.json", new_id()));
        let (sender, receiver) = mpsc::unbounded();
        sender.unbounded_send("old".to_owned()).unwrap();
        sender.unbounded_send("new".to_owned()).unwrap();
        drop(sender);
        let writer = Arc::new(WriterShared {
            pending: Mutex::new(Some("new".to_owned())),
            write_lock: Mutex::new(()),
            closed: AtomicBool::new(false),
            path: Some(path.clone()),
        });

        futures::executor::block_on(write_snapshots(receiver, writer.clone()));

        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(writer.pending.lock().unwrap().is_none());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn flush_writes_the_pending_snapshot_and_blocks_later_writes() {
        let path = std::env::temp_dir().join(format!("flarevpn-flush-{}.json", new_id()));
        let writer = Arc::new(WriterShared {
            pending: Mutex::new(Some("pending".to_owned())),
            write_lock: Mutex::new(()),
            closed: AtomicBool::new(false),
            path: Some(path.clone()),
        });

        writer.flush();

        assert_eq!(fs::read_to_string(&path).unwrap(), "pending");
        assert!(!writer.write("stale"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "pending");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn formats_traffic_and_expiry() {
        assert_eq!(
            traffic_remaining(1024, 512, 4096),
            ("2.5".into(), "4 KB".into(), 0.625)
        );
        assert_eq!(
            traffic_remaining(4096, 1024, 4096),
            ("0".into(), "4 KB".into(), 0.)
        );
        assert_eq!(traffic_remaining(-1, -1, 0), ("—".into(), "∞".into(), 0.));
        assert_eq!(format_expiry(0), "—");
        assert_eq!(format_expiry(1_700_000_000), "14.11.2023");
    }

    #[test]
    fn describes_profile_protocol_details() {
        let parsed = parse_text("vless://uuid@example.com:443?type=ws&security=tls#WS").unwrap();
        assert_eq!(profile_display(&parsed.profiles[0]), "VLESS / WS / TLS");

        let parsed = parse_text("hy2://secret@example.org:8443#Fast").unwrap();
        assert_eq!(profile_display(&parsed.profiles[0]), "Hysteria 2 / TLS");

        let json = r#"{
            "outbounds": [{
                "type": "vless",
                "server": "example.com",
                "server_port": 443,
                "transport": { "type": "tcp" },
                "tls": { "enabled": true, "reality": { "enabled": true } }
            }]
        }"#;
        let profile = profile_from_json(json).expect("json should parse");
        assert_eq!(profile_display(&profile), "VLESS / TCP / REALITY | JSON");

        let serialized = serde_json::to_string(&profile).unwrap();
        assert!(!serialized.contains("display"));
        let restored: Profile = serde_json::from_str(&serialized).unwrap();
        assert_eq!(profile_display(&restored), "VLESS / TCP / REALITY | JSON");

        let xray_json = r#"{
            "outbounds": [
                { "protocol": "freedom", "tag": "direct" },
                {
                    "protocol": "vless",
                    "tag": "proxy",
                    "settings": { "vnext": [{ "address": "example.com", "port": 443 }] },
                    "streamSettings": { "network": "tcp", "security": "reality" }
                }
            ]
        }"#;
        let xray_profile = profile_from_json(xray_json).expect("xray json should parse");
        assert_eq!(profile_display(&xray_profile), "VLESS / TCP / REALITY | JSON");

        let singbox_multi = r#"{
            "outbounds": [
                { "type": "direct", "tag": "direct" },
                {
                    "type": "vless",
                    "tag": "proxy",
                    "server": "example.com",
                    "server_port": 443,
                    "transport": { "type": "grpc" },
                    "tls": { "enabled": true, "reality": { "enabled": true } }
                }
            ]
        }"#;
        let multi_profile = profile_from_json(singbox_multi).expect("sing-box json should parse");
        assert_eq!(profile_display(&multi_profile), "VLESS / gRPC / REALITY | JSON");
    }

    #[test]
    fn fetches_refreshes_and_merges_a_subscription() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let body = "# profile-title: Local Test\n# profile-update-interval: 12\n\
                    vless://uuid@p1.example.com:443?type=tcp&security=reality#Alpha\n\
                    hy2://pass@p2.example.com:8443#Beta\n";

        let mut settings = crate::settings::AppSettings {
            user_agent: "FlareTest/1.0".into(),
            send_hwid: true,
            send_os: true,
            send_model: true,
            ..Default::default()
        };
        settings.ensure_subscription_device_id();
        let expected_hwid = settings.subscription_device_id.unwrap().to_string();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]).to_ascii_lowercase();
            assert!(request.starts_with(&format!("get /sub.txt?hwid={expected_hwid} ")));
            assert!(request.contains("user-agent: flaretest/1.0"));
            assert!(request.contains(&format!("x-hwid: {expected_hwid}")));
            assert!(request.contains("x-ver-os: "));
            assert!(request.contains("x-device-model: "));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });

        let mut existing =
            parse_text("vless://uuid@p1.example.com:443?type=tcp&security=reality#Alpha")
                .unwrap()
                .profiles;
        existing[0].id = "stable-id".to_string();

        let client: std::sync::Arc<dyn HttpClient> =
            std::sync::Arc::new(crate::http::ReqwestClient::new());
        let executor =
            gpui::BackgroundExecutor::new(std::sync::Arc::new(gpui::TestDispatcher::new(0)));
        let parsed = futures::executor::block_on(fetch_subscription(
            client,
            executor,
            &format!("http://{address}/sub.txt"),
            &settings,
        ))
        .expect("subscription should download");

        assert_eq!(parsed.name, "Local Test");
        assert_eq!(parsed.update_interval, 12 * 3600);
        assert_eq!(parsed.profiles.len(), 2);

        let merged = merge_profiles(&existing, parsed.profiles);
        assert_eq!(merged[0].id, "stable-id");
        assert_eq!(merged[1].name, "Beta");

        server.join().unwrap();
    }

    #[test]
    fn sends_anonymous_device_headers_when_toggles_are_off() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let body = "vless://uuid@p1.example.com:443?type=tcp&security=reality#Alpha\n";

        let mut settings = crate::settings::AppSettings::default();
        settings.ensure_anonymous_device_id();
        let expected_hwid = settings.anonymous_device_id.unwrap().to_string();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]).to_ascii_lowercase();
            assert!(request.starts_with(&format!("get /sub.txt?hwid={expected_hwid} ")));
            assert!(request.contains(&format!("x-hwid: {expected_hwid}")));
            assert!(request.contains("x-ver-os: flare vpn os"));
            assert!(request.contains("x-device-model: flare vpn client"));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });

        let client: std::sync::Arc<dyn HttpClient> =
            std::sync::Arc::new(crate::http::ReqwestClient::new());
        let executor =
            gpui::BackgroundExecutor::new(std::sync::Arc::new(gpui::TestDispatcher::new(0)));
        let parsed = futures::executor::block_on(fetch_subscription(
            client,
            executor,
            &format!("http://{address}/sub.txt"),
            &settings,
        ))
        .expect("subscription should download");

        assert_eq!(parsed.profiles.len(), 1);
        server.join().unwrap();
    }
}
