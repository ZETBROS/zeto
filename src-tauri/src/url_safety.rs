use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const METADATA_HOSTNAMES: &[&str] = &[
    "metadata.google.internal",
    "metadata.goog",
    "metadata.tencentyun.com",
    "instance-data",
];

const METADATA_IPV4: &[Ipv4Addr] = &[
    Ipv4Addr::new(169, 254, 169, 254),
    Ipv4Addr::new(169, 254, 170, 2),
    Ipv4Addr::new(100, 100, 100, 200),
];

const METADATA_IPV6: &[Ipv6Addr] = &[
    Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254), // fd00:ec2::254
];

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "access_token",
    "api_key",
    "apikey",
    "auth_token",
    "client_secret",
    "password",
    "secret",
    "token",
    "sig",
    "x-amz-signature",
    "x-amz-security-token",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UrlPolicy {
    pub allow_loopback: bool,
    pub allow_private_ips: bool,
    pub allowed_domains: Vec<String>,
    pub blocked_domains: Vec<String>,
}

/// Validates an outbound HTTP/HTTPS URL against scheme, credential, SSRF/IP,
/// cloud metadata, and subdomain-safe domain allowlist/denylist policies.
pub fn validate_outbound_url(raw_url: &str, policy: &UrlPolicy) -> Result<String, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("URL must not be empty.".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("URL must not contain control characters.".to_string());
    }

    let scheme_end = trimmed
        .find("://")
        .ok_or_else(|| "URL must include an explicit http:// or https:// scheme.".to_string())?;
    let scheme_raw = &trimmed[..scheme_end];
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!(
            "Disallowed URL scheme '{scheme_raw}'. Only http and https are permitted."
        ));
    }

    let after_scheme = &trimmed[scheme_end + 3..];
    if after_scheme.is_empty() {
        return Err("URL is missing a host.".to_string());
    }

    let authority_end = after_scheme
        .find(|c| matches!(c, '/' | '?' | '#'))
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];

    if authority.is_empty() {
        return Err("URL authority (host) must not be empty.".to_string());
    }
    if authority.chars().any(|c| c.is_whitespace()) {
        return Err("URL authority must not contain whitespace.".to_string());
    }
    if authority.contains('\\') {
        return Err("URL authority must not contain backslashes.".to_string());
    }
    if authority.contains('@') {
        return Err("Embedded credentials (user:pass@) are not allowed in outbound URLs.".to_string());
    }

    let host_raw = parse_authority_host(authority)?;
    if host_raw.is_empty() {
        return Err("URL host must not be empty.".to_string());
    }
    if host_raw.contains('%') {
        return Err("Percent-encoding or zone identifiers are not allowed in URL hosts.".to_string());
    }

    if let Some(ip) = parse_host_ip(&host_raw)? {
        validate_ip(ip, policy)?;
        validate_ip_against_domain_lists(ip, policy)?;
    } else {
        let host = normalize_domain(&host_raw);
        validate_hostname(&host, policy)?;
    }

    Ok(format!("{scheme}://{after_scheme}"))
}

/// Redacts embedded `user:pass@` / `user@` credentials and known secret query
/// parameters from a URL string before logging or displaying it.
pub fn redact_url_credentials(raw_url: &str) -> String {
    let Some(scheme_end) = raw_url.find("://") else {
        return raw_url.to_string();
    };
    let scheme = &raw_url[..scheme_end];
    if !is_valid_scheme(scheme) {
        return raw_url.to_string();
    }

    let after_scheme = &raw_url[scheme_end + 3..];
    let authority_end = after_scheme
        .find(|c| matches!(c, '/' | '?' | '#'))
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];
    let tail = &after_scheme[authority_end..];

    let redacted_authority = if let Some(at_pos) = authority.rfind('@') {
        format!("[REDACTED]@{}", &authority[at_pos + 1..])
    } else {
        authority.to_string()
    };

    let redacted_tail = redact_sensitive_query(tail);
    format!("{scheme}://{redacted_authority}{redacted_tail}")
}

