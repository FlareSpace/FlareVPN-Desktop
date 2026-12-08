use std::sync::Arc;

use base64::engine::general_purpose;
use base64::Engine as _;
use gpui::{Image, ImageFormat};
use serde_json::{Map, Value};

use crate::model::{self, Profile};

const NON_PROXY: [&str; 6] = ["direct", "reject", "block", "dns", "freedom", "blackhole"];

pub fn profile_share_link(profile: &Profile) -> Option<String> {
    if !profile.config_json.trim().is_empty() {
        if let Ok(config) = serde_json::from_str::<Value>(&profile.config_json) {
            if let Some(link) = config_link(&config, &profile.name) {
                return Some(link);
            }
        }
    }
    let uri = profile.uri.trim();
    if model::is_proxy_uri(uri) {
        return Some(relabel(uri, &profile.name));
    }
    None
}

pub fn qr_image(link: &str) -> Option<Arc<Image>> {
    let code = qrcode::QrCode::new(link.as_bytes()).ok()?;
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(512, 512)
        .build();
    Some(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        svg.into_bytes(),
    )))
}

fn config_link(config: &Value, name: &str) -> Option<String> {
    let outbound = primary_outbound(config)?;
    Endpoint::read(outbound)?.link(name)
}

fn primary_outbound(config: &Value) -> Option<&Value> {
    let outbounds = config.get("outbounds").and_then(Value::as_array);
    if outbounds.is_none() && config.get("type").is_none() && config.get("protocol").is_none() {
        return config
            .get("endpoints")
            .and_then(Value::as_array)
            .and_then(|endpoints| endpoints.first());
    }
    if outbounds.is_none() {
        return Some(config);
    }
    let proxy = |outbound: &&Value| {
        !NON_PROXY.contains(&kind_of(outbound).as_str())
            && (outbound.get("server").is_some()
                || outbound.get("server_port").is_some()
                || outbound.get("settings").is_some())
    };
    if let Some(outbound) = outbounds.and_then(|outbounds| outbounds.iter().find(proxy)) {
        return Some(outbound);
    }
    if let Some(endpoints) = config.get("endpoints").and_then(Value::as_array) {
        if let Some(endpoint) = endpoints.iter().find(proxy).or_else(|| endpoints.first()) {
            return Some(endpoint);
        }
    }
    outbounds.and_then(|outbounds| outbounds.first())
}

