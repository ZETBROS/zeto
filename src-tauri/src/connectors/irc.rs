use serde::{Deserialize, Serialize};
use std::fmt;

const MAX_IRC_LINE_BYTES: usize = 510; // Leaves 2 bytes for CRLF in RFC 2812 512-byte limit.
const MAX_IRC_NICK_LEN: usize = 32;
const MAX_IRC_CHANNEL_LEN: usize = 50;
const MAX_IRC_HOST_LEN: usize = 253;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IrcConfig {
    pub server: String,
    #[serde(default = "default_irc_port")]
    pub port: u16,
    #[serde(default = "default_true")]
    pub use_tls: bool,
    pub nick: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_password: Option<String>,
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default)]
    pub allowed_senders: Vec<String>,
}

impl fmt::Debug for IrcConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IrcConfig")
            .field("server", &self.server)
            .field("port", &self.port)
            .field("use_tls", &self.use_tls)
            .field("nick", &self.nick)
            .field("username", &self.username)
            .field("realname", &self.realname)
            .field(
                "server_password",
                &self.server_password.as_ref().map(|_| "[REDACTED]"),
            )
            .field("channels", &self.channels)
            .field("allowed_senders", &self.allowed_senders)
            .finish()
    }
}

fn default_irc_port() -> u16 {
    6697
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IrcMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    pub command: String,
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trailing: Option<String>,
}

fn reject_crlf_nul(field: &str, value: &str) -> Result<(), String> {
    if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(format!("{field} must not contain CR, LF, or NUL bytes."));
    }
    Ok(())
}

fn validate_nick(nick: &str) -> Result<String, String> {
    let clean = nick.trim();
    reject_crlf_nul("IRC nick", nick)?;
    if clean.is_empty() {
        return Err("IRC nick is required.".to_string());
    }
    if clean.len() > MAX_IRC_NICK_LEN {
        return Err(format!(
            "IRC nick exceeds maximum length of {MAX_IRC_NICK_LEN} characters."
        ));
    }
    let first = clean.as_bytes()[0];
    if first.is_ascii_digit() || matches!(first, b'-' | b'#' | b'&' | b':') {
        return Err("IRC nick starts with an invalid character.".to_string());
    }
    if !clean.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'[' | b']' | b'\\' | b'`' | b'^' | b'{' | b'}')
    }) {
        return Err("IRC nick contains disallowed characters.".to_string());
    }
    Ok(clean.to_string())
}

fn validate_channel(channel: &str) -> Result<String, String> {
    reject_crlf_nul("IRC channel", channel)?;
    let clean = channel.trim();
    if clean.len() < 2 || clean.len() > MAX_IRC_CHANNEL_LEN {
        return Err(format!(
            "IRC channel must be between 2 and {MAX_IRC_CHANNEL_LEN} characters."
        ));
    }
    if !(clean.starts_with('#') || clean.starts_with('&')) {
        return Err("IRC channel must start with '#' or '&'.".to_string());
    }
    if clean
        .bytes()
        .any(|b| b == b' ' || b == b',' || b == 0x07 || b == b'\t' || b == b':')
    {
        return Err("IRC channel contains disallowed whitespace or delimiters.".to_string());
    }
    Ok(clean.to_string())
}

