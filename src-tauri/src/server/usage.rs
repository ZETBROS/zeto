use super::org_finance::{estimate_cost_usd_with_rates, extract_iso_date, load_model_pricing};
use super::org_governance::is_org_chat_record;
use super::{ok_json, AppState};
use crate::db::ZetoDb;
use axum::extract::State;
use axum::response::Response;
use chrono::{Datelike, Duration, Local, NaiveDate};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

const DAILY_WINDOW_DAYS: i64 = 14;
const MONTHLY_WINDOW_MONTHS: usize = 6;

#[derive(Default, Clone)]
struct BucketAcc {
    tokens: u64,
    thinking_tokens: u64,
    answer_tokens: u64,
    cost_usd: f64,
    messages: u64,
}

#[derive(Default)]
struct ScopeAcc {
    total_tokens: u64,
    thinking_tokens: u64,
    answer_tokens: u64,
    total_cost_usd: f64,
    message_count: u64,
    daily: BTreeMap<String, BucketAcc>,
    monthly: BTreeMap<String, BucketAcc>,
    by_model: HashMap<String, BucketAcc>,
}

fn round_usd4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10_000.0).round() / 10_000.0
}

fn month_key(date: NaiveDate) -> String {
    format!("{:04}-{:02}", date.year(), date.month())
}

fn prev_month(year: i32, month: u32) -> (i32, u32) {
    if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    }
}

fn month_label(year: i32, month: u32) -> String {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let idx = month.saturating_sub(1).min(11) as usize;
    format!("{} {}", NAMES[idx], year % 100)
}

impl ScopeAcc {
    fn new_seeded(today: NaiveDate) -> Self {
        let mut acc = Self::default();
        for offset in (0..DAILY_WINDOW_DAYS).rev() {
            let d = today - Duration::days(offset);
            acc.daily.insert(d.format("%Y-%m-%d").to_string(), BucketAcc::default());
        }
        let mut y = today.year();
        let mut m = today.month();
        let mut keys = Vec::with_capacity(MONTHLY_WINDOW_MONTHS);
        for _ in 0..MONTHLY_WINDOW_MONTHS {
            keys.push(format!("{y:04}-{m:02}"));
            (y, m) = prev_month(y, m);
        }
        for k in keys.into_iter().rev() {
            acc.monthly.insert(k, BucketAcc::default());
        }
        acc
    }

    fn record(
        &mut self,
        date_opt: Option<NaiveDate>,
        model_id: &str,
        thinking_tokens: u64,
        answer_tokens: u64,
        cost_usd: f64,
    ) {
        let total = thinking_tokens.saturating_add(answer_tokens);
        self.message_count += 1;
        if total == 0 && cost_usd == 0.0 {
            return;
        }
        self.total_tokens = self.total_tokens.saturating_add(total);
        self.thinking_tokens = self.thinking_tokens.saturating_add(thinking_tokens);
        self.answer_tokens = self.answer_tokens.saturating_add(answer_tokens);
        self.total_cost_usd += cost_usd;

        let model_key = if model_id.trim().is_empty() {
            "Unassigned"
        } else {
            model_id.trim()
        };
        let mb = self.by_model.entry(model_key.to_string()).or_default();
        mb.tokens = mb.tokens.saturating_add(total);
        mb.thinking_tokens = mb.thinking_tokens.saturating_add(thinking_tokens);
        mb.answer_tokens = mb.answer_tokens.saturating_add(answer_tokens);
        mb.cost_usd += cost_usd;
        mb.messages += 1;

        if let Some(d) = date_opt {
            let dk = d.format("%Y-%m-%d").to_string();
            if let Some(b) = self.daily.get_mut(&dk) {
                b.tokens = b.tokens.saturating_add(total);
                b.thinking_tokens = b.thinking_tokens.saturating_add(thinking_tokens);
                b.answer_tokens = b.answer_tokens.saturating_add(answer_tokens);
                b.cost_usd += cost_usd;
                b.messages += 1;
            }
            let mk = month_key(d);
            if let Some(b) = self.monthly.get_mut(&mk) {
                b.tokens = b.tokens.saturating_add(total);
                b.thinking_tokens = b.thinking_tokens.saturating_add(thinking_tokens);
                b.answer_tokens = b.answer_tokens.saturating_add(answer_tokens);
                b.cost_usd += cost_usd;
                b.messages += 1;
            }
        }
    }

