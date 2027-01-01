use super::{err_json, ok_json, AppState};
use crate::db::{now_local_stamp, ZetoDb};
use axum::extract::{Path as AxPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Datelike, Duration, Local, NaiveDate};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;
use tokio::sync::{broadcast, Mutex};

pub(crate) const ORG_FINANCE_ENTRIES_KV_KEY: &str = "my_org_finance_v1";
pub(crate) const ORG_FINANCE_CATEGORIES_KV_KEY: &str = "my_org_finance_categories_v1";
const ORG_MAX_FINANCE_ENTRIES: usize = 500;
const ORG_MAX_CATEGORIES: usize = 60;
const MAX_AMOUNT_USD: f64 = 100_000_000.0;

pub(crate) const DEFAULT_FINANCE_CATEGORIES: &[&str] = &[
    "API / Compute",
    "Payroll / Salaries",
    "Marketing",
    "Promo",
    "Software / Tools",
    "Operations",
    "Legal",
    "Client Revenue",
    "Product Revenue",
    "Other",
];

pub(crate) fn finance_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn round_usd(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

fn round_cost(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10_000.0).round() / 10_000.0
}

pub(crate) const ORG_MODEL_PRICING_KV_KEY: &str = "my_org_model_pricing_v1";

pub(crate) fn load_model_pricing(db: &ZetoDb) -> (HashMap<String, f64>, f64) {
    let mut rates = HashMap::new();
    let mut default_rate = 0.0;
    if let Ok(Some(Value::Object(obj))) = db.get_kv(ORG_MODEL_PRICING_KV_KEY) {
        if let Some(d) = obj
            .get("defaultUsdPerMillion")
            .and_then(|v| v.as_f64())
            .filter(|d| d.is_finite() && *d >= 0.0)
        {
            default_rate = d;
        }
        if let Some(Value::Object(map)) = obj.get("rates") {
            for (k, v) in map {
                if let Some(r) = v.as_f64().filter(|r| r.is_finite() && *r >= 0.0) {
                    rates.insert(k.trim().to_ascii_lowercase(), r);
                }
            }
        }
    }
    (rates, default_rate)
}

pub(crate) fn estimate_cost_usd_with_rates(
    model_id: &str,
    total_tokens: u64,
    rates: &HashMap<String, f64>,
    default_rate: f64,
) -> f64 {
    if total_tokens == 0 {
        return 0.0;
    }
    let per_million = rates
        .get(&model_id.trim().to_ascii_lowercase())
        .copied()
        .unwrap_or(default_rate);
    if !per_million.is_finite() || per_million <= 0.0 {
        return 0.0;
    }
    round_cost((total_tokens as f64 / 1_000_000.0) * per_million)
}

