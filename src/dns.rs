//! Custom remote-DNS address parsing, ported from the Tauri frontend's
//! `parseCustomDnsAddress` (configPatcher.ts).
//!
//! Used by the Advanced tab to render the parsed-type badge next to the input
//! and by the future config patcher to build the `dns-remote` server object.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDnsConfig {
    /// sing-box DNS server type: `https`, `h3`, `tls`, `quic`, `udp`, `tcp`.
    pub kind: String,
    pub server: String,
    pub server_port: Option<u16>,
    pub path: Option<String>,
}

impl ParsedDnsConfig {
    pub fn type_label(&self) -> String {
        match self.kind.as_str() {
            "https" => "DoH".to_string(),
            "h3" => "DoH3".to_string(),
            "tls" => "DoT".to_string(),
            "quic" => "DoQ".to_string(),
            other => other.to_ascii_uppercase(),
        }
    }
}

/// User-provided DNS address parsing into a sing-box server description.
///
/// Supported forms mirror the Tauri client: `doh://`, `dot://`, `doq://`,
/// `h3://`, `https://`, `tls://`, `quic://`, `udp://`, `tcp://`, bare
/// `host[:port]` and bare `host/path` (treated as DoH).
pub fn parse_custom_dns_address(raw_input: &str, is_doh_enabled: bool) -> ParsedDnsConfig {
    let mut str = raw_input.trim().to_string();

    if str.is_empty() {
        return if is_doh_enabled {
            ParsedDnsConfig {
                kind: "https".to_string(),
                server: "1.1.1.1".to_string(),
                server_port: None,
                path: Some("/dns-query".to_string()),
            }
        } else {
            ParsedDnsConfig {
                kind: "udp".to_string(),
                server: "1.1.1.1".to_string(),
                server_port: None,
                path: None,
            }
        };
    }

    let mut lower = str.to_ascii_lowercase();

    for (scheme, replacement) in [
        ("doh://", "https://"),
        ("dot://", "tls://"),
        ("doq://", "quic://"),
    ] {
        if lower.starts_with(scheme) {
            str = format!("{replacement}{}", &str[scheme.len()..]);
            lower = str.to_ascii_lowercase();
        }
    }

    if lower.starts_with("https://") {
        return parse_https_dns(&str[8..], is_doh_enabled);
    }

    if lower.starts_with("h3://") {
        let mut parsed = parse_https_dns(&str[5..], is_doh_enabled);
        parsed.kind = "h3".to_string();
        return parsed;
    }

    if lower.starts_with("tls://") {
        return parse_host_port_dns(&str[6..], "tls");
    }

    if lower.starts_with("quic://") {
        return parse_host_port_dns(&str[7..], "quic");
    }

    if lower.starts_with("udp://") {
        return parse_host_port_dns(&str[6..], "udp");
    }

    if lower.starts_with("tcp://") {
        return parse_host_port_dns(&str[6..], "tcp");
    }

    // `host/path` without a scheme is a DoH endpoint.
    if str.contains('/') {
        return parse_https_dns(&str, is_doh_enabled);
    }

    let (host, port) = parse_host_and_port(&str);

    if port == Some(853) {
        return ParsedDnsConfig {
            kind: "tls".to_string(),
            server: host,
            server_port: port,
            path: None,
        };
    }

    if port == Some(443) && is_doh_enabled {
        return ParsedDnsConfig {
            kind: "https".to_string(),
            server: host,
            server_port: port,
            path: Some("/dns-query".to_string()),
        };
    }

    if is_doh_enabled {
        ParsedDnsConfig {
            kind: "https".to_string(),
            server: host,
            server_port: port,
            path: Some("/dns-query".to_string()),
        }
    } else {
        ParsedDnsConfig {
            kind: "udp".to_string(),
            server: host,
            server_port: port,
            path: None,
        }
    }
}

fn parse_https_dns(input: &str, _is_doh_enabled: bool) -> ParsedDnsConfig {
    let (host_part, raw_path) = match input.find('/') {
        Some(index) => (&input[..index], &input[index..]),
        None => (input, "/dns-query"),
    };

    let path = if raw_path.is_empty() || raw_path == "/" {
        "/dns-query".to_string()
    } else {
        raw_path.to_string()
    };

    let (host, port) = parse_host_and_port(host_part);

    ParsedDnsConfig {
        kind: "https".to_string(),
        server: host,
        server_port: port,
        path: Some(path),
    }
}

fn parse_host_port_dns(input: &str, kind: &str) -> ParsedDnsConfig {
    let clean = input.trim_end_matches('/');
    let (host, port) = parse_host_and_port(clean);

    ParsedDnsConfig {
        kind: kind.to_string(),
        server: host,
        server_port: port,
        path: None,
    }
}

