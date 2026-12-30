use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use serde_json::{json, Value};

use crate::app::TunnelMode;
use crate::journal::CoreLog;
use crate::model::Profile;
use crate::parser::{converter, dns, inbound, outbound, uri};
use crate::settings::AppSettings;
use crate::traffic::TrafficApi;

const VERSION: &str = "1.14.12";
const PROXY_PORT: u16 = 2080;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const STARTUP_GRACE: Duration = Duration::from_millis(800);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

pub enum Event {
    Started(Option<TrafficApi>),
    Exited(Option<String>),
}

pub struct Tunnel {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Tunnel {
    pub fn start(
        profile: Profile,
        chain: Vec<Profile>,
        mode: TunnelMode,
        settings: AppSettings,
        log: CoreLog,
    ) -> Result<(Self, UnboundedReceiver<Event>)> {
        Self::start_process(profile, chain, mode, settings, Some(log), None)
    }

    pub fn start_probe(
        profile: Profile,
        settings: AppSettings,
    ) -> Result<(Self, UnboundedReceiver<Event>, u16)> {
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let (tunnel, events) = Self::start_process(
            profile,
            Vec::new(),
            TunnelMode::Proxy,
            settings,
            None,
            Some(port),
        )?;
        Ok((tunnel, events, port))
    }

    fn start_process(
        profile: Profile,
        chain: Vec<Profile>,
        mode: TunnelMode,
        settings: AppSettings,
        log: Option<CoreLog>,
        probe_port: Option<u16>,
    ) -> Result<(Self, UnboundedReceiver<Event>)> {
        Self::start_worker(move |cancelled, events| {
            run(
                &profile,
                &chain,
                mode,
                &settings,
                log.as_ref(),
                probe_port,
                cancelled,
                events,
            )
        })
    }

    pub fn start_blocker(
        mode: TunnelMode,
        settings: AppSettings,
    ) -> Result<(Self, UnboundedReceiver<Event>)> {
        Self::start_worker(move |cancelled, events| run_blocker(mode, &settings, cancelled, events))
    }

    fn start_worker<F>(job: F) -> Result<(Self, UnboundedReceiver<Event>)>
    where
        F: FnOnce(&mpsc::Receiver<()>, &UnboundedSender<Event>) -> Result<()> + Send + 'static,
    {
        let (stop, cancelled) = mpsc::channel();
        let (events, receiver) = unbounded();
        let worker = thread::Builder::new()
            .name("sing-box".into())
            .spawn(move || {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    job(&cancelled, &events)
                }));
                let error = match outcome {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => {
                        let message = format!("{error:#}");
                        crate::diagnostics::log_error("tunnel", &message);
                        Some(message)
                    }
                    Err(payload) => {
                        let message = format!(
                            "tunnel worker panicked: {}",
                            crate::diagnostics::format_panic_payload(&*payload)
                        );
                        crate::diagnostics::log_error("tunnel", &message);
                        Some(message)
                    }
                };
                let _ = events.unbounded_send(Event::Exited(error));
            })?;
        Ok((
            Self {
                stop: Some(stop),
                worker: Some(worker),
            },
            receiver,
        ))
    }

    pub fn stop(&self) {
        if let Some(stop) = &self.stop {
            let _ = stop.send(());
        }
    }

    pub fn shutdown(self) {
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            self.stop_and_join();
            let _ = done.send(());
        });
        let _ = finished.recv_timeout(SHUTDOWN_TIMEOUT + Duration::from_secs(1));
    }

    pub fn shutdown_async(self) -> impl std::future::Future<Output = ()> {
        let (done, finished) = futures::channel::oneshot::channel();
        thread::spawn(move || {
            self.shutdown();
            let _ = done.send(());
        });
        async move {
            let _ = finished.await;
        }
    }

    fn stop_and_join(mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        self.stop();
        // detached worker join: a blocking core handshake must not freeze the UI
        thread::spawn(move || {
            let _ = worker.join();
        });
    }
}

fn binary() -> Result<PathBuf> {
    let name = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "sing-box-x86_64-unknown-linux-gnu",
        ("windows", "x86_64") => "sing-box-x86_64-pc-windows-msvc.exe",
        _ => bail!("sing-box {VERSION} is unavailable on this platform"),
    };
    let executable = std::env::current_exe()?;
    let adjacent = executable.with_file_name(name);
    if adjacent.is_file() {
        return Ok(adjacent);
    }
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("backend/bin")
        .join(name);
    if development.is_file() {
        return Ok(development);
    }
    bail!("sing-box {VERSION} is missing: {}", adjacent.display());
}

fn configuration(
    profile: &Profile,
    chain: &[Profile],
    mode: TunnelMode,
    settings: &AppSettings,
) -> Result<Value> {
    let mut config = profile_config(profile, settings.remote_dns_type == "doh")?;
    dns::fix_dns_remote_detour(config.as_object_mut().context("Invalid sing-box profile")?);
    let mut listeners = Vec::new();
    if mode != TunnelMode::Proxy {
        let mut tun = inbound::create_tun_inbound(&config);
        if !settings.mtu_auto {
            tun["mtu"] = json!(settings.mtu_value);
        }
        tun["stack"] = json!(settings.network_stack);
        tun["dns_mode"] = json!("hijack");
        listeners.push(tun);
    }
    if mode != TunnelMode::Tun {
        listeners.push(json!({
            "type": "mixed", "tag": "mixed-in", "listen": "127.0.0.1",
            "listen_port": PROXY_PORT, "set_system_proxy": mode == TunnelMode::Proxy
        }));
    }
    config["inbounds"] = json!(listeners);
    config["log"] = if settings.core_log_enabled {
        json!({"level": settings.core_log_level})
    } else {
        json!({"disabled": true})
    };

    let local_resolver = "flare-local";
    if config["dns"].is_null() {
        config["dns"] = json!({});
    }
    let dns_config = config["dns"]
        .as_object_mut()
        .context("Invalid DNS configuration")?;
    dns_config.remove("independent_cache");
    let servers = dns_config
        .entry("servers")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .context("Invalid DNS servers")?;
    for server in servers.iter_mut() {
        if server.is_string() || server.get("address").is_some() {
            *server = dns::migrate_dns_server(server).context("Invalid DNS server")?;
        }
    }
    if !servers.iter().any(|server| server["tag"] == local_resolver) {
        servers.push(json!({"type": "local", "tag": local_resolver}));
    }

    let (primary, removed) = migrate_outbounds(&mut config)?;
    let chain_entry = chain_entry_tag(&config).unwrap_or_else(|| primary.clone());
    let base_outbounds = config["outbounds"].as_array().map_or(0, Vec::len);
    let chain_exit =
        append_proxy_chain(&mut config, chain, settings, &chain_entry, local_resolver)?;
    if let Some(exit) = chain_exit.as_deref() {
        redirect_chain_references(&mut config, base_outbounds, &chain_entry, exit);
    }
    let primary = chain_exit.as_deref().unwrap_or(&primary);
    apply_advanced_outbound_settings(&mut config, settings);
    apply_advanced_dns_settings(&mut config, settings, primary, local_resolver)?;
    apply_cache_file(&mut config, settings);
    if config["route"].is_null() {
        config["route"] = json!({});
    }
    let route = config["route"]
        .as_object_mut()
        .context("Invalid route configuration")?;
    if mode != TunnelMode::Proxy {
        route.insert("auto_detect_interface".into(), json!(true));
    }
    route
        .entry("default_domain_resolver")
        .or_insert(json!(local_resolver));
    let final_tag = route.entry("final").or_insert_with(|| json!(primary));
    let final_action = final_tag.as_str().and_then(|tag| removed.get(tag)).copied();
    if final_action.is_some() {
        *final_tag = json!(primary);
    }
    let rules = route
        .entry("rules")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .context("Invalid routing rules")?;
    for rule in rules.iter_mut() {
        if let Some(action) = rule["outbound"].as_str().and_then(|tag| removed.get(tag)) {
            let object = rule.as_object_mut().context("Invalid routing rule")?;
            object.remove("outbound");
            object.insert("action".into(), json!(action));
        }
    }
    if mode != TunnelMode::Proxy {
        rules.splice(
            0..0,
            [
                json!({"action": "sniff"}),
                json!({"protocol": "dns", "action": "hijack-dns"}),
                json!({"port": 53, "action": "hijack-dns"}),
            ],
        );
    }
    if let Some(action) = final_action {
        if !split_tunneling_whitelist(mode, settings) {
            rules.push(json!({"action": action}));
        }
    }
    apply_split_tunneling(&mut config, mode, settings, primary)?;
    apply_custom_routing(&mut config, settings, primary)?;
    Ok(config)
}

fn split_tunneling_whitelist(mode: TunnelMode, settings: &AppSettings) -> bool {
    mode != TunnelMode::Proxy
        && settings.split_tunneling_enabled
        && ((settings.split_tunneling_apps_mode == "whitelist"
            && !settings.split_tunneling_apps.is_empty())
            || (settings.split_tunneling_domains_mode == "whitelist"
                && !settings.split_tunneling_domains.is_empty()))
}