pub(crate) fn load_finance_entries(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(ORG_FINANCE_ENTRIES_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn save_finance_entries(db: &ZetoDb, list: &[Value]) -> Result<(), String> {
    let trimmed: Vec<Value> = list.iter().take(ORG_MAX_FINANCE_ENTRIES).cloned().collect();
    db.set_kv(ORG_FINANCE_ENTRIES_KV_KEY, &Value::Array(trimmed))
}

pub(crate) fn load_finance_categories(db: &ZetoDb) -> Vec<String> {
    let mut out: Vec<String> = DEFAULT_FINANCE_CATEGORIES
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Ok(Some(Value::Array(saved))) = db.get_kv(ORG_FINANCE_CATEGORIES_KV_KEY) {
        for item in saved {
            if let Some(s) = item.as_str() {
                let clean = s.trim();
                if !clean.is_empty() && !out.iter().any(|c| c.eq_ignore_ascii_case(clean)) {
                    out.push(clean.to_string());
                }
            }
        }
    }
    out
}

pub(crate) fn add_finance_category(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    raw_category: &str,
) -> Result<Vec<String>, String> {
    let clean = raw_category.trim();
    if clean.is_empty() || clean.chars().count() > 64 {
        return Err("Category name must be 1..=64 characters.".to_string());
    }
    let mut cats = load_finance_categories(db);
    if !cats.iter().any(|c| c.eq_ignore_ascii_case(clean)) {
        if cats.len() >= ORG_MAX_CATEGORIES {
            return Err(format!("Maximum of {ORG_MAX_CATEGORIES} categories reached."));
        }
        cats.push(clean.to_string());
        let saved_json: Vec<Value> = cats.iter().map(|c| json!(c)).collect();
        db.set_kv(ORG_FINANCE_CATEGORIES_KV_KEY, &Value::Array(saved_json))?;
        let _ = events_tx.send(json!({ "type": "org_updated", "financeCategory": clean }));
    }
    Ok(cats)
}

pub(crate) fn extract_iso_date(raw: &str) -> Option<NaiveDate> {
    let trimmed = raw.trim();
    let prefix = trimmed.get(..10)?;
    NaiveDate::parse_from_str(prefix, "%Y-%m-%d").ok()
}

pub(crate) fn record_finance_entry(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    args: &Value,
    default_recorded_by: &str,
) -> Result<Value, String> {
    let kind = args
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if kind != "revenue" && kind != "spend" {
        return Err("Field 'kind' must be 'revenue' or 'spend'.".to_string());
    }

    let amount_raw = args
        .get("amountUsd")
        .or_else(|| args.get("amount_usd"))
        .or_else(|| args.get("amount"))
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "Field 'amountUsd' must be a positive number.".to_string())?;
    if !amount_raw.is_finite() || amount_raw <= 0.0 || amount_raw > MAX_AMOUNT_USD {
        return Err(format!(
            "Field 'amountUsd' must be between 0.01 and {MAX_AMOUNT_USD}."
        ));
    }
    let amount_usd = round_usd(amount_raw);
    if amount_usd <= 0.0 {
        return Err("Field 'amountUsd' must be at least 0.01.".to_string());
    }

    let category = args
        .get("category")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if category.is_empty() || category.chars().count() > 64 {
        return Err("Field 'category' must be 1..=64 characters.".to_string());
    }

    let description = args
        .get("description")
        .or_else(|| args.get("note"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(500)
        .collect::<String>();

    let employee_id = args
        .get("employeeId")
        .or_else(|| args.get("employee_id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(100).collect::<String>());

    let today = Local::now().date_naive();
    let date_str = match args.get("date").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let parsed = NaiveDate::parse_from_str(raw, "%Y-%m-%d")
                .map_err(|_| "Field 'date' must use YYYY-MM-DD format.".to_string())?;
            parsed.format("%Y-%m-%d").to_string()
        }
        None => today.format("%Y-%m-%d").to_string(),
    };

    let recorded_by = args
        .get("recordedBy")
        .or_else(|| args.get("recorded_by"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_recorded_by)
        .chars()
        .take(80)
        .collect::<String>();

    // Best-effort register in dropdown category list; never block logging if list hits ORG_MAX_CATEGORIES.
    let _ = add_finance_category(db, events_tx, &category);

    let entry = json!({
        "id": format!("fin-{}", uuid::Uuid::new_v4().simple()),
        "kind": kind,
        "category": category,
        "amountUsd": amount_usd,
        "description": description,
        "employeeId": employee_id,
        "date": date_str,
        "recordedBy": recorded_by,
        "createdAt": now_local_stamp(),
    });

    let mut list = load_finance_entries(db);
    list.insert(0, entry.clone());
    list.sort_by(|a, b| {
        let da = a.get("date").and_then(|v| v.as_str()).unwrap_or("");
        let db_s = b.get("date").and_then(|v| v.as_str()).unwrap_or("");
        db_s.cmp(da).then_with(|| {
            let ca = a.get("createdAt").and_then(|v| v.as_str()).unwrap_or("");
            let cb = b.get("createdAt").and_then(|v| v.as_str()).unwrap_or("");
            cb.cmp(ca)
        })
    });
    save_finance_entries(db, &list)?;
    let _ = events_tx.send(json!({ "type": "org_updated", "financeEntry": entry }));
    Ok(entry)
}

fn month_start_offset(today: NaiveDate, months_back: i32) -> NaiveDate {
    let total_months = today.year() * 12 + (today.month() as i32 - 1) - months_back;
    let y = total_months.div_euclid(12);
    let m = (total_months.rem_euclid(12) + 1) as u32;
    NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(today)
}

pub(crate) fn compute_finance_summary(
    db: &ZetoDb,
    weekly_api_by_date: &HashMap<String, f64>,
) -> Value {
    let today = Local::now().date_naive();
    let entries = load_finance_entries(db);
    let categories = load_finance_categories(db);

    // Last 8 rolling 7-day buckets ending today (index 0 = oldest, 7 = current week).
    let mut week_buckets: Vec<(NaiveDate, NaiveDate, String, f64, f64)> = Vec::with_capacity(8);
    for w in (0..8).rev() {
        let end = today - Duration::days((w * 7) as i64);
        let start = end - Duration::days(6);
        let label = end.format("%b %d").to_string();
        week_buckets.push((start, end, label, 0.0, 0.0));
    }

    // Last 6 calendar months ending this month.
    let mut month_buckets: Vec<(String, String, f64, f64)> = Vec::with_capacity(6);
    for mb in (0..6).rev() {
        let ms = month_start_offset(today, mb);
        month_buckets.push((
            ms.format("%Y-%m").to_string(),
            ms.format("%b %y").to_string(),
            0.0,
            0.0,
        ));
    }

    let week_start = today - Duration::days(6);
    let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);

    let mut wk_rev = 0.0;
    let mut wk_manual_spend = 0.0;
    let mut wk_api_spend = 0.0;
    let mut mo_rev = 0.0;
    let mut mo_manual_spend = 0.0;
    let mut mo_api_spend = 0.0;
    let mut tot_rev = 0.0;
    let mut tot_manual_spend = 0.0;
    let mut tot_api_spend = 0.0;

    let mut wk_cats: BTreeMap<String, f64> = BTreeMap::new();
    let mut mo_cats: BTreeMap<String, f64> = BTreeMap::new();
    let mut tot_cats: BTreeMap<String, f64> = BTreeMap::new();

    for entry in &entries {
        let kind = entry.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let amount = entry.get("amountUsd").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !amount.is_finite() || amount <= 0.0 {
            continue;
        }
        let cat = entry
            .get("category")
            .and_then(|v| v.as_str())
            .unwrap_or("Other")
            .to_string();
        let entry_date = entry
            .get("date")
            .and_then(|v| v.as_str())
            .and_then(extract_iso_date);
        let entry_ym = entry_date.map(|d| d.format("%Y-%m").to_string());

        if kind == "revenue" {
            tot_rev += amount;
            if let Some(ed) = entry_date {
                if ed >= week_start && ed <= today {
                    wk_rev += amount;
                }
                if ed >= month_start && ed <= today {
                    mo_rev += amount;
                }
                for (s, e, _, rev, _) in &mut week_buckets {
                    if ed >= *s && ed <= *e {
                        *rev += amount;
                    }
                }
                if let Some(ref ym_s) = entry_ym {
                    for (ym, _, rev, _) in &mut month_buckets {
                        if ym == ym_s {
                            *rev += amount;
                        }
                    }
                }
            }
        } else if kind == "spend" {
            tot_manual_spend += amount;
            *tot_cats.entry(cat.clone()).or_insert(0.0) += amount;
            if let Some(ed) = entry_date {
                if ed >= week_start && ed <= today {
                    wk_manual_spend += amount;
                    *wk_cats.entry(cat.clone()).or_insert(0.0) += amount;
                }
                if ed >= month_start && ed <= today {
                    mo_manual_spend += amount;
                    *mo_cats.entry(cat.clone()).or_insert(0.0) += amount;
                }
                for (s, e, _, _, sp) in &mut week_buckets {
                    if ed >= *s && ed <= *e {
                        *sp += amount;
                    }
                }
                if let Some(ref ym_s) = entry_ym {
                    for (ym, _, _, sp) in &mut month_buckets {
                        if ym == ym_s {
                            *sp += amount;
                        }
                    }
                }
            }
        }
    }

    // Fold tracked LLM API/Compute spend from org chats into buckets & category breakdown.
    for (date_s, cost) in weekly_api_by_date {
        if !cost.is_finite() || *cost <= 0.0 {
            continue;
        }
        tot_api_spend += *cost;
        if let Some(d) = extract_iso_date(date_s) {
            let ym = d.format("%Y-%m").to_string();
            if d >= week_start && d <= today {
                wk_api_spend += *cost;
            }
            if d >= month_start && d <= today {
                mo_api_spend += *cost;
            }
            for (s, e, _, _, sp) in &mut week_buckets {
                if d >= *s && d <= *e {
                    *sp += *cost;
                }
            }
            for (my_ym, _, _, sp) in &mut month_buckets {
                if *my_ym == ym {
                    *sp += *cost;
                }
            }
        }
    }
    if wk_api_spend > 0.0 {
        *wk_cats.entry("API / Compute (Auto)".to_string()).or_insert(0.0) += wk_api_spend;
    }
    if mo_api_spend > 0.0 {
        *mo_cats.entry("API / Compute (Auto)".to_string()).or_insert(0.0) += mo_api_spend;
    }
    if tot_api_spend > 0.0 {
        *tot_cats.entry("API / Compute (Auto)".to_string()).or_insert(0.0) += tot_api_spend;
    }

    let map_cats = |m: BTreeMap<String, f64>| -> Vec<Value> {
        let mut items: Vec<(String, f64)> = m.into_iter().collect();
        items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        items
            .into_iter()
            .map(|(cat, amt)| json!({ "category": cat, "amountUsd": round_cost(amt) }))
            .collect()
    };

    let wk_total_spend = wk_manual_spend + wk_api_spend;
    let mo_total_spend = mo_manual_spend + mo_api_spend;
    let tot_total_spend = tot_manual_spend + tot_api_spend;

    let weekly_bucket_json: Vec<Value> = week_buckets
        .into_iter()
        .map(|(s, e, label, rev, sp)| {
            json!({
                "label": label,
                "startDate": s.format("%Y-%m-%d").to_string(),
                "endDate": e.format("%Y-%m-%d").to_string(),
                "revenue": round_usd(rev),
                "spend": round_cost(sp),
                "profitLoss": round_cost(rev - sp),
            })
        })
        .collect();

    let monthly_bucket_json: Vec<Value> = month_buckets
        .into_iter()
        .map(|(ym, label, rev, sp)| {
            json!({
                "label": label,
                "month": ym,
                "revenue": round_usd(rev),
                "spend": round_cost(sp),
                "profitLoss": round_cost(rev - sp),
            })
        })
        .collect();

    json!({
        "entries": entries,
        "categories": categories,
        "weekly": {
            "revenue": round_usd(wk_rev),
            "manualSpend": round_usd(wk_manual_spend),
            "apiSpend": round_cost(wk_api_spend),
            "totalSpend": round_cost(wk_total_spend),
            "profitLoss": round_cost(wk_rev - wk_total_spend),
            "categories": map_cats(wk_cats),
            "buckets": weekly_bucket_json,
        },
        "monthly": {
            "revenue": round_usd(mo_rev),
            "manualSpend": round_usd(mo_manual_spend),
            "apiSpend": round_cost(mo_api_spend),
            "totalSpend": round_cost(mo_total_spend),
            "profitLoss": round_cost(mo_rev - mo_total_spend),
            "categories": map_cats(mo_cats),
            "buckets": monthly_bucket_json,
        },
        "totals": {
            "revenue": round_usd(tot_rev),
            "manualSpend": round_usd(tot_manual_spend),
            "apiSpend": round_cost(tot_api_spend),
            "totalSpend": round_cost(tot_total_spend),
            "profitLoss": round_cost(tot_rev - tot_total_spend),
            "categories": map_cats(tot_cats),
        }
    })
}

pub(super) async fn get_finance_api(State(st): State<AppState>) -> Response {
    let empty_api = HashMap::new();
    let finance = compute_finance_summary(&st.db, &empty_api);
    let mut out = json!({ "ok": true });
    if let (Some(om), Some(fm)) = (out.as_object_mut(), finance.as_object()) {
        for (k, v) in fm {
            om.insert(k.clone(), v.clone());
        }
    }
    ok_json(out)
}

pub(super) async fn create_finance_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let _guard = finance_lock().lock().await;
    match record_finance_entry(&st.db, &st.events_tx, &body, "You") {
        Ok(entry) => (
            StatusCode::CREATED,
            Json(json!({
                "ok": true,
                "entry": entry,
                "categories": load_finance_categories(&st.db),
            })),
        )
            .into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_FINANCE", e),
    }
}

pub(super) async fn delete_finance_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    let _guard = finance_lock().lock().await;
    let mut list = load_finance_entries(&st.db);
    let before = list.len();
    list.retain(|e| e.get("id").and_then(|v| v.as_str()) != Some(id.as_str()));
    if list.len() == before {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Finance entry not found.");
    }
    if let Err(e) = save_finance_entries(&st.db, &list) {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e);
    }
    let _ = st.events_tx.send(json!({ "type": "org_updated", "deletedFinanceId": id }));
    ok_json(json!({ "ok": true, "deletedId": id }))
}