fn is_valid_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn redact_sensitive_query(tail: &str) -> String {
    let Some(q_idx) = tail.find('?') else {
        return tail.to_string();
    };
    let path = &tail[..q_idx];
    let after_q = &tail[q_idx + 1..];
    let (query, fragment) = match after_q.find('#') {
        Some(f_idx) => (&after_q[..f_idx], &after_q[f_idx..]),
        None => (after_q, ""),
    };
    if query.is_empty() {
        return tail.to_string();
    }

    let parts: Vec<String> = query
        .split('&')
        .map(|pair| {
            let Some(eq_idx) = pair.find('=') else {
                return pair.to_string();
            };
            let key = &pair[..eq_idx];
            let lower_key = key.to_ascii_lowercase();
            if SENSITIVE_QUERY_KEYS.contains(&lower_key.as_str()) {
                format!("{key}=[REDACTED]")
            } else {
                pair.to_string()
            }
        })
        .collect();
    format!("{path}?{}{fragment}", parts.join("&"))
}

fn parse_authority_host(authority: &str) -> Result<String, String> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let close_idx = after_open
            .find(']')
            .ok_or_else(|| "Unclosed IPv6 bracket in URL host.".to_string())?;
        let ipv6_str = &after_open[..close_idx];
        let remainder = &after_open[close_idx + 1..];
        if !remainder.is_empty() {
            let port_str = remainder
                .strip_prefix(':')
                .ok_or_else(|| "Unexpected characters after IPv6 host bracket.".to_string())?;
            validate_port(port_str)?;
        }
        if ipv6_str.contains('%') {
            return Err("IPv6 zone identifiers are not allowed in outbound URLs.".to_string());
        }
        let parsed: Ipv6Addr = ipv6_str
            .parse()
            .map_err(|_| format!("Invalid IPv6 address in URL: '{ipv6_str}'."))?;
        return Ok(format!("[{parsed}]"));
    }

    if let Some(colon_idx) = authority.find(':') {
        let host = &authority[..colon_idx];
        let port_str = &authority[colon_idx + 1..];
        if port_str.contains(':') {
            return Err("Unbracketed IPv6 literal is not valid in URLs.".to_string());
        }
        validate_port(port_str)?;
        Ok(host.to_string())
    } else {
        Ok(authority.to_string())
    }
}

fn validate_port(port_str: &str) -> Result<u16, String> {
    if port_str.is_empty() {
        return Err("URL port must not be empty after ':'.".to_string());
    }
    if !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("Invalid URL port '{port_str}'."));
    }
    let port: u16 = port_str
        .parse()
        .map_err(|_| format!("URL port out of range: '{port_str}'."))?;
    if port == 0 {
        return Err("URL port 0 is not allowed.".to_string());
    }
    Ok(port)
}

fn parse_host_ip(host_raw: &str) -> Result<Option<IpAddr>, String> {
    if let Some(inner) = host_raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let v6: Ipv6Addr = inner
            .parse()
            .map_err(|_| format!("Invalid IPv6 address '{inner}'."))?;
        return Ok(Some(IpAddr::V6(v6)));
    }

    let stripped = host_raw.strip_suffix('.').unwrap_or(host_raw);
    if let Ok(v4) = stripped.parse::<Ipv4Addr>() {
        return Ok(Some(IpAddr::V4(v4)));
    }
    if let Some(v4) = parse_obfuscated_ipv4(stripped)? {
        return Ok(Some(IpAddr::V4(v4)));
    }
    Ok(None)
}

