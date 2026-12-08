use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::storage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PingType {
    /// Full request to the test URL through the selected profile.
    #[default]
    Proxy,
    /// TCP handshake to the profile endpoint.
    Tcp,
    /// ICMP echo via the system `ping` binary.
    Icmp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PingDisplayStyle {
    #[default]
    Time,
    Icon,
    Both,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModifierKey {
    #[default]
    Control,
    Alt,
    Shift,
    Super,
    None,
}

impl ModifierKey {
    pub fn active(self, modifiers: &gpui::Modifiers) -> bool {
        match self {
            Self::Control => modifiers.control,
            Self::Alt => modifiers.alt,
            Self::Shift => modifiers.shift,
            Self::Super => modifiers.platform,
            Self::None => {
                !modifiers.control && !modifiers.alt && !modifiers.shift && !modifiers.platform
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub fragmentation_enabled: bool,
    pub fragmentation_fallback: String,
    pub fragmentation_timeout: i64,

    pub mux_enabled: bool,
    pub mux_protocol: String,
    pub mux_concurrency: i64,
    pub mux_padding: bool,

    pub tls_spoof_enabled: bool,
    pub tls_spoof_domain: String,
    pub tls_spoof_method: String,
    pub tls_fingerprint: String,

    pub remote_dns: String,
    pub remote_dns_type: String,
    pub custom_remote_dns: String,
    pub remote_dns_strictly_tun: bool,
    pub dns_optimistic: bool,
    pub parallel_dns_enabled: bool,
    pub secondary_remote_dns: String,
    pub secondary_remote_dns_type: String,
    pub secondary_custom_remote_dns: String,
    pub fake_ip_enabled: bool,

    pub split_tunneling_enabled: bool,
    #[serde(alias = "split_tunneling_mode")]
    pub split_tunneling_apps_mode: String,
    pub split_tunneling_domains_mode: String,
    pub split_tunneling_apps: Vec<String>,
    pub split_tunneling_domains: Vec<String>,

    pub reset_chain_on_disconnect: bool,
    pub chain_profile_ids: Vec<String>,
    /// Profile restored on the next launch when it still exists.
    pub selected_profile_id: Option<String>,
    pub mtu_auto: bool,
    pub mtu_value: i64,
    pub network_stack: String,

    /// Sing-box core journal capture.
    pub core_log_enabled: bool,
    /// Minimum level written by the sing-box core.
    pub core_log_level: String,

    pub ping_type: PingType,
    pub ping_test_url: String,
    pub ping_display_style: PingDisplayStyle,
    pub ping_timeout: i64,
    /// Modifier held while left-clicking a profile to run a latency check.
    pub ping_modifier: ModifierKey,
    /// Modifier held while right-clicking a profile to add or remove a chain hop.
    pub chain_modifier: ModifierKey,

    /// Per-subscription updates after each announced interval.
    pub update_interval: bool,
    /// Fixed global interval updates for every subscription.
    pub auto_update: bool,
    pub auto_update_interval: i64,
    /// Network timeout for subscription downloads, seconds.
    pub update_timeout: i64,
    pub user_agent: String,
    pub send_hwid: bool,
    pub subscription_device_id: Option<uuid::Uuid>,
    pub anonymous_device_id: Option<uuid::Uuid>,
    pub send_os: bool,
    pub send_model: bool,

    /// Window close behavior: minimize to the system tray instead of quitting.
    pub close_to_tray: bool,
    /// Application registration for launch at user login.
    pub autostart: bool,
    /// Connection of the saved profile as soon as the application starts.
    pub auto_connect: bool,
    /// Automatic reconnect after an unexpected tunnel exit.
    pub auto_reconnect: bool,
    /// Traffic blocking while an automatic reconnect is in progress.
    pub kill_switch: bool,
    /// Expanded subscription cards when the app starts.
    pub expand_subscriptions_on_start: bool,
    /// Interface language: `auto`, `en` or `ru`.
    pub language: String,

    pub accent_color: u32,
    pub accent_custom: bool,
    /// Absolute path of the workspace background image.
    pub background_image: Option<String>,

    /// Session token of the management account.
    pub jwt_token: Option<String>,
    /// Whether the session belongs to an account without a linked Telegram.
    pub anonymous_session: bool,
    /// Recovery key of an anonymous account.
    pub account_key: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            fragmentation_enabled: false,
            fragmentation_fallback: "enabled".to_string(),
            fragmentation_timeout: 300,

            mux_enabled: false,
            mux_protocol: "h2mux".to_string(),
            mux_concurrency: 4,
            mux_padding: false,

            tls_spoof_enabled: false,
            tls_spoof_domain: "google.com".to_string(),
            tls_spoof_method: "wrong-ack".to_string(),
            tls_fingerprint: "auto".to_string(),

            remote_dns: "auto".to_string(),
            remote_dns_type: "doh".to_string(),
            custom_remote_dns: String::new(),
            remote_dns_strictly_tun: false,
            dns_optimistic: true,
            parallel_dns_enabled: false,
            secondary_remote_dns: "google".to_string(),
            secondary_remote_dns_type: "doh".to_string(),
            secondary_custom_remote_dns: String::new(),
            fake_ip_enabled: false,

            split_tunneling_enabled: false,
            split_tunneling_apps_mode: "whitelist".to_string(),
            split_tunneling_domains_mode: "blacklist".to_string(),
            split_tunneling_apps: Vec::new(),
            split_tunneling_domains: Vec::new(),

            reset_chain_on_disconnect: false,
            chain_profile_ids: Vec::new(),
            selected_profile_id: None,
            mtu_auto: true,
            mtu_value: 1500,
            network_stack: "mixed".to_string(),

            core_log_enabled: false,
            core_log_level: "warn".to_string(),

            ping_type: PingType::Proxy,
            ping_test_url: "https://www.google.com/generate_204".to_string(),
            ping_display_style: PingDisplayStyle::Time,
            ping_timeout: 10,
            ping_modifier: ModifierKey::Control,
            chain_modifier: ModifierKey::Control,

            update_interval: true,
            auto_update: false,
            auto_update_interval: 3600,
            update_timeout: 10,
            user_agent: crate::model::USER_AGENT.to_string(),
            send_hwid: false,
            subscription_device_id: None,
            anonymous_device_id: None,
            send_os: false,
            send_model: false,
            close_to_tray: true,
            autostart: false,
            auto_connect: false,
            auto_reconnect: true,
            kill_switch: false,
            expand_subscriptions_on_start: true,
            language: "auto".to_string(),
            accent_color: crate::theme::DEFAULT_ACCENT,
            accent_custom: false,
            background_image: None,
            jwt_token: None,
            anonymous_session: false,
            account_key: None,
        }
    }
}

impl AppSettings {
    pub fn ensure_subscription_device_id(&mut self) {
        self.subscription_device_id
            .get_or_insert_with(uuid::Uuid::new_v4);
    }

    pub fn ensure_anonymous_device_id(&mut self) {
        self.anonymous_device_id
            .get_or_insert_with(uuid::Uuid::new_v4);
    }

    /// Sanitization of values that cannot be persisted in a broken state.
    pub fn sanitize(&mut self) {
        self.tls_spoof_domain = self.tls_spoof_domain.trim().to_lowercase();
        if self.tls_spoof_domain.is_empty() {
            self.tls_spoof_domain = "google.com".to_string();
        }
        if !matches!(
            self.tls_spoof_method.trim(),
            "wrong-sequence" | "wrong-checksum" | "wrong-ack" | "wrong-md5" | "wrong-timestamp"
        ) {
            self.tls_spoof_method = "wrong-ack".to_string();
        }
        self.ensure_subscription_device_id();
        self.ensure_anonymous_device_id();

        if !matches!(self.fragmentation_fallback.as_str(), "enabled" | "disabled") {
            self.fragmentation_fallback = "enabled".to_string();
        }
        if !matches!(self.mux_protocol.as_str(), "h2mux" | "smux" | "yamux") {
            self.mux_protocol = "h2mux".to_string();
        }
        if !matches!(self.network_stack.as_str(), "mixed" | "system" | "gvisor") {
            self.network_stack = "mixed".to_string();
        }
        if !matches!(
            self.core_log_level.as_str(),
            "debug" | "info" | "warn" | "error" | "fatal"
        ) {
            self.core_log_level = "warn".to_string();
        }
        if !matches!(
            self.split_tunneling_apps_mode.as_str(),
            "whitelist" | "blacklist"
        ) {
            self.split_tunneling_apps_mode = "whitelist".to_string();
        }
        if !matches!(
            self.split_tunneling_domains_mode.as_str(),
            "whitelist" | "blacklist"
        ) {
            self.split_tunneling_domains_mode = "blacklist".to_string();
        }
        self.split_tunneling_apps = normalize_split_apps(&self.split_tunneling_apps);
        self.split_tunneling_domains = normalize_split_domains(&self.split_tunneling_domains);
        self.selected_profile_id = self
            .selected_profile_id
            .take()
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty());
        if !matches!(
            self.remote_dns.as_str(),
            "auto" | "cloudflare" | "google" | "adguard" | "quad9" | "custom"
        ) {
            self.remote_dns = "auto".to_string();
        }
        if !matches!(self.remote_dns_type.as_str(), "doh" | "dot" | "doq") {
            self.remote_dns_type = "doh".to_string();
        }
        if !matches!(
            self.secondary_remote_dns.as_str(),
            "cloudflare" | "google" | "adguard" | "quad9" | "custom"
        ) {
            self.secondary_remote_dns = "google".to_string();
        }
        if !matches!(
            self.secondary_remote_dns_type.as_str(),
            "doh" | "dot" | "doq"
        ) {
            self.secondary_remote_dns_type = "doh".to_string();
        }
        self.secondary_custom_remote_dns = self.secondary_custom_remote_dns.trim().to_string();
        self.custom_remote_dns = self.custom_remote_dns.trim().to_string();
        if !matches!(
            self.tls_fingerprint.as_str(),
            "auto"
                | "chrome"
                | "firefox"
                | "edge"
                | "safari"
                | "360"
                | "qq"
                | "ios"
                | "android"
                | "random"
                | "randomized"
        ) {
            self.tls_fingerprint = "auto".to_string();
        }
        if !matches!(self.language.as_str(), "auto" | "en" | "ru") {
            self.language = "auto".to_string();
        }
        self.accent_color &= 0x00ffffff;
        self.background_image = self
            .background_image
            .take()
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty());
        self.jwt_token = normalize_credential(self.jwt_token.take());
        self.account_key = normalize_credential(self.account_key.take());
        if self.jwt_token.is_none() {
            self.anonymous_session = false;
        }

        self.fragmentation_timeout = self.fragmentation_timeout.clamp(10, 3600);
        self.mux_concurrency = self.mux_concurrency.clamp(1, 128);
        self.auto_update_interval = self.auto_update_interval.clamp(60, i32::MAX.into());
        self.update_timeout = self.update_timeout.clamp(1, 25);
        self.ping_timeout = self.ping_timeout.clamp(1, 20);
        self.mtu_value = self.mtu_value.clamp(576, 65535);
        self.user_agent = if self.user_agent.trim().is_empty() {
            "Happ/3.21.1".to_string()
        } else {
            self.user_agent.trim().to_string()
        };
        if self.ping_test_url.trim().is_empty() {
            self.ping_test_url = "https://www.google.com/generate_204".to_string();
        }
    }
}

pub fn normalize_split_app(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    (!name.is_empty()).then(|| name.to_string())
}

pub fn normalize_split_domain(value: &str) -> Option<String> {
    let mut domain = value.trim().to_ascii_lowercase();
    if let Some(rest) = domain
        .strip_prefix("https://")
        .or_else(|| domain.strip_prefix("http://"))
    {
        domain = rest.to_string();
    }
    let domain = domain
        .split('/')
        .next()
        .unwrap_or_default()
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.')
        .trim();

    if domain.is_empty() || domain.chars().any(char::is_whitespace) {
        return None;
    }
    Some(domain.to_string())
}

pub fn normalize_split_apps(values: &[String]) -> Vec<String> {
    let mut apps = Vec::new();
    for value in values {
        let Some(app) = normalize_split_app(value) else {
            continue;
        };
        if !apps
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&app))
        {
            apps.push(app);
        }
    }
    apps
}