/// `host` or `host:port`, with IPv6 handled through `[...]` brackets.
fn parse_host_and_port(input: &str) -> (String, Option<u16>) {
    let str = input.trim();

    if let Some(rest) = str.strip_prefix('[') {
        if let Some((ipv6_host, remainder)) = rest.split_once(']') {
            if let Some(port_str) = remainder.strip_prefix(':') {
                if let Ok(port) = port_str.parse::<u16>() {
                    if port > 0 {
                        return (ipv6_host.to_string(), Some(port));
                    }
                }
            }
            return (ipv6_host.to_string(), None);
        }
    }

    if let Some((host, port_str)) = str.rsplit_once(':') {
        // Only a single colon means host:port; raw IPv6 stays untouched.
        if !host.contains(':') {
            if let Ok(port) = port_str.parse::<u16>() {
                if port > 0 {
                    return (host.to_string(), Some(port));
                }
            }
        }
    }

    (str.to_string(), None)
}

pub use crate::parser::dns::{encryption_label, normalize_encryption, supported_encryption};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_addresses() {
        let parsed = parse_custom_dns_address("1.1.1.1", true);
        assert_eq!(parsed.kind, "https");
        assert_eq!(parsed.server, "1.1.1.1");
        assert_eq!(parsed.server_port, None);
        assert_eq!(parsed.path.as_deref(), Some("/dns-query"));

        let parsed = parse_custom_dns_address("1.1.1.1", false);
        assert_eq!(parsed.kind, "udp");

        let parsed = parse_custom_dns_address("8.8.8.8:53", false);
        assert_eq!(parsed.server, "8.8.8.8");
        assert_eq!(parsed.server_port, Some(53));

        let parsed = parse_custom_dns_address("dns.example:853", false);
        assert_eq!(parsed.kind, "tls");
    }

    #[test]
    fn parses_schemes() {
        let parsed = parse_custom_dns_address("https://dns.google/dns-query", true);
        assert_eq!(parsed.kind, "https");
        assert_eq!(parsed.server, "dns.google");
        assert_eq!(parsed.path.as_deref(), Some("/dns-query"));

        let parsed = parse_custom_dns_address("tls://dns.google", true);
        assert_eq!(parsed.kind, "tls");

        let parsed = parse_custom_dns_address("dot://dns.quad9.net", true);
        assert_eq!(parsed.kind, "tls");
        assert_eq!(parsed.server, "dns.quad9.net");

        let parsed = parse_custom_dns_address("doq://dns.adguard.com", true);
        assert_eq!(parsed.kind, "quic");

        let parsed = parse_custom_dns_address("h3://dns.adguard.com/dns-query", true);
        assert_eq!(parsed.kind, "h3");
    }

    #[test]
    fn parses_ipv6() {
        let parsed = parse_custom_dns_address("[2606:4700:4700::1111]:443", true);
        assert_eq!(parsed.server, "2606:4700:4700::1111");
        assert_eq!(parsed.server_port, Some(443));
        assert_eq!(parsed.kind, "https");
    }

    #[test]
    fn defaults_on_empty_input() {
        let parsed = parse_custom_dns_address("", true);
        assert_eq!(parsed.server, "1.1.1.1");
        assert_eq!(parsed.kind, "https");
    }

    #[test]
    fn type_labels() {
        assert_eq!(
            parse_custom_dns_address("https://1.1.1.1/dns-query", true).type_label(),
            "DoH"
        );
        assert_eq!(
            parse_custom_dns_address("tls://1.1.1.1", true).type_label(),
            "DoT"
        );
        assert_eq!(
            parse_custom_dns_address("1.1.1.1", false).type_label(),
            "UDP"
        );
    }

    #[test]
    fn provider_encryption_support() {
        assert_eq!(supported_encryption("cloudflare"), &["doh", "dot"]);
        assert_eq!(supported_encryption("adguard"), &["doh", "dot", "doq"]);
        assert_eq!(normalize_encryption("cloudflare", "doq"), "doh");
        assert_eq!(normalize_encryption("adguard", "doq"), "doq");
        assert_eq!(encryption_label("doq"), "DoQ");
    }

    #[test]
    fn resolves_provider_addresses() {
        use crate::parser::dns::provider_address;

        assert_eq!(provider_address("cloudflare", "dot", ""), "tls://1.1.1.1");
        assert_eq!(
            provider_address("adguard", "doq", ""),
            "quic://dns.adguard-dns.com"
        );
        assert_eq!(
            provider_address("google", "doh", ""),
            "https://dns.google/dns-query"
        );
        assert_eq!(
            provider_address("custom", "doh", "  tls://dns.example  "),
            "tls://dns.example"
        );
        assert_eq!(provider_address("auto", "doh", ""), "");
    }
}
