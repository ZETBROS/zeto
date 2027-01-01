use super::*;
use reqwest::Client;
use serde_json::{json, Value};

fn is_mediawiki_template_content(inner: &str) -> bool {
    let low = inner.trim().to_ascii_lowercase();
    if low.contains('|') {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "cite ",
        "citation",
        "wikidata",
        "cslist",
        "hlist",
        "ubl",
        "plainlist",
        "flatlist",
        "infobox",
        "short description",
        "reflist",
        "nowrap",
        "lang-",
        "ipa",
        "efn",
        "sfn",
        "harv",
        "main",
        "see also",
        "hatnote",
    ];
    PREFIXES.iter().any(|p| low.starts_with(p))
}

/// Strips raw MediaWiki template markup (`{{Cite ...}}`, `{{wikidata|...}}`, `{{cslist|...}}`, etc.)
/// including nested braces, while preserving harmless `{{var}}` placeholders in code docs unless
/// `strip_all_braces` is true (e.g. on Wikipedia/MediaWiki pages).
pub fn strip_mediawiki_templates(input: &str, strip_all_braces: bool) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'{' {
            let start = i;
            let mut depth = 0usize;
            let mut j = i;
            let mut matched = None;
            while j + 1 < bytes.len() {
                if bytes[j] == b'{' && bytes[j + 1] == b'{' {
                    depth += 1;
                    j += 2;
                } else if bytes[j] == b'}' && bytes[j + 1] == b'}' {
                    depth = depth.saturating_sub(1);
                    j += 2;
                    if depth == 0 {
                        matched = Some(j);
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            if let Some(end) = matched {
                let inner = &input[start + 2..end - 2];
                if strip_all_braces || is_mediawiki_template_content(inner) {
                    out.push(' ');
                    i = end;
                    continue;
                }
            } else if strip_all_braces {
                let inner = &input[start + 2..];
                if is_mediawiki_template_content(inner) {
                    out.push(' ');
                    break;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn pick_ddg_kl(query: &str) -> &'static str {
    let has_hangul = query.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c) || ('\u{3130}'..='\u{318F}').contains(&c));
    if has_hangul {
        return "kr-kr";
    }
    let has_kana = query.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c));
    if has_kana {
        return "jp-jp";
    }
    let has_cjk = query.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    if has_cjk {
        return "wt-wt";
    }
    "us-en"
}
async fn search_ddg_html_once(http: &Client, query: &str) -> Vec<RawSearchHit> {
    wait_provider_slot(ddg_html_gate(), Duration::from_millis(DDG_MIN_SPACING_MS)).await;
    let kl = pick_ddg_kl(query);
    let url = format!(
        "https://html.duckduckgo.com/html/?q={}&kl={}",
        urlencoding::encode(query),
        kl
    );
    let Ok(resp) = http
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .timeout(Duration::from_millis(4500))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text().await else {
        return Vec::new();
    };
    parse_ddg_html(&body)
}

async fn search_ddg_html(http: &Client, query: &str) -> Vec<RawSearchHit> {
    let hits = search_ddg_html_once(http, query).await;
    if !hits.is_empty() {
        return hits;
    }
    tokio::time::sleep(Duration::from_millis(650)).await;
    search_ddg_html_once(http, query).await
}

async fn search_ddg_lite_post_once(http: &Client, query: &str) -> Vec<RawSearchHit> {
    wait_provider_slot(ddg_lite_gate(), Duration::from_millis(DDG_MIN_SPACING_MS)).await;
    let kl = pick_ddg_kl(query);
    let Ok(resp) = http
        .post("https://lite.duckduckgo.com/lite/")
        .header("User-Agent", USER_AGENT)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Origin", "https://lite.duckduckgo.com")
        .header("Referer", "https://lite.duckduckgo.com/")
        .form(&[("q", query), ("kl", kl)])
        .timeout(Duration::from_millis(4000))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text().await else {
        return Vec::new();
    };
    parse_ddg_lite(&body)
}

async fn search_ddg_lite_get_once(http: &Client, query: &str) -> Vec<RawSearchHit> {
    wait_provider_slot(ddg_lite_gate(), Duration::from_millis(DDG_MIN_SPACING_MS)).await;
    let kl = pick_ddg_kl(query);
    let url = format!(
        "https://lite.duckduckgo.com/lite/?q={}&kl={}",
        urlencoding::encode(query),
        kl
    );
    let Ok(resp) = http
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .timeout(Duration::from_millis(4000))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text().await else {
        return Vec::new();
    };
    parse_ddg_lite(&body)
}

async fn search_ddg_lite(http: &Client, query: &str) -> Vec<RawSearchHit> {
    let post_hits = search_ddg_lite_post_once(http, query).await;
    if !post_hits.is_empty() {
        return post_hits;
    }
    tokio::time::sleep(Duration::from_millis(650)).await;
    search_ddg_lite_get_once(http, query).await
}

async fn search_ddg_instant(http: &Client, query: &str) -> Vec<RawSearchHit> {
    let url = format!(
        "https://api.duckduckgo.com/?q={}&format=json&no_html=1&skip_disambig=1",
        urlencoding::encode(query)
    );
    let Ok(resp) = http
        .get(&url)
        .header("User-Agent", "Zeto/0.1 (local-first desktop assistant)")
        .timeout(Duration::from_millis(2800))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(v) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let abstract_txt = v.get("AbstractText").and_then(|x| x.as_str()).unwrap_or("").trim();
    let abstract_url = v.get("AbstractURL").and_then(|x| x.as_str()).unwrap_or("").trim();
    let heading = v.get("Heading").and_then(|x| x.as_str()).unwrap_or("").trim();
    if !abstract_txt.is_empty() && !abstract_url.is_empty() {
        if let Some(norm) = normalize_result_url(abstract_url) {
            out.push(RawSearchHit {
                title: if heading.is_empty() {
                    query.to_string()
                } else {
                    heading.to_string()
                },
                url: norm,
                snippet: clean_text(abstract_txt),
                source: "ddg_instant",
                source_bonus: 1.6,
            });
        }
    }
    if let Some(topics) = v.get("RelatedTopics").and_then(|x| x.as_array()) {
        for item in topics.iter().take(4) {
            let txt = item.get("Text").and_then(|x| x.as_str()).unwrap_or("").trim();
            let link = item.get("FirstURL").and_then(|x| x.as_str()).unwrap_or("").trim();
            if txt.is_empty() || link.is_empty() {
                continue;
            }
            if let Some(norm) = normalize_result_url(link) {
                let title: String = txt.split(" - ").next().unwrap_or(txt).chars().take(90).collect();
                out.push(RawSearchHit {
                    title,
                    url: norm,
                    snippet: clean_text(txt),
                    source: "ddg_instant",
                    source_bonus: 0.8,
                });
            }
        }
    }
    out
}

async fn search_wikipedia(http: &Client, query: &str) -> Vec<RawSearchHit> {
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&format=json&utf8=1&srlimit=6&srsearch={}",
        urlencoding::encode(query)
    );
    let Ok(resp) = http
        .get(&url)
        .header("User-Agent", "Zeto/0.1 (local-first desktop assistant)")
        .timeout(Duration::from_millis(3200))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(v) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(items) = v.pointer("/query/search").and_then(|x| x.as_array()) {
        for item in items {
            let title = item.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
            if title.is_empty() {
                continue;
            }
            let slug = title.replace(' ', "_");
            let url = format!("https://en.wikipedia.org/wiki/{}", urlencoding::encode(&slug));
            let snippet = clean_text(item.get("snippet").and_then(|x| x.as_str()).unwrap_or(""));
            out.push(RawSearchHit {
                title: title.to_string(),
                url,
                snippet,
                source: "wikipedia",
                source_bonus: 0.9,
            });
        }
    }
    out
}