/// Validate and normalize an `IrcConfig`, strictly rejecting CR/LF/NUL injection.
pub fn validate_irc_config(cfg: &IrcConfig) -> Result<IrcConfig, String> {
    reject_crlf_nul("IRC server", &cfg.server)?;
    let server = cfg.server.trim();
    if server.is_empty() {
        return Err("IRC server host is required.".to_string());
    }
    if server.len() > MAX_IRC_HOST_LEN {
        return Err("IRC server host exceeds maximum length.".to_string());
    }
    if server.contains("://") || server.chars().any(char::is_whitespace) {
        return Err("IRC server must be a bare hostname or IP without a scheme.".to_string());
    }
    if cfg.port == 0 {
        return Err("IRC port must be between 1 and 65535.".to_string());
    }
    let nick = validate_nick(&cfg.nick)?;

    let username = match cfg.username.as_deref() {
        None => None,
        Some(raw) => {
            reject_crlf_nul("IRC username", raw)?;
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.chars().any(char::is_whitespace) {
                return Err("IRC username must not contain whitespace.".to_string());
            } else {
                Some(trimmed.to_string())
            }
        }
    };
    let realname = match cfg.realname.as_deref() {
        None => None,
        Some(raw) => {
            reject_crlf_nul("IRC realname", raw)?;
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
    };
    let server_password = match cfg.server_password.as_deref() {
        None => None,
        Some(raw) => {
            reject_crlf_nul("IRC server password", raw)?;
            if raw.trim().is_empty() {
                None
            } else {
                Some(raw.to_string())
            }
        }
    };

    let mut channels = Vec::new();
    for ch in &cfg.channels {
        let valid_ch = validate_channel(ch)?;
        if !channels
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&valid_ch))
        {
            channels.push(valid_ch);
        }
    }

    let mut allowed_senders = Vec::new();
    for entry in &cfg.allowed_senders {
        reject_crlf_nul("IRC allowed sender", entry)?;
        let clean = entry.trim();
        if clean.is_empty() {
            continue;
        }
        if !allowed_senders
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(clean))
        {
            allowed_senders.push(clean.to_string());
        }
    }

    Ok(IrcConfig {
        server: server.to_string(),
        port: cfg.port,
        use_tls: cfg.use_tls,
        nick,
        username,
        realname,
        server_password,
        channels,
        allowed_senders,
    })
}

/// Extract the nickname portion of an IRC prefix (e.g. `:alice!u@host` -> `Some("alice")`).
pub fn extract_nick_from_prefix(prefix: &str) -> Option<String> {
    if prefix.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return None;
    }
    let trimmed = prefix.trim().strip_prefix(':').unwrap_or(prefix.trim());
    if trimmed.is_empty() {
        return None;
    }
    let nick = trimmed
        .split(['!', '@'])
        .next()
        .unwrap_or("")
        .trim();
    if nick.is_empty() || nick.chars().any(char::is_whitespace) {
        return None;
    }
    Some(nick.to_string())
}

/// Parse a single IRC protocol line (optionally with IRCv3 `@tags` prefix).
pub fn parse_irc_line(raw: &str) -> Result<Option<IrcMessage>, String> {
    let stripped = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw);
    reject_crlf_nul("IRC line", stripped)?;
    if stripped.trim().is_empty() {
        return Ok(None);
    }

    let mut rest = stripped;

    // Skip optional IRCv3 message tags (`@key=val;... `).
    if rest.starts_with('@') {
        let Some(idx) = rest.find(' ') else {
            return Err("Malformed IRC line: tags missing command.".to_string());
        };
        rest = rest[idx + 1..].trim_start_matches(' ');
    }

    // Optional `:prefix`.
    let prefix = if let Some(after_colon) = rest.strip_prefix(':') {
        let Some(idx) = after_colon.find(' ') else {
            return Err("Malformed IRC line: prefix missing command.".to_string());
        };
        let p = after_colon[..idx].trim();
        rest = after_colon[idx + 1..].trim_start_matches(' ');
        if p.is_empty() {
            None
        } else {
            Some(p.to_string())
        }
    } else {
        None
    };

    if rest.is_empty() {
        return Err("Malformed IRC line: missing command.".to_string());
    }

    let (head, trailing) = if let Some(idx) = rest.find(" :") {
        (&rest[..idx], Some(rest[idx + 2..].to_string()))
    } else {
        (rest, None)
    };

    let mut parts = head.split(' ').filter(|s| !s.is_empty());
    let command = parts
        .next()
        .ok_or_else(|| "Malformed IRC line: empty command.".to_string())?
        .to_ascii_uppercase();
    let valid_cmd = (command.len() == 3 && command.bytes().all(|b| b.is_ascii_digit()))
        || (!command.is_empty() && command.bytes().all(|b| b.is_ascii_alphabetic()));
    if !valid_cmd {
        return Err(format!("Malformed IRC command: '{command}'."));
    }

    let params: Vec<String> = parts.map(ToString::to_string).collect();
    Ok(Some(IrcMessage {
        prefix,
        command,
        params,
        trailing,
    }))
}

