use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use serde_json::{json, Map, Value};

pub fn convert_vless(xray_ob: &Value, sb_ob: &mut Map<String, Value>) {
    sb_ob.insert("type".to_string(), json!("vless"));

    let settings = &xray_ob["settings"];
    let server = settings["vnext"].get(0).unwrap_or(settings);
    let user = server["users"].get(0).unwrap_or(server);

    if let Some(addr) = server.get("address") {
        sb_ob.insert("server".to_string(), addr.clone());
    }
    if let Some(port) = server.get("port") {
        sb_ob.insert("server_port".to_string(), port.clone());
    }
    if let Some(id) = user.get("id") {
        sb_ob.insert("uuid".to_string(), id.clone());
    }

    let mut flow = user
        .get("flow")
        .and_then(|f| f.as_str())
        .unwrap_or("")
        .to_string();
    if flow == "null" {
        flow = "".to_string();
    }

    let mut pe = xray_ob
        .get("packet_encoding")
        .and_then(|pe| pe.as_str())
        .unwrap_or("xudp")
        .to_string();

    if flow == "xtls-rprx-vision-udp443" {
        flow = "xtls-rprx-vision".to_string();
        pe = "xudp".to_string();
    }

    if !pe.is_empty() && pe != "xudp" && pe != "packetaddr" {
        pe = "xudp".to_string();
    }

    sb_ob.insert("flow".to_string(), json!(flow));
    sb_ob.insert("packet_encoding".to_string(), json!(pe));

    if let Some(stream_settings) = xray_ob.get("streamSettings") {
        convert_stream_settings(stream_settings, sb_ob);
    }
}

pub fn convert_vmess(xray_ob: &Value, sb_ob: &mut Map<String, Value>) {
    sb_ob.insert("type".to_string(), json!("vmess"));

    let settings = &xray_ob["settings"];
    let server = settings["vnext"].get(0).unwrap_or(settings);
    let user = server["users"].get(0).unwrap_or(server);

    if let Some(addr) = server.get("address") {
        sb_ob.insert("server".to_string(), addr.clone());
    }
    if let Some(port) = server.get("port") {
        sb_ob.insert("server_port".to_string(), port.clone());
    }
    if let Some(id) = user.get("id") {
        sb_ob.insert("uuid".to_string(), id.clone());
    }

    if let Some(alter_id) = user.get("alterId").and_then(unsigned_value) {
        sb_ob.insert("alter_id".into(), json!(alter_id));
    }
    let security = user
        .get("security")
        .and_then(|s| s.as_str())
        .unwrap_or("auto");
    sb_ob.insert("security".to_string(), json!(security));
    sb_ob.insert("packet_encoding".to_string(), json!("xudp"));

    if let Some(stream_settings) = xray_ob.get("streamSettings") {
        convert_stream_settings(stream_settings, sb_ob);
    }
}

pub fn convert_trojan(xray_ob: &Value, sb_ob: &mut Map<String, Value>) {
    sb_ob.insert("type".to_string(), json!("trojan"));

    let settings = &xray_ob["settings"];
    let server = settings["servers"].get(0).unwrap_or(settings);

    if let Some(addr) = server.get("address") {
        sb_ob.insert("server".to_string(), addr.clone());
    }
    if let Some(port) = server.get("port") {
        sb_ob.insert("server_port".to_string(), port.clone());
    }
    if let Some(pass) = server.get("password") {
        sb_ob.insert("password".to_string(), pass.clone());
    }

    if let Some(stream_settings) = xray_ob.get("streamSettings") {
        convert_stream_settings(stream_settings, sb_ob);
    }
}