    fn to_json(&self) -> Value {
        let daily: Vec<Value> = self
            .daily
            .iter()
            .map(|(k, b)| {
                let lbl = NaiveDate::parse_from_str(k, "%Y-%m-%d")
                    .map(|d| d.format("%b %-d").to_string())
                    .unwrap_or_else(|_| k.clone());
                json!({
                    "date": k,
                    "label": lbl,
                    "tokens": b.tokens,
                    "thinkingTokens": b.thinking_tokens,
                    "answerTokens": b.answer_tokens,
                    "costUsd": round_usd4(b.cost_usd),
                    "messages": b.messages,
                })
            })
            .collect();

        let monthly: Vec<Value> = self
            .monthly
            .iter()
            .map(|(k, b)| {
                let mut parts = k.split('-');
                let y = parts.next().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let m = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
                json!({
                    "date": k,
                    "label": month_label(y, m),
                    "tokens": b.tokens,
                    "thinkingTokens": b.thinking_tokens,
                    "answerTokens": b.answer_tokens,
                    "costUsd": round_usd4(b.cost_usd),
                    "messages": b.messages,
                })
            })
            .collect();

        let mut models: Vec<(&String, &BucketAcc)> = self.by_model.iter().collect();
        models.sort_by(|a, b| b.1.tokens.cmp(&a.1.tokens).then_with(|| a.0.cmp(b.0)));
        let by_model: Vec<Value> = models
            .into_iter()
            .map(|(id, b)| {
                json!({
                    "modelId": id,
                    "tokens": b.tokens,
                    "thinkingTokens": b.thinking_tokens,
                    "answerTokens": b.answer_tokens,
                    "costUsd": round_usd4(b.cost_usd),
                    "messages": b.messages,
                })
            })
            .collect();

        json!({
            "totalTokens": self.total_tokens,
            "thinkingTokens": self.thinking_tokens,
            "answerTokens": self.answer_tokens,
            "totalCostUsd": round_usd4(self.total_cost_usd),
            "messageCount": self.message_count,
            "daily": daily,
            "monthly": monthly,
            "byModel": by_model,
        })
    }
}

fn msg_date(entry: &Value, fallback: Option<NaiveDate>) -> Option<NaiveDate> {
    for key in ["sentAt", "createdAt", "timestamp", "updatedAt", "finishedAt"] {
        if let Some(s) = entry.get(key).and_then(Value::as_str) {
            if let Some(d) = extract_iso_date(s) {
                return Some(d);
            }
        }
    }
    fallback
}

fn collect_model_sets(db: &ZetoDb) -> (std::collections::HashSet<String>, std::collections::HashSet<String>) {
    let mut api_models = std::collections::HashSet::new();
    if let Ok(providers) = db.list_providers(false) {
        for p in providers {
            if !p.get("hasKey").and_then(Value::as_bool).unwrap_or(false) {
                continue;
            }
            if let Some(arr) = p.get("models").and_then(Value::as_array) {
                for m in arr {
                    if let Some(s) = m.as_str() {
                        let lo = s.trim().to_ascii_lowercase();
                        if !lo.is_empty() {
                            api_models.insert(lo);
                        }
                    }
                }
            }
        }
    }

    let mut zetbros_models = std::collections::HashSet::new();
    for s in super::desktop_models::load_selected_model_ids(db) {
        let lo = s.trim().to_ascii_lowercase();
        if !lo.is_empty() {
            zetbros_models.insert(lo);
        }
    }
    if let Ok(Some(meta)) = db.get_kv(super::desktop_auth::DESKTOP_AUTH_META_KV) {
        if let Some(arr) = meta.get("models").and_then(Value::as_array) {
            for m in arr {
                if let Some(s) = m.get("id").and_then(Value::as_str) {
                    let lo = s.trim().to_ascii_lowercase();
                    if !lo.is_empty() && !api_models.contains(&lo) {
                        zetbros_models.insert(lo);
                    }
                }
            }
        }
    }
    (zetbros_models, api_models)
}