/// Format an RFC 2812 `PRIVMSG` frame, strictly rejecting CR/LF/NUL injection and overlong lines.
pub fn format_privmsg(target: &str, message: &str) -> Result<String, String> {
    reject_crlf_nul("IRC target", target)?;
    reject_crlf_nul("IRC message", message)?;
    let clean_target = target.trim();
    if clean_target.is_empty() {
        return Err("IRC PRIVMSG target is required.".to_string());
    }
    if clean_target.starts_with(':')
        || clean_target
            .bytes()
            .any(|b| b == b' ' || b == b',' || b == 0x07 || b == b'\t')
    {
        return Err("IRC PRIVMSG target contains disallowed characters.".to_string());
    }
    if message.is_empty() {
        return Err("IRC PRIVMSG message must not be empty.".to_string());
    }
    let body = format!("PRIVMSG {clean_target} :{message}");
    if body.len() > MAX_IRC_LINE_BYTES {
        return Err(format!(
            "IRC PRIVMSG exceeds {MAX_IRC_LINE_BYTES}-byte line limit; split message before sending."
        ));
    }
    Ok(format!("{body}\r\n"))
}

/// Format an RFC 2812 `PONG` frame, strictly rejecting CR/LF/NUL injection.
pub fn format_pong(token: &str) -> Result<String, String> {
    reject_crlf_nul("IRC PONG token", token)?;
    if token.is_empty() {
        return Err("IRC PONG token must not be empty.".to_string());
    }
    let body = format!("PONG :{token}");
    if body.len() > MAX_IRC_LINE_BYTES {
        return Err(format!(
            "IRC PONG exceeds {MAX_IRC_LINE_BYTES}-byte line limit."
        ));
    }
    Ok(format!("{body}\r\n"))
}