fn apply_split_tunneling(
    config: &mut Value,
    mode: TunnelMode,
    settings: &AppSettings,
    proxy: &str,
) -> Result<()> {
    if !settings.split_tunneling_enabled || mode == TunnelMode::Proxy {
        return Ok(());
    }

    let apps = crate::settings::normalize_split_apps(&settings.split_tunneling_apps);
    let domains = crate::settings::normalize_split_domains(&settings.split_tunneling_domains);
    if apps.is_empty() && domains.is_empty() {
        return Ok(());
    }

    let direct = ensure_direct_outbound(config)?;
    let mut direct_matchers = Vec::new();
    let mut proxy_matchers = Vec::new();

    if !apps.is_empty() {
        let matcher = json!({
            "process_path_regex": apps.iter().map(|app| split_app_pattern(app)).collect::<Vec<_>>()
        });
        if settings.split_tunneling_apps_mode == "whitelist" {
            proxy_matchers.push(matcher);
        } else {
            direct_matchers.push(matcher);
        }
    }

    let mut names = Vec::new();
    let mut cidrs = Vec::new();
    for domain in domains {
        match domain.parse::<IpAddr>() {
            Ok(IpAddr::V4(_)) => cidrs.push(format!("{domain}/32")),
            Ok(IpAddr::V6(_)) => cidrs.push(format!("{domain}/128")),
            Err(_) => names.push(domain),
        }
    }
    let domain_target = if settings.split_tunneling_domains_mode == "whitelist" {
        &mut proxy_matchers
    } else {
        &mut direct_matchers
    };
    if !names.is_empty() {
        domain_target.push(json!({"domain_suffix": names}));
    }
    if !cidrs.is_empty() {
        domain_target.push(json!({"ip_cidr": cidrs}));
    }

    let whitelist = !proxy_matchers.is_empty();
    let route = config["route"]
        .as_object_mut()
        .context("Invalid route configuration")?;
    if whitelist {
        route.insert("final".into(), json!(direct));
    }
    let rules = route["rules"]
        .as_array_mut()
        .context("Invalid routing rules")?;
    let mut index = rules
        .iter()
        .position(|rule| rule["action"] == "hijack-dns")
        .map(|index| index + 1)
        .unwrap_or(0);

    for (matchers, outbound) in [(direct_matchers, direct.as_str()), (proxy_matchers, proxy)] {
        if matchers.is_empty() {
            continue;
        }
        let rule = split_rule(matchers, outbound)?;
        rules.insert(index, rule);
        index += 1;
    }
    if whitelist {
        rules.insert(index, json!({"action": "route", "outbound": direct}));
    }
    Ok(())
}

fn split_rule(mut matchers: Vec<Value>, outbound: &str) -> Result<Value> {
    let mut rule = if matchers.len() == 1 {
        matchers.remove(0)
    } else {
        json!({"type": "logical", "mode": "or", "rules": matchers})
    };
    let object = rule.as_object_mut().context("Invalid split rule")?;
    object.insert("action".into(), json!("route"));
    object.insert("outbound".into(), json!(outbound));
    Ok(rule)
}

/// Custom routing rule placement ahead of split tunneling and the profile
/// defaults.
fn apply_custom_routing(config: &mut Value, settings: &AppSettings, proxy: &str) -> Result<()> {
    let referenced_rule_sets = settings
        .routing_rules
        .iter()
        .filter(|rule| rule.enabled && rule.matcher == "rule_set")
        .flat_map(|rule| rule.values.iter().map(String::as_str))
        .collect::<Vec<_>>();
    let rule_sets = settings
        .geo_assets
        .iter()
        .filter(|asset| asset.enabled && !asset.path.trim().is_empty())
        .filter(|asset| Path::new(&asset.path).is_file())
        .filter(|asset| {
            referenced_rule_sets
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&asset.name))
        })
        .map(|asset| (format!("flare-rs-{}", asset.name), asset))
        .collect::<Vec<_>>();

    let mut custom_rules = Vec::new();
    for rule in settings
        .routing_rules
        .iter()
        .filter(|rule| rule.enabled && !rule.values.is_empty())
    {
        let mut object = serde_json::Map::new();
        match rule.matcher.as_str() {
            "domain" => {
                object.insert("domain".into(), json!(rule.values));
            }
            "domain_suffix" => {
                object.insert("domain_suffix".into(), json!(rule.values));
            }
            "domain_keyword" => {
                object.insert("domain_keyword".into(), json!(rule.values));
            }
            "ip_cidr" => {
                object.insert("ip_cidr".into(), json!(rule.values));
            }
            "process_name" => {
                object.insert("process_name".into(), json!(rule.values));
            }
            "port" => {
                let ports = rule
                    .values
                    .iter()
                    .filter_map(|value| value.parse::<u16>().ok())
                    .collect::<Vec<_>>();
                if ports.is_empty() {
                    continue;
                }
                object.insert("port".into(), json!(ports));
            }
            "rule_set" => {
                let tags = rule
                    .values
                    .iter()
                    .filter_map(|name| {
                        rule_sets
                            .iter()
                            .find(|(_, asset)| asset.name.eq_ignore_ascii_case(name))
                            .map(|(tag, _)| tag.clone())
                    })
                    .collect::<Vec<_>>();
                if tags.is_empty() {
                    continue;
                }
                object.insert("rule_set".into(), json!(tags));
            }
            _ => continue,
        }
        match rule.action.as_str() {
            "direct" => {
                let direct = ensure_direct_outbound(config)?;
                object.insert("outbound".into(), json!(direct));
            }
            "block" => {
                object.insert("action".into(), json!("reject"));
            }
            _ => {
                object.insert("outbound".into(), json!(proxy));
            }
        }
        custom_rules.push(Value::Object(object));
    }

    if rule_sets.is_empty() && custom_rules.is_empty() {
        return Ok(());
    }

    let route = config["route"]
        .as_object_mut()
        .context("Invalid route configuration")?;

    if !rule_sets.is_empty() {
        let sets = rule_sets
            .iter()
            .map(|(tag, asset)| {
                json!({
                    "type": "local",
                    "tag": tag,
                    "format": asset.format,
                    "path": asset.path,
                })
            })
            .collect::<Vec<_>>();
        route
            .entry("rule_set")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .context("Invalid rule sets")?
            .extend(sets);
    }

    if !custom_rules.is_empty() {
        let rules = route
            .entry("rules")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .context("Invalid routing rules")?;
        let index = rules
            .iter()
            .position(|rule| rule["action"] == "hijack-dns")
            .map(|index| index + 1)
            .unwrap_or(0);
        for (offset, rule) in custom_rules.into_iter().enumerate() {
            rules.insert(index + offset, rule);
        }
    }
    Ok(())
}

fn split_app_pattern(app: &str) -> String {
    let base = app
        .strip_suffix(".exe")
        .or_else(|| app.strip_suffix(".EXE"))
        .unwrap_or(app);
    let escaped = regex::escape(base);
    format!(r"(?i)(^|[/\\]){escaped}(\.exe)?$")
}

fn ensure_direct_outbound(config: &mut Value) -> Result<String> {
    let outbounds = config["outbounds"]
        .as_array_mut()
        .context("Invalid outbounds")?;
    if let Some(tag) = outbounds
        .iter()
        .find(|outbound| outbound["type"] == "direct")
        .and_then(|outbound| outbound["tag"].as_str())
    {
        return Ok(tag.to_string());
    }
    let mut tag = "flare-direct".to_string();
    while outbounds
        .iter()
        .any(|outbound| outbound["tag"].as_str() == Some(tag.as_str()))
    {
        tag.push('_');
    }
    outbounds.push(json!({"type": "direct", "tag": tag}));
    Ok(tag)
}

fn chain_entry_tag(config: &Value) -> Option<String> {
    let outbounds = config["outbounds"].as_array()?;
    let tag = outbound::find_primary_proxy_tag(outbounds);
    outbounds
        .iter()
        .any(|outbound| outbound["tag"].as_str() == Some(tag.as_str()))
        .then_some(tag)
}

/// Redirection of every reference to the entry proxy outbound at the chain
/// exit, so routing rules and DNS detours reach the destination hop instead of
/// bypassing the chain. Chain hops themselves are appended after the base
/// outbounds and stay untouched.
fn redirect_chain_references(config: &mut Value, base_outbounds: usize, entry: &str, exit: &str) {
    if let Some(outbounds) = config["outbounds"].as_array_mut() {
        for outbound in outbounds.iter_mut().take(base_outbounds) {
            redirect_outbound_references(outbound, entry, exit);
        }
    }
    if config["route"]["final"].as_str() == Some(entry) {
        config["route"]["final"] = json!(exit);
    }
    redirect_outbound_references(&mut config["route"], entry, exit);
    redirect_outbound_references(&mut config["dns"], entry, exit);
}

fn redirect_outbound_references(value: &mut Value, entry: &str, exit: &str) {
    match value {
        Value::Object(object) => {
            for key in ["outbound", "detour"] {
                if object.get(key).and_then(Value::as_str) == Some(entry) {
                    object.insert(key.to_owned(), json!(exit));
                }
            }
            if let Some(tags) = object.get_mut("outbounds").and_then(Value::as_array_mut) {
                for tag in tags {
                    if tag.as_str() == Some(entry) {
                        *tag = json!(exit);
                    }
                }
            }
            for child in object.values_mut() {
                redirect_outbound_references(child, entry, exit);
            }
        }
        Value::Array(items) => {
            for item in items {
                redirect_outbound_references(item, entry, exit);
            }
        }
        _ => {}
    }
}