/// Parses BSD `inet_aton` style obfuscated IPv4 literals (decimal integer,
/// octal, hex, or short 2/3-part dotted forms) so they cannot bypass IP filters.
fn parse_obfuscated_ipv4(host: &str) -> Result<Option<Ipv4Addr>, String> {
    if host.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return Ok(None);
    }

    let last = parts[parts.len() - 1];
    let last_looks_numeric = !last.is_empty()
        && (last.bytes().all(|b| b.is_ascii_digit())
            || last.starts_with("0x")
            || last.starts_with("0X"));
    if !last_looks_numeric {
        return Ok(None);
    }

    let mut nums = Vec::with_capacity(parts.len());
    for part in &parts {
        match parse_ipv4_part(part) {
            Some(n) => nums.push(n),
            None => {
                return Err(format!("Malformed or obfuscated numeric host '{host}'."));
            }
        }
    }

    let addr_u32: u32 = match nums.as_slice() {
        [a] => *a,
        [a, b] if *a <= 0xff && *b <= 0x00ff_ffff => (a << 24) | b,
        [a, b, c] if *a <= 0xff && *b <= 0xff && *c <= 0xffff => (a << 24) | (b << 16) | c,
        [a, b, c, d] if *a <= 0xff && *b <= 0xff && *c <= 0xff && *d <= 0xff => {
            (a << 24) | (b << 16) | (c << 8) | d
        }
        _ => {
            return Err(format!("Out-of-range obfuscated IPv4 host '{host}'."));
        }
    };
    Ok(Some(Ipv4Addr::from(addr_u32)))
}

fn parse_ipv4_part(part: &str) -> Option<u32> {
    if part.is_empty() {
        return None;
    }
    if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return u32::from_str_radix(hex, 16).ok();
    }
    if part.len() > 1 && part.starts_with('0') {
        if !part.bytes().all(|b| matches!(b, b'0'..=b'7')) {
            return None;
        }
        return u32::from_str_radix(part, 8).ok();
    }
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<u32>().ok()
}

fn validate_ip(ip: IpAddr, policy: &UrlPolicy) -> Result<(), String> {
    match ip {
        IpAddr::V4(v4) => validate_ipv4(v4, policy),
        IpAddr::V6(v6) => validate_ipv6(v6, policy),
    }
}

fn validate_ipv4(v4: Ipv4Addr, policy: &UrlPolicy) -> Result<(), String> {
    let oct = v4.octets();
    if METADATA_IPV4.contains(&v4) {
        return Err(format!("Blocked cloud metadata IP address: {v4}."));
    }
    if oct[0] == 0 {
        return Err(format!("Blocked unspecified IPv4 range: {v4}."));
    }
    if v4.is_broadcast() {
        return Err(format!("Blocked broadcast IPv4 address: {v4}."));
    }
    if v4.is_multicast() || oct[0] >= 240 {
        return Err(format!("Blocked multicast/reserved IPv4 address: {v4}."));
    }
    if v4.is_loopback() {
        if !policy.allow_loopback {
            return Err(format!("Blocked loopback IPv4 address: {v4}."));
        }
        return Ok(());
    }
    if v4.is_link_local() {
        if !policy.allow_private_ips {
            return Err(format!("Blocked link-local IPv4 address: {v4}."));
        }
        return Ok(());
    }
    let is_cgnat = oct[0] == 100 && (64..=127).contains(&oct[1]);
    if v4.is_private() || is_cgnat {
        if !policy.allow_private_ips {
            return Err(format!("Blocked private IPv4 address: {v4}."));
        }
        return Ok(());
    }
    Ok(())
}

fn validate_ip_against_domain_lists(ip: IpAddr, policy: &UrlPolicy) -> Result<(), String> {
    let ip_str = ip.to_string().to_ascii_lowercase();
    for blocked in &policy.blocked_domains {
        let norm = normalize_domain(blocked);
        if !norm.is_empty() && norm == ip_str {
            return Err(format!("IP address '{ip_str}' is blocked by policy rule '{norm}'."));
        }
    }
    if !policy.allowed_domains.is_empty() {
        let allowed = policy.allowed_domains.iter().any(|entry| {
            let norm = normalize_domain(entry);
            !norm.is_empty() && norm == ip_str
        });
        if !allowed {
            return Err(format!(
                "IP literal '{ip_str}' is not in the allowed domains list."
            ));
        }
    }
    Ok(())
}