fn is_zetbros_model(
    model_id: &str,
    msg_provider: Option<&str>,
    zetbros_models: &std::collections::HashSet<String>,
    api_models: &std::collections::HashSet<String>,
) -> bool {
    if let Some(p) = msg_provider {
        let lp = p.trim().to_ascii_lowercase();
        if lp == "zetbros" || lp == "zetbros-cloud" || lp == "prov-zetbros-cloud" {
            return true;
        }
        if !lp.is_empty() {
            return false;
        }
    }
    let lo = model_id.trim().to_ascii_lowercase();
    if lo.is_empty() {
        return false;
    }
    if zetbros_models.contains(&lo) {
        return true;
    }
    if api_models.contains(&lo) {
        return false;
    }
    false
}

fn accumulate_messages_split(
    all_acc: &mut ScopeAcc,
    zb_acc: &mut ScopeAcc,
    api_acc: &mut ScopeAcc,
    msgs: Option<&Vec<Value>>,
    fallback_model: &str,
    fallback_date: Option<NaiveDate>,
    rates: &HashMap<String, f64>,
    default_rate: f64,
    zetbros_models: &std::collections::HashSet<String>,
    api_models: &std::collections::HashSet<String>,
) {
    let Some(arr) = msgs else { return };
    for m in arr {
        let mt = m.get("thinkingTokens").and_then(Value::as_u64).unwrap_or(0);
        let ma = m.get("answerTokens").and_then(Value::as_u64).unwrap_or(0);
        let model = m
            .get("modelId")
            .or_else(|| m.get("model"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_model);
        let msg_prov = m.get("provider").and_then(Value::as_str);
        let total = mt.saturating_add(ma);
        let cost = estimate_cost_usd_with_rates(model, total, rates, default_rate);
        if total > 0 || cost > 0.0 {
            let d = msg_date(m, fallback_date);
            all_acc.record(d, model, mt, ma, cost);
            if is_zetbros_model(model, msg_prov, zetbros_models, api_models) {
                zb_acc.record(d, model, mt, ma, cost);
            } else {
                api_acc.record(d, model, mt, ma, 0.0);
            }
        }
    }
}

pub(crate) fn compute_usage_summary(db: &ZetoDb, today: NaiveDate) -> Value {
    let (rates, default_rate) = load_model_pricing(db);
    let pricing_configured = !rates.is_empty() || default_rate > 0.0;
    let (zetbros_models, api_models) = collect_model_sets(db);

    let mut assistant_acc = ScopeAcc::new_seeded(today);
    let mut chats_acc = ScopeAcc::new_seeded(today);
    let mut org_acc = ScopeAcc::new_seeded(today);

    let mut zb_assistant = ScopeAcc::new_seeded(today);
    let mut zb_chats = ScopeAcc::new_seeded(today);
    let mut zb_org = ScopeAcc::new_seeded(today);

    let mut api_assistant = ScopeAcc::new_seeded(today);
    let mut api_chats = ScopeAcc::new_seeded(today);
    let mut api_org = ScopeAcc::new_seeded(today);

    if let Ok(asst) = db.get_assistant() {
        let model = asst.get("modelId").and_then(Value::as_str).unwrap_or("");
        let fallback_d = msg_date(&asst, Some(today));
        accumulate_messages_split(
            &mut assistant_acc,
            &mut zb_assistant,
            &mut api_assistant,
            asst.get("messages").and_then(Value::as_array),
            model,
            fallback_d,
            &rates,
            default_rate,
            &zetbros_models,
            &api_models,
        );
        accumulate_messages_split(
            &mut assistant_acc,
            &mut zb_assistant,
            &mut api_assistant,
            asst.get("subAgents").and_then(Value::as_array),
            model,
            fallback_d,
            &rates,
            default_rate,
            &zetbros_models,
            &api_models,
        );
    }

    for chat in db.list_chats().unwrap_or_default() {
        let model = chat.get("modelId").and_then(Value::as_str).unwrap_or("");
        let fallback_d = msg_date(&chat, Some(today));
        let (all_t, zb_t, api_t) = if is_org_chat_record(&chat) {
            (&mut org_acc, &mut zb_org, &mut api_org)
        } else {
            (&mut chats_acc, &mut zb_chats, &mut api_chats)
        };
        accumulate_messages_split(
            all_t,
            zb_t,
            api_t,
            chat.get("messages").and_then(Value::as_array),
            model,
            fallback_d,
            &rates,
            default_rate,
            &zetbros_models,
            &api_models,
        );
        accumulate_messages_split(
            all_t,
            zb_t,
            api_t,
            chat.get("subAgents").and_then(Value::as_array),
            model,
            fallback_d,
            &rates,
            default_rate,
            &zetbros_models,
            &api_models,
        );
    }

    let remote_zetbros = db
        .get_kv(super::desktop_auth::DESKTOP_AUTH_META_KV)
        .ok()
        .flatten()
        .and_then(|m| m.get("usage").cloned())
        .unwrap_or(Value::Null);

    json!({
        "ok": true,
        "pricingConfigured": pricing_configured,
        "assistant": assistant_acc.to_json(),
        "chats": chats_acc.to_json(),
        "org": org_acc.to_json(),
        "zetbros": {
            "assistant": zb_assistant.to_json(),
            "chats": zb_chats.to_json(),
            "org": zb_org.to_json(),
            "remote": remote_zetbros,
        },
        "apiLocal": {
            "assistant": api_assistant.to_json(),
            "chats": api_chats.to_json(),
            "org": api_org.to_json(),
        },
    })
}

pub(super) async fn get_usage_api(State(st): State<AppState>) -> Response {
    let today = Local::now().date_naive();
    ok_json(compute_usage_summary(&st.db, today))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::org_finance::ORG_MODEL_PRICING_KV_KEY;

    #[test]
    fn isolates_usage_across_assistant_chats_and_org() {
        let dir = std::env::temp_dir().join(format!("zeto-usage-test-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let stamp = "2026-12-29 10:00";

        db.set_kv(
            ORG_MODEL_PRICING_KV_KEY,
            &json!({
                "defaultUsdPerMillion": 0.0,
                "rates": { "model-a": 2.0, "model-b": 5.0 }
            }),
        )
        .unwrap();

        let mut asst = db.get_assistant().unwrap();
        asst["modelId"] = json!("model-a");
        asst["messages"] = json!([
            { "id": "a1", "role": "head-agent", "modelId": "model-a", "thinkingTokens": 100_000, "answerTokens": 400_000, "sentAt": stamp }
        ]);
        db.save_assistant(&asst).unwrap();

        db.upsert_chat(&json!({
            "id": "chat-personal",
            "title": "Personal",
            "modelId": "model-a",
            "messages": [
                { "id": "c1", "role": "assistant", "thinkingTokens": 50_000, "answerTokens": 150_000, "sentAt": stamp }
            ]
        }))
        .unwrap();

        db.upsert_chat(&json!({
            "id": "chat-org",
            "title": "Org · CEO",
            "isOrgChat": true,
            "orgNodeId": "ceo",
            "orgRole": "CEO",
            "modelId": "model-b",
            "messages": [
                { "id": "o1", "role": "assistant", "thinkingTokens": 200_000, "answerTokens": 800_000, "sentAt": stamp }
            ]
        }))
        .unwrap();

        let summary = compute_usage_summary(&db, today);
        assert_eq!(summary["pricingConfigured"], json!(true));
        assert_eq!(summary["assistant"]["totalTokens"], json!(500_000));
        assert_eq!(summary["assistant"]["totalCostUsd"], json!(1.0));
        assert_eq!(summary["chats"]["totalTokens"], json!(200_000));
        assert_eq!(summary["chats"]["totalCostUsd"], json!(0.4));
        assert_eq!(summary["org"]["totalTokens"], json!(1_000_000));
        assert_eq!(summary["org"]["totalCostUsd"], json!(5.0));
        assert_eq!(summary["assistant"]["daily"].as_array().unwrap().len(), 14);
        assert_eq!(summary["org"]["monthly"].as_array().unwrap().len(), 6);

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
