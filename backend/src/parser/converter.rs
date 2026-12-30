use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

use crate::parser::dns::migrate_dns_server_object;
use crate::parser::inbound::create_tun_inbound;
use crate::parser::outbound::{convert_outbounds, ensure_outbound, normalize_tag};

pub fn convert_if_needed(json_str: &str, is_doh_enabled: bool) -> Result<String, String> {
    let trimmed = json_str.trim();
    let Ok(mut source) = serde_json::from_str::<Value>(trimmed) else {
        return Ok(trimmed.to_owned());
    };
    if source.get("outbounds").is_none()
        && source.get("endpoints").is_none()
        && source.get("routing").is_none()
        && source["config"].is_object()
    {
        source = source.as_object_mut().unwrap().remove("config").unwrap();
    }
    if source.get("outbounds").is_none() && source["protocol"].is_string() {
        source = json!({"outbounds": [source]});
    }
    if source.get("routing").is_some()
        || source["outbounds"].as_array().is_some_and(|outbounds| {
            outbounds
                .iter()
                .any(|outbound| outbound["protocol"].is_string())
        })
    {
        return convert_v2ray_to_singbox(&mut source, is_doh_enabled);
    }
    Ok(serde_json::to_string_pretty(&source).unwrap())
}

pub fn convert_v2ray_to_singbox(xray: &mut Value, is_doh_enabled: bool) -> Result<String, String> {
    let mut sb = Map::new();

    sb.insert(
        "log".to_string(),
        json!({
            "level": "info",
            "timestamp": true
        }),
    );

    let xray_outbounds = xray["outbounds"]
        .as_array()
        .ok_or("Missing Xray outbounds")?;
    let mut loopback_inbounds = HashMap::new();
    let mut regular_outbounds = Vec::new();
    for (index, outbound) in xray_outbounds.iter().enumerate() {
        let protocol = outbound["protocol"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase();
        if protocol == "loopback" {
            let fallback = format!("outbound-{index}");
            let tag = outbound["tag"]
                .as_str()
                .filter(|tag| !tag.is_empty())
                .unwrap_or(&fallback);
            let inbound_tag = outbound["settings"]["inboundTag"]
                .as_str()
                .filter(|tag| !tag.is_empty())
                .ok_or_else(|| format!("Outbound {tag} (loopback): Missing inboundTag"))?;
            loopback_inbounds.insert(tag.to_owned(), inbound_tag.to_owned());
        } else {
            regular_outbounds.push(outbound.clone());
        }
    }
    let mut sb_outbounds = convert_outbounds(&regular_outbounds)?;
    let first = sb_outbounds.first().ok_or("Xray config has no outbounds")?;
    let default_tag = first["tag"].as_str().unwrap().to_owned();
    let mut special = HashMap::new();
    sb_outbounds.retain(|entry| {
        let action = match entry["type"].as_str() {
            Some("block") => "reject",
            Some("dns") => "hijack-dns",
            _ => return true,
        };
        special.insert(entry["tag"].as_str().unwrap().to_owned(), action);
        false
    });
    let default_action = special.get(&default_tag);
    if special.contains_key("direct") {
        return Err("Reserved routing tag direct is used by a special outbound".into());
    }
    ensure_outbound(&mut sb_outbounds, "direct");
    let primary_proxy_tag = if default_action.is_some() {
        "direct"
    } else {
        &default_tag
    };

    let mut proxy_domains_set = std::collections::BTreeSet::new();
    proxy_domains_set.insert("raw.githubusercontent.com".to_string());

    for ob in &sb_outbounds {
        let type_str = ob.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if type_str == "direct" || type_str == "block" {
            continue;
        }

        let server = ob.get("server").and_then(|s| s.as_str()).unwrap_or("");
        if !server.is_empty() {
            if server.parse::<std::net::IpAddr>().is_err() {
                proxy_domains_set.insert(server.to_string());
            }
        }
    }

    let proxy_domains: Vec<_> = proxy_domains_set.into_iter().collect();

    let xray_routing = xray.get("routing");
    let xray_rules = xray_routing
        .and_then(|r| r.get("rules"))
        .and_then(|r| r.as_array());
    let mut routing_rules_objects = Vec::new();
    let mut required_rule_sets = std::collections::BTreeSet::new();
    let mut direct_rule_sets = std::collections::BTreeSet::new();
    let mut direct_domains = Vec::new();

    let loopback_inbound_tags: HashSet<&str> =
        loopback_inbounds.values().map(String::as_str).collect();
    let mut loopback_targets: HashMap<String, String> = HashMap::new();
    let mut skipped_rules = HashSet::new();
    if let Some(rules) = xray_rules {
        for (index, rule) in rules.iter().enumerate() {
            if !is_loopback_dispatch_rule(rule, &loopback_inbound_tags) {
                continue;
            }
            let Some(target) = rule_target(rule) else {
                continue;
            };
            for inbound in rule["inboundTag"].as_array().unwrap() {
                if let Some(inbound_tag) = inbound.as_str() {
                    loopback_targets
                        .entry(inbound_tag.to_owned())
                        .or_insert_with(|| target.to_owned());
                }
            }
            skipped_rules.insert(index);
        }
    }

    let xray_balancers = xray_routing
        .and_then(|r| r.get("balancers"))
        .and_then(|r| r.as_array());
    let mut balancer_tags = HashMap::new();
    let mut balancer_defs: Vec<(String, Vec<String>, Option<String>)> = Vec::new();
    let mut balancer_index: HashMap<String, usize> = HashMap::new();

    if let Some(balancers) = xray_balancers {
        for b in balancers {
            let b_tag = b.get("tag").and_then(|t| t.as_str()).unwrap_or("");
            if b_tag.is_empty() {
                continue;
            }

            let mut matched_outbounds = Vec::new();
            let mut seen = HashSet::new();
            if let Some(selectors) = b.get("selector").and_then(|s| s.as_array()) {
                for sel_val in selectors {
                    let sel = sel_val.as_str().unwrap_or("");
                    if sel.is_empty() {
                        continue;
                    }

                    for ob in &sb_outbounds {
                        let ob_tag = ob.get("tag").and_then(|t| t.as_str()).unwrap_or("");
                        if ob_tag.starts_with(sel) && seen.insert(ob_tag.to_string()) {
                            matched_outbounds.push(ob_tag.to_string());
                        }
                    }
                }
            }

            let fallback = b
                .get("fallbackTag")
                .and_then(|t| t.as_str())
                .filter(|t| !t.is_empty())
                .map(str::to_owned);
            balancer_index.insert(b_tag.to_string(), balancer_defs.len());
            balancer_defs.push((b_tag.to_string(), matched_outbounds, fallback));
        }
    }

    let probe_url = xray["burstObservatory"]["pingConfig"]["destination"]
        .as_str()
        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
        .unwrap_or("http://www.gstatic.com/generate_204");

    for index in 0..balancer_defs.len() {
        let mut expanded = Vec::new();
        let mut seen_outbounds = HashSet::new();
        let mut visited_balancers = HashSet::new();
        expand_balancer_members(
            index,
            &balancer_defs,
            &balancer_index,
            &sb_outbounds,
            &loopback_inbounds,
            &loopback_targets,
            &mut expanded,
            &mut seen_outbounds,
            &mut visited_balancers,
        );
        if expanded.is_empty() {
            continue;
        }
        let b_tag = &balancer_defs[index].0;
        let final_b_tag = if sb_outbounds.iter().any(|ob| ob["tag"] == *b_tag) {
            format!("{b_tag}-urltest")
        } else {
            b_tag.clone()
        };
        sb_outbounds.push(json!({
            "type": "urltest",
            "tag": final_b_tag,
            "outbounds": expanded,
            "url": probe_url,
            "interval": "3m",
            "tolerance": 50
        }));
        balancer_tags.insert(b_tag.clone(), final_b_tag);
    }

    if let Some(rules) = xray_rules {
        for (index, x_rule) in rules.iter().enumerate() {
            if skipped_rules.contains(&index) {
                continue;
            }
            let Some(target) = rule_target(x_rule) else {
                continue;
            };
            let resolved_target =
                resolve_loopback_target(target, &loopback_inbounds, &loopback_targets);
            let raw_actual_out_tag = balancer_tags
                .get(resolved_target)
                .map(String::as_str)
                .unwrap_or(resolved_target);

            let actual_out_tag = normalize_tag(raw_actual_out_tag);
            if !special.contains_key(actual_out_tag)
                && !sb_outbounds
                    .iter()
                    .any(|entry| entry["tag"] == actual_out_tag)
            {
                return Err(format!("Unknown Xray routing target: {actual_out_tag}"));
            }
            let mut domain_rule = Map::new();
            let mut ip_rule = Map::new();

            let mut sb_rule = Map::new();

            if let Some(domains) = x_rule.get("domain").and_then(|d| d.as_array()) {
                if !domains.is_empty() {
                    let mut domain_suffixes = Vec::new();
                    let mut domain_exact = Vec::new();
                    let mut domain_regex = Vec::new();
                    let mut domain_keywords = Vec::new();

                    for d_val in domains {
                        let d = d_val.as_str().unwrap_or("");
                        if d.starts_with("geosite:") {
                            let gs = &d[8..];
                            if gs == "category-ru" || gs == "ru" {
                                required_rule_sets.insert("geosite-ru".to_string());
                                domain_rule.insert("rule_set".into(), json!("geosite-ru"));
                                if actual_out_tag == "direct" {
                                    direct_rule_sets.insert("geosite-ru".to_string());
                                }
                            } else {
                                return Err(format!("Unsupported Xray routing list: {d}"));
                            }
                        } else if d.starts_with("domain:") {
                            let dom = &d[7..];
                            if !dom.is_empty() {
                                domain_suffixes.push(dom.to_string());
                                if actual_out_tag == "direct" {
                                    direct_domains.push(dom.to_string());
                                }
                            }
                        } else if d.starts_with("full:") {
                            let dom = &d[5..];
                            if !dom.is_empty() {
                                domain_exact.push(dom.to_string());
                            }
                        } else if d.starts_with("regexp:") {
                            let dom = &d[7..];
                            if !dom.is_empty() {
                                domain_regex.push(dom.to_string());
                            }
                        } else if d.starts_with("keyword:") {
                            let dom = &d[8..];
                            if !dom.is_empty() {
                                domain_keywords.push(dom.to_string());
                            }
                        } else if d.starts_with("ext:") {
                            return Err(
                                "External Xray domain lists require a sing-box rule-set".into()
                            );
                        } else if !d.is_empty() {
                            domain_keywords.push(d.to_string());
                        }
                    }

                    if !domain_suffixes.is_empty() {
                        domain_rule.insert("domain_suffix".to_string(), json!(domain_suffixes));
                    }
                    if !domain_exact.is_empty() {
                        domain_rule.insert("domain".to_string(), json!(domain_exact));
                    }
                    if !domain_regex.is_empty() {
                        domain_rule.insert("domain_regex".to_string(), json!(domain_regex));
                    }
                    if !domain_keywords.is_empty() {
                        domain_rule.insert("domain_keyword".to_string(), json!(domain_keywords));
                    }
                }
            }

            if let Some(ips) = x_rule.get("ip").and_then(|i| i.as_array()) {
                if !ips.is_empty() {
                    let mut raw_ips = Vec::new();
                    let mut has_private = false;
                    for ip_val in ips {
                        let ip = ip_val.as_str().unwrap_or("");
                        if ip == "geoip:private" {
                            has_private = true;
                        } else if ip.starts_with("geoip:") {
                            let gi = &ip[6..];
                            if gi == "ru" {
                                required_rule_sets.insert("geoip-ru".to_string());
                                ip_rule.insert("rule_set".into(), json!("geoip-ru"));
                            } else {
                                return Err(format!("Unsupported Xray routing list: {ip}"));
                            }
                        } else if !ip.is_empty() {
                            raw_ips.push(ip.to_string());
                        }
                    }
                    if has_private {
                        ip_rule.insert("ip_is_private".to_string(), json!(true));
                    }
                    if !raw_ips.is_empty() {
                        ip_rule.insert("ip_cidr".to_string(), json!(raw_ips));
                    }
                }
            }

            for (field, single, range) in [
                ("port", "port", "port_range"),
                ("sourcePort", "source_port", "source_port_range"),
            ] {
                if let Some(value) = x_rule.get(field) {
                    let text = value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string());
                    let mut ports = Vec::new();
                    let mut ranges = Vec::new();
                    for entry in text.split(',').map(str::trim) {
                        if let Some((start, end)) = entry.split_once('-') {
                            let start = start
                                .trim()
                                .parse::<u16>()
                                .map_err(|_| format!("Invalid Xray routing {field}"))?;
                            let end = end
                                .trim()
                                .parse::<u16>()
                                .map_err(|_| format!("Invalid Xray routing {field}"))?;
                            if start > end {
                                return Err(format!("Invalid Xray routing {field} range"));
                            }
                            ranges.push(format!("{start}:{end}"));
                        } else {
                            ports.push(
                                entry
                                    .parse::<u16>()
                                    .map_err(|_| format!("Invalid Xray routing {field}"))?,
                            );
                        }
                    }
                    if !ports.is_empty() {
                        sb_rule.insert(single.into(), json!(ports));
                    }
                    if !ranges.is_empty() {
                        sb_rule.insert(range.into(), json!(ranges));
                    }
                }
            }

            let network = x_rule.get("network").and_then(|n| n.as_str()).unwrap_or("");
            if !network.is_empty() {
                if network.contains(',') {
                    let nets: Vec<&str> = network.split(',').map(|n| n.trim()).collect();
                    sb_rule.insert("network".to_string(), json!(nets));
                } else {
                    sb_rule.insert("network".to_string(), json!(network.trim()));
                }
            }

            for (source, target) in [
                ("protocol", "protocol"),
                ("inboundTag", "inbound"),
                ("user", "auth_user"),
                ("sourceIP", "source_ip_cidr"),
                ("source", "source_ip_cidr"),
            ] {
                if let Some(value) = x_rule.get(source) {
                    let values = value
                        .as_str()
                        .map(|text| json!(text.split(',').map(str::trim).collect::<Vec<_>>()))
                        .unwrap_or_else(|| value.clone());
                    sb_rule.insert(target.into(), values);
                }
            }

            if ["attrs", "process", "localIP", "localPort", "vlessRoute"]
                .iter()
                .any(|key| x_rule.get(key).is_some())
            {
                return Err("Unsupported Xray routing filter".into());
            }
            let mut parts = [domain_rule, ip_rule, sb_rule]
                .into_iter()
                .filter(|rule| !rule.is_empty())
                .map(Value::Object)
                .collect::<Vec<_>>();
            if !parts.is_empty() {
                let mut rule = if parts.len() > 1 {
                    json!({"type": "logical", "mode": "and", "rules": parts})
                } else {
                    parts.pop().unwrap()
                };
                if let Some(action) = special.get(actual_out_tag) {
                    rule["action"] = json!(action);
                } else {
                    rule["action"] = json!("route");
                    rule["outbound"] = json!(actual_out_tag);
                }
                routing_rules_objects.push(rule);
            }
        }
    }

    let mut primary_dns = if is_doh_enabled {
        "https://1.1.1.1/dns-query".to_string()
    } else {
        "1.1.1.1".to_string()
    };
    let mut direct_dns = "8.8.8.8".to_string();
    let mut strategy = "prefer_ipv4".to_string();

    let xray_dns = xray.get("dns");
    if let Some(xdns) = xray_dns {
        strategy = match xdns
            .get("queryStrategy")
            .and_then(|q| q.as_str())
            .unwrap_or("")
        {
            "UseIPv4" => "ipv4_only".to_string(),
            "UseIPv6" => "ipv6_only".to_string(),
            "UseIP" => "prefer_ipv4".to_string(),
            _ => "prefer_ipv4".to_string(),
        };

        if let Some(servers) = xdns.get("servers").and_then(|s| s.as_array()) {
            let extract_addr = |val: &Value| -> String {
                if let Some(obj) = val.as_object() {
                    obj.get("address")
                        .and_then(|a| a.as_str())
                        .unwrap_or("")
                        .to_string()
                } else if let Some(s) = val.as_str() {
                    s.to_string()
                } else {
                    "".to_string()
                }
            };

            if !servers.is_empty() {
                let first = extract_addr(&servers[0]);
                if !first.is_empty() {
                    primary_dns = first.replace("+local://", "://");
                }

                for i in 1..servers.len() {
                    let addr = extract_addr(&servers[i]);
                    if !addr.is_empty()
                        && !addr.starts_with("localhost")
                        && !addr.replace("+local://", "://").starts_with("https://")
                    {
                        direct_dns = addr.replace("+local://", "://");
                        break;
                    }
                }
            }
        }
    }

    let mut sb_dns_servers = Vec::new();

    let mut remote_dns = Map::new();
    remote_dns.insert("tag".to_string(), json!("dns-remote"));
    remote_dns.insert("address".to_string(), json!(primary_dns));
    remote_dns.insert("domain_resolver".to_string(), json!("dns-direct"));
    if !matches!(primary_dns.as_str(), "local" | "localhost")
        && sb_outbounds
            .iter()
            .any(|entry| entry["tag"] == primary_proxy_tag && entry["type"] != "direct")
    {
        remote_dns.insert("detour".into(), json!(primary_proxy_tag));
    }
    sb_dns_servers.push(migrate_dns_server_object(&mut remote_dns));

    let mut ddns = Map::new();
    ddns.insert("tag".to_string(), json!("dns-direct"));
    ddns.insert("address".to_string(), json!(direct_dns));
    ddns.insert("detour".to_string(), json!("direct"));
    sb_dns_servers.push(migrate_dns_server_object(&mut ddns));

    let mut sb_dns_rules = Vec::new();

    if let Some(servers) = xray_dns
        .and_then(|d| d.get("servers"))
        .and_then(|s| s.as_array())
    {
        for (i, s) in servers.iter().enumerate() {
            if let Some(obj) = s.as_object() {
                let addr = obj
                    .get("address")
                    .and_then(|a| a.as_str())
                    .unwrap_or("")
                    .replace("+local://", "://");
                let port = obj.get("port").and_then(|p| p.as_i64()).unwrap_or(53);
                let domains = obj.get("domains").and_then(|d| d.as_array());

                if let Some(doms) = domains {
                    if !doms.is_empty() {
                        let tag = format!("dns-custom-{}", i);
                        let mut cust_dns = Map::new();
                        cust_dns.insert("tag".to_string(), json!(tag));
                        cust_dns.insert("address".to_string(), json!(addr));
                        if port != 53 && port > 0 {
                            cust_dns.insert("port".to_string(), json!(port));
                        }
                        cust_dns.insert("detour".to_string(), json!("direct"));
                        sb_dns_servers.push(migrate_dns_server_object(&mut cust_dns));

                        let mut dns_rule = Map::new();
                        dns_rule.insert("server".to_string(), json!(tag));

                        let mut dns_domain_exact = Vec::new();
                        let mut dns_domain_suffixes = Vec::new();
                        let mut dns_rule_sets = Vec::new();

                        for d_val in doms {
                            let d = d_val.as_str().unwrap_or("");
                            if d.starts_with("geosite:") {
                                let gs = &d[8..];
                                if gs == "category-ru" || gs == "ru" {
                                    required_rule_sets.insert("geosite-ru".to_string());
                                    dns_rule_sets.push("geosite-ru".to_string());
                                }
                            } else if d.starts_with("domain:") {
                                let dom = &d[7..];
                                if !dom.is_empty() {
                                    dns_domain_suffixes.push(dom.to_string());
                                }
                            } else if d.starts_with("full:") {
                                let dom = &d[5..];
                                if !dom.is_empty() {
                                    dns_domain_exact.push(dom.to_string());
                                }
                            } else if !d.is_empty() {
                                dns_domain_suffixes.push(d.to_string());
                            }
                        }

                        if !dns_domain_exact.is_empty() {
                            dns_rule.insert("domain".to_string(), json!(dns_domain_exact));
                        }
                        if !dns_domain_suffixes.is_empty() {
                            dns_rule
                                .insert("domain_suffix".to_string(), json!(dns_domain_suffixes));
                        }
                        if !dns_rule_sets.is_empty() {
                            dns_rule.insert("rule_set".to_string(), json!(dns_rule_sets));
                        }

                        if !dns_domain_exact.is_empty()
                            || !dns_domain_suffixes.is_empty()
                            || !dns_rule_sets.is_empty()
                        {
                            sb_dns_rules.push(Value::Object(dns_rule));
                        }
                    }
                }
            }
        }
    }

    let mut dns_direct_domains = Vec::new();
    for pd in &proxy_domains {
        dns_direct_domains.push(pd.clone());
    }
    for dd in &direct_domains {
        dns_direct_domains.push(dd.clone());
    }

    if !dns_direct_domains.is_empty() {
        sb_dns_rules.push(json!({
            "domain_suffix": dns_direct_domains,
            "server": "dns-direct"
        }));
    }

    for rs in &direct_rule_sets {
        sb_dns_rules.push(json!({
            "rule_set": rs,
            "server": "dns-direct"
        }));
    }

    sb.insert(
        "dns".to_string(),
        json!({
            "servers": sb_dns_servers,
            "rules": sb_dns_rules,
            "final": "dns-remote",
            "strategy": strategy
        }),
    );

    let mut sb_inbounds = Vec::new();
    sb_inbounds.push(create_tun_inbound(xray));
    sb.insert("inbounds".to_string(), json!(sb_inbounds));

    let (endpoints, outbounds): (Vec<_>, Vec<_>) = sb_outbounds
        .into_iter()
        .partition(|outbound| outbound["type"] == "wireguard");
    sb.insert("outbounds".into(), json!(outbounds));
    if !endpoints.is_empty() {
        sb.insert("endpoints".into(), json!(endpoints));
    }

    let mut sb_route = Map::new();
    sb_route.insert("auto_detect_interface".to_string(), json!(true));
    sb_route.insert("final".to_string(), json!(primary_proxy_tag));

    let mut sb_rules = Vec::new();
    sb_rules.push(json!({"action": "sniff"}));
    sb_rules.push(json!({"protocol": "dns", "action": "hijack-dns"}));
    sb_rules.push(json!({"port": 53, "action": "hijack-dns"}));

    for rule in routing_rules_objects {
        sb_rules.push(rule);
    }

    if !proxy_domains.is_empty() {
        sb_rules.push(json!({
            "domain": proxy_domains,
            "outbound": "direct"
        }));
    }

    if let Some(action) = default_action {
        sb_rules.push(json!({"action": action}));
    }

    sb_route.insert("default_domain_resolver".into(), json!("dns-direct"));
    let mut sb_rule_sets = Vec::new();
    for rs in &required_rule_sets {
        sb_rule_sets.push(json!({
            "tag": rs,
            "type": "local",
            "format": "binary",
            "path": format!("{}.srs", rs)
        }));
    }

    sb_route.insert("rules".to_string(), json!(sb_rules));
    if !sb_rule_sets.is_empty() {
        sb_route.insert("rule_set".to_string(), json!(sb_rule_sets));
    }

    sb.insert("route".to_string(), Value::Object(sb_route));

    let json_output = serde_json::to_string_pretty(&sb)
        .unwrap()
        .replace("\\/", "/");
    Ok(json_output)
}