fn kind_of(outbound: &Value) -> String {
    outbound
        .get("type")
        .or_else(|| outbound.get("protocol"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn relabel(uri: &str, name: &str) -> String {
    if name.trim().is_empty() {
        return uri.to_owned();
    }
    let base = uri.split('#').next().unwrap_or(uri);
    format!("{base}#{}", encode(name.trim()))
}

#[derive(Default)]
struct Endpoint {
    kind: String,
    server: String,
    port: u16,
    uuid: String,
    password: String,
    method: String,
    flow: String,
    alter_id: u16,
    security: String,
    sni: String,
    insecure: bool,
    alpn: Vec<String>,
    fingerprint: String,
    public_key: String,
    short_id: String,
    network: String,
    path: String,
    host: String,
    service_name: String,
    mode: String,
    obfs: String,
    obfs_password: String,
    congestion_control: String,
    udp_relay_mode: String,
    address: String,
    private_key: String,
    peer_public_key: String,
    pre_shared_key: String,
}

impl Endpoint {
    fn read(outbound: &Value) -> Option<Self> {
        let mut endpoint = Self {
            kind: kind_of(outbound),
            ..Self::default()
        };
        if endpoint.kind.is_empty() {
            return None;
        }

        let vnext = &outbound["settings"]["vnext"][0];
        let user = &vnext["users"][0];
        let server = &outbound["settings"]["servers"][0];
        let peer = &outbound["peers"][0];

        endpoint.server = first_string(&[
            &outbound["server"],
            &vnext["address"],
            &server["address"],
            &outbound["settings"]["address"],
            &peer["address"],
        ]);
        endpoint.port = first_port(&[
            &outbound["server_port"],
            &outbound["port"],
            &vnext["port"],
            &server["port"],
            &outbound["settings"]["port"],
            &peer["port"],
        ]);
        endpoint.uuid = first_string(&[
            &outbound["uuid"],
            &outbound["id"],
            &outbound["username"],
            &user["id"],
            &server["users"][0]["user"],
        ]);
        endpoint.password = first_string(&[
            &outbound["password"],
            &user["password"],
            &server["password"],
            &server["users"][0]["pass"],
            &outbound["auth_str"],
            &outbound["auth"],
        ]);
        endpoint.method = first_string(&[&outbound["method"], &server["method"]]);
        endpoint.flow = first_string(&[&outbound["flow"], &user["flow"]]);
        endpoint.alter_id = first_port(&[
            &outbound["alter_id"],
            &outbound["alterId"],
            &user["alterId"],
            &user["alter_id"],
        ]);
        endpoint.obfs = first_string(&[
            &outbound["obfs"]["type"],
            &outbound["settings"]["obfs"]["type"],
            &outbound["settings"]["obfs"],
        ]);
        endpoint.obfs_password = first_string(&[
            &outbound["obfs"]["password"],
            &outbound["settings"]["obfs"]["password"],
        ]);
        endpoint.congestion_control =
            first_string(&[&outbound["congestion_control"], &outbound["congestion-control"]]);
        endpoint.udp_relay_mode =
            first_string(&[&outbound["udp_relay_mode"], &outbound["udp-relay-mode"]]);
        endpoint.address = joined_strings(&outbound["address"]);
        if endpoint.address.is_empty() {
            endpoint.address = joined_strings(&outbound["local_address"]);
        }
        endpoint.private_key = first_string(&[&outbound["private_key"]]);
        endpoint.peer_public_key = first_string(&[&peer["public_key"], &outbound["public_key"]]);
        endpoint.pre_shared_key =
            first_string(&[&peer["pre_shared_key"], &outbound["pre_shared_key"]]);

        read_tls(outbound, &mut endpoint);
        read_transport(outbound, &mut endpoint);
        Some(endpoint)
    }

    fn link(&self, name: &str) -> Option<String> {
        let raw_name = name.trim();
        let name = encode(raw_name);
        match self.kind.as_str() {
            "vless" => {
                let mut params = vec![("encryption".to_owned(), "none".to_owned())];
                if !self.flow.is_empty() {
                    params.push(("flow".to_owned(), self.flow.clone()));
                }
                self.with_stream(&mut params);
                Some(format!(
                    "vless://{}@{}?{}#{}",
                    encode(&self.uuid),
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "vmess" => self.vmess_link(raw_name),
            "trojan" => {
                let mut params = Vec::new();
                self.with_stream(&mut params);
                Some(format!(
                    "trojan://{}@{}?{}#{}",
                    encode(&self.password),
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "ss" | "shadowsocks" => {
                let credentials = general_purpose::STANDARD
                    .encode(format!("{}:{}", self.method, self.password));
                Some(format!(
                    "ss://{credentials}@{}#{}",
                    self.authority()?,
                    name
                ))
            }
            "hysteria2" | "hy2" => {
                let mut params = self.tls_params();
                if !self.obfs.is_empty() {
                    params.push(("obfs".to_owned(), self.obfs.clone()));
                }
                if !self.obfs_password.is_empty() {
                    params.push(("obfs-password".to_owned(), self.obfs_password.clone()));
                }
                Some(format!(
                    "hysteria2://{}@{}?{}#{}",
                    encode(&self.password),
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "hysteria" | "hy" => {
                let mut params = self.tls_params();
                if !self.password.is_empty() {
                    params.push(("auth".to_owned(), self.password.clone()));
                }
                if !self.obfs.is_empty() {
                    params.push(("obfs".to_owned(), self.obfs.clone()));
                }
                Some(format!(
                    "hysteria://{}?{}#{}",
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "tuic" => {
                let mut params = self.tls_params();
                if !self.congestion_control.is_empty() {
                    params.push(("congestion_control".to_owned(), self.congestion_control.clone()));
                }
                if !self.udp_relay_mode.is_empty() {
                    params.push(("udp_relay_mode".to_owned(), self.udp_relay_mode.clone()));
                }
                Some(format!(
                    "tuic://{}:{}@{}?{}#{}",
                    encode(&self.uuid),
                    encode(&self.password),
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "wireguard" | "wg" => {
                let mut params = vec![
                    ("publickey".to_owned(), self.peer_public_key.clone()),
                    ("address".to_owned(), self.address.clone()),
                ];
                if !self.pre_shared_key.is_empty() {
                    params.push(("presharedkey".to_owned(), self.pre_shared_key.clone()));
                }
                params.retain(|(_, value)| !value.is_empty());
                Some(format!(
                    "wireguard://{}@{}?{}#{}",
                    encode(&self.private_key),
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "anytls" => {
                let params = self.tls_params();
                Some(format!(
                    "anytls://{}@{}?{}#{}",
                    encode(&self.password),
                    self.authority()?,
                    query(&params),
                    name
                ))
            }
            "socks" | "http" => {
                let credentials = match (self.uuid.is_empty(), self.password.is_empty()) {
                    (false, false) => format!("{}:{}@", encode(&self.uuid), encode(&self.password)),
                    (false, true) => format!("{}@", encode(&self.uuid)),
                    _ => String::new(),
                };
                Some(format!(
                    "{}://{credentials}{}#{}",
                    self.kind,
                    self.authority()?,
                    name
                ))
            }
            _ => None,
        }
    }

    fn vmess_link(&self, name: &str) -> Option<String> {
        let mut object = Map::new();
        object.insert("v".into(), "2".into());
        object.insert("ps".into(), name.into());
        object.insert("add".into(), self.server.clone().into());
        object.insert("port".into(), self.port.to_string().into());
        object.insert("id".into(), self.uuid.clone().into());
        object.insert("aid".into(), self.alter_id.to_string().into());
        object.insert("scy".into(), "auto".into());
        object.insert("net".into(), self.network_name().into());
        object.insert("type".into(), "none".into());
        object.insert("host".into(), self.host.clone().into());
        object.insert(
            "path".into(),
            if self.network == "grpc" {
                self.service_name.clone()
            } else {
                self.path.clone()
            }
            .into(),
        );
        object.insert(
            "tls".into(),
            if self.security == "tls" || self.security == "reality" {
                self.security.clone()
            } else {
                String::new()
            }
            .into(),
        );
        object.insert("sni".into(), self.sni.clone().into());
        object.insert("alpn".into(), self.alpn.join(",").into());
        object.insert("fp".into(), self.fingerprint.clone().into());
        let payload = serde_json::to_vec(&Value::Object(object)).ok()?;
        Some(format!(
            "vmess://{}",
            general_purpose::STANDARD.encode(payload)
        ))
    }

    fn with_stream(&self, params: &mut Vec<(String, String)>) {
        if !self.network.is_empty() {
            params.push(("type".to_owned(), self.network_name()));
        }
        params.extend(self.tls_params());
        if !self.path.is_empty() {
            params.push(("path".to_owned(), self.path.clone()));
        }
        if !self.host.is_empty() {
            params.push(("host".to_owned(), self.host.clone()));
        }
        if !self.service_name.is_empty() {
            params.push(("serviceName".to_owned(), self.service_name.clone()));
        }
        if !self.mode.is_empty() {
            params.push(("mode".to_owned(), self.mode.clone()));
        }
    }

    fn tls_params(&self) -> Vec<(String, String)> {
        let mut params = Vec::new();
        if !self.security.is_empty() {
            params.push(("security".to_owned(), self.security.clone()));
        }
        if !self.sni.is_empty() {
            params.push(("sni".to_owned(), self.sni.clone()));
        }
        if !self.alpn.is_empty() {
            params.push(("alpn".to_owned(), self.alpn.join(",")));
        }
        if !self.fingerprint.is_empty() {
            params.push(("fp".to_owned(), self.fingerprint.clone()));
        }
        if !self.public_key.is_empty() {
            params.push(("pbk".to_owned(), self.public_key.clone()));
        }
        if !self.short_id.is_empty() {
            params.push(("sid".to_owned(), self.short_id.clone()));
        }
        if self.insecure {
            params.push(("allowInsecure".to_owned(), "1".to_owned()));
        }
        params
    }

    fn network_name(&self) -> String {
        match self.network.as_str() {
            "" | "raw" => "tcp".to_owned(),
            "h2" => "http".to_owned(),
            network => network.to_owned(),
        }
    }

    fn authority(&self) -> Option<String> {
        if self.server.is_empty() || self.port == 0 {
            return None;
        }
        let host = if self.server.contains(':') && !self.server.starts_with('[') {
            format!("[{}]", self.server)
        } else {
            self.server.clone()
        };
        Some(format!("{host}:{}", self.port))
    }
}

fn read_tls(outbound: &Value, endpoint: &mut Endpoint) {
    let tls = &outbound["tls"];
    let stream = &outbound["streamSettings"];
    let stream_security = stream["security"].as_str().unwrap_or_default();
    let enabled = tls["enabled"].as_bool().unwrap_or(false)
        || matches!(stream_security, "tls" | "reality");
    if enabled {
        let reality = stream_security == "reality"
            || tls["reality"]["enabled"].as_bool().unwrap_or(false);
        endpoint.security = if reality { "reality" } else { "tls" }.to_owned();
        endpoint.sni = first_string(&[
            &tls["server_name"],
            &stream["tlsSettings"]["serverName"],
            &stream["realitySettings"]["serverName"],
        ]);
        endpoint.insecure = truthy(&tls["insecure"])
            || truthy(&stream["tlsSettings"]["allowInsecure"]);
        endpoint.alpn = first_strings(&[
            &tls["alpn"],
            &stream["tlsSettings"]["alpn"],
            &stream["realitySettings"]["alpn"],
        ]);
        endpoint.fingerprint = first_string(&[
            &tls["utls"]["fingerprint"],
            &stream["tlsSettings"]["fingerprint"],
            &stream["realitySettings"]["fingerprint"],
        ]);
        endpoint.public_key = first_string(&[
            &tls["reality"]["public_key"],
            &stream["realitySettings"]["publicKey"],
        ]);
        endpoint.short_id = first_string(&[
            &tls["reality"]["short_id"],
            &stream["realitySettings"]["shortId"],
        ]);
    }
    if matches!(
        endpoint.kind.as_str(),
        "trojan" | "hysteria" | "hy" | "hysteria2" | "hy2" | "tuic" | "anytls"
    ) && endpoint.security.is_empty()
    {
        endpoint.security = "tls".to_owned();
    }
}

fn read_transport(outbound: &Value, endpoint: &mut Endpoint) {
    let transport = &outbound["transport"];
    if transport.is_object() {
        endpoint.network = transport["type"]
            .as_str()
            .unwrap_or("tcp")
            .to_ascii_lowercase();
        endpoint.path = first_string(&[&transport["path"]]);
        endpoint.host = first_string(&[&transport["host"]]);
        if endpoint.host.is_empty() {
            endpoint.host = header_host(&transport["headers"]);
        }
        endpoint.service_name = first_string(&[&transport["service_name"]]);
        endpoint.mode = first_string(&[&transport["mode"]]);
        return;
    }

    let stream = &outbound["streamSettings"];
    endpoint.network = stream["network"]
        .as_str()
        .or_else(|| stream["method"].as_str())
        .unwrap_or("tcp")
        .to_ascii_lowercase();
    match endpoint.network.as_str() {
        "ws" => {
            let settings = &stream["wsSettings"];
            endpoint.path = first_string(&[&settings["path"]]);
            endpoint.host = first_string(&[&settings["host"]]);
            if endpoint.host.is_empty() {
                endpoint.host = header_host(&settings["headers"]);
            }
        }
        "grpc" => {
            endpoint.service_name = first_string(&[&stream["grpcSettings"]["serviceName"]]);
        }
        "h2" | "http" | "httpupgrade" | "xhttp" | "splithttp" => {
            let settings = stream
                .get("httpSettings")
                .or_else(|| stream.get("httpupgradeSettings"))
                .or_else(|| stream.get("xhttpSettings"))
                .or_else(|| stream.get("splithttpSettings"))
                .unwrap_or(&Value::Null);
            endpoint.path = first_string(&[&settings["path"]]);
            endpoint.host = first_string(&[&settings["host"]]);
            if endpoint.host.is_empty() {
                endpoint.host = header_host(&settings["headers"]);
            }
            endpoint.mode = first_string(&[&settings["mode"]]);
            if endpoint.network == "splithttp" {
                endpoint.network = "xhttp".to_owned();
            }
            if endpoint.network == "httpupgrade" {
                endpoint.network = "httpupgrade".to_owned();
            }
        }
        "tcp" | "raw" => {
            let settings = stream
                .get("rawSettings")
                .or_else(|| stream.get("tcpSettings"))
                .unwrap_or(&Value::Null);
            let request = &settings["header"]["request"];
            if !request.is_null() {
                endpoint.path = first_string(&[&request["path"]]);
                endpoint.host = header_host(&request["headers"]);
            }
        }
        _ => {}
    }
}

fn truthy(value: &Value) -> bool {
    value.as_bool().unwrap_or_else(|| {
        matches!(
            value.as_str().map(str::to_ascii_lowercase).as_deref(),
            Some("1" | "true" | "yes")
        )
    })
}

fn header_host(headers: &Value) -> String {    headers
        .as_object()
        .and_then(|object| {
            object
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case("host"))
                .and_then(|(_, value)| match value {
                    Value::String(text) => Some(text.clone()),
                    Value::Array(items) => items.first().and_then(Value::as_str).map(str::to_owned),
                    _ => None,
                })
        })
        .unwrap_or_default()
}

fn first_string(values: &[&Value]) -> String {
    values
        .iter()
        .find_map(|value| match value {
            Value::String(text) if !text.is_empty() => Some(text.clone()),
            Value::Array(items) => items
                .first()
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
            _ => None,
        })
        .unwrap_or_default()
}

fn first_strings(values: &[&Value]) -> Vec<String> {
    values
        .iter()
        .find_map(|value| match value {
            Value::Array(items) => {
                let strings = items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                (!strings.is_empty()).then_some(strings)
            }
            Value::String(text) if !text.is_empty() => {
                Some(text.split(',').map(str::to_owned).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

fn joined_strings(value: &Value) -> String {
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(","),
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

fn first_port(values: &[&Value]) -> u16 {
    values
        .iter()
        .find_map(|value| {
            value
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .or_else(|| value.as_str().and_then(|port| port.parse().ok()))
        })
        .unwrap_or(0)
}

fn query(params: &[(String, String)]) -> String {
    params
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(config: &str) -> Profile {
        Profile {
            config_json: config.to_owned(),
            ..Profile::default()
        }
    }

    #[test]
    fn builds_vless_link_from_sing_box_config() {
        let link = profile_share_link(&profile(
            r#"{"outbounds":[{"type":"vless","server":"example.com","server_port":443,
                "uuid":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision",
                "tls":{"enabled":true,"server_name":"example.com",
                    "reality":{"enabled":true,"public_key":"pk","short_id":"ab"}},
                "transport":{"type":"ws","path":"/ws","headers":{"Host":"cdn.example"}}}]}"#,
        ))
        .unwrap();

        assert!(link.starts_with("vless://11111111-1111-1111-1111-111111111111@example.com:443?"));
        assert!(link.contains("security=reality"));
        assert!(link.contains("type=ws"));
        assert!(link.contains("pbk=pk"));
        assert!(link.ends_with("#"));
    }

    #[test]
    fn builds_shadowsocks_link() {
        let link = profile_share_link(&profile(
            r#"{"type":"shadowsocks","server":"1.2.3.4","server_port":8388,
                "method":"aes-256-gcm","password":"secret"}"#,
        ))
        .unwrap();

        assert!(link.starts_with("ss://"));
        assert!(link.contains("@1.2.3.4:8388"));
        let credentials = link
            .trim_start_matches("ss://")
            .split('@')
            .next()
            .unwrap();
        let decoded = general_purpose::STANDARD.decode(credentials).unwrap();
        assert_eq!(decoded, b"aes-256-gcm:secret");
    }

    #[test]
    fn builds_hysteria2_link_from_sing_box_config() {
        let link = profile_share_link(&profile(
            r#"{"type":"hysteria2","server":"hy.example","server_port":8443,
                "password":"secret","tls":{"enabled":true,"server_name":"hy.example"}}"#,
        ))
        .unwrap();

        assert!(link.starts_with("hysteria2://secret@hy.example:8443?"));
        assert!(link.contains("security=tls"));
        assert!(link.contains("sni=hy.example"));
    }

    #[test]
    fn builds_vmess_link_from_xray_config() {
        let link = profile_share_link(&profile(
            r#"{"protocol":"vmess","settings":{"vnext":[{"address":"vm.example","port":443,
                "users":[{"id":"11111111-1111-1111-1111-111111111111","alterId":0}]}]},
                "streamSettings":{"network":"ws","security":"tls",
                    "wsSettings":{"path":"/ws","headers":{"Host":"cdn.example"}}}}"#,
        ))
        .unwrap();
        let payload = general_purpose::STANDARD
            .decode(link.trim_start_matches("vmess://"))
            .unwrap();
        let value: Value = serde_json::from_slice(&payload).unwrap();

        assert_eq!(value["add"], "vm.example");
        assert_eq!(value["net"], "ws");
        assert_eq!(value["path"], "/ws");
        assert_eq!(value["host"], "cdn.example");
        assert_eq!(value["tls"], "tls");
    }

    #[test]
    fn renders_qr_code_as_svg_image() {
        let image = qr_image("vless://11111111-1111-1111-1111-111111111111@example.com:443").unwrap();
        let rendered = image
            .clone()
            .to_image_data(gpui::SvgRenderer::new(Arc::new(())))
            .unwrap();

        assert!(rendered.size(0).width.0 > 200);
    }

    #[test]
    fn keeps_original_uri_and_updates_name() {
        let profile = Profile {
            uri: "vless://uuid@example.com:443?security=tls#Old".into(),
            name: "New Name".into(),
            ..Profile::default()
        };

        assert_eq!(
            profile_share_link(&profile).unwrap(),
            "vless://uuid@example.com:443?security=tls#New%20Name"
        );
    }
}