async fn search_hackernews(http: &Client, query: &str) -> Vec<RawSearchHit> {
    let url = format!(
        "https://hn.algolia.com/api/v1/search?query={}&hitsPerPage=6&tags=story",
        urlencoding::encode(query)
    );
    let Ok(resp) = http
        .get(&url)
        .header("User-Agent", "Zeto/0.1 (local-first desktop assistant)")
        .timeout(Duration::from_millis(2800))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(v) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(hits) = v.get("hits").and_then(|x| x.as_array()) {
        for hit in hits {
            let title = hit.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
            let raw_url = hit
                .get("url")
                .and_then(|x| x.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    hit.get("objectID")
                        .and_then(|x| x.as_str())
                        .map(|id| format!("https://news.ycombinator.com/item?id={id}"))
                })
                .unwrap_or_default();
            if title.is_empty() || raw_url.is_empty() {
                continue;
            }
            let Some(url) = normalize_result_url(&raw_url) else {
                continue;
            };
            let points = hit.get("points").and_then(|x| x.as_u64()).unwrap_or(0);
            let comments = hit.get("num_comments").and_then(|x| x.as_u64()).unwrap_or(0);
            let created = hit
                .get("created_at")
                .and_then(|x| x.as_str())
                .and_then(|s| s.get(0..10))
                .unwrap_or("");
            let story_text = clean_text(hit.get("story_text").and_then(|x| x.as_str()).unwrap_or(""));
            let snippet = if !story_text.is_empty() {
                story_text.chars().take(240).collect()
            } else {
                format!("Hacker News ({created}) · {points} pts · {comments} comments")
            };
            out.push(RawSearchHit {
                title: title.to_string(),
                url,
                snippet,
                source: "hackernews",
                source_bonus: if points >= 100 { 0.95 } else { 0.5 },
            });
        }
    }
    out
}