pub(super) async fn create_finance_category_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let _guard = finance_lock().lock().await;
    let name = body
        .get("category")
        .or_else(|| body.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match add_finance_category(&st.db, &st.events_tx, name) {
        Ok(categories) => ok_json(json!({ "ok": true, "categories": categories })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_CATEGORY", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finance_ledger_validates_adds_custom_categories_and_computes_pnl() {
        let dir = std::env::temp_dir().join(format!("zeto-org-fin-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        let (tx, _rx) = broadcast::channel::<Value>(16);

        // Invalid inputs rejected
        assert!(record_finance_entry(&db, &tx, &json!({ "kind": "bad", "category": "Ads", "amountUsd": 10 }), "Accountant").is_err());
        assert!(record_finance_entry(&db, &tx, &json!({ "kind": "spend", "category": "Ads", "amountUsd": -5 }), "Accountant").is_err());
        assert!(record_finance_entry(&db, &tx, &json!({ "kind": "spend", "category": "Ads", "amountUsd": 0 }), "Accountant").is_err());
        assert!(record_finance_entry(&db, &tx, &json!({ "kind": "spend", "category": "", "amountUsd": 10 }), "Accountant").is_err());
        assert!(record_finance_entry(&db, &tx, &json!({ "kind": "spend", "category": "Ads", "amountUsd": 10, "date": "2026/12/26" }), "Accountant").is_err());

        let today = Local::now().date_naive().format("%Y-%m-%d").to_string();
        record_finance_entry(
            &db,
            &tx,
            &json!({
                "kind": "revenue",
                "category": "Client Revenue",
                "amountUsd": 1000.0,
                "description": "Retainer invoice",
                "date": today
            }),
            "Accountant",
        )
        .expect("record revenue");

        record_finance_entry(
            &db,
            &tx,
            &json!({
                "kind": "spend",
                "category": "Cloud Hosting",
                "amountUsd": 250.0,
                "description": "GPU cluster",
                "date": today
            }),
            "Accountant",
        )
        .expect("record spend");

        let mut api_map = HashMap::new();
        api_map.insert(today.clone(), 50.0);

        let summary = compute_finance_summary(&db, &api_map);
        assert_eq!(summary["weekly"]["revenue"], json!(1000.0));
        assert_eq!(summary["weekly"]["manualSpend"], json!(250.0));
        assert_eq!(summary["weekly"]["apiSpend"], json!(50.0));
        assert_eq!(summary["weekly"]["totalSpend"], json!(300.0));
        assert_eq!(summary["weekly"]["profitLoss"], json!(700.0));
        assert_eq!(summary["weekly"]["buckets"].as_array().unwrap().len(), 8);
        assert_eq!(summary["monthly"]["buckets"].as_array().unwrap().len(), 6);
        let cats = summary["categories"].as_array().unwrap();
        assert!(cats.iter().any(|c| c == "Cloud Hosting"));

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
