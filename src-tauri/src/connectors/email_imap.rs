use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EmailConnectorConfig {
    pub imap_host: String,
    #[serde(default = "default_imap_port")]
    pub imap_port: u16,
    #[serde(default = "default_true")]
    pub imap_tls: bool,
    pub smtp_host: String,
    #[serde(default = "default_smtp_port")]
    pub smtp_port: u16,
    #[serde(default = "default_true")]
    pub smtp_tls: bool,
    pub username: String,
    pub password: String,
    pub from_address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<String>,
    #[serde(default)]
    pub allowed_senders: Vec<String>,
}

impl fmt::Debug for EmailConnectorConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmailConnectorConfig")
            .field("imap_host", &self.imap_host)
            .field("imap_port", &self.imap_port)
            .field("imap_tls", &self.imap_tls)
            .field("smtp_host", &self.smtp_host)
            .field("smtp_port", &self.smtp_port)
            .field("smtp_tls", &self.smtp_tls)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("from_address", &self.from_address)
            .field("mailbox", &self.mailbox)
            .field("allowed_senders", &self.allowed_senders)
            .finish()
    }
}

fn default_imap_port() -> u16 {
    993
}

fn default_smtp_port() -> u16 {
    465
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct EmailHeaders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default)]
    pub raw: Vec<(String, String)>,
}

fn reject_header_injection(field: &str, value: &str) -> Result<(), String> {
    if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(format!("{field} must not contain CR, LF, or NUL bytes."));
    }
    Ok(())
}

fn validate_hostname(field: &str, raw: &str) -> Result<String, String> {
    reject_header_injection(field, raw)?;
    let clean = raw.trim();
    if clean.is_empty() {
        return Err(format!("{field} is required."));
    }
    if clean.contains("://") || clean.chars().any(char::is_whitespace) {
        return Err(format!("{field} must be a bare hostname or IP address."));
    }
    Ok(clean.to_string())
}

/// Extract and normalize a bare email address from `"Display Name <user@example.com>"` or `"user@example.com"`.
pub fn extract_email_address(raw: &str) -> Option<String> {
    if raw.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lt_count = trimmed.bytes().filter(|b| *b == b'<').count();
    let gt_count = trimmed.bytes().filter(|b| *b == b'>').count();
    if lt_count > 1 || gt_count > 1 || lt_count != gt_count {
        return None;
    }
    let candidate = if lt_count == 1 {
        let lt = trimmed.find('<')?;
        let gt = trimmed.find('>')?;
        if lt >= gt || !trimmed[gt + 1..].trim().is_empty() {
            return None;
        }
        trimmed[lt + 1..gt].trim()
    } else {
        trimmed.trim_matches('"').trim()
    };
    if candidate.is_empty()
        || candidate
            .bytes()
            .any(|b| matches!(b, b' ' | b'\t' | b'<' | b'>' | b',' | b';' | b'"'))
    {
        return None;
    }
    let mut parts = candidate.split('@');
    let local = parts.next()?;
    let domain = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if local.is_empty() || domain.len() < 3 {
        return None;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return None;
    }
    Some(format!(
        "{}@{}",
        local.to_ascii_lowercase(),
        domain.to_ascii_lowercase()
    ))
}

fn is_valid_allowlist_entry(entry: &str) -> bool {
    if entry == "*" {
        return true;
    }
    if extract_email_address(entry).is_some() {
        return true;
    }
    let domain = entry.strip_prefix('@').unwrap_or(entry);
    !domain.contains('@')
        && !domain.chars().any(char::is_whitespace)
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
}