async fn fetch_wikipedia_summary_excerpt(http: &Client, url: &str, max_chars: usize) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if !host.ends_with(".wikipedia.org") {
        return None;
    }
    let path = parsed.path();
    let title = path.strip_prefix("/wiki/")?.trim();
    if title.is_empty() || title.contains(':') {
        return None;
    }
    let api_url = format!("https://{host}/api/rest_v1/page/summary/{title}");
    let resp = http
        .get(&api_url)
        .header("User-Agent", "Zeto/0.1 (local-first desktop assistant)")
        .header("Accept", "application/json")
        .timeout(Duration::from_millis(2400))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let raw = val.get("extract")?.as_str()?.trim();
    let cleaned = strip_mediawiki_templates(raw, true);
    let norm = re_ws().replace_all(cleaned.trim(), " ").into_owned();
    if norm.len() < 40 {
        return None;
    }
    if norm.chars().count() <= max_chars {
        Some(norm)
    } else {
        let mut out: String = norm.chars().take(max_chars).collect();
        out.push('…');
        Some(out)
    }
}

async fn fetch_clean_excerpt(http: &Client, url: &str, max_chars: usize) -> Option<String> {
    if let Some(wiki) = fetch_wikipedia_summary_excerpt(http, url, max_chars).await {
        return Some(wiki);
    }
    let resp = http
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "text/html,application/xhtml+xml,text/plain;q=0.9")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://duckduckgo.com/")
        .timeout(Duration::from_millis(3200))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ctype.is_empty() && !ctype.contains("html") && !ctype.contains("text") {
        return None;
    }
    let body = resp.text().await.ok()?;
    let excerpt = extract_clean_page_text(&body, max_chars);
    if is_page_challenge(&body, &excerpt) || excerpt.len() < 40 {
        None
    } else {
        Some(excerpt)
    }
}

pub fn format_for_llm(query: &str, ranked: &[RankedSearchHit], elapsed_ms: u64) -> String {
    if ranked.is_empty() {
        return format!("No web search results found for \"{query}\" ({elapsed_ms}ms).");
    }
    let mut lines = vec![format!(
        "Web search results for \"{query}\" ({} ranked results, {elapsed_ms}ms):",
        ranked.len()
    )];
    for r in ranked {
        lines.push(format!(
            "\n[{}] {} ({})\nURL: {}",
            r.rank, r.title, r.domain, r.url
        ));
        if !r.snippet.is_empty() {
            lines.push(format!("Snippet: {}", r.snippet));
        }
        if let Some(ex) = &r.excerpt {
            lines.push(format!("Excerpt: {ex}"));
        }
    }
    lines.join("\n")
}