fn validate_ipv6(v6: Ipv6Addr, policy: &UrlPolicy) -> Result<(), String> {
    if METADATA_IPV6.contains(&v6) {
        return Err(format!("Blocked cloud metadata IPv6 address: {v6}."));
    }
    if v6.is_unspecified() {
        return Err(format!("Blocked unspecified IPv6 address: {v6}."));
    }
    if v6.is_loopback() {
        if !policy.allow_loopback {
            return Err(format!("Blocked loopback IPv6 address: {v6}."));
        }
        return Ok(());
    }
    if let Some(mapped) = v6.to_ipv4_mapped() {
        return validate_ipv4(mapped, policy)
            .map_err(|e| format!("Blocked IPv4-mapped IPv6 ({v6}): {e}"));
    }
    let seg = v6.segments();
    // IPv4-translated address ::ffff:0:a.b.c.d (RFC 2765, ::ffff:0:0/96)
    if seg[0..4] == [0; 4] && seg[4] == 0xffff && seg[5] == 0 {
        let embedded = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            (seg[6] & 0xff) as u8,
            (seg[7] >> 8) as u8,
            (seg[7] & 0xff) as u8,
        );
        return validate_ipv4(embedded, policy)
            .map_err(|e| format!("Blocked IPv4-translated IPv6 ({v6}): {e}"));
    }
    // Deprecated IPv4-compatible IPv6 ::a.b.c.d
    if seg[0..6] == [0; 6] {
        let embedded = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            (seg[6] & 0xff) as u8,
            (seg[7] >> 8) as u8,
            (seg[7] & 0xff) as u8,
        );
        return validate_ipv4(embedded, policy)
            .map_err(|e| format!("Blocked IPv4-compatible IPv6 ({v6}): {e}"));
    }
    // Local-use NAT64 prefix 64:ff9b:1::/48 (RFC 8215)
    if seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2] == 0x0001 {
        if !policy.allow_private_ips {
            return Err(format!("Blocked local NAT64 IPv6 address: {v6}."));
        }
        return Ok(());
    }
    // NAT64 well-known prefix 64:ff9b::/96
    if seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2..6] == [0; 4] {
        let embedded = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            (seg[6] & 0xff) as u8,
            (seg[7] >> 8) as u8,
            (seg[7] & 0xff) as u8,
        );
        return validate_ipv4(embedded, policy)
            .map_err(|e| format!("Blocked NAT64 IPv6 ({v6}): {e}"));
    }
    // 6to4 prefix 2002::/16
    if seg[0] == 0x2002 {
        let embedded = Ipv4Addr::new(
            (seg[1] >> 8) as u8,
            (seg[1] & 0xff) as u8,
            (seg[2] >> 8) as u8,
            (seg[2] & 0xff) as u8,
        );
        return validate_ipv4(embedded, policy)
            .map_err(|e| format!("Blocked 6to4 IPv6 ({v6}): {e}"));
    }
    // Teredo prefix 2001:0000::/32 (client IPv4 is bitwise-inverted in last 32 bits)
    if seg[0] == 0x2001 && seg[1] == 0 {
        let client_ip = Ipv4Addr::new(
            !(seg[6] >> 8) as u8,
            !(seg[6] & 0xff) as u8,
            !(seg[7] >> 8) as u8,
            !(seg[7] & 0xff) as u8,
        );
        return validate_ipv4(client_ip, policy)
            .map_err(|e| format!("Blocked Teredo IPv6 ({v6}): {e}"));
    }
    if v6.is_multicast() {
        return Err(format!("Blocked multicast IPv6 address: {v6}."));
    }
    // Link-local fe80::/10
    if (seg[0] & 0xffc0) == 0xfe80 {
        if !policy.allow_private_ips {
            return Err(format!("Blocked link-local IPv6 address: {v6}."));
        }
        return Ok(());
    }
    // Deprecated site-local fec0::/10
    if (seg[0] & 0xffc0) == 0xfec0 {
        if !policy.allow_private_ips {
            return Err(format!("Blocked site-local IPv6 address: {v6}."));
        }
        return Ok(());
    }
    // Unique local fc00::/7
    if (seg[0] & 0xfe00) == 0xfc00 {
        if !policy.allow_private_ips {
            return Err(format!("Blocked private (ULA) IPv6 address: {v6}."));
        }
        return Ok(());
    }
    Ok(())
}