fn unique_chain_tag(outbounds: &[Value], base: &str) -> String {
    let mut tag = base.to_string();
    while outbounds
        .iter()
        .any(|outbound| outbound["tag"].as_str() == Some(tag.as_str()))
    {
        tag.push('_');
    }
    tag
}

fn is_chain_group(kind: &str) -> bool {
    matches!(kind, "selector" | "urltest")
}

fn is_legacy_special(kind: &str) -> bool {
    matches!(kind, "direct" | "block" | "dns" | "dns-out")
}

fn chain_hop_primary(profile: &Profile, outbounds: &[Value]) -> Result<String> {
    let primary = outbound::find_primary_proxy_tag(outbounds);
    outbounds
        .iter()
        .find(|outbound| outbound["tag"].as_str() == Some(primary.as_str()))
        .or_else(|| {
            outbounds
                .iter()
                .find(|outbound| !is_legacy_special(outbound["type"].as_str().unwrap_or_default()))
        })
        .and_then(|outbound| outbound["tag"].as_str())
        .map(str::to_owned)
        .with_context(|| {
            format!(
                "Missing primary outbound for the chain hop: {}",
                profile.name
            )
        })
}

/// Merge of every hop profile into the base config, mirroring the Android
/// client: hop tags are renamed to avoid collisions, internal references are
/// remapped, and each hop dials through the previous one so the last hop
/// becomes the exit.
fn append_proxy_chain(
    config: &mut Value,
    chain: &[Profile],
    settings: &AppSettings,
    entry: &str,
    resolver: &str,
) -> Result<Option<String>> {
    if chain.is_empty() {
        return Ok(None);
    }
    let outbounds = config["outbounds"]
        .as_array_mut()
        .context("Invalid outbounds")?;
    let mut previous = entry.to_owned();
    for (index, profile) in chain.iter().enumerate() {
        let hop_config = profile_config(profile, settings.remote_dns_type == "doh")
            .with_context(|| format!("Invalid chain profile: {}", profile.name))?;
        let hop_outbounds = hop_config["outbounds"]
            .as_array()
            .context("Missing chain outbounds")?;
        let hop_primary = chain_hop_primary(profile, hop_outbounds)?;
        let exit_tag = unique_chain_tag(outbounds, &format!("flare-chain-{}", index + 1));
        let mut renamed = HashMap::new();
        for (position, outbound) in hop_outbounds.iter().enumerate() {
            let Some(tag) = outbound["tag"].as_str() else {
                continue;
            };
            let target = if tag == hop_primary {
                exit_tag.clone()
            } else {
                unique_chain_tag(outbounds, &format!("{exit_tag}-{position}"))
            };
            renamed.insert(tag.to_owned(), target);
        }

        for outbound in hop_outbounds {
            let kind = outbound["type"].as_str().unwrap_or_default();
            if is_legacy_special(kind) {
                continue;
            }
            let Some(target) = outbound["tag"]
                .as_str()
                .and_then(|tag| renamed.get(tag))
                .cloned()
            else {
                continue;
            };
            let mut hop = outbound.clone();
            hop["tag"] = json!(target);
            let internal_detour = hop["detour"]
                .as_str()
                .and_then(|tag| renamed.get(tag))
                .cloned();
            match internal_detour {
                Some(detour) => hop["detour"] = json!(detour),
                None if is_chain_group(kind) => {
                    hop.as_object_mut()
                        .context("Invalid chain outbound")?
                        .remove("detour");
                }
                None => hop["detour"] = json!(previous),
            }
            if let Some(tags) = hop.get_mut("outbounds").and_then(Value::as_array_mut) {
                for tag in tags {
                    if let Some(renamed) = tag.as_str().and_then(|tag| renamed.get(tag)) {
                        *tag = json!(renamed);
                    }
                }
            }
            if let Some(default) = hop
                .get("default")
                .and_then(Value::as_str)
                .and_then(|tag| renamed.get(tag))
            {
                hop["default"] = json!(default);
            }
            hop.as_object_mut()
                .context("Invalid chain outbound")?
                .remove("domain_resolver");
            if hop["server"]
                .as_str()
                .is_some_and(|server| server.parse::<IpAddr>().is_err())
            {
                hop["domain_resolver"] = json!(resolver);
            }
            outbounds.push(hop);
        }
        previous = exit_tag;
    }
    Ok(Some(previous))
}

fn apply_advanced_outbound_settings(config: &mut Value, settings: &AppSettings) {
    let Some(outbounds) = config["outbounds"].as_array_mut() else {
        return;
    };
    for outbound in outbounds {
        let protocol = outbound["type"].as_str().unwrap_or_default();
        let supports_tls_options = !matches!(
            protocol,
            "hysteria" | "hysteria2" | "tuic" | "anytls" | "naive"
        ) && outbound["transport"]["type"] != "quic";
        let supports_mux = matches!(protocol, "shadowsocks" | "vmess" | "vless" | "trojan")
            && outbound["flow"] != "xtls-rprx-vision"
            && outbound["tls"]["reality"]["enabled"] != true
            && outbound["udp_over_tcp"] != true
            && outbound["udp_over_tcp"]["enabled"] != true;

        if supports_tls_options && outbound["tls"]["enabled"] == true {
            let tls = &mut outbound["tls"];
            if settings.tls_fingerprint != "auto" {
                tls["utls"] = json!({"enabled": true, "fingerprint": settings.tls_fingerprint});
            }
            if settings.tls_spoof_enabled {
                let server_name = tls["server_name"].as_str().unwrap_or_default();
                let spoof_domain = settings.tls_spoof_domain.trim();
                if !spoof_domain.is_empty()
                    && tls["disable_sni"] != true
                    && !server_name.is_empty()
                    && server_name.parse::<IpAddr>().is_err()
                    && !server_name.eq_ignore_ascii_case(spoof_domain)
                {
                    tls["spoof"] = json!(spoof_domain);
                    tls["spoof_method"] = json!(settings.tls_spoof_method);
                }
            }
            if settings.fragmentation_enabled {
                tls["record_fragment"] = json!(true);
                tls["fragment"] = json!(settings.fragmentation_fallback == "enabled");
                if settings.fragmentation_fallback == "enabled" {
                    tls["fragment_fallback_delay"] =
                        json!(format!("{}ms", settings.fragmentation_timeout));
                }
            }
        }

        if settings.mux_enabled && supports_mux {
            outbound["multiplex"] = json!({
                "enabled": true,
                "protocol": settings.mux_protocol,
                "max_streams": settings.mux_concurrency,
                "padding": settings.mux_padding
            });
        }
    }
}

fn apply_advanced_dns_settings(
    config: &mut Value,
    settings: &AppSettings,
    primary: &str,
    local_resolver: &str,
) -> Result<()> {
    if config["dns"].is_null() {
        config["dns"] = json!({});
    }
    let dns = config["dns"]
        .as_object_mut()
        .context("Invalid DNS configuration")?;
    dns.remove("independent_cache");
    if settings.dns_optimistic {
        dns.remove("disable_cache");
        dns.remove("disable_expire");
        dns.insert("optimistic".into(), json!(true));
    } else {
        dns.remove("optimistic");
    }
    dns.entry("timeout").or_insert_with(|| json!("4s"));
    dns.entry("strategy")
        .or_insert_with(|| json!("prefer_ipv4"));
    dns.entry("servers").or_insert_with(|| json!([]));

    let remote_tag = "dns-remote";
    let secondary_tag = "dns-remote-secondary";
    let has_remote;
    let mut has_secondary = false;

    {
        let servers = dns["servers"]
            .as_array_mut()
            .context("Invalid DNS servers")?;
        let primary_address = if settings.remote_dns == "auto" {
            auto_dns_address(servers, remote_tag)
        } else {
            dns::provider_address(
                &settings.remote_dns,
                &settings.remote_dns_type,
                &settings.custom_remote_dns,
            )
        };
        if primary_address.is_empty() {
            has_remote = servers.iter().any(|server| server["tag"] == remote_tag);
        } else {
            let server = build_dns_server(remote_tag, &primary_address, primary, local_resolver);
            upsert_dns_server(servers, server);
            has_remote = true;
        }

        let secondary_address = if settings.parallel_dns_enabled {
            dns::provider_address(
                &settings.secondary_remote_dns,
                &settings.secondary_remote_dns_type,
                &settings.secondary_custom_remote_dns,
            )
        } else {
            String::new()
        };
        if secondary_address.is_empty() {
            servers.retain(|server| server["tag"] != secondary_tag);
        } else {
            let server =
                build_dns_server(secondary_tag, &secondary_address, primary, local_resolver);
            upsert_dns_server(servers, server);
            has_secondary = true;
        }
    }

    if has_remote && dns.get("final").map_or(true, Value::is_null) {
        dns.insert("final".into(), json!(remote_tag));
    }
    if settings.remote_dns_strictly_tun && has_remote {
        dns.insert("final".into(), json!(remote_tag));
    }

    if settings.fake_ip_enabled {
        let servers = dns["servers"]
            .as_array_mut()
            .context("Invalid DNS servers")?;
        if !servers.iter().any(|server| server["tag"] == "dns-fakeip") {
            servers.push(json!({
                "type": "fakeip", "tag": "dns-fakeip", "inet4_range": "198.18.0.0/15", "inet6_range": "fc00::/18"
            }));
        }
        dns.insert("reverse_mapping".into(), json!(true));
    }

    dns.entry("rules").or_insert_with(|| json!([]));
    let rules = dns["rules"].as_array_mut().context("Invalid DNS rules")?;
    rules.retain(|rule| {
        let tag = rule["tag"].as_str().unwrap_or_default();
        let matched = rule["match_response"].as_str().unwrap_or_default();
        !matches!(tag, "resp_primary" | "resp_secondary")
            && !matches!(matched, "resp_primary" | "resp_secondary")
    });
    if settings.fake_ip_enabled && !rules.iter().any(|rule| rule["server"] == "dns-fakeip") {
        rules.push(json!({"query_type": ["A", "AAAA"], "action": "route", "server": "dns-fakeip"}));
    }
    if has_secondary {
        rules.push(json!({
            "action": "evaluate", "server": remote_tag, "tag": "resp_primary",
            "remove_client_subnet": true
        }));
        rules.push(json!({
            "action": "evaluate", "server": secondary_tag, "tag": "resp_secondary",
            "remove_client_subnet": true
        }));
        rules.push(json!({"match_response": "resp_primary", "action": "respond", "race": true}));
        rules.push(json!({"match_response": "resp_secondary", "action": "respond", "race": true}));
    }
    Ok(())
}

