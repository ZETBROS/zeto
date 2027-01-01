use chrono::Datelike;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

mod providers;

pub use self::providers::{format_for_llm, run_search};
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DDG_MIN_SPACING_MS: u64 = 800;
const MAX_FETCH_HTML_BYTES: usize = 300_000;

#[derive(Clone, Debug)]
pub struct RawSearchHit {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub source: &'static str,
    pub source_bonus: f64,
}

#[derive(Clone, Debug)]
pub struct RankedSearchHit {
    pub rank: usize,
    pub title: String,
    pub url: String,
    pub domain: String,
    pub snippet: String,
    pub score: f64,
    pub sources: Vec<String>,
    pub excerpt: Option<String>,
}

fn ddg_html_gate() -> &'static Mutex<Option<Instant>> {
    static G: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(None))
}

fn ddg_lite_gate() -> &'static Mutex<Option<Instant>> {
    static G: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(None))
}

async fn wait_provider_slot(gate: &Mutex<Option<Instant>>, min_spacing: Duration) {
    let mut last = gate.lock().await;
    if let Some(prev) = *last {
        let elapsed = prev.elapsed();
        if elapsed < min_spacing {
            tokio::time::sleep(min_spacing - elapsed).await;
        }
    }
    *last = Some(Instant::now());
}

fn re_tags() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?is)<[^>]+>").unwrap())
}

use providers::strip_mediawiki_templates;

fn re_noise_blocks() -> &'static [Regex] {
    static R: OnceLock<Vec<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        [
            "script", "style", "noscript", "svg", "nav", "footer", "header", "aside", "iframe",
            "form", "textarea", "template",
        ]
        .iter()
        .map(|tag| Regex::new(&format!(r"(?is)<{tag}\b[^>]*>.*?</{tag}>")).unwrap())
        .collect()
    })
}

fn re_article() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?is)<article\b[^>]*>(.*?)</article>").unwrap())
}

fn re_main() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?is)<main\b[^>]*>(.*?)</main>").unwrap())
}

fn re_meta_desc() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?is)<meta\b[^>]*(?:name=["']description["']|property=["']og:description["'])[^>]*content=["']([^"']+)["'][^>]*>|<meta\b[^>]*content=["']([^"']+)["'][^>]*(?:name=["']description["']|property=["']og:description["'])[^>]*>"#).unwrap()
    })
}

fn re_block_breaks() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?is)</(p|div|li|h[1-6]|tr|br|article|section)>").unwrap())
}

fn re_comments() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?is)<!--.*?-->").unwrap())
}

fn re_ws() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn re_entity_dec() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"&#(\d{1,7});").unwrap())
}

fn re_entity_hex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"&#[xX]([0-9a-fA-F]{1,6});").unwrap())
}

fn re_ddg_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?is)<a[^>]*class="[^"]*result__a[^"]*"[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#)
            .unwrap()
    })
}

fn re_ddg_snippet() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?is)<(?:a|div)[^>]*class="[^"]*result__snippet[^"]*"[^>]*>(.*?)</(?:a|div)>"#)
            .unwrap()
    })
}

fn re_ddg_lite_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?is)<a[^>]*href=['"]([^'"]+)['"][^>]*class=['"]result-link['"][^>]*>(.*?)</a>|<a[^>]*class=['"]result-link['"][^>]*href=['"]([^'"]+)['"][^>]*>(.*?)</a>"#)
            .unwrap()
    })
}

fn re_ddg_lite_snippet() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?is)<td[^>]*class=['"]result-snippet['"][^>]*>(.*?)</td>"#).unwrap()
    })
}

fn re_iso_date() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\b202[4-9][-/](?:0[1-9]|1[0-2])[-/](?:0[1-9]|[12]\d|3[01])\b").unwrap())
}

fn re_month_date() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|sept|oct|nov|dec)[a-z]*\.?\s+\d{1,2}(?:,?\s+202[4-9])?\b").unwrap()
    })
}