fn validate_hostname(host: &str, policy: &UrlPolicy) -> Result<(), String> {
    if host.is_empty() || host.starts_with('.') || host.contains("..") {
        return Err(format!("Invalid URL hostname '{host}'."));
    }
    // Reject non-ASCII / IDNA / fullwidth characters to prevent UTS#46 SSRF normalization bypasses.
    if !host
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
    {
        return Err(format!(
            "Invalid URL hostname '{host}': only ASCII letters, digits, hyphens, and dots are allowed."
        ));
    }
    for meta in METADATA_HOSTNAMES {
        if domain_matches(host, meta) {
            return Err(format!("Blocked cloud metadata hostname: {host}."));
        }
    }
    if domain_matches(host, "localhost") {
        if !policy.allow_loopback {
            return Err(format!("Blocked loopback hostname: {host}."));
        }
    }
    for blocked in &policy.blocked_domains {
        let norm = normalize_domain(blocked);
        if !norm.is_empty() && domain_matches(host, &norm) {
            return Err(format!("Domain '{host}' is blocked by policy rule '{norm}'."));
        }
    }
    if !policy.allowed_domains.is_empty() {
        let allowed = policy.allowed_domains.iter().any(|entry| {
            let norm = normalize_domain(entry);
            !norm.is_empty() && domain_matches(host, &norm)
        });
        if !allowed {
            return Err(format!("Domain '{host}' is not in the allowed domains list."));
        }
    }
    Ok(())
}

fn normalize_domain(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    while let Some(stripped) = s.strip_prefix("*.") {
        s = stripped.to_string();
    }
    let s = s.trim_start_matches('.').trim_end_matches('.');
    s.to_string()
}