/// Format an RFC 2812 `JOIN` frame, strictly rejecting CR/LF/NUL injection.
pub fn format_join(channel: &str, key: Option<&str>) -> Result<String, String> {
    let valid_ch = validate_channel(channel)?;
    let body = match key {
        Some(raw_key) => {
            reject_crlf_nul("IRC channel key", raw_key)?;
            let k = raw_key.trim();
            if k.is_empty() {
                format!("JOIN {valid_ch}")
            } else if k.bytes().any(|b| b == b' ' || b == b',' || b == b'\t') {
                return Err("IRC channel key contains disallowed characters.".to_string());
            } else {
                format!("JOIN {valid_ch} {k}")
            }
        }
        None => format!("JOIN {valid_ch}"),
    };
    if body.len() > MAX_IRC_LINE_BYTES {
        return Err(format!(
            "IRC JOIN exceeds {MAX_IRC_LINE_BYTES}-byte line limit."
        ));
    }
    Ok(format!("{body}\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_config_accepts_valid_and_redacts_password() {
        let cfg = IrcConfig {
            server: "irc.libera.chat".into(),
            port: 6697,
            use_tls: true,
            nick: "zeto_bot".into(),
            username: Some("zeto".into()),
            realname: Some("Zeto Assistant".into()),
            server_password: Some("supersecret".into()),
            channels: vec!["#ops".into(), "#OPS".into(), "#general".into()],
            allowed_senders: vec!["alice".into(), "Alice".into()],
        };
        let valid = validate_irc_config(&cfg).unwrap();
        assert_eq!(valid.channels, vec!["#ops", "#general"]);
        assert_eq!(valid.allowed_senders, vec!["alice"]);
        let dbg = format!("{valid:?}");
        assert!(!dbg.contains("supersecret"));
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn validate_config_rejects_crlf_and_bad_fields() {
        let base = IrcConfig {
            server: "irc.example.org".into(),
            port: 6697,
            use_tls: true,
            nick: "bot".into(),
            username: None,
            realname: None,
            server_password: None,
            channels: vec!["#room".into()],
            allowed_senders: vec![],
        };
        let mut c = base.clone();
        c.nick = "bot\r\nQUIT :pwn".into();
        assert!(validate_irc_config(&c).is_err());

        let mut c = base.clone();
        c.channels = vec!["#room\nPART #other".into()];
        assert!(validate_irc_config(&c).is_err());

        let mut c = base.clone();
        c.channels = vec!["nohash".into()];
        assert!(validate_irc_config(&c).is_err());

        let mut c = base.clone();
        c.server = "irc://irc.example.org".into();
        assert!(validate_irc_config(&c).is_err());

        let mut c = base;
        c.port = 0;
        assert!(validate_irc_config(&c).is_err());
    }

    #[test]
    fn parse_irc_line_handles_privmsg_ping_tags_and_numerics() {
        let msg = parse_irc_line(":alice!u@host PRIVMSG #ops :hello world\r\n")
            .unwrap()
            .unwrap();
        assert_eq!(msg.prefix.as_deref(), Some("alice!u@host"));
        assert_eq!(msg.command, "PRIVMSG");
        assert_eq!(msg.params, vec!["#ops"]);
        assert_eq!(msg.trailing.as_deref(), Some("hello world"));

        let ping = parse_irc_line("PING :server.token\n").unwrap().unwrap();
        assert_eq!(ping.prefix, None);
        assert_eq!(ping.command, "PING");
        assert_eq!(ping.trailing.as_deref(), Some("server.token"));

        let tagged = parse_irc_line("@time=2026-01-01T00:00:00Z :bob!b@h privmsg zeto :hi\r\n")
            .unwrap()
            .unwrap();
        assert_eq!(tagged.command, "PRIVMSG");
        assert_eq!(tagged.params, vec!["zeto"]);
        assert_eq!(tagged.trailing.as_deref(), Some("hi"));

        let num = parse_irc_line(":srv 001 zeto :Welcome\r\n").unwrap().unwrap();
        assert_eq!(num.command, "001");
        assert_eq!(parse_irc_line("   \r\n").unwrap(), None);
        assert!(parse_irc_line("PRIVMSG #a :line1\r\nJOIN #evil").is_err());
    }

    #[test]
    fn formatters_block_injection_and_enforce_rfc_limit() {
        assert_eq!(
            format_privmsg("#ops", "all good").unwrap(),
            "PRIVMSG #ops :all good\r\n"
        );
        assert!(format_privmsg("#ops", "hi\r\nQUIT :bye").is_err());
        assert!(format_privmsg("#ops\n#evil", "hi").is_err());
        assert!(format_privmsg("#ops", "a\0b").is_err());
        assert!(format_privmsg("#ops", &"x".repeat(500)).is_err());

        assert_eq!(format_pong("abc123").unwrap(), "PONG :abc123\r\n");
        assert!(format_pong("abc\r\nPRIVMSG #a :x").is_err());
        assert!(format_pong("").is_err());

        assert_eq!(format_join("#ops", None).unwrap(), "JOIN #ops\r\n");
        assert_eq!(format_join("#ops", Some("k3y")).unwrap(), "JOIN #ops k3y\r\n");
        assert!(format_join("#ops", Some("k\r\nQUIT")).is_err());
        assert!(format_join("ops", None).is_err());
    }

    #[test]
    fn extract_nick_from_various_prefixes() {
        assert_eq!(
            extract_nick_from_prefix(":alice!ident@host.example"),
            Some("alice".into())
        );
        assert_eq!(extract_nick_from_prefix("bob@host"), Some("bob".into()));
        assert_eq!(extract_nick_from_prefix("charlie"), Some("charlie".into()));
        assert_eq!(extract_nick_from_prefix("alice\r\nbad"), None);
        assert_eq!(extract_nick_from_prefix(""), None);
    }
}