pub fn convert_shadowsocks(
    xray_ob: &Value,
    sb_ob: &mut Map<String, Value>,
    extra_outbounds: &mut Vec<Value>,
) {
    sb_ob.insert("type".to_string(), json!("shadowsocks"));

    let settings = &xray_ob["settings"];
    let server = settings["servers"].get(0).unwrap_or(settings);

    if let Some(addr) = server.get("address") {
        sb_ob.insert("server".to_string(), addr.clone());
    }
    if let Some(port) = server.get("port") {
        sb_ob.insert("server_port".to_string(), port.clone());
    }
    if let Some(method) = server.get("method") {
        sb_ob.insert("method".to_string(), method.clone());
    }
    if let Some(pass) = server.get("password") {
        sb_ob.insert("password".to_string(), pass.clone());
    }

    if let Some(plugin) = xray_ob.get("plugin").and_then(|p| p.as_str()) {
        if plugin == "shadowtls" {
            let raw_opts = xray_ob
                .get("plugin_opts")
                .and_then(|o| o.as_str())
                .unwrap_or("");
            let mut opts_map = std::collections::HashMap::new();
            for opt in raw_opts.split(';') {
                let parts: Vec<&str> = opt.splitn(2, '=').collect();
                if parts.len() == 2 {
                    opts_map.insert(parts[0].trim().to_lowercase(), parts[1].trim().to_string());
                } else {
                    opts_map.insert(opt.trim().to_lowercase(), "true".to_string());
                }
            }

            let tag = sb_ob
                .get("tag")
                .and_then(|t| t.as_str())
                .unwrap_or("proxy")
                .to_string();
            let tls_tag = format!("{}-tls", tag);

            let mut shadow_tls_ob = Map::new();
            shadow_tls_ob.insert("type".to_string(), json!("shadowtls"));
            shadow_tls_ob.insert("tag".to_string(), json!(tls_tag));
            if let Some(addr) = server.get("address") {
                shadow_tls_ob.insert("server".to_string(), addr.clone());
            }
            if let Some(port) = server.get("port") {
                shadow_tls_ob.insert("server_port".to_string(), port.clone());
            }

            let version = opts_map
                .get("version")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(3);
            shadow_tls_ob.insert("version".to_string(), json!(version));

            if let Some(password) = opts_map.get("password") {
                if !password.is_empty() {
                    shadow_tls_ob.insert("password".to_string(), json!(password));
                }
            }

            let addr_str = server
                .get("address")
                .and_then(|a| a.as_str())
                .unwrap_or("")
                .to_string();
            let sni_val = opts_map
                .get("host")
                .or(opts_map.get("sni"))
                .unwrap_or(&addr_str)
                .to_string();

            shadow_tls_ob.insert(
                "tls".to_string(),
                json!({
                    "enabled": true,
                    "server_name": sanitize_sni(&sni_val)
                }),
            );

            extra_outbounds.push(Value::Object(shadow_tls_ob));
            sb_ob.insert("detour".to_string(), json!(tls_tag));
            return;
        } else {
            sb_ob.insert("plugin".to_string(), json!(plugin));
            let raw_opts = xray_ob
                .get("plugin_opts")
                .and_then(|o| o.as_str())
                .unwrap_or("");
            let sanitized_opts = if raw_opts.contains("sni=") {
                raw_opts
                    .split(';')
                    .map(|opt| {
                        if opt.starts_with("sni=") {
                            let val = &opt[4..];
                            format!("sni={}", sanitize_sni(val))
                        } else {
                            opt.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(";")
            } else {
                raw_opts.to_string()
            };
            sb_ob.insert("plugin_opts".to_string(), json!(sanitized_opts));
            return;
        }
    }

    if let Some(stream) = xray_ob.get("streamSettings") {
        let network = stream_network(stream);
        let security = stream
            .get("security")
            .and_then(|s| s.as_str())
            .unwrap_or("none");

        if network == "ws" || security == "tls" {
            sb_ob.insert("plugin".to_string(), json!("v2ray-plugin"));
            let mut opts = Vec::new();
            opts.push("mode=websocket".to_string());

            let ws_settings = stream.get("wsSettings");
            let path = ws_settings
                .and_then(|w| w.get("path"))
                .and_then(|p| p.as_str())
                .unwrap_or("/");
            opts.push(format!("path={}", path));

            let tls_settings = if security == "tls" {
                stream.get("tlsSettings")
            } else {
                None
            };
            if let Some(ts) = tls_settings {
                opts.push("tls".to_string());
                let server_name = ts.get("serverName").and_then(|s| s.as_str()).unwrap_or("");
                if !server_name.is_empty() {
                    opts.push(format!("sni={}", sanitize_sni(server_name)));
                }
                let host = ws_settings
                    .and_then(|w| w.get("headers"))
                    .and_then(|h| h.get("Host"))
                    .and_then(|h| h.as_str())
                    .unwrap_or("");
                if !host.is_empty() {
                    opts.push(format!("host={}", host));
                }

                let allow_insecure = ts
                    .get("allowInsecure")
                    .and_then(|a| a.as_bool())
                    .or(ts.get("insecure").and_then(|a| a.as_bool()))
                    .or(ts.get("skipCertVerify").and_then(|a| a.as_bool()))
                    .unwrap_or(false);

                if allow_insecure {
                    opts.push("skipCertVerify".to_string());
                    opts.push("skip-cert-verify".to_string());
                }
            } else {
                let host = ws_settings
                    .and_then(|w| w.get("headers"))
                    .and_then(|h| h.get("Host"))
                    .and_then(|h| h.as_str())
                    .unwrap_or("");
                if !host.is_empty() {
                    opts.push(format!("host={}", host));
                }
            }
            sb_ob.insert("plugin_opts".to_string(), json!(opts.join(";")));
        }
    }
}

pub fn convert_socks(xray_ob: &Value, sb_ob: &mut Map<String, Value>) {
    sb_ob.insert("type".to_string(), json!("socks"));

    let settings = &xray_ob["settings"];
    let server = settings["servers"].get(0).unwrap_or(settings);

    if let Some(addr) = server.get("address") {
        sb_ob.insert("server".to_string(), addr.clone());
    }
    if let Some(port) = server.get("port") {
        sb_ob.insert("server_port".to_string(), port.clone());
    }

    let credentials = server["users"]
        .get(0)
        .or_else(|| server["user"].get(0))
        .unwrap_or(server);
    copy_fields(
        credentials,
        sb_ob,
        &[("user", "username"), ("pass", "password")],
    );
}

pub fn convert_http(xray_ob: &Value, sb_ob: &mut Map<String, Value>) {
    sb_ob.insert("type".into(), json!("http"));

    let settings = &xray_ob["settings"];
    let server = settings["servers"].get(0).unwrap_or(settings);
    let credentials = server["users"]
        .get(0)
        .or_else(|| server["user"].get(0))
        .unwrap_or(server);
    copy_fields(
        server,
        sb_ob,
        &[
            ("address", "server"),
            ("port", "server_port"),
            ("headers", "headers"),
        ],
    );
    copy_fields(
        credentials,
        sb_ob,
        &[("user", "username"), ("pass", "password")],
    );
    if let Some(stream) = xray_ob.get("streamSettings") {
        convert_stream_settings(stream, sb_ob);
    }
}

pub fn unsigned_value(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub fn stream_network(stream: &Value) -> &str {
    match stream["method"]
        .as_str()
        .or_else(|| stream["network"].as_str())
        .unwrap_or("raw")
    {
        "websocket" => "ws",
        network => network,
    }
}

pub fn convert_hysteria(
    xray_ob: &Value,
    sb_ob: &mut Map<String, Value>,
    version_two: bool,
) -> Result<(), String> {
    let protocol = if version_two { "hysteria2" } else { "hysteria" };
    sb_ob.insert("type".into(), json!(protocol));

    let settings = &xray_ob["settings"];
    let server = &settings["servers"][0];
    let stream = &xray_ob["streamSettings"];
    let transport = &stream["hysteriaSettings"];
    let mask = &stream["finalmask"];
    let quic = &mask["quicParams"];
    let udp_hop = &quic["udpHop"];
    let sources = [server, settings, transport, xray_ob];
    let get = |names: &[&str]| {
        sources.iter().find_map(|source| {
            names.iter().find_map(|name| {
                source
                    .get(name)
                    .filter(|value| !value.is_null() && value.as_str() != Some(""))
            })
        })
    };
    if let Some(host) = get(&["address", "server"]) {
        sb_ob.insert("server".into(), host.clone());
    }
    if let Some(port) = get(&["port", "server_port"]) {
        sb_ob.insert("server_port".into(), port.clone());
    }
    let auth_field = if version_two { "password" } else { "auth_str" };
    if let Some(auth) = get(&["password", "auth_str", "auth"]) {
        sb_ob.insert(auth_field.into(), auth.clone());
    }
    for (field, alias) in [("up_mbps", "up"), ("down_mbps", "down")] {
        if let Some(mbps) = get(&[field, alias])
            .and_then(unsigned_value)
            .filter(|value| *value > 0)
        {
            sb_ob.insert(field.into(), json!(mbps));
        } else if !version_two {
            sb_ob.insert(field.into(), json!(100));
        }
    }

    if version_two {
        if let Some(ports) = get(&["server_ports", "mport"]).or_else(|| udp_hop.get("ports")) {
            let ports = if let Some(list) = ports.as_array() {
                list.iter()
                    .map(|value| value.as_str().ok_or("Invalid Hysteria 2 port range"))
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                ports
                    .as_str()
                    .ok_or("Invalid Hysteria 2 port range")?
                    .split(',')
                    .collect()
            };
            let ranges = ports
                .into_iter()
                .map(|range| {
                    let (start, end) = range.split_once(['-', ':']).unwrap_or((range, range));
                    let start = start
                        .trim()
                        .parse::<u16>()
                        .map_err(|_| "Invalid Hysteria 2 port range")?;
                    let end = end
                        .trim()
                        .parse::<u16>()
                        .map_err(|_| "Invalid Hysteria 2 port range")?;
                    if start == 0 || start > end {
                        return Err("Invalid Hysteria 2 port range");
                    }
                    Ok(format!("{start}:{end}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if !ranges.is_empty() {
                sb_ob.remove("server_port");
                sb_ob.insert("server_ports".into(), json!(ranges));
            }
        }
        for field in ["hop_interval", "hop_interval_max"] {
            if let Some(value) = get(&[field]) {
                sb_ob.insert(field.into(), seconds_duration(value));
            }
        }
        if let Some(interval) = udp_hop.get("interval") {
            if let Some((min, max)) = interval.as_str().and_then(|value| value.split_once('-')) {
                sb_ob
                    .entry("hop_interval")
                    .or_insert_with(|| seconds_duration(&json!(min)));
                sb_ob
                    .entry("hop_interval_max")
                    .or_insert_with(|| seconds_duration(&json!(max)));
            } else {
                sb_ob
                    .entry("hop_interval")
                    .or_insert_with(|| seconds_duration(interval));
            }
        }
        let masks = mask["udp"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        match (get(&["obfs"]), masks) {
            (Some(obfs), []) => {
                sb_ob.insert("obfs".into(), obfs.clone());
            }
            (None, [mask]) if mask["type"] == "salamander" => {
                let settings = &mask["settings"];
                let mut obfs = json!({"type": "salamander", "password": settings["password"]});
                if let Some(size) = settings
                    .get("packetSize")
                    .filter(|value| value.as_str() != Some(""))
                {
                    let (min, max) = if let Some((min, max)) =
                        size.as_str().and_then(|value| value.split_once('-'))
                    {
                        (min.parse().ok(), max.parse().ok())
                    } else if size.is_object() {
                        (unsigned_value(&size["from"]), unsigned_value(&size["to"]))
                    } else {
                        (unsigned_value(size), unsigned_value(size))
                    };
                    let (min, max) = min
                        .zip(max)
                        .filter(|(min, max)| *min > 0 && min <= max)
                        .ok_or("Invalid Gecko packetSize")?;
                    obfs["type"] = json!("gecko");
                    obfs["min_packet_size"] = json!(min);
                    obfs["max_packet_size"] = json!(max);
                }
                sb_ob.insert("obfs".into(), obfs);
            }
            (None, []) => {}
            _ => return Err("Unsupported Hysteria 2 finalmask UDP layers".into()),
        }
        copy_fields(
            quic,
            sb_ob,
            &[
                ("bbrProfile", "bbr_profile"),
                ("debug", "brutal_debug"),
                ("disablePathMTUDiscovery", "disable_path_mtu_discovery"),
                ("maxIncomingStreams", "max_concurrent_streams"),
            ],
        );
        for (source, target) in [
            ("maxIdleTimeout", "idle_timeout"),
            ("keepAlivePeriod", "keep_alive_period"),
        ] {
            if let Some(value) = quic.get(source) {
                sb_ob.insert(target.into(), seconds_duration(value));
            }
        }
        for (source, target) in [
            ("maxStreamReceiveWindow", "stream_receive_window"),
            ("maxConnectionReceiveWindow", "connection_receive_window"),
        ] {
            if let Some(bytes) = quic
                .get(source)
                .and_then(unsigned_value)
                .filter(|value| *value > 0)
            {
                sb_ob.insert(target.into(), json!(format!("{bytes} B")));
            }
        }
        for (source, target) in [("brutalUp", "up_mbps"), ("brutalDown", "down_mbps")] {
            if let Some(value) = quic.get(source).filter(|_| !sb_ob.contains_key(target)) {
                if let Some(mbps) = bandwidth_mbps(value)? {
                    sb_ob.insert(target.into(), json!(mbps));
                }
            }
        }
    } else if let Some(obfs) = get(&["obfs"]) {
        sb_ob.insert("obfs".into(), obfs.clone());
    }

    let mut tls = convert_tls(&stream["tlsSettings"], false, false);
    if let Some(sni) = get(&["server_name"]).and_then(Value::as_str) {
        tls.entry("server_name").or_insert(json!(sanitize_sni(sni)));
    }
    if let Some(alpn) = get(&["alpn"]).and_then(Value::as_str) {
        tls.entry("alpn")
            .or_insert(json!(alpn.split(',').map(str::trim).collect::<Vec<_>>()));
    }
    sb_ob.insert("tls".into(), Value::Object(tls));
    Ok(())
}

fn bandwidth_mbps(value: &Value) -> Result<Option<u64>, String> {
    let text = value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string());
    let text = text.trim().to_ascii_lowercase();
    let unit_start = text
        .find(|character: char| !character.is_ascii_digit() && character != '.')
        .unwrap_or(text.len());
    let amount = text[..unit_start]
        .parse::<f64>()
        .map_err(|_| "Invalid Hysteria 2 bandwidth")?;
    let unit = text[unit_start..].trim();
    let factor = match unit.trim_end_matches("ps").trim_end_matches('b') {
        "" => 0.000001,
        "k" => 0.001,
        "m" => 1.0,
        "g" => 1000.0,
        "t" => 1000000.0,
        _ => return Err("Invalid Hysteria 2 bandwidth unit".into()),
    };
    let mbps = (amount * factor).ceil();
    if mbps > i32::MAX as f64 {
        return Err("Hysteria 2 bandwidth is out of range".into());
    }
    Ok((mbps > 0.0).then_some(mbps as u64))
}

fn seconds_duration(value: &Value) -> Value {
    unsigned_value(value)
        .map(|seconds| json!(format!("{seconds}s")))
        .unwrap_or_else(|| value.clone())
}

pub fn validate_tls(settings: &Value) -> Result<(), String> {
    for field in [
        "pinnedPeerCertSha256",
        "pinnedPeerCertificateChainSha256",
        "verifyPeerCertByName",
        "verifyPeerCertInNames",
        "certificates",
    ] {
        if settings.get(field).is_some_and(|value| {
            !value.is_null()
                && value.as_str() != Some("")
                && !value.as_array().is_some_and(Vec::is_empty)
        }) {
            return Err(format!("Unsupported Xray TLS certificate option: {field}"));
        }
    }
    if settings["disableSystemRoot"] == true {
        return Err("Unsupported Xray TLS certificate option: disableSystemRoot".into());
    }
    if let Some(ech) = settings["echConfigList"]
        .as_str()
        .filter(|value| !value.is_empty())
    {
        if !ech.starts_with("-----BEGIN ECH CONFIGS-----")
            && base64::engine::general_purpose::STANDARD
                .decode(ech)
                .is_err()
        {
            return Err("Xray ECH requires an inline ECH config list".into());
        }
    }
    Ok(())
}

fn convert_tls(s: &Value, reality: bool, allow_utls: bool) -> Map<String, Value> {
    let mut tls = Map::new();
    tls.insert("enabled".to_string(), json!(true));

    if let Some(sni) = s.get("serverName").and_then(|sn| sn.as_str()) {
        if !sni.is_empty() {
            tls.insert("server_name".to_string(), json!(sanitize_sni(sni)));
        }
    }

    let insecure = s
        .get("allowInsecure")
        .and_then(|a| a.as_bool())
        .or_else(|| s.get("insecure").and_then(|i| i.as_bool()))
        .or_else(|| s.get("skipCertVerify").and_then(|sv| sv.as_bool()))
        .unwrap_or(false);

    if insecure {
        tls.insert("insecure".to_string(), json!(true));
    }

    if let Some(pin) = s.get("pin").and_then(|p| p.as_str()) {
        if !pin.is_empty() {
            let clean_pin = pin
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>();
            let clean_pin = clean_pin.split("sha256/").last().unwrap_or(&clean_pin);
            let clean_pin = clean_pin.split("SHA256:").last().unwrap_or(clean_pin);

            let is_hex = clean_pin.len() == 64 && clean_pin.chars().all(|c| c.is_ascii_hexdigit());
            let final_pin = if is_hex {
                match hex::decode(clean_pin) {
                    Ok(bytes) => STANDARD_NO_PAD.encode(&bytes),
                    Err(_) => clean_pin.to_string(),
                }
            } else {
                clean_pin.to_string()
            };

            let mut final_pin_padded = final_pin.clone();
            if let Ok(b) = STANDARD_NO_PAD.decode(&final_pin) {
                final_pin_padded = base64::engine::general_purpose::STANDARD.encode(&b);
            }

            tls.insert(
                "certificate_public_key_sha256".to_string(),
                json!([final_pin_padded]),
            );
        }
    }

    let mut alpn_arr = Vec::new();
    if let Some(alpn_raw) = s.get("alpn") {
        if let Some(arr) = alpn_raw.as_array() {
            for v in arr {
                if let Some(val) = v.as_str() {
                    if !val.is_empty() {
                        alpn_arr.push(val.to_string());
                    }
                }
            }
        } else if let Some(s_str) = alpn_raw.as_str() {
            for part in s_str.split(',') {
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    alpn_arr.push(trimmed.to_string());
                }
            }
        }
    }
    if !alpn_arr.is_empty() {
        tls.insert("alpn".to_string(), json!(alpn_arr));
    }

    let fingerprint = s
        .get("fingerprint")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && !matches!(*value, "none" | "unsafe"));
    if allow_utls && (reality || fingerprint.is_some()) {
        let fp = fingerprint.unwrap_or("chrome");
        tls.insert(
            "utls".to_string(),
            json!({
                "enabled": true,
                "fingerprint": fp
            }),
        );
    }

    if reality {
        let mut reality_obj = Map::new();
        reality_obj.insert("enabled".to_string(), json!(true));
        if let Some(pk) = s
            .get("publicKey")
            .or_else(|| s.get("password"))
            .and_then(Value::as_str)
        {
            reality_obj.insert("public_key".to_string(), json!(pk));
        }
        let short_id = s.get("shortId").and_then(|sid| sid.as_str()).unwrap_or("");
        reality_obj.insert("short_id".to_string(), json!(short_id));
        tls.insert("reality".to_string(), json!(reality_obj));
    }
    if let Some(ech) = s["echConfigList"]
        .as_str()
        .filter(|value| !value.is_empty())
    {
        let config = if ech.starts_with("-----BEGIN ECH CONFIGS-----") {
            ech.to_owned()
        } else {
            format!("-----BEGIN ECH CONFIGS-----\n{ech}\n-----END ECH CONFIGS-----")
        };
        tls.insert("ech".into(), json!({"enabled": true, "config": config}));
    }
    for (source, target) in [
        ("minVersion", "min_version"),
        ("maxVersion", "max_version"),
        ("disableSNI", "disable_sni"),
    ] {
        if let Some(value) = s.get(source) {
            tls.insert(target.into(), value.clone());
        }
    }
    tls
}

pub fn has_tcp_fragment(stream: &Value) -> bool {
    stream["finalmask"]["tcp"].as_array().is_some_and(|masks| {
        !masks.is_empty()
            && masks.iter().all(|mask| {
                mask["type"]
                    .as_str()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("fragment"))
                    && match &mask["settings"]["packets"] {
                        Value::Null => true,
                        Value::String(packets) => {
                            packets.is_empty() || packets.eq_ignore_ascii_case("tlshello")
                        }
                        _ => false,
                    }
            })
    })
}

fn convert_stream_settings(stream: &Value, sb_ob: &mut Map<String, Value>) {
    let security = stream["security"].as_str().unwrap_or("none");
    let network = stream_network(stream);
    let allow_utls = sb_ob["type"] != "tuic" && network != "quic";
    match security {
        "tls" => sb_ob.insert(
            "tls".into(),
            json!(convert_tls(&stream["tlsSettings"], false, allow_utls)),
        ),
        "reality" => sb_ob.insert(
            "tls".into(),
            json!(convert_tls(&stream["realitySettings"], true, allow_utls)),
        ),
        _ => None,
    };
    if has_tcp_fragment(stream) {
        if let Some(tls) = sb_ob.get_mut("tls").and_then(Value::as_object_mut) {
            tls.insert("fragment".into(), json!(true));
        }
    }

    let mut transport = match network {
        "ws" => {
            let settings = &stream["wsSettings"];
            let mut transport =
                json!({"type": "ws", "path": settings["path"].as_str().unwrap_or("/")});
            copy_fields(
                settings,
                transport.as_object_mut().unwrap(),
                &[
                    ("headers", "headers"),
                    ("maxEarlyData", "max_early_data"),
                    ("earlyDataHeaderName", "early_data_header_name"),
                ],
            );
            if let Some(host) = settings["host"].as_str().filter(|value| !value.is_empty()) {
                if transport["headers"].is_null() {
                    transport["headers"] = json!({});
                }
                transport["headers"]["Host"] = json!(host);
            }
            if let Some(path) = transport["path"].as_str() {
                if let Some((path, size)) = path
                    .rsplit_once("?ed=")
                    .and_then(|(path, size)| Some((path, size.parse::<u32>().ok()?)))
                {
                    transport["path"] = json!(path);
                    transport["max_early_data"] = json!(size);
                    transport["early_data_header_name"] = json!("Sec-WebSocket-Protocol");
                }
            }
            transport
        }
        "quic" => json!({"type": "quic"}),
        "grpc" => {
            let settings = &stream["grpcSettings"];
            let mut transport = Map::new();
            transport.insert("type".into(), json!("grpc"));
            copy_fields(
                settings,
                &mut transport,
                &[
                    ("serviceName", "service_name"),
                    ("permitWithoutStream", "permit_without_stream"),
                ],
            );
            for (source, target) in [
                ("idle_timeout", "idle_timeout"),
                ("health_check_timeout", "ping_timeout"),
            ] {
                if let Some(value) = settings.get(source) {
                    transport.insert(target.into(), seconds_duration(value));
                }
            }
            Value::Object(transport)
        }
        "xhttp" | "splithttp" => {
            let settings = stream
                .get("xhttpSettings")
                .or_else(|| stream.get("splithttpSettings"))
                .or_else(|| stream.get("xhttp_settings"))
                .unwrap_or(&Value::Null);
            let mut transport = xhttp_options(settings);
            transport.insert("type".into(), json!("xhttp"));
            transport.insert(
                "mode".into(),
                json!(settings["mode"].as_str().unwrap_or("auto")),
            );
            if let Some(download) = settings["extra"]
                .get("downloadSettings")
                .or_else(|| settings.get("downloadSettings"))
            {
                let mut options = xhttp_options(&download["xhttpSettings"]);
                copy_fields(
                    download,
                    &mut options,
                    &[("address", "server"), ("port", "server_port")],
                );
                if download["security"] == "tls" || download["security"] == "reality" {
                    let reality = download["security"] == "reality";
                    let tls_settings = if reality {
                        "realitySettings"
                    } else {
                        "tlsSettings"
                    };
                    options.insert(
                        "tls".into(),
                        json!(convert_tls(&download[tls_settings], reality, true)),
                    );
                }
                transport.insert("download".into(), Value::Object(options));
            }
            Value::Object(transport)
        }
        "httpUpgrade" | "httpupgrade" => {
            let settings = stream
                .get("httpupgradeSettings")
                .unwrap_or(&stream["httpUpgradeSettings"]);
            let mut transport = Map::new();
            transport.insert("type".into(), json!("httpupgrade"));
            copy_fields(
                settings,
                &mut transport,
                &[("host", "host"), ("path", "path"), ("headers", "headers")],
            );
            Value::Object(transport)
        }
        "h2" | "http" | "tcp" | "raw" => {
            let mut settings = &stream["httpSettings"];
            if matches!(network, "tcp" | "raw") {
                let header = &stream.get("rawSettings").unwrap_or(&stream["tcpSettings"])["header"];
                if header["type"] != "http" {
                    return;
                }
                settings = &header["request"];
            }
            let mut transport = Map::new();
            transport.insert("type".into(), json!("http"));
            copy_fields(
                settings,
                &mut transport,
                &[
                    ("host", "host"),
                    ("method", "method"),
                    ("headers", "headers"),
                ],
            );
            if let Some(path) = settings["path"]
                .as_str()
                .or_else(|| settings["path"][0].as_str())
            {
                transport.insert("path".into(), json!(path));
            }
            Value::Object(transport)
        }
        _ => return,
    };
    if transport["type"] == "http" || transport["type"] == "httpupgrade" {
        if let Some(headers) = transport["headers"].as_object_mut() {
            if let Some(key) = headers
                .keys()
                .find(|key| key.eq_ignore_ascii_case("host"))
                .cloned()
            {
                let host = headers.remove(&key).unwrap();
                if transport["host"].is_null() {
                    transport["host"] = if transport["type"] == "httpupgrade" && host.is_array() {
                        host[0].clone()
                    } else {
                        host
                    };
                }
            }
        }
    }
    sb_ob.insert("transport".into(), transport);
}

fn copy_fields(source: &Value, target: &mut Map<String, Value>, fields: &[(&str, &str)]) {
    for &(source_key, target_key) in fields {
        if let Some(value) = source.get(source_key).filter(|value| !value.is_null()) {
            target.insert(target_key.into(), value.clone());
        }
    }
}

fn xhttp_options(settings: &Value) -> Map<String, Value> {
    let extra = &settings["extra"];
    let mut options = Map::new();
    let fields = [
        ("path", "path"),
        ("xPaddingBytes", "x_padding_bytes"),
        ("noGRPCHeader", "no_grpc_header"),
        ("noSSEHeader", "no_sse_header"),
        ("scMaxEachPostBytes", "sc_max_each_post_bytes"),
        ("scMinPostsIntervalMs", "sc_min_posts_interval_ms"),
        ("scMaxBufferedPosts", "sc_max_buffered_posts"),
        ("scStreamUpServerSecs", "sc_stream_up_server_secs"),
        ("serverMaxHeaderBytes", "server_max_header_bytes"),
        ("trustedXForwardedFor", "trusted_x_forwarded_for"),
        ("xPaddingObfsMode", "x_padding_obfs_mode"),
        ("xPaddingKey", "x_padding_key"),
        ("xPaddingHeader", "x_padding_header"),
        ("xPaddingPlacement", "x_padding_placement"),
        ("xPaddingMethod", "x_padding_method"),
        ("uplinkHTTPMethod", "uplink_http_method"),
        ("sessionPlacement", "session_placement"),
        ("sessionKey", "session_key"),
        ("seqPlacement", "seq_placement"),
        ("seqKey", "seq_key"),
        ("uplinkDataPlacement", "uplink_data_placement"),
        ("uplinkDataKey", "uplink_data_key"),
        ("uplinkChunkSize", "uplink_chunk_size"),
    ];
    copy_fields(settings, &mut options, &fields);
    copy_fields(extra, &mut options, &fields);
    let mut headers = Map::new();
    let mut host_header = None;
    for source in [settings, extra] {
        if let Some(source_headers) = source["headers"].as_object() {
            for (name, value) in source_headers {
                if let Some(value) = value.as_str().or_else(|| value[0].as_str()) {
                    if name.eq_ignore_ascii_case("host") {
                        host_header = Some(value);
                    } else {
                        headers.insert(name.clone(), json!(value));
                    }
                }
            }
        }
    }
    if !headers.is_empty() {
        options.insert("headers".into(), Value::Object(headers));
    }
    if let Some(host) = [&extra["host"], &settings["host"]]
        .into_iter()
        .find_map(|value| {
            value
                .as_str()
                .or_else(|| value[0].as_str())
                .filter(|host| !host.is_empty())
        })
        .or(host_header)
    {
        options.insert("host".into(), json!(host));
    }
    if let Some(xmux) = extra.get("xmux").or_else(|| settings.get("xmux")) {
        let mut options_mux = Map::new();
        copy_fields(
            xmux,
            &mut options_mux,
            &[
                ("maxConcurrency", "max_concurrency"),
                ("maxConnections", "max_connections"),
                ("cMaxReuseTimes", "c_max_reuse_times"),
                ("hMaxRequestTimes", "h_max_request_times"),
                ("hMaxReusableSecs", "h_max_reusable_secs"),
                ("hKeepAlivePeriod", "h_keep_alive_period"),
            ],
        );
        options.insert("xmux".into(), Value::Object(options_mux));
    }
    options
}

fn sanitize_sni(sni: &str) -> String {
    if sni.trim().is_empty() {
        return "".to_string();
    }
    let mut clean = sni.trim();
    if let Some(idx) = clean.find("://") {
        clean = &clean[idx + 3..];
    }
    if let Some(idx) = clean.find('/') {
        clean = &clean[..idx];
    }
    if let Some(host) = clean
        .strip_prefix('[')
        .and_then(|host| host.split_once(']'))
    {
        return host.0.to_string();
    }
    if clean.matches(':').count() == 1 {
        clean = clean.split_once(':').unwrap().0;
    }
    clean.to_string()
}

pub fn convert_wireguard(xray_ob: &Value, sb_ob: &mut Map<String, Value>) -> Result<(), String> {
    let settings = &xray_ob["settings"];
    let key = settings["secretKey"]
        .as_str()
        .or_else(|| xray_ob["private_key"].as_str())
        .filter(|key| !key.is_empty())
        .ok_or("Missing WireGuard private key")?;
    let default_addresses = json!(["10.0.0.1/32", "fd59:7153:2388:b5fd::1/128"]);
    let addresses = settings
        .get("address")
        .or_else(|| xray_ob.get("local_address"))
        .unwrap_or(&default_addresses);
    let addresses = if let Some(addresses) = addresses.as_str() {
        addresses.split(',').map(str::trim).collect::<Vec<_>>()
    } else {
        addresses
            .as_array()
            .ok_or("Invalid WireGuard interface addresses")?
            .iter()
            .map(|value| value.as_str().ok_or("Invalid WireGuard interface address"))
            .collect::<Result<Vec<_>, _>>()?
    };
    if addresses.is_empty() {
        return Err("Missing WireGuard interface address".into());
    }
    let addresses = addresses
        .into_iter()
        .map(|address| match address.parse::<std::net::IpAddr>() {
            Ok(std::net::IpAddr::V4(_)) => format!("{address}/32"),
            Ok(std::net::IpAddr::V6(_)) => format!("{address}/128"),
            Err(_) => address.to_owned(),
        })
        .collect::<Vec<_>>();
    let peers = if let Some(peers) = settings["peers"].as_array() {
        peers
            .iter()
            .map(|peer| {
                let endpoint = peer["endpoint"]
                    .as_str()
                    .ok_or("Missing WireGuard peer endpoint")?;
                let endpoint = url::Url::parse(&format!("udp://{endpoint}"))
                    .map_err(|_| "Invalid WireGuard peer endpoint")?;
                let host = endpoint
                    .host_str()
                    .ok_or("Missing WireGuard peer host")?
                    .trim_matches(['[', ']']);
                let port = endpoint
                    .port()
                    .filter(|port| *port > 0)
                    .ok_or("Missing WireGuard peer port")?;
                let mut result = json!({"address": host, "port": port});
                copy_fields(
                    peer,
                    result.as_object_mut().unwrap(),
                    &[
                        ("publicKey", "public_key"),
                        ("preSharedKey", "pre_shared_key"),
                        ("allowedIPs", "allowed_ips"),
                        ("keepAlive", "persistent_keepalive_interval"),
                    ],
                );
                Ok(result)
            })
            .collect::<Result<Vec<Value>, &str>>()?
    } else {
        let mut peer = Map::new();
        copy_fields(
            xray_ob,
            &mut peer,
            &[
                ("server", "address"),
                ("server_port", "port"),
                ("public_key", "public_key"),
                ("pre_shared_key", "pre_shared_key"),
            ],
        );
        if let Some(host) = peer.get_mut("address") {
            if let Some(address) = host.as_str() {
                *host = json!(address.trim_matches(['[', ']']));
            }
        }
        vec![Value::Object(peer)]
    };

    let mut peers = peers;
    if peers.is_empty() {
        return Err("Missing WireGuard peers".into());
    }
    for peer in &mut peers {
        if peer["public_key"].as_str().is_none_or(str::is_empty) {
            return Err("Missing WireGuard peer public key".into());
        }
        if peer["address"].as_str().is_none_or(str::is_empty)
            || peer["port"].as_u64().unwrap_or(0) == 0
        {
            return Err("Missing WireGuard peer server or port".into());
        }
        if peer["allowed_ips"].is_null() {
            peer["allowed_ips"] = json!(["0.0.0.0/0", "::/0"]);
        }
        if let Some(reserved) = settings.get("reserved").or_else(|| xray_ob.get("reserved")) {
            peer["reserved"] = reserved.clone();
        }
    }
    sb_ob.insert("type".into(), json!("wireguard"));
    sb_ob.insert("address".into(), json!(addresses));
    sb_ob.insert("private_key".into(), json!(key));
    sb_ob.insert("peers".into(), json!(peers));
    copy_fields(xray_ob, sb_ob, &[("mtu", "mtu")]);
    copy_fields(
        settings,
        sb_ob,
        &[
            ("mtu", "mtu"),
            ("workers", "workers"),
            ("kernelMode", "system"),
        ],
    );
    Ok(())
}

pub fn convert_tuic(xray_ob: &Value, sb_ob: &mut Map<String, Value>) {
    sb_ob.insert("type".to_string(), json!("tuic"));

    if let Some(server) = xray_ob.get("server") {
        sb_ob.insert("server".to_string(), server.clone());
    }
    if let Some(port) = xray_ob.get("server_port") {
        sb_ob.insert("server_port".to_string(), port.clone());
    }
    if let Some(uuid) = xray_ob.get("uuid") {
        sb_ob.insert("uuid".to_string(), uuid.clone());
    }
    if let Some(pass) = xray_ob.get("password") {
        sb_ob.insert("password".to_string(), pass.clone());
    }
    if let Some(cc) = xray_ob.get("congestion_control") {
        sb_ob.insert("congestion_control".to_string(), cc.clone());
    }
    if let Some(urm) = xray_ob.get("udp_relay_mode") {
        sb_ob.insert("udp_relay_mode".to_string(), urm.clone());
    }

    if let Some(stream_settings) = xray_ob.get("streamSettings") {
        convert_stream_settings(stream_settings, sb_ob);
    }

    if !sb_ob.contains_key("tls") {
        let mut tls = Map::new();
        tls.insert("enabled".to_string(), json!(true));
        if let Some(server) = xray_ob.get("server").and_then(|s| s.as_str()) {
            if !server.is_empty() {
                tls.insert("server_name".to_string(), json!(server));
            }
        }
        sb_ob.insert("tls".to_string(), json!(tls));
    }
}