fn domain_matches(host: &str, pattern: &str) -> bool {
    if host == pattern {
        return true;
    }
    host.len() > pattern.len()
        && host.ends_with(pattern)
        && host.as_bytes()[host.len() - pattern.len() - 1] == b'.'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_public_http_and_https() {
        let policy = UrlPolicy::default();
        assert_eq!(
            validate_outbound_url("HTTPS://api.example.com/v1/items?page=2", &policy).unwrap(),
            "https://api.example.com/v1/items?page=2"
        );
        assert_eq!(
            validate_outbound_url("http://example.com/", &policy).unwrap(),
            "http://example.com/"
        );
    }

    #[test]
    fn blocks_dangerous_schemes_and_credentials() {
        let policy = UrlPolicy::default();
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "ftp://example.com/file",
            "gopher://127.0.0.1:6379/",
            "//example.com/path",
            "https://user:pass@example.com/secret",
            "https://token@example.com/",
            "https://evil.com\\@example.com/",
            "https://example.com/a\r\nb",
            "",
        ] {
            assert!(
                validate_outbound_url(bad, &policy).is_err(),
                "expected error for {bad}"
            );
        }
    }

    #[test]
    fn blocks_metadata_and_private_ranges_even_when_obfuscated() {
        let strict = UrlPolicy::default();
        for bad in [
            "http://169.254.169.254/latest/meta-data/",
            "http://169.254.170.2/v2/credentials",
            "http://100.100.100.200/latest/meta-data/",
            "http://[fd00:ec2::254]/latest/meta-data/",
            "http://metadata.google.internal/computeMetadata/v1/",
            "http://metadata.google.internal./computeMetadata/v1/",
            "http://sub.metadata.goog/",
            "http://127.0.0.1:8080/",
            "http://localhost:3000/",
            "http://api.localhost/",
            "http://10.0.0.1/",
            "http://172.16.5.4/",
            "http://192.168.1.1/",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://0.1.2.3/",
            "http://255.255.255.255/",
            "http://224.0.0.1/",
            "http://[::1]/",
            "http://[::]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://[fd12:3456::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:169.254.169.254]/",
            "http://[::ffff:a9fe:a9fe]/",
            "http://[::127.0.0.1]/",
            "http://[64:ff9b::169.254.169.254]/",
            "http://[2002:a9fe:a9fe::1]/",
            // Obfuscated IPv4
            "http://2852039166/",
            "http://0xa9fea9fe/",
            "http://0251.0376.0251.0376/",
            "http://127.1/",
            "http://0x7f.0.0.1/",
            "http://2130706433/",
            "http://[fe80::1%eth0]/",
            "http://127.0.0.1:0/",
            "http://127.0.0.1:99999/",
        ] {
            assert!(
                validate_outbound_url(bad, &strict).is_err(),
                "expected SSRF block for {bad}"
            );
        }

        // Metadata remains blocked even if allow_private_ips and allow_loopback are true.
        let permissive = UrlPolicy {
            allow_loopback: true,
            allow_private_ips: true,
            ..Default::default()
        };
        assert!(validate_outbound_url("http://127.0.0.1:8080/health", &permissive).is_ok());
        assert!(validate_outbound_url("http://localhost:11434/api/tags", &permissive).is_ok());
        assert!(validate_outbound_url("http://[::1]:8080/", &permissive).is_ok());
        assert!(validate_outbound_url("http://192.168.1.50/", &permissive).is_ok());
        assert!(validate_outbound_url("http://169.254.169.254/latest/", &permissive).is_err());
        assert!(validate_outbound_url("http://[fd00:ec2::254]/", &permissive).is_err());
        assert!(validate_outbound_url("http://metadata.google.internal/", &permissive).is_err());
    }

    #[test]
    fn enforces_subdomain_safe_allowlist_and_denylist() {
        let policy = UrlPolicy {
            allowed_domains: vec!["example.com".to_string()],
            blocked_domains: vec!["admin.example.com".to_string()],
            ..Default::default()
        };
        assert!(validate_outbound_url("https://example.com/ok", &policy).is_ok());
        assert!(validate_outbound_url("https://api.example.com/ok", &policy).is_ok());
        assert!(validate_outbound_url("https://a.b.example.com/ok", &policy).is_ok());
        assert!(validate_outbound_url("https://admin.example.com/", &policy).is_err());
        assert!(validate_outbound_url("https://sub.admin.example.com/", &policy).is_err());
        // Must NOT match naive contains/suffix without dot boundary.
        assert!(validate_outbound_url("https://evil-example.com/", &policy).is_err());
        assert!(validate_outbound_url("https://notexample.com/", &policy).is_err());
        assert!(validate_outbound_url("https://example.com.evil.org/", &policy).is_err());
        // Public IP literal must NOT bypass non-empty allowed_domains.
        assert!(validate_outbound_url("https://1.2.3.4/", &policy).is_err());
        assert!(validate_outbound_url("https://[2606:2800:220:1:248:1893:25c8:1946]/", &policy).is_err());

        // Unicode / fullwidth / ideographic-dot SSRF bypasses must be rejected.
        for uni in [
            "http://169\u{3002}254\u{3002}169\u{3002}254/",
            "http://metadata\u{3002}google\u{3002}internal/",
            "http://\u{ff11}\u{ff12}\u{ff17}\u{ff0e}\u{ff10}\u{ff0e}\u{ff10}\u{ff0e}\u{ff11}/",
            "http://[::ffff:0:169.254.169.254]/",
            "http://[64:ff9b:1::1]/",
            "http://[fec0::1]/",
        ] {
            assert!(
                validate_outbound_url(uni, &UrlPolicy::default()).is_err(),
                "expected block for {uni}"
            );
        }
    }

    #[test]
    fn redacts_userinfo_and_secret_query_params() {
        assert_eq!(
            redact_url_credentials("https://alice:s3cr3t@api.example.com/v1?page=2"),
            "https://[REDACTED]@api.example.com/v1?page=2"
        );
        assert_eq!(
            redact_url_credentials("https://user:p@ss@example.com/path"),
            "https://[REDACTED]@example.com/path"
        );
        assert_eq!(
            redact_url_credentials("https://example.com/hook?token=abc123&mode=fast#top"),
            "https://example.com/hook?token=[REDACTED]&mode=fast#top"
        );
        assert_eq!(
            redact_url_credentials("https://example.com/public?q=rust"),
            "https://example.com/public?q=rust"
        );
        assert_eq!(redact_url_credentials("not-a-url"), "not-a-url");
    }
}