/// The profile's own remote resolver upgraded to DoH, used by `auto` mode.
fn auto_dns_address(servers: &[Value], tag: &str) -> String {
    let Some(server) = servers.iter().find(|server| server["tag"] == tag) else {
        return String::new();
    };
    let server_type = server["type"].as_str().unwrap_or_default();
    let host = server["server"].as_str().unwrap_or_default();
    if !matches!(server_type, "udp" | "tcp") || host.is_empty() {
        return String::new();
    }
    format!("https://{host}/dns-query")
}

fn build_dns_server(tag: &str, address: &str, detour: &str, local_resolver: &str) -> Value {
    let mut server = dns::parse_dns_address(address);
    let host = server
        .get("server")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if !host.is_empty() && host.parse::<IpAddr>().is_err() {
        server.insert("domain_resolver".into(), json!(local_resolver));
    }
    if detour != "direct" {
        server.insert("detour".into(), json!(detour));
    }
    server.insert("tag".into(), json!(tag));
    Value::Object(server)
}

fn upsert_dns_server(servers: &mut Vec<Value>, server: Value) {
    let tag = server["tag"].clone();
    if let Some(index) = servers.iter().position(|existing| existing["tag"] == tag) {
        servers[index] = server;
    } else {
        servers.push(server);
    }
}

/// Persistent DNS and FakeIP cache across restarts, matching the Android client.
fn apply_cache_file(config: &mut Value, settings: &AppSettings) {
    let Some(dir) = crate::settings::data_dir() else {
        return;
    };
    if config["experimental"].is_null() {
        config["experimental"] = json!({});
    }
    let Some(experimental) = config["experimental"].as_object_mut() else {
        return;
    };
    let Some(cache) = experimental
        .entry("cache_file")
        .or_insert_with(|| json!({}))
        .as_object_mut()
    else {
        return;
    };
    cache.entry("enabled").or_insert_with(|| json!(true));
    cache.entry("store_dns").or_insert_with(|| json!(true));
    cache
        .entry("path")
        .or_insert_with(|| json!(dir.join("sing-box-cache.db").to_string_lossy()));
    if settings.fake_ip_enabled {
        cache.entry("store_fakeip").or_insert_with(|| json!(true));
    }
}

pub(crate) fn profile_config(profile: &Profile, doh: bool) -> Result<Value> {
    let source = if !profile.config_json.trim().is_empty() {
        let source: Value = serde_json::from_str(&profile.config_json)?;
        if source.get("outbounds").is_none()
            && source.get("endpoints").is_none()
            && (source.get("type").is_some() || source.get("protocol").is_some())
        {
            json!({"outbounds": [source]}).to_string()
        } else {
            profile.config_json.clone()
        }
    } else if profile.uri.starts_with("socks://") {
        let proxy = url::Url::parse(&profile.uri)?;
        let host = proxy.host_str().context("SOCKS profile has no server")?;
        return Ok(json!({"outbounds": [{
            "type": "socks", "tag": "proxy", "server": host.trim_matches(['[', ']']),
            "server_port": proxy.port().unwrap_or(1080),
            "username": crate::model::percent_decode(proxy.username()),
            "password": crate::model::percent_decode(proxy.password().unwrap_or_default())
        }]}));
    } else {
        let outbound = uri::parse_single_uri_to_xray(&profile.uri).map_err(anyhow::Error::msg)?;
        json!({"outbounds": [outbound]}).to_string()
    };
    let converted = converter::convert_if_needed(&source, doh).map_err(anyhow::Error::msg)?;
    Ok(serde_json::from_str(&converted)?)
}