pub fn normalize_split_domains(values: &[String]) -> Vec<String> {
    let mut domains = Vec::new();
    for value in values {
        let Some(domain) = normalize_split_domain(value) else {
            continue;
        };
        if !domains
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&domain))
        {
            domains.push(domain);
        }
    }
    domains
}

fn normalize_credential(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn data_dir_name() -> &'static str {
    if cfg!(debug_assertions) {
        "flarevpn-obsidian-dev"
    } else {
        "flarevpn-obsidian"
    }
}

fn data_base_dir() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|home| home.join(".local/share"))
            })
    }
}

pub fn data_dir() -> Option<PathBuf> {
    Some(data_base_dir()?.join(data_dir_name()))
}

/// Migration of the pre-profile data directory of a release build to its current name.
pub fn migrate_legacy_data_dir() {
    if cfg!(debug_assertions) {
        return;
    }
    let Some(base) = data_base_dir() else {
        return;
    };
    let current = base.join(data_dir_name());
    let legacy = base.join("flarevpn-gpui");
    if current.exists() || !legacy.exists() {
        return;
    }
    let _ = fs::rename(legacy, current);
}

fn storage_path() -> Option<PathBuf> {
    Some(data_dir()?.join("settings.json"))
}

/// Settings loading from disk with defaults as a fallback. Broken or partial
/// files degrade per-field thanks to `#[serde(default)]`.
pub fn load() -> AppSettings {
    let Some(path) = storage_path() else {
        return AppSettings::default();
    };

    let contents = fs::read_to_string(&path).unwrap_or_default();
    let mut settings: AppSettings = match serde_json::from_str(&contents) {
        Ok(settings) => settings,
        Err(_) => {
            if !contents.trim().is_empty() {
                storage::backup_corrupt(&path);
            }
            AppSettings::default()
        }
    };
    let device_id = settings.subscription_device_id;
    let anonymous_id = settings.anonymous_device_id;
    settings.sanitize();
    if settings.subscription_device_id != device_id || settings.anonymous_device_id != anonymous_id
    {
        save(&settings);
    }
    settings
}