/// Validate and normalize an `EmailConnectorConfig`.
pub fn validate_email_config(cfg: &EmailConnectorConfig) -> Result<EmailConnectorConfig, String> {
    let imap_host = validate_hostname("IMAP host", &cfg.imap_host)?;
    let smtp_host = validate_hostname("SMTP host", &cfg.smtp_host)?;
    if cfg.imap_port == 0 {
        return Err("IMAP port must be between 1 and 65535.".to_string());
    }
    if cfg.smtp_port == 0 {
        return Err("SMTP port must be between 1 and 65535.".to_string());
    }
    reject_header_injection("Email username", &cfg.username)?;
    let username = cfg.username.trim();
    if username.is_empty() {
        return Err("Email username is required.".to_string());
    }
    reject_header_injection("Email password", &cfg.password)?;
    if cfg.password.is_empty() {
        return Err("Email password is required.".to_string());
    }
    let from_address = extract_email_address(&cfg.from_address)
        .ok_or_else(|| "From address must be a valid email address.".to_string())?;
    let mailbox = match cfg.mailbox.as_deref() {
        None => Some("INBOX".to_string()),
        Some(raw) => {
            reject_header_injection("IMAP mailbox", raw)?;
            let clean = raw.trim();
            if clean.is_empty() {
                Some("INBOX".to_string())
            } else {
                Some(clean.to_string())
            }
        }
    };
    let mut allowed_senders = Vec::new();
    for raw in &cfg.allowed_senders {
        reject_header_injection("Allowed sender", raw)?;
        let clean = raw.trim().to_ascii_lowercase();
        if clean.is_empty() {
            continue;
        }
        if !is_valid_allowlist_entry(&clean) {
            return Err(format!(
                "Invalid email allowed sender entry '{clean}'; use an email address, @domain.tld, or *."
            ));
        }
        if !allowed_senders.contains(&clean) {
            allowed_senders.push(clean);
        }
    }

    Ok(EmailConnectorConfig {
        imap_host,
        imap_port: cfg.imap_port,
        imap_tls: cfg.imap_tls,
        smtp_host,
        smtp_port: cfg.smtp_port,
        smtp_tls: cfg.smtp_tls,
        username: username.to_string(),
        password: cfg.password.clone(),
        from_address,
        mailbox,
        allowed_senders,
    })
}

fn split_address_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Parse an RFC 5322 header block, unfolding continuation lines.
pub fn parse_email_headers(raw_headers: &str) -> EmailHeaders {
    let normalized = raw_headers.replace("\r\n", "\n");
    let mut unfolded: Vec<String> = Vec::new();
    for line in normalized.split('\n') {
        if line.is_empty() {
            break;
        }
        if (line.starts_with(' ') || line.starts_with('\t')) && !unfolded.is_empty() {
            if let Some(last) = unfolded.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
            }
        } else {
            unfolded.push(line.to_string());
        }
    }

    let mut out = EmailHeaders::default();
    for line in unfolded {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        let val: String = v
            .trim()
            .chars()
            .filter(|c| *c != '\r' && *c != '\n' && *c != '\0')
            .collect();
        match key.as_str() {
            "from" => out.from = Some(val.clone()),
            "to" => out.to.extend(split_address_list(&val)),
            "cc" => out.cc.extend(split_address_list(&val)),
            "subject" => out.subject = Some(val.clone()),
            "message-id" => out.message_id = Some(val.clone()),
            "in-reply-to" => out.in_reply_to = Some(val.clone()),
            "references" => out.references = Some(val.clone()),
            "date" => out.date = Some(val.clone()),
            _ => {}
        }
        out.raw.push((key, val));
    }
    out
}

/// Check if an incoming `From` header matches the configured email allowlist.
/// Empty allowlist permits all; non-empty requires exact email, `@domain`, `domain`, or `*`.
pub fn is_sender_allowed(allowed_senders: &[String], from_header: &str) -> bool {
    let entries: Vec<String> = allowed_senders
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if entries.is_empty() {
        return true;
    }
    let Some(email) = extract_email_address(from_header) else {
        return false;
    };
    let sender_domain = email.split_once('@').map(|(_, d)| d).unwrap_or("");
    for rule in entries {
        if rule == "*" || rule == email {
            return true;
        }
        let rule_domain = rule.strip_prefix('@').unwrap_or(&rule);
        if !rule_domain.contains('@') && !sender_domain.is_empty() && sender_domain == rule_domain {
            return true;
        }
    }
    false
}

