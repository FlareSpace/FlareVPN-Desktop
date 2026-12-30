use crate::parser::protocol::{
    convert_http, convert_hysteria, convert_shadowsocks, convert_socks, convert_trojan,
    convert_tuic, convert_vless, convert_vmess, convert_wireguard, has_tcp_fragment,
    stream_network, unsigned_value, validate_tls,
};
use serde_json::{json, Map, Value};

pub fn convert_outbounds(xray_outbounds: &[Value]) -> Result<Vec<Value>, String> {
    let mut outbounds = Vec::new();
    let mut extra_outbounds = Vec::new();

    for (index, source) in xray_outbounds.iter().enumerate() {
        let protocol = source["protocol"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase();
        let fallback = format!("outbound-{index}");
        let tag = source["tag"]
            .as_str()
            .filter(|tag| !tag.is_empty())
            .unwrap_or(&fallback);
        let tag = normalize_tag(tag);
        let mut outbound = Map::new();
        outbound.insert("tag".into(), json!(tag));

        let stream = &source["streamSettings"];
        let network = stream_network(stream);
        let security = stream["security"].as_str().unwrap_or("none");
        validate_options(source, &protocol, network, security)
            .map_err(|error| format!("Outbound {tag} ({protocol}): {error}"))?;

        match protocol.as_str() {
            "vless" => convert_vless(source, &mut outbound),
            "vmess" => convert_vmess(source, &mut outbound),
            "trojan" => convert_trojan(source, &mut outbound),
            "shadowsocks" => convert_shadowsocks(source, &mut outbound, &mut extra_outbounds),
            "hysteria" | "hy" | "hysteria2" | "hy2" => {
                let v2 = matches!(protocol.as_str(), "hysteria2" | "hy2")
                    || network == "hysteria"
                    || [
                        &source["settings"]["version"],
                        &stream["hysteriaSettings"]["version"],
                    ]
                    .iter()
                    .any(|value| unsigned_value(value) == Some(2));
                convert_hysteria(source, &mut outbound, v2)
                    .map_err(|error| format!("Outbound {tag} ({protocol}): {error}"))?;
            }
            "freedom" => {
                outbound.insert("type".into(), json!("direct"));
            }
            "blackhole" => {
                outbound.insert("type".into(), json!("block"));
            }
            "dns" => {
                outbound.insert("type".into(), json!("dns"));
            }
            "socks" => convert_socks(source, &mut outbound),
            "http" => convert_http(source, &mut outbound),
            "wireguard" | "wg" => convert_wireguard(source, &mut outbound)
                .map_err(|error| format!("Outbound {tag} ({protocol}): {error}"))?,
            "tuic" => convert_tuic(source, &mut outbound),
            _ => return Err(format!("Unsupported Xray outbound {tag}: {protocol}")),
        }

        if let Some(detour) = stream["sockopt"]["dialerProxy"]
            .as_str()
            .or_else(|| source["proxySettings"]["tag"].as_str())
            .filter(|tag| !tag.is_empty())
        {
            if outbound.contains_key("detour") {
                if let Some(plugin) = extra_outbounds.last_mut() {
                    plugin["detour"] = json!(normalize_tag(detour));
                }
            } else {
                outbound.insert("detour".into(), json!(normalize_tag(detour)));
            }
        }
        outbounds.push(Value::Object(outbound));
    }

    outbounds.extend(extra_outbounds);
    let mut tags = std::collections::HashSet::new();
    for outbound in &mut outbounds {
        let tag = outbound["tag"].as_str().unwrap_or_default().to_owned();
        if !tags.insert(tag.clone()) {
            return Err(format!("Duplicate outbound tag: {tag}"));
        }
        normalize_server(outbound).map_err(|error| format!("Outbound {tag}: {error}"))?;
    }
    for outbound in &outbounds {
        let mut chain = std::collections::HashSet::new();
        let mut hop = outbound;
        while let Some(detour) = hop["detour"].as_str() {
            if !chain.insert(detour) {
                return Err(format!("Outbound detour cycle at {detour}"));
            }
            hop = outbounds
                .iter()
                .find(|candidate| candidate["tag"] == detour)
                .filter(|candidate| !matches!(candidate["type"].as_str(), Some("dns" | "block")))
                .ok_or_else(|| format!("Invalid outbound detour: {detour}"))?;
        }
    }
    Ok(outbounds)
}

fn validate_options(
    source: &Value,
    protocol: &str,
    network: &str,
    security: &str,
) -> Result<(), String> {
    let settings = &source["settings"];
    if protocol == "vless" {
        let server = settings["vnext"].get(0).unwrap_or(settings);
        let user = server["users"].get(0).unwrap_or(server);
        if user["encryption"]
            .as_str()
            .is_some_and(|value| !matches!(value, "" | "none"))
        {
            return Err("VLESS Encryption is unavailable in this sing-box build".into());
        }
        if user["flow"].as_str().is_some_and(|flow| {
            !matches!(
                flow,
                "" | "null" | "xtls-rprx-vision" | "xtls-rprx-vision-udp443"
            )
        }) {
            return Err("Unsupported VLESS flow".into());
        }
        if user["reverse"]
            .as_object()
            .is_some_and(|options| !options.is_empty())
        {
            return Err("Unsupported VLESS reverse proxy".into());
        }
    }
    if !matches!(security, "" | "none" | "tls" | "reality") {
        return Err(format!("Unsupported stream security: {security}"));
    }
    let raw = matches!(network, "" | "tcp" | "raw");
    let supported = match protocol {
        "vless" | "vmess" | "trojan" => {
            raw || matches!(
                network,
                "ws" | "grpc"
                    | "h2"
                    | "http"
                    | "httpupgrade"
                    | "httpUpgrade"
                    | "quic"
                    | "xhttp"
                    | "splithttp"
            )
        }
        "shadowsocks" => {
            (raw && matches!(security, "" | "none")) || (network == "ws" && security != "reality")
        }
        "hysteria" | "hy" | "hysteria2" | "hy2" => {
            (raw || network == "hysteria") && security != "reality"
        }
        "http" => raw,
        "tuic" => raw && security != "reality",
        _ => raw && matches!(security, "" | "none"),
    };
    if !supported {
        return Err(format!(
            "Unsupported stream transport or security: {network}/{security}"
        ));
    }
    let stream = &source["streamSettings"];
    if matches!(network, "xhttp" | "splithttp") {
        if !matches!(security, "tls" | "reality") {
            return Err("XHTTP requires TLS or REALITY in this sing-box build".into());
        }
        let settings = stream
            .get("xhttpSettings")
            .or_else(|| stream.get("splithttpSettings"))
            .or_else(|| stream.get("xhttp_settings"))
            .unwrap_or(&Value::Null);
        if let Some(download) = settings["extra"]
            .get("downloadSettings")
            .or_else(|| settings.get("downloadSettings"))
        {
            if !matches!(download["security"].as_str(), Some("tls" | "reality")) {
                return Err(
                    "XHTTP downloadSettings requires TLS or REALITY in this sing-box build".into(),
                );
            }
            if download["security"] == "tls" {
                validate_tls(&download["tlsSettings"])?;
            }
        }
    }
    if security == "tls" || matches!(protocol, "hysteria" | "hy" | "hysteria2" | "hy2") {
        validate_tls(&stream["tlsSettings"])?;
    }
    let mask = &stream["finalmask"];
    let has_tcp_masks = mask["tcp"]
        .as_array()
        .is_some_and(|masks| !masks.is_empty());
    let supported_tcp_fragment = matches!(security, "tls" | "reality")
        && !matches!(protocol, "hysteria" | "hy" | "hysteria2" | "hy2" | "tuic")
        && network != "quic"
        && has_tcp_fragment(stream);
    if (has_tcp_masks && !supported_tcp_fragment)
        || (!matches!(protocol, "hysteria" | "hy" | "hysteria2" | "hy2")
            && (mask["udp"]
                .as_array()
                .is_some_and(|masks| !masks.is_empty())
                || mask["quicParams"]
                    .as_object()
                    .is_some_and(|options| !options.is_empty())))
    {
        return Err("Unsupported Xray finalmask options".into());
    }
    if network == "quic"
        && (stream["quicSettings"]["key"]
            .as_str()
            .is_some_and(|key| !key.is_empty())
            || stream["quicSettings"]["security"]
                .as_str()
                .is_some_and(|value| !matches!(value, "" | "none"))
            || stream["quicSettings"]["header"]["type"]
                .as_str()
                .is_some_and(|value| !matches!(value, "" | "none")))
    {
        return Err("Unsupported legacy QUIC encryption or header".into());
    }
    if network == "grpc" && stream["grpcSettings"]["multiMode"] == true {
        return Err("Unsupported gRPC multiMode".into());
    }
    if security == "reality" {
        let reality = &stream["realitySettings"];
        if reality["mldsa65Verify"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
        {
            return Err("Unsupported REALITY ML-DSA verification".into());
        }
        if !["publicKey", "password"]
            .iter()
            .any(|key| reality[key].as_str().is_some_and(|value| !value.is_empty()))
        {
            return Err("Missing REALITY public key".into());
        }
    }
    Ok(())
}

fn normalize_server(outbound: &mut Value) -> Result<(), String> {
    match outbound["type"].as_str().unwrap_or_default() {
        "direct" | "block" | "dns" => return Ok(()),
        "wireguard" => {
            outbound["domain_resolver"] = json!("dns-direct");
            return Ok(());
        }
        _ => {}
    }
    let server = outbound["server"]
        .as_str()
        .filter(|host| !host.trim().is_empty())
        .ok_or("Missing server address")?
        .trim()
        .trim_matches(['[', ']'])
        .to_owned();
    outbound["server"] = json!(server);
    if server.parse::<std::net::IpAddr>().is_err() {
        outbound["domain_resolver"] = json!("dns-direct");
    }
    if outbound["server_ports"].is_null() {
        let port = unsigned_value(&outbound["server_port"])
            .filter(|port| (1..=65535).contains(port))
            .ok_or("Invalid or missing server port")?;
        outbound["server_port"] = json!(port);
    }
    let required = match outbound["type"].as_str() {
        Some("vless" | "vmess" | "tuic") => "uuid",
        Some("trojan") => "password",
        Some("shadowsocks") => "method",
        _ => return Ok(()),
    };
    if outbound[required].as_str().is_none_or(str::is_empty) {
        return Err(format!("Missing {required}"));
    }
    Ok(())
}

pub fn normalize_tag(tag: &str) -> &str {
    ["direct", "block", "dns"]
        .into_iter()
        .find(|reserved| reserved.eq_ignore_ascii_case(tag))
        .unwrap_or(tag)
}

pub fn ensure_outbound(obs: &mut Vec<Value>, tag: &str) {
    if !obs.iter().any(|ob| ob["tag"] == tag) {
        obs.push(json!({"type": "direct", "tag": tag}));
    }
}

pub fn find_primary_proxy_tag(outbounds: &[Value]) -> String {
    let general_tags = [
        "proxy", "auto", "default", "main", "select", "selector", "urltest",
    ];

    for ob in outbounds {
        let type_str = ob.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if type_str == "urltest" || type_str == "selector" {
            if let Some(tag) = ob.get("tag").and_then(|t| t.as_str()) {
                if !tag.is_empty() && general_tags.iter().any(|g| g.eq_ignore_ascii_case(tag)) {
                    return tag.to_string();
                }
            }
        }
    }

    for ob in outbounds {
        if let Some(tag) = ob.get("tag").and_then(|t| t.as_str()) {
            if tag.eq_ignore_ascii_case("proxy")
                && !matches!(ob["type"].as_str(), Some("direct" | "block" | "dns"))
            {
                return tag.to_string();
            }
        }
    }

    for ob in outbounds {
        let type_str = ob.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if type_str == "urltest" || type_str == "selector" {
            if let Some(tag) = ob.get("tag").and_then(|t| t.as_str()) {
                if !tag.is_empty() {
                    return tag.to_string();
                }
            }
        }
    }

    for ob in outbounds {
        let type_str = ob.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let tag = ob.get("tag").and_then(|t| t.as_str()).unwrap_or("");
        if !tag.is_empty()
            && type_str != "direct"
            && type_str != "block"
            && type_str != "dns"
            && type_str != "dns-out"
        {
            return tag.to_string();
        }
    }

    "proxy".to_string()
}