pub fn save(settings: &AppSettings) {
    let Some(path) = storage_path() else {
        return;
    };
    if let Ok(contents) = serde_json::to_string_pretty(settings) {
        let _ = storage::write_atomic(&path, &contents);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_broken_values() {
        let mut settings = AppSettings {
            tls_spoof_enabled: true,
            tls_spoof_domain: "  Google.COM  ".to_string(),
            tls_spoof_method: "wrong-nothing".to_string(),
            fragmentation_fallback: "garbage".to_string(),
            mux_protocol: "http1".to_string(),
            network_stack: "tcp".to_string(),
            core_log_level: "verbose".to_string(),
            remote_dns: "example.com".to_string(),
            remote_dns_type: "doh3".to_string(),
            secondary_remote_dns: "example.com".to_string(),
            secondary_remote_dns_type: "dot3".to_string(),
            tls_fingerprint: "opera".to_string(),
            fragmentation_timeout: 1,
            mux_concurrency: 500,
            update_timeout: 0,
            ping_timeout: 100,
            mtu_value: 100,
            user_agent: "  ".to_string(),
            ping_test_url: String::new(),
            language: "german".to_string(),
            ..Default::default()
        };

        settings.sanitize();

        assert!(settings.tls_spoof_enabled);
        assert_eq!(settings.tls_spoof_domain, "google.com");
        assert_eq!(settings.tls_spoof_method, "wrong-ack");
        assert_eq!(settings.fragmentation_fallback, "enabled");
        assert_eq!(settings.mux_protocol, "h2mux");
        assert_eq!(settings.network_stack, "mixed");
        assert_eq!(settings.core_log_level, "warn");
        assert_eq!(settings.remote_dns, "auto");
        assert_eq!(settings.remote_dns_type, "doh");
        assert_eq!(settings.secondary_remote_dns, "google");
        assert_eq!(settings.secondary_remote_dns_type, "doh");
        assert_eq!(settings.tls_fingerprint, "auto");
        assert_eq!(settings.fragmentation_timeout, 10);
        assert_eq!(settings.mux_concurrency, 128);
        assert_eq!(settings.update_timeout, 1);
        assert_eq!(settings.ping_timeout, 20);
        assert_eq!(settings.mtu_value, 576);
        assert_eq!(settings.user_agent, "Happ/3.21.1");
        assert!(settings.subscription_device_id.is_some());
        assert!(settings.anonymous_device_id.is_some());
        assert_eq!(
            settings.ping_test_url,
            "https://www.google.com/generate_204"
        );
        assert_eq!(settings.language, "auto");
    }

    #[test]
    fn normalizes_split_tunneling_entries() {
        let mut settings = AppSettings {
            split_tunneling_apps_mode: "broken".into(),
            split_tunneling_domains_mode: "broken".into(),
            split_tunneling_apps: vec![
                "  /opt/google/chrome/chrome  ".into(),
                "CHROME".into(),
                String::new(),
            ],
            split_tunneling_domains: vec![
                "https://Example.COM/path?q=1".into(),
                "*.example.com".into(),
                ".example.com.".into(),
                "  ".into(),
            ],
            ..Default::default()
        };

        settings.sanitize();

        assert_eq!(settings.split_tunneling_apps_mode, "whitelist");
        assert_eq!(settings.split_tunneling_domains_mode, "blacklist");
        assert_eq!(settings.split_tunneling_apps, vec!["chrome".to_string()]);
        assert_eq!(
            settings.split_tunneling_domains,
            vec!["example.com".to_string()]
        );
    }

    #[test]
    fn migrates_legacy_split_mode_to_apps_mode() {
        let mut settings: AppSettings =
            serde_json::from_str(r#"{"split_tunneling_mode": "blacklist"}"#).unwrap();
        settings.sanitize();

        assert_eq!(settings.split_tunneling_apps_mode, "blacklist");
        assert_eq!(settings.split_tunneling_domains_mode, "blacklist");
    }

    #[test]
    fn round_trips_through_json() {
        let settings = AppSettings::default();
        let json = serde_json::to_string(&settings).unwrap();
        let restored: AppSettings = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.ping_type, PingType::Proxy);
        assert_eq!(restored.ping_display_style, PingDisplayStyle::Time);
        assert_eq!(restored.ping_modifier, ModifierKey::Control);
        assert_eq!(restored.chain_modifier, ModifierKey::Control);
        assert_eq!(restored.mux_concurrency, 4);
        assert!(restored.close_to_tray);
        assert!(restored.expand_subscriptions_on_start);
        assert_eq!(restored.accent_color, crate::theme::DEFAULT_ACCENT);
        assert!(!restored.accent_custom);
        assert_eq!(restored.background_image, None);
    }

    #[test]
    fn trims_background_image_path() {
        let mut settings = AppSettings {
            background_image: Some("  ".into()),
            ..Default::default()
        };

        settings.sanitize();

        assert_eq!(settings.background_image, None);
    }

    #[test]
    fn unknown_json_fields_and_missing_fields_are_tolerated() {
        let json = r#"{"mux_concurrency": 8, "unknown_field": 1}"#;
        let restored: AppSettings = serde_json::from_str(json).unwrap();

        assert_eq!(restored.mux_concurrency, 8);
        assert_eq!(restored.ping_timeout, 10);
        assert!(!restored.mux_enabled);
    }

    #[test]
    fn keeps_selected_profile_id() {
        let settings = AppSettings {
            selected_profile_id: Some("profile-1".into()),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let restored: AppSettings = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.selected_profile_id.as_deref(), Some("profile-1"));
    }

    #[test]
    fn drops_blank_selected_profile_id() {
        let mut settings = AppSettings {
            selected_profile_id: Some("   ".into()),
            ..Default::default()
        };

        settings.sanitize();

        assert_eq!(settings.selected_profile_id, None);
    }
}