/// Apply RFC 5321 §4.5.2 dot-stuffing to a CRLF-normalized SMTP message body before raw `DATA` send.
pub fn dot_stuff_smtp_body(body: &str) -> String {
    body.split("\r\n")
        .map(|line| {
            if line.starts_with('.') {
                format!(".{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// Build an RFC 5322 plain-text reply with strict CRLF/NUL header-injection rejection.
/// Note: callers sending over raw SMTP `DATA` must apply `dot_stuff_smtp_body` to the body first.
pub fn build_rfc822_reply(
    from: &str,
    to: &str,
    subject: &str,
    in_reply_to: Option<&str>,
    references: Option<&str>,
    body: &str,
) -> Result<String, String> {
    reject_header_injection("From", from)?;
    reject_header_injection("To", to)?;
    reject_header_injection("Subject", subject)?;
    if let Some(v) = in_reply_to {
        reject_header_injection("In-Reply-To", v)?;
    }
    if let Some(v) = references {
        reject_header_injection("References", v)?;
    }

    let clean_from = extract_email_address(from)
        .ok_or_else(|| "From header must be a valid email address.".to_string())?;
    let clean_to = extract_email_address(to)
        .ok_or_else(|| "To header must be a valid email address.".to_string())?;

    let trimmed_subject = subject.trim();
    let final_subject = if trimmed_subject.is_empty() {
        "Re:".to_string()
    } else if trimmed_subject
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("re:"))
    {
        trimmed_subject.to_string()
    } else {
        format!("Re: {trimmed_subject}")
    };

    let from_domain = clean_from
        .split_once('@')
        .map(|(_, d)| d)
        .unwrap_or("localhost");
    let msg_id = format!("<{}.zeto@{from_domain}>", Uuid::new_v4());

    let mut msg = String::new();
    msg.push_str(&format!("From: {clean_from}\r\n"));
    msg.push_str(&format!("To: {clean_to}\r\n"));
    msg.push_str(&format!("Subject: {final_subject}\r\n"));
    msg.push_str(&format!("Message-ID: {msg_id}\r\n"));
    if let Some(irt) = in_reply_to.map(str::trim).filter(|s| !s.is_empty()) {
        msg.push_str(&format!("In-Reply-To: {irt}\r\n"));
    }
    if let Some(refs) = references.map(str::trim).filter(|s| !s.is_empty()) {
        msg.push_str(&format!("References: {refs}\r\n"));
    }
    msg.push_str("MIME-Version: 1.0\r\n");
    msg.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    msg.push_str("\r\n");

    let normalized_body = body.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n");
    msg.push_str(&normalized_body);
    if !normalized_body.ends_with("\r\n") {
        msg.push_str("\r\n");
    }
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_email_handles_display_names_and_rejects_bad_input() {
        assert_eq!(
            extract_email_address("Alice Example <Alice@Example.COM>"),
            Some("alice@example.com".into())
        );
        assert_eq!(
            extract_email_address("bob@sub.example.org"),
            Some("bob@sub.example.org".into())
        );
        assert_eq!(extract_email_address("alice@example.com\r\nBcc: x@y.com"), None);
        assert_eq!(extract_email_address("not-an-email"), None);
        assert_eq!(extract_email_address("a@b@c.com"), None);
        assert_eq!(extract_email_address("a@.example.com"), None);
        assert_eq!(
            extract_email_address("Bob <bob@evil.com> <alice@trusted.net>"),
            None
        );
        assert_eq!(extract_email_address("Alice <alice@example.com> extra"), None);
        assert_eq!(dot_stuff_smtp_body(".hello\r\nnormal\r\n..end\r\n"), "..hello\r\nnormal\r\n...end\r\n");
    }

    #[test]
    fn validate_email_config_redacts_password_and_checks_rules() {
        let cfg = EmailConnectorConfig {
            imap_host: "imap.example.org".into(),
            imap_port: 993,
            imap_tls: true,
            smtp_host: "smtp.example.org".into(),
            smtp_port: 465,
            smtp_tls: true,
            username: "bot@example.org".into(),
            password: "app-password-secret".into(),
            from_address: "Zeto <bot@example.org>".into(),
            mailbox: None,
            allowed_senders: vec!["@Example.ORG".into(), "admin@other.test".into()],
        };
        let valid = validate_email_config(&cfg).unwrap();
        assert_eq!(valid.from_address, "bot@example.org");
        assert_eq!(valid.mailbox.as_deref(), Some("INBOX"));
        assert_eq!(valid.allowed_senders, vec!["@example.org", "admin@other.test"]);
        let dbg = format!("{valid:?}");
        assert!(!dbg.contains("app-password-secret"));
        assert!(dbg.contains("[REDACTED]"));

        let mut bad = cfg;
        bad.imap_host = "imap.example.org\r\nX-Bad: 1".into();
        assert!(validate_email_config(&bad).is_err());
    }

    #[test]
    fn parse_headers_unfolds_continuations_and_stops_at_body() {
        let raw = concat!(
            "From: Alice <alice@example.org>\r\n",
            "To: bot@example.org, team@example.org\r\n",
            "Subject: Weekly status\r\n",
            " report summary\r\n",
            "Message-ID: <m1@example.org>\r\n",
            "\r\n",
            "Ignored: body text\r\n",
        );
        let h = parse_email_headers(raw);
        assert_eq!(h.from.as_deref(), Some("Alice <alice@example.org>"));
        assert_eq!(h.to, vec!["bot@example.org", "team@example.org"]);
        assert_eq!(h.subject.as_deref(), Some("Weekly status report summary"));
        assert_eq!(h.message_id.as_deref(), Some("<m1@example.org>"));
        assert!(!h.raw.iter().any(|(k, _)| k == "ignored"));
    }

    #[test]
    fn allowlist_matches_exact_email_or_exact_domain_only() {
        let rules = vec!["alice@example.org".into(), "@trusted.net".into()];
        assert!(is_sender_allowed(&[], "anyone@wherever.test"));
        assert!(is_sender_allowed(&rules, "Alice <alice@example.org>"));
        assert!(is_sender_allowed(&rules, "bob@trusted.net"));
        assert!(!is_sender_allowed(&rules, "eve@evil-trusted.net"));
        assert!(!is_sender_allowed(&rules, "mallory@example.org"));
        assert!(!is_sender_allowed(&rules, "garbage"));
    }

    #[test]
    fn build_rfc822_reply_blocks_header_injection() {
        let ok = build_rfc822_reply(
            "Zeto <bot@example.org>",
            "Alice <alice@example.org>",
            "Hello",
            Some("<m1@example.org>"),
            Some("<m0@example.org> <m1@example.org>"),
            "Line 1\nLine 2",
        )
        .unwrap();
        assert!(ok.contains("From: bot@example.org\r\n"));
        assert!(ok.contains("To: alice@example.org\r\n"));
        assert!(ok.contains("Subject: Re: Hello\r\n"));
        assert!(ok.contains("In-Reply-To: <m1@example.org>\r\n"));
        assert!(ok.ends_with("\r\n\r\nLine 1\r\nLine 2\r\n"));

        let utf8_subj = build_rfc822_reply(
            "bot@example.org",
            "alice@example.org",
            "école update",
            None,
            None,
            "ok",
        )
        .unwrap();
        assert!(utf8_subj.contains("Subject: Re: école update\r\n"));

        assert!(build_rfc822_reply(
            "bot@example.org",
            "alice@example.org",
            "Hi\r\nBcc: attacker@evil.test",
            None,
            None,
            "body",
        )
        .is_err());
        assert!(build_rfc822_reply(
            "bot@example.org\nX: 1",
            "alice@example.org",
            "Hi",
            None,
            None,
            "body",
        )
        .is_err());
        assert!(build_rfc822_reply(
            "bot@example.org",
            "alice@example.org",
            "Hi",
            Some("<m1>\r\nBcc: evil@x.test"),
            None,
            "body",
        )
        .is_err());
        assert!(build_rfc822_reply(
            "bot@example.org",
            "alice@example.org",
            "Hi",
            None,
            Some("<m1>\0evil"),
            "body",
        )
        .is_err());
    }
}