pub fn decode_html_entities(input: &str) -> String {
    let mut s = input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&rdquo;", "”")
        .replace("&ldquo;", "“")
        .replace("&middot;", "·");

    s = re_entity_dec()
        .replace_all(&s, |caps: &regex::Captures| {
            caps.get(1)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_default()
        })
        .into_owned();

    s = re_entity_hex()
        .replace_all(&s, |caps: &regex::Captures| {
            caps.get(1)
                .and_then(|m| u32::from_str_radix(m.as_str(), 16).ok())
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_default()
        })
        .into_owned();

    s
}

pub fn clean_text(raw: &str) -> String {
    let stripped = re_tags().replace_all(raw, " ");
    let decoded = decode_html_entities(&stripped);
    re_ws().replace_all(decoded.trim(), " ").into_owned()
}

fn truncate_utf8_prefix(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn strip_html_to_lines(html_fragment: &str) -> String {
    let mut cleaned = re_comments().replace_all(html_fragment, " ").into_owned();
    for re in re_noise_blocks() {
        cleaned = re.replace_all(&cleaned, " ").into_owned();
    }
    let spaced = re_block_breaks().replace_all(&cleaned, "\n");
    let stripped = re_tags().replace_all(&spaced, " ");
    let decoded = decode_html_entities(&stripped);
    let is_mediawiki = html_fragment.contains("mw-parser-output")
        || html_fragment.contains("mediawiki")
        || decoded.contains("{{Cite ")
        || decoded.contains("{{wikidata|")
        || decoded.contains("{{cslist|");
    let no_tpl = strip_mediawiki_templates(&decoded, is_mediawiki);
    let mut lines = Vec::new();
    let mut seen = HashSet::new();
    for line in no_tpl.lines() {
        let norm = re_ws().replace_all(line.trim(), " ").into_owned();
        let low = norm.to_ascii_lowercase();
        if low.starts_with("you signed in with another tab")
            || low.starts_with("you signed out in another tab")
            || low.starts_with("you switched accounts on another tab")
            || low == "sorry, something went wrong."
            || low.starts_with("there was an error while loading")
        {
            continue;
        }
        if norm.len() >= 25 && seen.insert(norm.clone()) {
            lines.push(norm);
        }
    }
    if lines.is_empty() {
        re_ws().replace_all(decoded.trim(), " ").into_owned()
    } else {
        lines.join("\n")
    }
}

fn extract_meta_description(html: &str) -> Option<String> {
    let cap = re_meta_desc().captures(html)?;
    let raw = cap.get(1).or_else(|| cap.get(2))?.as_str();
    let cleaned = clean_text(raw);
    if cleaned.len() >= 30 {
        Some(cleaned)
    } else {
        None
    }
}

pub fn extract_clean_page_text(html: &str, max_chars: usize) -> String {
    let slice = truncate_utf8_prefix(html, MAX_FETCH_HTML_BYTES);
    // Prefer focused <article> or <main> content when it contains substantial text.
    let candidate = if let Some(cap) = re_article().captures(slice) {
        let inner = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let txt = strip_html_to_lines(inner);
        if txt.len() >= 120 {
            txt
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let candidate = if !candidate.is_empty() {
        candidate
    } else if let Some(cap) = re_main().captures(slice) {
        let inner = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let txt = strip_html_to_lines(inner);
        if txt.len() >= 120 {
            txt
        } else {
            strip_html_to_lines(slice)
        }
    } else {
        strip_html_to_lines(slice)
    };
    let joined = if candidate.len() < 40 {
        extract_meta_description(slice).unwrap_or(candidate)
    } else {
        candidate
    };
    if joined.chars().count() <= max_chars {
        joined
    } else {
        let mut out: String = joined.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

pub fn normalize_result_url(raw: &str) -> Option<String> {
    let mut u = decode_html_entities(raw.trim());
    if u.is_empty() {
        return None;
    }
    if u.starts_with("//") {
        u = format!("https:{u}");
    }
    // Unwrap DuckDuckGo redirect links (`?uddg=<encoded_url>`).
    if u.contains("duckduckgo.com/l/") {
        if let Some((_, query)) = u.split_once('?') {
            for pair in query.split('&') {
                if let Some(val) = pair.strip_prefix("uddg=") {
                    if let Ok(decoded) = urlencoding::decode(val) {
                        u = decoded.into_owned();
                        break;
                    }
                }
            }
        }
    }
    let lower = u.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return None;
    }
    if lower.contains("duckduckgo.com/y.js") || lower.contains("ad_domain=") {
        return None;
    }
    let no_frag = u.split('#').next().unwrap_or(&u).to_string();
    let cleaned = if let Some((base, q)) = no_frag.split_once('?') {
        let kept: Vec<&str> = q
            .split('&')
            .filter(|kv| {
                let k = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
                !k.is_empty()
                    && !k.starts_with("utm_")
                    && !matches!(
                        k.as_str(),
                        "fbclid" | "gclid" | "yclid" | "mc_cid" | "mc_eid" | "msclkid"
                    )
            })
            .collect();
        if kept.is_empty() {
            base.to_string()
        } else {
            format!("{base}?{}", kept.join("&"))
        }
    } else {
        no_frag
    };
    Some(cleaned)
}

pub fn extract_domain(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split('/').next().unwrap_or(rest);
    host.split(':')
        .next()
        .unwrap_or(host)
        .trim_start_matches("www.")
        .to_ascii_lowercase()
}

fn canonical_dedup_key(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let no_www = rest.trim_start_matches("www.");
    let no_trail = no_www.trim_end_matches('/');
    no_trail.to_ascii_lowercase()
}

fn domain_brand_stem(domain: &str) -> &str {
    let stripped = domain
        .trim_start_matches("www.")
        .trim_start_matches("en.")
        .trim_start_matches("m.");
    stripped.split('.').next().unwrap_or(stripped)
}

pub fn normalize_title_for_dedup(title: &str, domain: &str) -> String {
    let mut t = title.trim().to_ascii_lowercase();
    if t.is_empty() {
        return String::new();
    }
    let stem = domain_brand_stem(domain);
    // Strip common trailing brand/site suffixes like " - Tripadvisor", " | Wikipedia".
    for sep in [" - ", " | ", " — ", " – ", " · "] {
        if let Some((head, tail)) = t.rsplit_once(sep) {
            let tail_trim = tail.trim();
            let head_trim = head.trim();
            if head_trim.len() >= 10
                && ((!stem.is_empty() && stem.len() >= 3 && tail_trim.contains(stem))
                    || matches!(
                        tail_trim,
                        "tripadvisor"
                            | "wikipedia"
                            | "yelp"
                            | "tabelog"
                            | "reddit"
                            | "youtube"
                            | "reuters"
                            | "bloomberg"
                            | "bbc"
                            | "bbc news"
                            | "the japan times"
                            | "japan times"
                            | "google maps"
                            | "restaurant"
                            | "reviews"
                            | "restaurant reviews"
                    ))
            {
                t = head_trim.to_string();
                break;
            }
        }
    }
    let alpha: String = t
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    re_ws().replace_all(alpha.trim(), " ").into_owned()
}

fn is_encyclopedic_domain(domain: &str) -> bool {
    domain.contains("wikipedia.org")
        || domain.contains("wikimedia.org")
        || domain == "britannica.com"
        || domain.ends_with(".britannica.com")
        || domain == "merriam-webster.com"
        || domain == "dictionary.com"
        || domain == "wiktionary.org"
        || domain.ends_with(".wiktionary.org")
}

fn is_news_domain(domain: &str) -> bool {
    matches!(
        domain,
        "reuters.com"
            | "apnews.com"
            | "bbc.com"
            | "bbc.co.uk"
            | "japantimes.co.jp"
            | "nhk.or.jp"
            | "www3.nhk.or.jp"
            | "nikkei.com"
            | "asia.nikkei.com"
            | "bloomberg.com"
            | "ft.com"
            | "wsj.com"
            | "nytimes.com"
            | "theguardian.com"
            | "cnbc.com"
            | "arstechnica.com"
            | "techcrunch.com"
            | "theverge.com"
            | "lwn.net"
            | "washingtonpost.com"
            | "economist.com"
            | "kyodonews.net"
            | "english.kyodonews.net"
    )
}

fn is_official_domain(domain: &str, url_low: &str) -> bool {
    domain.ends_with(".gov")
        || domain.ends_with(".edu")
        || domain.ends_with(".go.jp")
        || domain == "boj.or.jp"
        || domain == "federalreserve.gov"
        || domain == "ecb.europa.eu"
        || domain.starts_with("blog.")
        || domain.starts_with("releases.")
        || domain.starts_with("changelog.")
        || domain.starts_with("news.")
        || domain.ends_with("rust-lang.org")
        || domain.ends_with("python.org")
        || domain.ends_with("nodejs.org")
        || domain.ends_with("mozilla.org")
        || domain == "docs.rs"
        || domain == "arxiv.org"
        || (domain == "github.com" && url_low.contains("/releases"))
}

pub fn locale_preference_score(domain: &str, url: &str) -> f64 {
    let u_low = url.to_ascii_lowercase();
    if domain.starts_with("en.") || u_low.contains("/en/") || u_low.contains("/en-us/") {
        return 0.7;
    }
    if domain.ends_with(".com")
        || domain.ends_with(".org")
        || domain.ends_with(".gov")
        || domain.ends_with(".edu")
        || domain.ends_with(".io")
        || domain.ends_with(".dev")
        || domain.ends_with(".ai")
        || domain.ends_with(".jp")
        || domain.ends_with(".co.jp")
        || domain.ends_with(".go.jp")
    {
        return 0.5;
    }
    if domain.ends_with(".co.uk") || domain.ends_with(".com.au") || domain.ends_with(".ca") {
        return 0.25;
    }
    const NON_EN_MIRRORS: &[&str] = &[
        ".de", ".fr", ".es", ".it", ".pt", ".nl", ".pl", ".ru", ".sv", ".da", ".fi", ".tr",
        ".com.hk", ".com.tw", ".com.br", ".com.mx", ".com.ar", ".co.id", ".co.th", ".vn", ".kr",
        ".cn", ".hk", ".tw", ".br", ".mx",
    ];
    if NON_EN_MIRRORS.iter().any(|tld| domain.ends_with(tld))
        || domain.starts_with("de.")
        || domain.starts_with("fr.")
        || domain.starts_with("es.")
        || domain.starts_with("it.")
        || domain.starts_with("hk.")
        || domain.starts_with("tw.")
        || domain.starts_with("zh.")
    {
        return -0.7;
    }
    0.0
}

pub fn is_time_sensitive_query(query: &str) -> bool {
    let low = query.trim().to_ascii_lowercase();
    let cur_year = chrono::Local::now().year();
    for y in (cur_year - 1)..=(cur_year + 1) {
        if low.contains(&y.to_string()) {
            return true;
        }
    }
    const FRESH_KEYWORDS: &[&str] = &[
        "latest",
        "newest",
        "release",
        "released",
        "releases",
        "news",
        "today",
        "tonight",
        "yesterday",
        "current",
        "currently",
        "breaking",
        "update",
        "updated",
        "weather",
        "forecast",
        "price",
        "stock",
        "score",
        "decision",
        "announcement",
        "version",
        "changelog",
        "roadmap",
        "meeting",
    ];
    let tokens: HashSet<&str> = low
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    if FRESH_KEYWORDS.iter().any(|kw| tokens.contains(kw)) {
        return true;
    }
    low.contains("this week")
        || low.contains("this month")
        || low.contains("right now")
        || low.contains("rate decision")
        || low.contains("what's new")
}

fn recent_date_bonus(title_low: &str, url_low: &str, snippet_low: &str) -> f64 {
    let cur_year = chrono::Local::now().year();
    let cur_y = cur_year.to_string();
    let prev_y = (cur_year - 1).to_string();
    let combined = format!("{title_low} {url_low} {snippet_low}");
    let mut bonus = 0.0;
    if re_iso_date().is_match(&combined) || re_month_date().is_match(&combined) {
        bonus += 0.9;
    }
    if url_low.contains(&format!("/{cur_y}/")) || title_low.contains(&cur_y) {
        bonus += 0.8;
    } else if snippet_low.contains(&cur_y) {
        bonus += 0.5;
    } else if url_low.contains(&format!("/{prev_y}/")) {
        bonus += 0.25;
    }
    bonus
}

fn is_search_challenge_page(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("anomaly-modal")
        || lower.contains("verify you are human")
        || lower.contains("unusual traffic")
        || lower.contains("bots use duckduckgo")
        || lower.contains("challenge-form")
        || (body.len() < 12_000 && lower.contains("captcha"))
}

fn is_page_challenge(raw_html: &str, extracted_text: &str) -> bool {
    // Only treat a fetched article page as a bot challenge when extracted text is tiny
    // AND real bot-wall signatures appear (prevents dropping real 1MB pages like Wikipedia
    // that merely contain the word "captcha" in scripts or footer notices).
    if extracted_text.len() >= 450 {
        return false;
    }
    let slice = truncate_utf8_prefix(raw_html, 40_000).to_ascii_lowercase();
    slice.contains("cf-challenge")
        || slice.contains("challenge-platform")
        || slice.contains("just a moment...")
        || slice.contains("attention required! | cloudflare")
        || slice.contains("verify you are human")
        || slice.contains("enable javascript and cookies")
        || slice.contains("perimeterx")
        || slice.contains("px-captcha")
        || slice.contains("datadome")
        || slice.contains("unusual traffic from your computer")
}

pub fn parse_ddg_html(html: &str) -> Vec<RawSearchHit> {
    if is_search_challenge_page(html) {
        return Vec::new();
    }
    let links: Vec<_> = re_ddg_link().captures_iter(html).collect();
    let snippets: Vec<String> = re_ddg_snippet()
        .captures_iter(html)
        .map(|c| clean_text(c.get(1).map(|m| m.as_str()).unwrap_or("")))
        .collect();

    let mut out = Vec::new();
    for (idx, cap) in links.into_iter().enumerate() {
        let raw_href = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw_title = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        let Some(url) = normalize_result_url(raw_href) else {
            continue;
        };
        let title = clean_text(raw_title);
        if title.is_empty() {
            continue;
        }
        let snippet = snippets.get(idx).cloned().unwrap_or_default();
        out.push(RawSearchHit {
            title,
            url,
            snippet,
            source: "duckduckgo",
            source_bonus: 1.4,
        });
    }
    out
}

pub fn parse_ddg_lite(html: &str) -> Vec<RawSearchHit> {
    if is_search_challenge_page(html) {
        return Vec::new();
    }
    let links: Vec<_> = re_ddg_lite_link().captures_iter(html).collect();
    let snippets: Vec<String> = re_ddg_lite_snippet()
        .captures_iter(html)
        .map(|c| clean_text(c.get(1).map(|m| m.as_str()).unwrap_or("")))
        .collect();

    let mut out = Vec::new();
    for (idx, cap) in links.into_iter().enumerate() {
        let raw_href = cap
            .get(1)
            .or_else(|| cap.get(3))
            .map(|m| m.as_str())
            .unwrap_or("");
        let raw_title = cap
            .get(2)
            .or_else(|| cap.get(4))
            .map(|m| m.as_str())
            .unwrap_or("");
        let Some(url) = normalize_result_url(raw_href) else {
            continue;
        };
        let title = clean_text(raw_title);
        if title.is_empty() {
            continue;
        }
        let snippet = snippets.get(idx).cloned().unwrap_or_default();
        out.push(RawSearchHit {
            title,
            url,
            snippet,
            source: "duckduckgo_lite",
            source_bonus: 1.3,
        });
    }
    out
}

fn tokenize_query(query: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "with", "that", "this", "from", "are", "was", "were", "have",
        "has", "had", "not", "but", "what", "when", "where", "which", "who", "how", "why",
        "can", "will", "about", "into", "over", "after", "your", "you", "our", "its",
    ];
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in query.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#') {
        let tok = raw.trim().to_ascii_lowercase();
        if tok.len() < 2 {
            continue;
        }
        if STOP.contains(&tok.as_str()) {
            continue;
        }
        if seen.insert(tok.clone()) {
            out.push(tok);
        }
    }
    if out.is_empty() {
        for raw in query.split_whitespace() {
            let tok = raw.to_ascii_lowercase();
            if !tok.is_empty() && seen.insert(tok.clone()) {
                out.push(tok);
            }
        }
    }
    out
}

fn domain_authority_bonus(domain: &str, url_low: &str, time_sensitive: bool) -> f64 {
    if is_encyclopedic_domain(domain) {
        return if time_sensitive { -3.5 } else { 0.6 };
    }
    if is_official_domain(domain, url_low) {
        return if time_sensitive { 2.2 } else { 0.9 };
    }
    if is_news_domain(domain) {
        return if time_sensitive { 2.2 } else { 0.7 };
    }
    if domain == "github.com" || domain == "stackoverflow.com" || domain.starts_with("docs.") {
        return 0.7;
    }
    0.0
}

pub fn rank_results(query: &str, raw_hits: Vec<RawSearchHit>, limit: usize) -> Vec<RankedSearchHit> {
    let phrase = query.trim().to_ascii_lowercase();
    let tokens = tokenize_query(query);
    let time_sensitive = is_time_sensitive_query(query);

    struct Merged {
        title: String,
        url: String,
        domain: String,
        snippet: String,
        sources: Vec<String>,
        source_bonus: f64,
    }

    // Pass 1: merge exact canonical URL duplicates.
    let mut url_map: HashMap<String, Merged> = HashMap::new();
    for hit in raw_hits {
        let key = canonical_dedup_key(&hit.url);
        if key.is_empty() {
            continue;
        }
        let domain = extract_domain(&hit.url);
        let eff_source_bonus = if time_sensitive && hit.source == "wikipedia" {
            0.15
        } else {
            hit.source_bonus
        };
        let entry = url_map.entry(key).or_insert_with(|| Merged {
            title: hit.title.clone(),
            url: hit.url.clone(),
            domain: domain.clone(),
            snippet: hit.snippet.clone(),
            sources: Vec::new(),
            source_bonus: eff_source_bonus,
        });
        if hit.snippet.len() > entry.snippet.len() {
            entry.snippet = hit.snippet.clone();
        }
        if hit.title.len() > entry.title.len() && entry.title.len() < 16 {
            entry.title = hit.title.clone();
        }
        if !entry.sources.iter().any(|s| s == hit.source) {
            entry.sources.push(hit.source.to_string());
        }
        if eff_source_bonus > entry.source_bonus {
            entry.source_bonus = eff_source_bonus;
        }
    }

    // Pass 2: collapse cross-domain duplicate normalized titles (e.g., tripadvisor.de vs tripadvisor.com.hk),
    // preferring English/global/JP domains over unrelated regional mirrors.
    let mut title_map: HashMap<String, Merged> = HashMap::new();
    let mut no_title_key: Vec<Merged> = Vec::new();
    for m in url_map.into_values() {
        let tkey = normalize_title_for_dedup(&m.title, &m.domain);
        if tkey.len() < 10 {
            no_title_key.push(m);
            continue;
        }
        if let Some(existing) = title_map.get_mut(&tkey) {
            let new_pref = locale_preference_score(&m.domain, &m.url)
                + (if m.snippet.len() >= 60 { 0.25 } else { 0.0 })
                + m.source_bonus * 0.2;
            let cur_pref = locale_preference_score(&existing.domain, &existing.url)
                + (if existing.snippet.len() >= 60 { 0.25 } else { 0.0 })
                + existing.source_bonus * 0.2;
            for src in m.sources {
                if !existing.sources.iter().any(|s| s == &src) {
                    existing.sources.push(src);
                }
            }
            if m.source_bonus > existing.source_bonus {
                existing.source_bonus = m.source_bonus;
            }
            if new_pref > cur_pref {
                existing.title = m.title;
                existing.url = m.url;
                existing.domain = m.domain;
                if !m.snippet.is_empty() {
                    existing.snippet = m.snippet;
                }
            } else if m.snippet.len() > existing.snippet.len() {
                existing.snippet = m.snippet;
            }
        } else {
            title_map.insert(tkey, m);
        }
    }

    let all_merged: Vec<Merged> = title_map.into_values().chain(no_title_key).collect();

    let mut scored: Vec<(f64, Merged)> = all_merged
        .into_iter()
        .map(|m| {
            let t_low = m.title.to_ascii_lowercase();
            let s_low = m.snippet.to_ascii_lowercase();
            let u_low = m.url.to_ascii_lowercase();
            let mut score = m.source_bonus;

            if !tokens.is_empty() {
                let mut covered = 0usize;
                for tok in &tokens {
                    let in_t = t_low.contains(tok);
                    let in_s = s_low.contains(tok);
                    let in_u = u_low.contains(tok);
                    if in_t {
                        score += 3.0;
                    }
                    if in_u {
                        score += 1.4;
                    }
                    if in_s {
                        score += 1.0;
                    }
                    if in_t || in_s || in_u {
                        covered += 1;
                    }
                }
                let coverage = covered as f64 / tokens.len() as f64;
                score += coverage * 3.5;
            }

            if phrase.len() >= 4 {
                if t_low.contains(&phrase) {
                    score += 4.0;
                }
                if s_low.contains(&phrase) {
                    score += 2.2;
                }
            }

            // Cross-source agreement bonus (reduced for wikipedia-only matches on fresh queries).
            if m.sources.len() > 1 {
                score += (m.sources.len() - 1) as f64 * 2.0;
            }

            // Cleanliness, locale, authority, and freshness signals.
            if m.url.starts_with("https://") {
                score += 0.3;
            }
            let sn_len = m.snippet.len();
            if (60..=360).contains(&sn_len) {
                score += 0.6;
            } else if sn_len == 0 {
                score -= 0.8;
            }
            score += domain_authority_bonus(&m.domain, &u_low, time_sensitive);
            score += locale_preference_score(&m.domain, &m.url);
            if time_sensitive {
                score += recent_date_bonus(&t_low, &u_low, &s_low);
            } else {
                score += recent_date_bonus(&t_low, &u_low, &s_low) * 0.25;
            }

            (score, m)
        })
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    // Diversity pass: max 2 hits per domain first, then backfill if fewer than `limit`.
    let mut selected: Vec<(f64, Merged)> = Vec::new();
    let mut overflow: Vec<(f64, Merged)> = Vec::new();
    let mut per_domain: HashMap<String, usize> = HashMap::new();

    for item in scored {
        let count = per_domain.entry(item.1.domain.clone()).or_insert(0);
        if *count < 2 && selected.len() < limit {
            *count += 1;
            selected.push(item);
        } else {
            overflow.push(item);
        }
    }
    for item in overflow {
        if selected.len() >= limit {
            break;
        }
        selected.push(item);
    }

    selected
        .into_iter()
        .enumerate()
        .map(|(i, (score, m))| RankedSearchHit {
            rank: i + 1,
            title: m.title,
            url: m.url,
            domain: m.domain,
            snippet: m.snippet,
            score: (score * 100.0).round() / 100.0,
            sources: m.sources,
            excerpt: None,
        })
        .collect()
}