fn rule_target(rule: &Value) -> Option<&str> {
    rule.get("balancerTag")
        .and_then(Value::as_str)
        .filter(|tag| !tag.is_empty())
        .or_else(|| {
            rule.get("outboundTag")
                .and_then(Value::as_str)
                .filter(|tag| !tag.is_empty())
        })
        .or_else(|| {
            rule.get("outbound")
                .and_then(Value::as_str)
                .filter(|tag| !tag.is_empty())
        })
}

fn is_loopback_dispatch_rule(rule: &Value, loopback_inbounds: &HashSet<&str>) -> bool {
    let Some(object) = rule.as_object() else {
        return false;
    };
    let Some(inbounds) = object.get("inboundTag").and_then(Value::as_array) else {
        return false;
    };
    if inbounds.is_empty()
        || !inbounds.iter().all(|entry| {
            entry
                .as_str()
                .is_some_and(|tag| loopback_inbounds.contains(tag))
        })
    {
        return false;
    }
    object.keys().all(|key| {
        matches!(
            key.as_str(),
            "type" | "ruleTag" | "inboundTag" | "outboundTag" | "outbound" | "balancerTag"
        )
    })
}

fn resolve_loopback_target<'a>(
    mut target: &'a str,
    loopback_inbounds: &'a HashMap<String, String>,
    loopback_targets: &'a HashMap<String, String>,
) -> &'a str {
    let mut visited = HashSet::new();
    while visited.insert(target) {
        let Some(inbound_tag) = loopback_inbounds.get(target) else {
            break;
        };
        let Some(next) = loopback_targets.get(inbound_tag) else {
            break;
        };
        target = next.as_str();
    }
    target
}