pub async fn run_search(
    http: &Client,
    query: &str,
    limit: usize,
    fetch_top: bool,
) -> Result<Value, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Search query cannot be empty.".into());
    }
    let clamped_limit = limit.clamp(1, 15);
    let started = Instant::now();

    let (ddg_html, ddg_ia, wiki, hn) = tokio::join!(
        search_ddg_html(http, q),
        search_ddg_instant(http, q),
        search_wikipedia(http, q),
        search_hackernews(http, q),
    );

    let mut raw: Vec<RawSearchHit> = Vec::new();
    let mut active_sources: Vec<String> = Vec::new();

    if !ddg_html.is_empty() {
        active_sources.push("duckduckgo".into());
        raw.extend(ddg_html);
    } else {
        let lite = search_ddg_lite(http, q).await;
        if !lite.is_empty() {
            active_sources.push("duckduckgo_lite".into());
            raw.extend(lite);
        }
    }
    if !ddg_ia.is_empty() {
        active_sources.push("ddg_instant".into());
        raw.extend(ddg_ia);
    }
    if !wiki.is_empty() {
        active_sources.push("wikipedia".into());
        raw.extend(wiki);
    }
    if !hn.is_empty() {
        active_sources.push("hackernews".into());
        raw.extend(hn);
    }

    let total_raw = raw.len();
    let mut ranked = rank_results(q, raw, clamped_limit);

    let mut excerpts_count = 0usize;
    if fetch_top && !ranked.is_empty() {
        // Fetch top 2 pages in parallel; if fewer than 2 succeed (e.g. 401/paywall),
        // fall back to ranks 3–4 so callers still get up to 2 clean excerpts.
        let batch1_n = ranked.len().min(2);
        let u0 = ranked[0].url.clone();
        let u1 = if batch1_n > 1 { Some(ranked[1].url.clone()) } else { None };
        let (ex0, ex1) = tokio::join!(
            fetch_clean_excerpt(http, &u0, 1200),
            async {
                match u1 {
                    Some(u) => fetch_clean_excerpt(http, &u, 1200).await,
                    None => None,
                }
            }
        );
        if let Some(e) = ex0 {
            ranked[0].excerpt = Some(e);
            excerpts_count += 1;
        }
        if batch1_n > 1 {
            if let Some(e) = ex1 {
                ranked[1].excerpt = Some(e);
                excerpts_count += 1;
            }
        }
        if excerpts_count < 2 && ranked.len() > 2 {
            let u2 = ranked[2].url.clone();
            let u3 = if ranked.len() > 3 { Some(ranked[3].url.clone()) } else { None };
            let (ex2, ex3) = tokio::join!(
                fetch_clean_excerpt(http, &u2, 1200),
                async {
                    match u3 {
                        Some(u) => fetch_clean_excerpt(http, &u, 1200).await,
                        None => None,
                    }
                }
            );
            if let Some(e) = ex2 {
                ranked[2].excerpt = Some(e);
                excerpts_count += 1;
            }
            if excerpts_count < 2 && ranked.len() > 3 {
                if let Some(e) = ex3 {
                    ranked[3].excerpt = Some(e);
                    excerpts_count += 1;
                }
            }
        }
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let results_json: Vec<Value> = ranked
        .iter()
        .map(|r| {
            json!({
                "rank": r.rank,
                "title": r.title,
                "url": r.url,
                "domain": r.domain,
                "snippet": r.snippet,
                "score": r.score,
                "sources": r.sources,
                "excerpt": r.excerpt,
            })
        })
        .collect();

    Ok(json!({
        "ok": true,
        "query": q,
        "elapsedMs": elapsed_ms,
        "sources": active_sources,
        "totalRaw": total_raw,
        "excerptsCount": excerpts_count,
        "results": results_json,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_html_entities_and_unwraps_ddg_redirects() {
        assert_eq!(
            clean_text("<b>Rust &amp; Tauri</b> &mdash; Fast&#39;s best &nbsp; app"),
            "Rust & Tauri — Fast's best app"
        );
        let redir = "//duckduckgo.com/l/?uddg=https%3A%2F%2Fdocs.rs%2Freqwest%3Futm_source%3Dddg%26page%3D1&rut=abc";
        assert_eq!(
            normalize_result_url(redir).as_deref(),
            Some("https://docs.rs/reqwest?page=1")
        );
        assert!(normalize_result_url("https://duckduckgo.com/y.js?ad_domain=foo").is_none());
    }

    #[test]
    fn parses_ddg_html_and_skips_challenge_pages() {
        let sample = r#"
            <div class="result">
              <a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fdoc.rust-lang.org%2Fbook%2F">The <b>Rust</b> Book</a>
              <a class="result__snippet">Official <b>Rust</b> programming language guide and reference.</a>
            </div>
        "#;
        let hits = parse_ddg_html(sample);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "The Rust Book");
        assert_eq!(hits[0].url, "https://doc.rust-lang.org/book/");
        assert!(hits[0].snippet.contains("Official Rust programming"));

        assert!(parse_ddg_html("<div class='anomaly-modal'>Verify you are human</div>").is_empty());
    }

    #[test]
    fn ranks_dedups_and_caps_domain_diversity() {
        let hits = vec![
            RawSearchHit {
                title: "Random blog".into(),
                url: "https://example.com/1".into(),
                snippet: "Something unrelated to systems coding.".into(),
                source: "duckduckgo",
                source_bonus: 1.0,
            },
            RawSearchHit {
                title: "Rust async guide".into(),
                url: "https://docs.rs/tokio/latest".into(),
                snippet: "Complete Rust async runtime guide for fast networking.".into(),
                source: "duckduckgo",
                source_bonus: 1.0,
            },
            RawSearchHit {
                title: "Rust async guide".into(),
                url: "https://www.docs.rs/tokio/latest/".into(),
                snippet: "Complete Rust async runtime guide for fast networking and Tokio.".into(),
                source: "wikipedia",
                source_bonus: 1.0,
            },
            RawSearchHit {
                title: "Rust async 2".into(),
                url: "https://docs.rs/async-std".into(),
                snippet: "Rust async alternative.".into(),
                source: "duckduckgo",
                source_bonus: 1.0,
            },
            RawSearchHit {
                title: "Rust async 3".into(),
                url: "https://docs.rs/smol".into(),
                snippet: "Rust async minimal runtime.".into(),
                source: "duckduckgo",
                source_bonus: 1.0,
            },
        ];
        let ranked = rank_results("rust async guide", hits, 3);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].domain, "docs.rs");
        assert_eq!(ranked[0].sources.len(), 2);
        assert!(ranked.iter().any(|r| r.domain == "example.com"));
    }

    #[test]
    fn extracts_clean_page_text_without_scripts_or_nav() {
        let html = r#"
            <html><head><style>body{color:red}</style><script>alert(1)</script></head>
            <body><nav>Home About Contact</nav>
            <article><p>This is a clean informative paragraph extracted for the AI model with enough length to exceed threshold.</p>
            <p>Second clean paragraph providing additional useful context about the page topic.</p></article>
            <footer>Copyright 2026</footer></body></html>
        "#;
        let text = extract_clean_page_text(html, 500);
        assert!(text.contains("clean informative paragraph"));
        assert!(!text.contains("alert(1)"));
        assert!(!text.contains("Home About"));
        assert!(!text.contains("Copyright"));
        // Real page mentioning "captcha" in script is NOT falsely dropped.
        let large_wiki_like = format!(
            "<html><body><script>var x='captcha';</script><article><p>{}</p></article></body></html>",
            "Informative encyclopedia content about Rust programming language safety and speed. ".repeat(8)
        );
        let wiki_txt = extract_clean_page_text(&large_wiki_like, 500);
        assert!(!is_page_challenge(&large_wiki_like, &wiki_txt));
        // Actual short Cloudflare challenge IS rejected.
        let cf = "<html><title>Just a moment...</title><body>cf-challenge enable javascript and cookies</body></html>";
        let cf_txt = extract_clean_page_text(cf, 500);
        assert!(is_page_challenge(cf, &cf_txt));
    }

    #[test]
    fn downranks_wikipedia_on_time_sensitive_queries_and_boosts_official_and_news() {
        let hits = vec![
            RawSearchHit {
                title: "Rust (programming language)".into(),
                url: "https://en.wikipedia.org/wiki/Rust_(programming_language)".into(),
                snippet: "Rust is a general-purpose programming language emphasizing performance.".into(),
                source: "wikipedia",
                source_bonus: 0.9,
            },
            RawSearchHit {
                title: "Announcing Rust 1.92.0".into(),
                url: "https://blog.rust-lang.org/2026/12/15/Rust-1.92.0/".into(),
                snippet: "December 15, 2026 — The Rust team is happy to announce a new version of Rust.".into(),
                source: "duckduckgo",
                source_bonus: 1.4,
            },
            RawSearchHit {
                title: "Bank of Japan rate decision".into(),
                url: "https://www.reuters.com/markets/asia/boj-rate-2026-12-18/".into(),
                snippet: "2026-12-18 — Bank of Japan announces its policy rate decision.".into(),
                source: "duckduckgo",
                source_bonus: 1.4,
            },
        ];
        assert!(is_time_sensitive_query("Rust latest release 2026"));
        let ranked = rank_results("Rust latest release 2026", hits, 5);
        assert_eq!(ranked[0].domain, "blog.rust-lang.org");
        assert!(
            ranked.iter().position(|r| r.domain == "en.wikipedia.org").unwrap()
                > ranked.iter().position(|r| r.domain == "blog.rust-lang.org").unwrap()
        );
    }

    #[test]
    fn collapses_cross_domain_duplicate_titles_and_prefers_global_locale() {
        let hits = vec![
            RawSearchHit {
                title: "Spice Garden Curry - Tripadvisor".into(),
                url: "https://www.tripadvisor.de/Restaurant_Review-Spice_Garden".into(),
                snippet: "Great curry near Wakoshi Station in Saitama.".into(),
                source: "duckduckgo",
                source_bonus: 1.4,
            },
            RawSearchHit {
                title: "Spice Garden Curry - Tripadvisor".into(),
                url: "https://www.tripadvisor.com.hk/Restaurant_Review-Spice_Garden".into(),
                snippet: "Great curry near Wakoshi Station in Saitama, open daily.".into(),
                source: "duckduckgo",
                source_bonus: 1.4,
            },
            RawSearchHit {
                title: "Spice Garden Curry - Tripadvisor".into(),
                url: "https://www.tripadvisor.com/Restaurant_Review-Spice_Garden".into(),
                snippet: "Best curry restaurant near Wakoshi Station.".into(),
                source: "duckduckgo",
                source_bonus: 1.4,
            },
        ];
        let ranked = rank_results("Best curry near Wakoshi Station", hits, 5);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].domain, "tripadvisor.com");
    }

    #[test]
    fn extracts_meta_description_fallback_when_body_is_sparse() {
        let html = r#"<html><head><meta name="description" content="Official release notes covering performance improvements and compiler fixes."></head><body><div id="app"></div></body></html>"#;
        let text = extract_clean_page_text(html, 500);
        assert!(text.contains("Official release notes"));
    }

    #[test]
    fn strips_mediawiki_templates_and_selects_ddg_locale() {
        let html = r#"<div class="mw-parser-output"><p>Rust is a systems programming language. {{Cite mailing list |last=Anderson |title=Announcement}} {{wikidata|property|edit|P348}} {{cslist|{{url|https://rust-lang.org}}}} It focuses on safety and performance.</p><textarea>{{infobox |name=Rust}}</textarea></div>"#;
        let text = extract_clean_page_text(html, 500);
        assert!(text.contains("Rust is a systems programming language."));
        assert!(text.contains("It focuses on safety and performance."));
        assert!(!text.contains("{{"));
        assert!(!text.contains("Cite mailing list"));
        assert!(!text.contains("wikidata"));
        assert!(!text.contains("cslist"));

        // Preserves harmless code placeholders outside MediaWiki pages.
        let doc = "Use template syntax {{username}} when greeting users.";
        assert_eq!(strip_mediawiki_templates(doc, false), doc);

        assert_eq!(pick_ddg_kl("Rust latest release 2026"), "us-en");
        assert_eq!(pick_ddg_kl("和光市駅 カレー おすすめ"), "jp-jp");
        assert_eq!(pick_ddg_kl("러스트 최신 릴리즈"), "kr-kr");
    }

    #[tokio::test]
    async fn live_benchmark_fetch_top_and_parallel_ddg() {
        if std::env::var("ZETO_LIVE_WS_BENCH").ok().as_deref() != Some("1") {
            return;
        }
        let http = Client::builder().build().unwrap();
        let (r1, r2, r3) = tokio::join!(
            run_search(&http, "Rust latest release 2026", 6, true),
            run_search(&http, "Bank of Japan rate decision December 2026", 6, false),
            run_search(&http, "Best curry near Wakoshi Station", 6, false),
        );
        for (name, res) in [("rust_fetch_top", r1), ("boj_parallel", r2), ("curry_dedup", r3)] {
            let v = res.unwrap();
            println!(
                "BENCH[{name}]: ms={} sources={:?} excerpts={} results={}",
                v["elapsedMs"],
                v["sources"],
                v["excerptsCount"],
                serde_json::to_string_pretty(&v["results"]).unwrap()
            );
        }
    }
}