fn migrate_outbounds(config: &mut Value) -> Result<(String, HashMap<String, &'static str>)> {
    let mut removed = HashMap::new();
    let mut migrated = Vec::new();
    if config["outbounds"].is_null() {
        config["outbounds"] = json!([]);
    }
    let outbounds = config["outbounds"]
        .as_array_mut()
        .context("Invalid outbounds")?;
    outbounds.retain_mut(|entry| {
        let action = match entry["type"].as_str() {
            Some("wireguard") => {
                let mut endpoint = entry.take();
                let mut peer = json!({"allowed_ips": ["0.0.0.0/0", "::/0"]});
                for (old, new) in [
                    ("server", "address"),
                    ("server_port", "port"),
                    ("peer_public_key", "public_key"),
                    ("pre_shared_key", "pre_shared_key"),
                    ("reserved", "reserved"),
                ] {
                    if let Some(value) = endpoint
                        .as_object_mut()
                        .and_then(|object| object.remove(old))
                    {
                        peer[new] = value;
                    }
                }
                if let Some(address) = endpoint
                    .as_object_mut()
                    .and_then(|object| object.remove("local_address"))
                {
                    endpoint["address"] = address;
                }
                endpoint["peers"] = json!([peer]);
                migrated.push(endpoint);
                return false;
            }
            Some("block") => "reject",
            Some("dns") => "hijack-dns",
            _ => return true,
        };
        if let Some(tag) = entry["tag"].as_str() {
            removed.insert(tag.to_owned(), action);
        }
        false
    });
    let primary = outbound::find_primary_proxy_tag(outbounds);
    let primary = outbounds
        .iter()
        .any(|entry| entry["tag"] == primary)
        .then_some(primary);
    let has_outbounds = !outbounds.is_empty();

    if config["endpoints"].is_null() {
        config["endpoints"] = json!([]);
    }
    let endpoints = config["endpoints"]
        .as_array_mut()
        .context("Invalid endpoints")?;
    endpoints.extend(migrated);
    if !has_outbounds && endpoints.is_empty() {
        bail!("Profile has no usable outbounds");
    }
    let primary = config["route"]["final"]
        .as_str()
        .filter(|tag| {
            config["outbounds"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(config["endpoints"].as_array().into_iter().flatten())
                .any(|outbound| outbound["tag"] == *tag)
        })
        .map(str::to_owned)
        .or(primary)
        .or_else(|| {
            config["endpoints"]
                .as_array()?
                .first()
                .and_then(|entry| entry["tag"].as_str())
                .map(str::to_owned)
        })
        .or_else(|| {
            config["outbounds"].as_array()?.first()?["tag"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_default();
    Ok((primary, removed))
}

fn run(
    profile: &Profile,
    chain: &[Profile],
    mode: TunnelMode,
    settings: &AppSettings,
    log: Option<&CoreLog>,
    probe_port: Option<u16>,
    cancelled: &mpsc::Receiver<()>,
    events: &UnboundedSender<Event>,
) -> Result<()> {
    let binary = binary()?;
    #[cfg(target_os = "linux")]
    if mode != TunnelMode::Proxy && probe_port.is_none() {
        crate::elevation::prepare_core(&binary)?;
    }
    verify_core(&binary)?;
    let mut config = configuration(profile, chain, mode, settings)?;
    let traffic = if probe_port.is_none() {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        drop(listener);
        let api = TrafficApi {
            port,
            secret: uuid::Uuid::new_v4().to_string(),
        };
        if config["experimental"].is_null() {
            config["experimental"] = json!({});
        }
        config["experimental"]["clash_api"] = json!({
            "external_controller": format!("127.0.0.1:{}", api.port),
            "secret": api.secret
        });
        Some(api)
    } else {
        None
    };
    if let Some(port) = probe_port {
        let config_object = config
            .as_object_mut()
            .context("Invalid probe configuration")?;
        config_object.remove("services");
        config_object.remove("experimental");
        let inbound = config
            .get_mut("inbounds")
            .and_then(Value::as_array_mut)
            .and_then(|items| items.first_mut())
            .context("Missing probe inbound")?;
        inbound["listen_port"] = json!(port);
        inbound["set_system_proxy"] = json!(false);
    }
    let config = serde_json::to_vec(&config)?;
    if !matches!(cancelled.try_recv(), Err(TryRecvError::Empty)) {
        return Ok(());
    }

    run_core(
        binary,
        &config,
        traffic.as_ref(),
        log,
        probe_port.is_some(),
        cancelled,
        events,
    )
}

fn verify_core(binary: &Path) -> Result<()> {
    let mut command = Command::new(binary);
    command.arg("version").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let version = command.output()?;
    let expected = format!("sing-box version {VERSION}");
    if !version.status.success()
        || String::from_utf8_lossy(&version.stdout).lines().next() != Some(expected.as_str())
    {
        bail!("Expected {expected} at {}", binary.display());
    }
    Ok(())
}

fn run_blocker(
    mode: TunnelMode,
    settings: &AppSettings,
    cancelled: &mpsc::Receiver<()>,
    events: &UnboundedSender<Event>,
) -> Result<()> {
    let binary = binary()?;
    #[cfg(target_os = "linux")]
    if mode != TunnelMode::Proxy {
        crate::elevation::prepare_core(&binary)?;
    }
    let config = blocker_configuration(mode, settings)?;
    let config = serde_json::to_vec(&config)?;
    if !matches!(cancelled.try_recv(), Err(TryRecvError::Empty)) {
        return Ok(());
    }
    run_core(binary, &config, None, None, false, cancelled, events)
}

fn blocker_configuration(mode: TunnelMode, settings: &AppSettings) -> Result<Value> {
    let mut listeners = Vec::new();
    if mode != TunnelMode::Proxy {
        let mut tun = inbound::create_tun_inbound(&json!({}));
        if !settings.mtu_auto {
            tun["mtu"] = json!(settings.mtu_value);
        }
        tun["stack"] = json!(settings.network_stack);
        listeners.push(tun);
    }
    if mode != TunnelMode::Tun {
        listeners.push(json!({
            "type": "mixed", "tag": "mixed-in", "listen": "127.0.0.1",
            "listen_port": PROXY_PORT, "set_system_proxy": mode == TunnelMode::Proxy
        }));
    }
    Ok(json!({
        "log": {"level": "error"},
        "dns": {
            "servers": [{"type": "local", "tag": "blocked"}],
            "rules": [{"action": "reject", "method": "drop"}]
        },
        "inbounds": listeners,
        "outbounds": [{"type": "block", "tag": "block"}],
        "route": {
            "auto_detect_interface": mode != TunnelMode::Proxy,
            "final": "block",
            "rules": [{"action": "sniff"}]
        }
    }))
}

fn run_core(
    binary: PathBuf,
    config: &[u8],
    traffic: Option<&TrafficApi>,
    log: Option<&CoreLog>,
    force_kill: bool,
    cancelled: &mpsc::Receiver<()>,
    events: &UnboundedSender<Event>,
) -> Result<()> {
    let mut command = Command::new(binary);
    command
        .args(["run", "--disable-color", "-c", "stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // process-death signal bound to the worker thread, which outlives the child
        unsafe {
            command.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let mut child = command.spawn().context("Could not launch sing-box")?;
    #[cfg(windows)]
    let job = job::Job::create();
    #[cfg(windows)]
    if let Some(job) = &job {
        job.assign(&child);
    }
    let result = monitor(&mut child, config, traffic, log, cancelled, events);
    stop_child(&mut child, force_kill);
    result
}

fn monitor(
    child: &mut Child,
    config: &[u8],
    traffic: Option<&TrafficApi>,
    log: Option<&CoreLog>,
    cancelled: &mpsc::Receiver<()>,
    events: &UnboundedSender<Event>,
) -> Result<()> {
    let stderr = child.stderr.take().context("Missing sing-box stderr")?;
    let (logs, lines) = mpsc::channel();
    let log = log.cloned();
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(log) = &log {
                log.push(line.clone());
            }
            if logs.send(line).is_err() {
                break;
            }
        }
    });
    if let Err(error) = child
        .stdin
        .take()
        .context("Missing sing-box stdin")?
        .write_all(config)
    {
        let mut last_error = None;
        while let Ok(line) = lines.recv_timeout(Duration::from_millis(50)) {
            if line.contains("FATAL") || line.contains("ERROR") {
                last_error = Some(line);
            }
        }
        if let Some(detail) = last_error {
            bail!("{detail}");
        }
        return Err(error).context("Failed to pass configuration to sing-box");
    }

    let started_at = Instant::now();
    let mut started = false;
    let mut last_error = None;
    loop {
        if !matches!(cancelled.try_recv(), Err(TryRecvError::Empty)) {
            return Ok(());
        }
        match lines.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                if !started && line.contains("sing-box started") {
                    started = true;
                    let _ = events.unbounded_send(Event::Started(traffic.cloned()));
                }
                if line.contains("FATAL") || line.contains("ERROR") {
                    last_error = Some(line);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => thread::sleep(Duration::from_millis(50)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(status) = child.try_wait()? {
            while let Ok(line) = lines.recv_timeout(Duration::from_millis(50)) {
                if line.contains("FATAL") || line.contains("ERROR") {
                    last_error = Some(line);
                }
            }
            bail!(
                "{}",
                last_error.unwrap_or_else(|| format!("sing-box exited ({status})"))
            );
        }
        if !started && started_at.elapsed() >= STARTUP_GRACE {
            started = true;
            let _ = events.unbounded_send(Event::Started(traffic.cloned()));
        }
        if !started && started_at.elapsed() >= STARTUP_TIMEOUT {
            bail!("sing-box startup timed out");
        }
    }
}

fn stop_child(child: &mut Child, force_kill: bool) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    if force_kill {
        terminate_child(child);
        return;
    }
    #[cfg(unix)]
    let signaled = {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            // process-group signal, reaching any helper that may still hold the TUN device
            unsafe { libc::kill(-pid, libc::SIGTERM) == 0 || libc::kill(pid, libc::SIGTERM) == 0 }
        } else {
            false
        }
    };
    #[cfg(windows)]
    let signaled = send_ctrl_break(child.id());
    #[cfg(not(any(unix, windows)))]
    let signaled = false;
    if signaled {
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    terminate_child(child);
}

fn terminate_child(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
fn send_ctrl_break(pid: u32) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use windows_sys::Win32::System::Console::{
        AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, GetConsoleWindow,
        SetConsoleCtrlHandler, CTRL_BREAK_EVENT,
    };

    static CONSOLE_LOCK: Mutex<()> = Mutex::new(());
    static HANDLER_INSTALLED: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn ignore_ctrl_break(ctrl_type: u32) -> windows_sys::core::BOOL {
        if ctrl_type == CTRL_BREAK_EVENT {
            1
        } else {
            0
        }
    }

    if pid == 0 {
        return false;
    }
    let _guard = CONSOLE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    unsafe {
        if !GetConsoleWindow().is_null() {
            return false;
        }
        if AttachConsole(pid) == 0 {
            return false;
        }
        if !HANDLER_INSTALLED.load(Ordering::Acquire) {
            // permanent handler because GenerateConsoleCtrlEvent delivers asynchronously
            if SetConsoleCtrlHandler(Some(ignore_ctrl_break), 1) == 0 {
                FreeConsole();
                return false;
            }
            HANDLER_INSTALLED.store(true, Ordering::Release);
        }
        let sent = GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) != 0;
        FreeConsole();
        sent
    }
}

#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Job(HANDLE);

    impl Job {
        pub fn create() -> Option<Self> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let assigned = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if assigned == 0 {
                unsafe {
                    CloseHandle(handle);
                }
                return None;
            }
            Some(Self(handle))
        }

        pub fn assign(&self, child: &std::process::Child) {
            unsafe {
                AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_xray_profiles_for_the_bundled_core() {
        const ID: &str = "11111111-1111-1111-1111-111111111111";
        let fixtures = [
            json!({"protocol": "vless", "settings": {"address": "example.org", "port": "443", "id": ID, "encryption": "none"},
                   "streamSettings": {"method": "websocket", "security": "tls", "wsSettings": {"path": "/ws?ed=2048", "host": "example.org"}}}),
            json!({"protocol": "vless", "settings": {"address": "127.0.0.1", "port": 443, "id": ID, "encryption": "none"},
            "streamSettings": {"method": "xhttp", "security": "tls", "xhttpSettings": {
              "mode": "stream-up", "extra": {"xPaddingBytes": "100-200", "xmux": {"maxConcurrency": "1-4"},
              "downloadSettings": {"address": "example.org", "port": 8443, "security": "tls", "xhttpSettings": {"path": "/down"}}}
            }}}),
            json!({"protocol": "vless", "settings": {"address": "127.0.0.1", "port": 443, "id": ID, "flow": "xtls-rprx-vision"},
            "streamSettings": {"method": "raw", "security": "reality", "realitySettings": {
              "serverName": "example.org", "password": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE", "shortId": "0123456789abcdef"
            }}}),
            json!({"protocol": "hysteria", "settings": {"version": 2, "address": "127.0.0.1", "port": 443},
                   "streamSettings": {"method": "hysteria", "security": "tls", "hysteriaSettings": {"auth": "test-auth"},
                     "finalmask": {"udp": [{"type": "salamander", "settings": {"password": "test-obfs"}}],
                     "quicParams": {"brutalUp": "25 mbps", "udpHop": {"ports": "443,5000-5010", "interval": "5-10"}}}}}),
            json!({"protocol": "vmess", "settings": {"vnext": [{"address": "127.0.0.1", "port": 443, "users": [{"id": ID, "alterId": 1}]}]},
                   "streamSettings": {"network": "grpc", "security": "tls", "grpcSettings": {"serviceName": "proxy", "idle_timeout": 10}}}),
            json!({"protocol": "trojan", "settings": {"address": "127.0.0.1", "port": 443, "password": "test"},
                   "streamSettings": {"method": "httpupgrade", "security": "tls", "httpupgradeSettings": {"host": "example.org", "path": "/"}}}),
            json!({"protocol": "shadowsocks", "settings": {"address": "127.0.0.1", "port": 443, "method": "aes-128-gcm", "password": "test"}}),
            json!({"protocol": "socks", "settings": {"address": "127.0.0.1", "port": 1080, "user": "test", "pass": "password"}}),
            json!({"protocol": "http", "settings": {"address": "127.0.0.1", "port": 3128, "user": "test", "pass": "password"},
                   "streamSettings": {"security": "tls"}}),
            json!({"protocol": "wireguard", "settings": {"address": ["10.0.0.2"], "reserved": [0, 0, 0],
                   "secretKey": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=",
                   "peers": [{"endpoint": "[2001:db8::1]:51820", "publicKey": "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI="}]}}),
            json!({"protocol": "freedom"}),
        ];

        for outbound in fixtures {
            let protocol = outbound["protocol"].as_str().unwrap();
            let source = json!({
                "outbounds": [outbound, {"protocol": "blackhole", "tag": "reject-traffic"}, {"protocol": "dns", "tag": "resolve-dns"}],
                "routing": {"rules": [
                    {"domain": ["full:example.net"], "ip": ["geoip:private"], "network": "tcp", "port": "10-20", "outboundTag": "reject-traffic"},
                    {"inboundTag": ["mixed-in"], "protocol": ["dns"], "outboundTag": "resolve-dns"}
                ]}
            });
            let converted = converter::convert_if_needed(&source.to_string(), true).unwrap();
            let config: Value = serde_json::from_str(&converted).unwrap();
            assert!(config["route"]["rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["action"] == "reject" && rule["type"] == "logical"));
            check_with_core(&config, protocol);
            let profile = Profile {
                config_json: source.to_string(),
                ..Default::default()
            };
            let config =
                configuration(&profile, &[], TunnelMode::Proxy, &AppSettings::default()).unwrap();
            check_with_core(&config, protocol);
        }
    }

    #[test]
    fn imports_hysteria_and_tuic_links_with_their_authentication_and_transport() {
        let cases = [
            ("hy2://user:p%40ss+word@[2001:db8::1]:443,5000-5010/?sni=example.org&obfs=salamander&obfs-password=abc%26xyz&insecure=1",
             "hysteria2", "password", "user:p@ss+word"),
            ("hysteria://example.org:443?auth=token&peer=example.org", "hysteria", "auth_str", "token"),
            ("tuic://11111111-1111-1111-1111-111111111111:pass%3D@127.0.0.1:443?sni=example.org",
             "tuic", "password", "pass="),
        ];
        for (uri, kind, key, credential) in cases {
            let profile = crate::model::profile_from_uri(uri).unwrap();
            let config =
                configuration(&profile, &[], TunnelMode::Proxy, &AppSettings::default()).unwrap();
            let outbound = &config["outbounds"][0];
            assert_eq!(outbound["type"], kind);
            assert_eq!(outbound[key], credential);
            assert_eq!(outbound["tls"]["server_name"], "example.org");
            if kind == "hysteria2" {
                assert_eq!(outbound["server"], "2001:db8::1");
                assert_eq!(outbound["server_ports"], json!(["443:443", "5000:5010"]));
                assert_eq!(outbound["obfs"]["password"], "abc&xyz");
                assert_eq!(outbound["tls"]["insecure"], true);
            }
            check_with_core(&config, kind);
        }
    }

    #[test]
    fn converts_wrapped_xray_config_with_tcp_fragment_and_loopbacks() {
        const ID: &str = "11111111-1111-1111-1111-111111111111";
        const KEY: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE";
        let fragment = json!({
            "tcp": [{
                "type": "fragment",
                "settings": {"delay": "10-20", "length": "3-5", "packets": "tlshello", "maxSplit": "3-6"}
            }]
        });
        let source = json!({
            "name": "Auto",
            "config": {
                "dns": {"servers": ["1.1.1.1", "https://1.1.1.1/dns-query", "8.8.8.8"], "queryStrategy": "UseIPv4"},
                "routing": {
                    "rules": [
                        {"type": "field", "ruleTag": "STAGE_AI", "inboundTag": ["lb-ai"], "balancerTag": "AUTO"},
                        {"type": "field", "ruleTag": "STAGE_SD", "inboundTag": ["lb-sd"], "balancerTag": "CSD"},
                        {"type": "field", "domain": ["domain:example.org"], "balancerTag": "FAST"},
                        {"type": "field", "domain": ["domain:nalog.gov.ru"], "outboundTag": "direct"},
                        {"type": "field", "network": "tcp,udp", "balancerTag": "AUTO"}
                    ],
                    "balancers": [
                        {"tag": "AUTO", "selector": ["proxy"], "strategy": {"type": "leastLoad"}, "fallbackTag": "lb-sd"},
                        {"tag": "CSD", "selector": ["csd"], "strategy": {"type": "leastPing"}},
                        {"tag": "FAST", "selector": ["csd"], "fallbackTag": "lb-ai"}
                    ]
                },
                "outbounds": [
                    {
                        "tag": "proxy",
                        "protocol": "vless",
                        "settings": {"vnext": [{"address": "192.0.2.10", "port": 443, "users": [{"id": ID, "encryption": "none"}]}]},
                        "streamSettings": {
                            "network": "grpc",
                            "grpcSettings": {"serviceName": "cdn.v2.AssetSync", "mode": false},
                            "security": "reality",
                            "realitySettings": {"serverName": "example.org", "publicKey": KEY, "shortId": "", "fingerprint": "ios"},
                            "finalmask": fragment
                        }
                    },
                    {
                        "tag": "csd",
                        "protocol": "vless",
                        "settings": {"vnext": [{"address": "192.0.2.20", "port": 443, "users": [{"id": ID, "encryption": "none", "flow": "xtls-rprx-vision"}]}]},
                        "streamSettings": {
                            "network": "tcp",
                            "security": "reality",
                            "realitySettings": {"serverName": "example.org", "publicKey": KEY, "shortId": "", "fingerprint": "chrome"},
                            "finalmask": fragment
                        }
                    },
                    {"tag": "direct", "protocol": "freedom"},
                    {"tag": "block", "protocol": "blackhole"},
                    {"tag": "lb-sd", "protocol": "loopback", "settings": {"inboundTag": "lb-sd"}},
                    {"tag": "lb-ai", "protocol": "loopback", "settings": {"inboundTag": "lb-ai"}}
                ],
                "burstObservatory": {
                    "pingConfig": {"destination": "https://www.gstatic.com/generate_204"}
                }
            }
        });
        let parsed = crate::model::profile_from_json(&source.to_string()).unwrap();
        assert_eq!(parsed.name, "Auto");
        assert_eq!(parsed.protocol, "vless");
        assert_eq!(parsed.server, "192.0.2.10");
        assert_eq!(parsed.port, 443);

        let converted = converter::convert_if_needed(&source.to_string(), true).unwrap();
        let config: Value = serde_json::from_str(&converted).unwrap();
        let outbounds = config["outbounds"].as_array().unwrap();
        assert!(!outbounds
            .iter()
            .any(|ob| ob["tag"].as_str().is_some_and(|tag| tag.starts_with("lb-"))));
        assert_eq!(outbounds[0]["tls"]["fragment"], true);
        assert_eq!(outbounds[1]["tls"]["fragment"], true);
        let auto = outbounds.iter().find(|ob| ob["tag"] == "AUTO").unwrap();
        assert_eq!(auto["type"], "urltest");
        assert_eq!(auto["outbounds"], json!(["proxy", "csd"]));
        assert_eq!(auto["url"], "https://www.gstatic.com/generate_204");
        let fast = outbounds.iter().find(|ob| ob["tag"] == "FAST").unwrap();
        assert_eq!(fast["outbounds"], json!(["csd", "proxy"]));
        let rules = config["route"]["rules"].as_array().unwrap();
        assert!(!rules.iter().any(|rule| !rule["inbound"].is_null()));

        let built = configuration(&parsed, &[], TunnelMode::Proxy, &AppSettings::default()).unwrap();
        check_with_core(&built, "vless-fragment-loopback");
    }

    #[test]
    fn reports_incompatible_xray_features_before_starting_the_core() {
        for (outbound, expected) in [
            (
                json!({"protocol": "vless", "settings": {"encryption": "mlkem768x25519plus.native.0rtt.key"}}),
                "VLESS Encryption",
            ),
            (
                json!({"protocol": "vless", "streamSettings": {"method": "mkcp"}}),
                "mkcp",
            ),
            (json!({"protocol": "masque"}), "Unsupported Xray outbound"),
            (
                json!({"protocol": "vless", "settings": {"id": "test"}}),
                "Missing server address",
            ),
            (
                json!({"protocol": "vless", "streamSettings": {"security": "none", "finalmask": {"tcp": [{"type": "fragment", "settings": {"packets": "tlshello"}}]}}}),
                "Unsupported Xray finalmask options",
            ),
            (
                json!({"protocol": "vless", "streamSettings": {"security": "tls", "finalmask": {"tcp": [{"type": "fragment", "settings": {"packets": "1-3"}}]}}}),
                "Unsupported Xray finalmask options",
            ),
            (
                json!({"protocol": "vless", "streamSettings": {"security": "tls", "finalmask": {"tcp": [{"type": "header-custom"}]}}}),
                "Unsupported Xray finalmask options",
            ),
        ] {
            let error = converter::convert_if_needed(&outbound.to_string(), true).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    fn check_with_core(config: &Value, protocol: &str) {
        if let Ok(core) = binary() {
            let mut child = Command::new(core)
                .args(["check", "--disable-color", "-c", "stdin"])
                .stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            serde_json::to_writer(child.stdin.take().unwrap(), config).unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "{protocol}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn kill_switch_configuration_blocks_every_route() {
        let settings = AppSettings::default();
        for mode in [TunnelMode::Tun, TunnelMode::Proxy, TunnelMode::Mixed] {
            let config = blocker_configuration(mode, &settings).unwrap();
            assert_eq!(config["route"]["final"], "block");
            assert!(config["outbounds"]
                .as_array()
                .unwrap()
                .iter()
                .all(|outbound| outbound["type"] == "block"));
            assert_eq!(
                config["dns"]["rules"],
                json!([{"action": "reject", "method": "drop"}])
            );
            let types: Vec<_> = config["inbounds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|inbound| inbound["type"].as_str().unwrap())
                .collect();
            match mode {
                TunnelMode::Tun => assert_eq!(types, vec!["tun"]),
                TunnelMode::Proxy => assert_eq!(types, vec!["mixed"]),
                TunnelMode::Mixed => assert_eq!(types, vec!["tun", "mixed"]),
            }
            check_with_core(&config, "kill switch");
        }
    }

    #[test]
    fn converts_xhttp_profile_for_each_tunnel_mode() {
        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@example.com:443?type=xhttp&security=tls&path=%2Ftest".into(),
            ..Default::default()
        };
        let settings = AppSettings::default();

        for (mode, expected_types) in [
            (TunnelMode::Tun, vec!["tun"]),
            (TunnelMode::Proxy, vec!["mixed"]),
            (TunnelMode::Mixed, vec!["tun", "mixed"]),
        ] {
            let config = configuration(&profile, &[], mode, &settings).unwrap();
            let types: Vec<_> = config["inbounds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|inbound| inbound["type"].as_str().unwrap())
                .collect();
            assert_eq!(types, expected_types);
            assert_eq!(config["outbounds"][0]["transport"]["type"], "xhttp");
            assert!(config["outbounds"]
                .as_array()
                .unwrap()
                .iter()
                .all(|outbound| outbound["type"] != "block"));
            if mode == TunnelMode::Proxy {
                assert_eq!(config["inbounds"][0]["set_system_proxy"], true);
            }
        }
    }

    #[test]
    fn split_tunneling_routes_listed_apps_and_domains() {
        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443?security=tls".into(),
            ..Default::default()
        };
        let settings = AppSettings {
            split_tunneling_enabled: true,
            split_tunneling_apps_mode: "whitelist".into(),
            split_tunneling_domains_mode: "whitelist".into(),
            split_tunneling_apps: vec!["chrome.exe".into(), "/usr/bin/firefox".into()],
            split_tunneling_domains: vec!["https://Example.COM/path".into(), "10.20.30.40".into()],
            ..Default::default()
        };

        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();
        let rules = config["route"]["rules"].as_array().unwrap();
        let split = rules
            .iter()
            .find(|rule| rule["type"] == "logical")
            .expect("split rule");
        assert_eq!(split["action"], "route");
        assert_eq!(split["outbound"], "proxy");
        assert_eq!(config["route"]["final"], "direct");
        let matchers = split["rules"].as_array().unwrap();
        assert_eq!(
            matchers[0]["process_path_regex"],
            json!([
                r"(?i)(^|[/\\])chrome(\.exe)?$",
                r"(?i)(^|[/\\])firefox(\.exe)?$"
            ])
        );
        assert_eq!(matchers[1]["domain_suffix"], json!(["example.com"]));
        assert_eq!(matchers[2]["ip_cidr"], json!(["10.20.30.40/32"]));
        assert_eq!(rules[1]["action"], "hijack-dns");
        assert_eq!(rules[2], *split);
        assert!(config["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|outbound| outbound["type"] == "direct" && outbound["tag"] == "direct"));

        check_with_core(&config, "split tunneling whitelist");

        let settings = AppSettings {
            split_tunneling_apps_mode: "blacklist".into(),
            split_tunneling_domains_mode: "blacklist".into(),
            ..settings
        };
        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();
        let rules = config["route"]["rules"].as_array().unwrap();
        let split = rules
            .iter()
            .find(|rule| rule["type"] == "logical")
            .expect("split rule");
        assert_eq!(split["outbound"], "direct");
        assert_eq!(config["route"]["final"], "proxy");

        check_with_core(&config, "split tunneling blacklist");

        let settings = AppSettings {
            split_tunneling_apps_mode: "whitelist".into(),
            split_tunneling_domains_mode: "blacklist".into(),
            ..settings
        };
        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();
        let rules = config["route"]["rules"].as_array().unwrap();
        let app_rule = rules
            .iter()
            .find(|rule| rule["process_path_regex"].is_array())
            .expect("app split rule");
        let domain_rule = rules
            .iter()
            .find(|rule| rule["type"] == "logical" && rule["rules"][0]["domain_suffix"].is_array())
            .expect("domain split rule");
        assert_eq!(app_rule["outbound"], "proxy");
        assert_eq!(domain_rule["outbound"], "direct");
        assert!(
            rules.iter().position(|rule| rule == app_rule).unwrap()
                > rules.iter().position(|rule| rule == domain_rule).unwrap()
        );
        assert_eq!(config["route"]["final"], "direct");

        check_with_core(&config, "split tunneling per-category modes");
    }

    #[test]
    fn custom_routing_rules_and_geo_files_reach_the_core() {
        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443?security=tls".into(),
            ..Default::default()
        };
        let dir = std::env::temp_dir().join(format!("flare-routing-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let geo_path = dir.join("geosite-test.json");
        std::fs::write(
            &geo_path,
            br#"{"version":1,"rules":[{"domain_suffix":["example.org"]}]}"#,
        )
        .unwrap();
        let geo_path = geo_path.to_string_lossy().into_owned();

        let rule =
            |id: &str, matcher: &str, values: &[&str], action: &str| crate::settings::RoutingRule {
                id: id.into(),
                name: String::new(),
                enabled: true,
                matcher: matcher.into(),
                values: values.iter().map(|value| value.to_string()).collect(),
                action: action.into(),
            };
        let settings = AppSettings {
            routing_rules: vec![
                rule("proxy-rule", "domain_suffix", &["example.com"], "proxy"),
                rule("direct-rule", "ip_cidr", &["10.0.0.0/8"], "direct"),
                rule("block-rule", "domain_keyword", &["ads"], "block"),
                rule("geo-rule", "rule_set", &["geosite-test"], "direct"),
                crate::settings::RoutingRule {
                    enabled: false,
                    ..rule("disabled-rule", "domain", &["disabled.example"], "proxy")
                },
            ],
            geo_assets: vec![
                crate::settings::GeoAsset {
                    id: "asset".into(),
                    name: "geosite-test".into(),
                    path: geo_path.clone(),
                    format: "source".into(),
                    size: 64,
                    enabled: true,
                },
                crate::settings::GeoAsset {
                    id: "unused".into(),
                    name: "unused-set".into(),
                    path: geo_path.clone(),
                    format: "source".into(),
                    size: 64,
                    enabled: true,
                },
            ],
            ..Default::default()
        };

        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();
        let rules = config["route"]["rules"].as_array().unwrap();

        let proxy_rule = rules
            .iter()
            .find(|rule| rule["domain_suffix"] == json!(["example.com"]))
            .expect("proxy rule");
        assert_eq!(proxy_rule["outbound"], "proxy");

        let direct_rule = rules
            .iter()
            .find(|rule| rule["ip_cidr"] == json!(["10.0.0.0/8"]))
            .expect("direct rule");
        assert_ne!(direct_rule["outbound"], "proxy");
        assert!(config["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|outbound| outbound["type"] == "direct"
                && outbound["tag"] == direct_rule["outbound"]));

        let block_rule = rules
            .iter()
            .find(|rule| rule["domain_keyword"] == json!(["ads"]))
            .expect("block rule");
        assert_eq!(block_rule["action"], "reject");

        let geo_rule = rules
            .iter()
            .find(|rule| rule["rule_set"] == json!(["flare-rs-geosite-test"]))
            .expect("geo rule");
        assert_eq!(geo_rule["outbound"], direct_rule["outbound"]);

        assert!(!rules
            .iter()
            .any(|rule| rule["domain"] == json!(["disabled.example"])));

        let hijack = rules
            .iter()
            .position(|rule| rule["action"] == "hijack-dns")
            .unwrap();
        let custom = rules
            .iter()
            .position(|rule| rule["domain_suffix"] == json!(["example.com"]))
            .unwrap();
        assert!(custom > hijack);

        let rule_sets = config["route"]["rule_set"].as_array().unwrap();
        assert_eq!(rule_sets.len(), 1);
        assert!(rule_sets.iter().any(|set| {
            set["type"] == "local"
                && set["tag"] == "flare-rs-geosite-test"
                && set["format"] == "source"
                && set["path"] == json!(geo_path)
        }));

        check_with_core(&config, "custom routing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tls_spoof_requires_a_domain_server_name() {
        let settings = AppSettings {
            tls_spoof_enabled: true,
            tls_spoof_domain: "google.com".into(),
            tls_spoof_method: "wrong-timestamp".into(),
            ..Default::default()
        };
        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@example.com:443?security=tls&sni=example.com".into(),
            ..Default::default()
        };
        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();
        let tls = &config["outbounds"][0]["tls"];
        assert_eq!(tls["spoof"], "google.com");
        assert_eq!(tls["spoof_method"], "wrong-timestamp");
        check_with_core(&config, "tls spoof");

        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443?security=tls".into(),
            ..Default::default()
        };
        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();
        assert!(config["outbounds"][0]["tls"]["spoof"].is_null());
    }

    #[test]
    fn advanced_options_produce_a_valid_sing_box_config() {
        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443?security=tls".into(),
            ..Default::default()
        };
        let hop = Profile {
            uri: "socks://hop.example:1080".into(),
            ..Default::default()
        };
        let settings = AppSettings {
            fragmentation_enabled: true,
            fragmentation_timeout: 420,
            mux_enabled: true,
            mux_padding: true,
            tls_fingerprint: "firefox".into(),
            remote_dns: "custom".into(),
            custom_remote_dns: "tls://dns.example:853".into(),
            remote_dns_strictly_tun: true,
            fake_ip_enabled: true,
            mtu_auto: false,
            mtu_value: 1350,
            network_stack: "system".into(),
            ..Default::default()
        };
        let config = configuration(&profile, &[hop], TunnelMode::Tun, &settings).unwrap();
        assert_eq!(config["inbounds"][0]["mtu"], 1350);
        assert_eq!(config["inbounds"][0]["stack"], "system");
        let exit = &config["outbounds"].as_array().unwrap().last().unwrap();
        assert_eq!(exit["detour"], config["outbounds"][0]["tag"]);
        assert_eq!(config["route"]["final"], exit["tag"]);
        assert_eq!(
            config["outbounds"][0]["tls"]["fragment_fallback_delay"],
            "420ms"
        );
        assert_eq!(
            config["outbounds"][0]["tls"]["utls"]["fingerprint"],
            "firefox"
        );
        assert_eq!(config["outbounds"][0]["multiplex"]["padding"], true);
        let remote = config["dns"]["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|server| server["tag"] == config["dns"]["final"])
            .unwrap();
        assert_eq!(remote["server"], "dns.example");
        assert_eq!(remote["detour"], exit["tag"]);
        assert_eq!(
            config["dns"]["rules"].as_array().unwrap().last().unwrap()["server"],
            "dns-fakeip"
        );

        check_with_core(&config, "advanced options");
    }

    #[test]
    fn core_log_settings_shape_the_log_section() {
        let profile = Profile {
            uri: "socks://127.0.0.1:1080".into(),
            ..Default::default()
        };
        let disabled =
            configuration(&profile, &[], TunnelMode::Proxy, &AppSettings::default()).unwrap();
        assert_eq!(disabled["log"]["disabled"], true);
        assert!(disabled["log"]["level"].is_null());

        let settings = AppSettings {
            core_log_enabled: true,
            core_log_level: "debug".into(),
            ..Default::default()
        };
        let enabled = configuration(&profile, &[], TunnelMode::Proxy, &settings).unwrap();
        assert_eq!(enabled["log"]["level"], "debug");
        assert!(enabled["log"]["disabled"].is_null());
    }

    #[test]
    fn dns_race_and_optimistic_cache_produce_a_valid_config() {
        let profile = Profile {
            uri: "vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443?security=tls".into(),
            ..Default::default()
        };
        let settings = AppSettings {
            remote_dns: "adguard".into(),
            remote_dns_type: "doq".into(),
            parallel_dns_enabled: true,
            secondary_remote_dns: "quad9".into(),
            secondary_remote_dns_type: "dot".into(),
            ..Default::default()
        };
        let config = configuration(&profile, &[], TunnelMode::Tun, &settings).unwrap();

        assert_eq!(config["dns"]["optimistic"], true);
        assert_eq!(config["dns"]["strategy"], "prefer_ipv4");
        assert_eq!(config["dns"]["timeout"], "4s");
        let servers = config["dns"]["servers"].as_array().unwrap();
        let primary = servers
            .iter()
            .find(|server| server["tag"] == "dns-remote")
            .unwrap();
        assert_eq!(primary["type"], "quic");
        assert_eq!(primary["server"], "dns.adguard-dns.com");
        let secondary = servers
            .iter()
            .find(|server| server["tag"] == "dns-remote-secondary")
            .unwrap();
        assert_eq!(secondary["type"], "tls");
        assert_eq!(secondary["server"], "dns.quad9.net");
        let rules = config["dns"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|rule| rule["tag"] == "resp_primary"));
        assert!(rules
            .iter()
            .any(|rule| { rule["match_response"] == "resp_secondary" && rule["race"] == true }));
        assert_eq!(config["experimental"]["cache_file"]["store_dns"], true);

        check_with_core(&config, "dns race");
    }

    #[test]
    fn chain_hops_dial_through_the_selected_profile_and_keep_routing_intact() {
        const ID: &str = "11111111-1111-1111-1111-111111111111";
        let entry = Profile {
            config_json: json!({
                "outbounds": [
                    {"type": "vless", "tag": "proxy", "server": "127.0.0.1", "server_port": 443,
                     "uuid": ID, "tls": {"enabled": true, "server_name": "example.org"}},
                    {"type": "direct", "tag": "direct"}
                ],
                "route": {
                    "final": "direct",
                    "rules": [{"domain_suffix": ["example.com"], "outbound": "proxy"}]
                }
            })
            .to_string(),
            ..Default::default()
        };
        let grouped = Profile {
            config_json: json!({
                "outbounds": [
                    {"type": "selector", "tag": "select", "outbounds": ["node-a", "node-b"], "default": "node-a"},
                    {"type": "socks", "tag": "node-a", "server": "hop-a.example", "server_port": 1080},
                    {"type": "socks", "tag": "node-b", "server": "10.0.0.2", "server_port": 1080},
                    {"type": "direct", "tag": "direct"}
                ]
            })
            .to_string(),
            ..Default::default()
        };
        let exit = Profile {
            config_json: json!({
                "outbounds": [{"type": "hysteria2", "tag": "hy2", "server": "hop-b.example",
                               "server_port": 443, "password": "secret",
                               "tls": {"enabled": true, "server_name": "hop-b.example"}}]
            })
            .to_string(),
            ..Default::default()
        };

        let config = configuration(
            &entry,
            &[grouped, exit],
            TunnelMode::Proxy,
            &AppSettings::default(),
        )
        .unwrap();

        assert_eq!(config["route"]["final"], "direct");
        assert_eq!(config["route"]["rules"][0]["outbound"], "flare-chain-2");

        let outbounds = config["outbounds"].as_array().unwrap();
        let find = |tag: &str| {
            outbounds
                .iter()
                .find(|outbound| outbound["tag"] == tag)
                .unwrap()
        };
        let first = find("flare-chain-1");
        assert_eq!(first["type"], "selector");
        assert!(first["detour"].is_null());
        assert_eq!(first["default"], "flare-chain-1-1");
        assert_eq!(
            first["outbounds"],
            json!(["flare-chain-1-1", "flare-chain-1-2"])
        );
        for tag in ["flare-chain-1-1", "flare-chain-1-2"] {
            assert_eq!(find(tag)["detour"], "proxy");
        }
        assert_eq!(find("flare-chain-1-1")["domain_resolver"], "flare-local");
        assert!(find("flare-chain-1-2")["domain_resolver"].is_null());

        let last = find("flare-chain-2");
        assert_eq!(last["type"], "hysteria2");
        assert_eq!(last["detour"], "flare-chain-1");

        check_with_core(&config, "proxy chain");
    }
}