#[allow(clippy::too_many_arguments)]
fn expand_balancer_members(
    index: usize,
    balancer_defs: &[(String, Vec<String>, Option<String>)],
    balancer_index: &HashMap<String, usize>,
    sb_outbounds: &[Value],
    loopback_inbounds: &HashMap<String, String>,
    loopback_targets: &HashMap<String, String>,
    expanded: &mut Vec<String>,
    seen_outbounds: &mut HashSet<String>,
    visited_balancers: &mut HashSet<usize>,
) {
    if !visited_balancers.insert(index) {
        return;
    }
    for member in &balancer_defs[index].1 {
        if seen_outbounds.insert(member.clone()) {
            expanded.push(member.clone());
        }
    }
    if let Some(fallback) = balancer_defs[index].2.as_deref() {
        let resolved = resolve_loopback_target(fallback, loopback_inbounds, loopback_targets);
        if let Some(&next_index) = balancer_index.get(resolved) {
            expand_balancer_members(
                next_index,
                balancer_defs,
                balancer_index,
                sb_outbounds,
                loopback_inbounds,
                loopback_targets,
                expanded,
                seen_outbounds,
                visited_balancers,
            );
        } else {
            let normalized = normalize_tag(resolved);
            if sb_outbounds.iter().any(|ob| ob["tag"] == normalized)
                && seen_outbounds.insert(normalized.to_owned())
            {
                expanded.push(normalized.to_owned());
            }
        }
    }
}
