use crate::db::ZetoDb;
use serde::{Deserialize, Serialize};

pub const DELIVERY_RETRY_KV: &str = "cron_delivery_retries_v1";
pub const CRON_INCIDENTS_KV: &str = "cron_incidents_v1";
pub const MAX_CRON_INCIDENTS: usize = 100;
pub const MAX_DELIVERY_RETRIES: usize = 500;
const MAX_INCIDENT_MSG_CHARS: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissedRunEntry {
    pub job_id: String,
    pub scheduled_for_ms: i64,
    pub detected_at_ms: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeliveryRetryItem {
    pub id: String,
    pub job_id: String,
    pub target: String,
    pub payload: String,
    pub attempts: u32,
    pub max_attempts: u32,
    pub next_retry_at_ms: i64,
    pub last_error: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CronIncident {
    pub id: String,
    pub job_id: String,
    pub severity: String,
    pub message: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HoldState {
    pub quota_hold_until_ms: Option<i64>,
    pub quota_reason: Option<String>,
    pub maintenance_hold_until_ms: Option<i64>,
    pub maintenance_reason: Option<String>,
}

/// Computes missed scheduled run timestamps in `(last_run_ms, now_ms]` in O(1),
/// returning at most the most recent `max_catchup` timestamps in ascending order.
pub fn compute_missed_runs(
    last_run_ms: Option<i64>,
    interval_secs: u64,
    now_ms: i64,
    max_catchup: usize,
) -> Vec<i64> {
    if interval_secs == 0 || max_catchup == 0 {
        return Vec::new();
    }
    let Some(last) = last_run_ms else {
        return Vec::new();
    };
    let Some(interval_ms) = i64::try_from(interval_secs)
        .ok()
        .and_then(|s| s.checked_mul(1000))
    else {
        return Vec::new();
    };
    if interval_ms <= 0 || now_ms <= last {
        return Vec::new();
    }

    let elapsed = (now_ms as i128) - (last as i128);
    let interval_i128 = interval_ms as i128;
    let total_missed = elapsed / interval_i128;
    if total_missed <= 0 {
        return Vec::new();
    }

    let take = total_missed.min(max_catchup as i128);
    let first_k = total_missed - take + 1;
    let mut runs = Vec::with_capacity(take as usize);
    for k in first_k..=total_missed {
        if let Some(delta) = k.checked_mul(interval_i128) {
            if let Ok(ts) = i64::try_from((last as i128) + delta) {
                runs.push(ts);
            }
        }
    }
    runs
}

/// Returns `Some(reason)` if dispatch is currently paused due to an active quota
/// or maintenance hold; returns `None` if no hold is active or all holds expired.
pub fn should_hold_dispatch(hold: &HoldState, now_ms: i64) -> Option<String> {
    if let Some(until) = hold.quota_hold_until_ms {
        if now_ms < until {
            let reason = hold
                .quota_reason
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("quota hold active");
            return Some(format!("{reason} (until {until} ms)"));
        }
    }
    if let Some(until) = hold.maintenance_hold_until_ms {
        if now_ms < until {
            let reason = hold
                .maintenance_reason
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("maintenance hold active");
            return Some(format!("{reason} (until {until} ms)"));
        }
    }
    None
}

/// Computes overflow-safe exponential backoff in milliseconds, clamped to `max_ms`.
pub fn next_backoff_ms(attempt: u32, base_ms: u64, max_ms: u64) -> u64 {
    if base_ms == 0 || max_ms == 0 {
        return 0;
    }
    let shift = attempt.min(63);
    let factor = 1u64 << shift;
    base_ms.saturating_mul(factor).min(max_ms)
}

/// Resolves the effective model identifier for a scheduled job without hardcoding
/// any provider or model name.
pub fn resolve_job_model(job_pinned_model: Option<&str>, routing_default: &str) -> String {
    if let Some(pinned) = job_pinned_model.map(str::trim).filter(|s| !s.is_empty()) {
        return pinned.to_string();
    }
    routing_default.trim().to_string()
}

pub fn enqueue_delivery_retry(db: &ZetoDb, item: DeliveryRetryItem) -> Result<(), String> {
    if item.id.trim().is_empty() {
        return Err("Delivery retry id must not be empty.".to_string());
    }
    let mut items = load_retries(db);
    if let Some(existing) = items.iter_mut().find(|r| r.id == item.id) {
        *existing = item;
    } else {
        items.push(item);
    }
    if items.len() > MAX_DELIVERY_RETRIES {
        items.sort_by_key(|r| r.created_at_ms);
        let drop_count = items.len() - MAX_DELIVERY_RETRIES;
        items.drain(0..drop_count);
    }
    save_retries(db, &items)
}

pub fn list_due_retries(db: &ZetoDb, now_ms: i64) -> Vec<DeliveryRetryItem> {
    let mut due: Vec<DeliveryRetryItem> = load_retries(db)
        .into_iter()
        .filter(|r| r.next_retry_at_ms <= now_ms && (r.max_attempts == 0 || r.attempts < r.max_attempts))
        .collect();
    due.sort_by_key(|r| r.next_retry_at_ms);
    due
}

pub fn mark_retry_done(db: &ZetoDb, id: &str) -> Result<bool, String> {
    let mut items = load_retries(db);
    let before = items.len();
    items.retain(|r| r.id != id);
    if items.len() == before {
        return Ok(false);
    }
    save_retries(db, &items)?;
    Ok(true)
}

/// Appends an incident to the bounded cron incident ring buffer (max 100 entries).
pub fn record_cron_incident(
    db: &ZetoDb,
    job_id: &str,
    severity: &str,
    message: &str,
) -> Result<CronIncident, String> {
    let sev = match severity.trim().to_ascii_lowercase().as_str() {
        "info" => "info",
        "warning" | "warn" => "warning",
        "error" => "error",
        "critical" => "critical",
        _ => "warning",
    };
    let clipped_msg: String = message.trim().chars().take(MAX_INCIDENT_MSG_CHARS).collect();
    let incident = CronIncident {
        id: uuid::Uuid::new_v4().to_string(),
        job_id: job_id.trim().to_string(),
        severity: sev.to_string(),
        message: clipped_msg,
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
    };

    let mut list = list_cron_incidents(db);
    list.push(incident.clone());
    if list.len() > MAX_CRON_INCIDENTS {
        let drop_count = list.len() - MAX_CRON_INCIDENTS;
        list.drain(0..drop_count);
    }
    let val = serde_json::to_value(&list).map_err(|e| e.to_string())?;
    db.set_kv(CRON_INCIDENTS_KV, &val)?;
    Ok(incident)
}

pub fn list_cron_incidents(db: &ZetoDb) -> Vec<CronIncident> {
    db.get_kv(CRON_INCIDENTS_KV)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value::<Vec<CronIncident>>(v).ok())
        .unwrap_or_default()
}

fn load_retries(db: &ZetoDb) -> Vec<DeliveryRetryItem> {
    db.get_kv(DELIVERY_RETRY_KV)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value::<Vec<DeliveryRetryItem>>(v).ok())
        .unwrap_or_default()
}

fn save_retries(db: &ZetoDb, items: &[DeliveryRetryItem]) -> Result<(), String> {
    let val = serde_json::to_value(items).map_err(|e| e.to_string())?;
    db.set_kv(DELIVERY_RETRY_KV, &val)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_db() -> (PathBuf, ZetoDb) {
        let dir = std::env::temp_dir().join(format!(
            "zeto-cron-resilience-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        (dir, db)
    }

    #[test]
    fn computes_missed_runs_with_catchup_cap() {
        assert!(compute_missed_runs(None, 60, 120_000, 5).is_empty());
        assert!(compute_missed_runs(Some(1000), 0, 120_000, 5).is_empty());
        assert!(compute_missed_runs(Some(1000), 60, 1000, 5).is_empty());
        assert!(compute_missed_runs(Some(1000), 60, 59_999, 5).is_empty());
        assert!(compute_missed_runs(Some(1000), 60, 120_000, 0).is_empty());

        // Exact 3 missed intervals
        assert_eq!(
            compute_missed_runs(Some(0), 60, 180_000, 10),
            vec![60_000, 120_000, 180_000]
        );

        // 10 missed intervals capped to most recent 3
        assert_eq!(
            compute_missed_runs(Some(0), 60, 600_000, 3),
            vec![480_000, 540_000, 600_000]
        );
    }

    #[test]
    fn evaluates_hold_state_backoff_and_model_resolution() {
        let hold = HoldState {
            quota_hold_until_ms: Some(5_000),
            quota_reason: Some("rate limit".to_string()),
            maintenance_hold_until_ms: Some(10_000),
            maintenance_reason: Some("db compact".to_string()),
        };
        assert!(should_hold_dispatch(&hold, 4_999)
            .unwrap()
            .contains("rate limit"));
        assert!(should_hold_dispatch(&hold, 5_000)
            .unwrap()
            .contains("db compact"));
        assert!(should_hold_dispatch(&hold, 10_000).is_none());

        assert_eq!(next_backoff_ms(0, 500, 10_000), 500);
        assert_eq!(next_backoff_ms(1, 500, 10_000), 1_000);
        assert_eq!(next_backoff_ms(4, 500, 10_000), 8_000);
        assert_eq!(next_backoff_ms(10, 500, 10_000), 10_000);
        assert_eq!(next_backoff_ms(100, u64::MAX, 60_000), 60_000);
        assert_eq!(next_backoff_ms(2, 0, 10_000), 0);

        assert_eq!(
            resolve_job_model(Some("provider/pinned-model"), "provider/default-model"),
            "provider/pinned-model"
        );
        assert_eq!(
            resolve_job_model(Some("   "), "provider/default-model"),
            "provider/default-model"
        );
        assert_eq!(
            resolve_job_model(None, "provider/default-model"),
            "provider/default-model"
        );
    }

    #[test]
    fn manages_retry_queue_and_incident_ring_buffer() {
        let (dir, db) = temp_db();

        enqueue_delivery_retry(
            &db,
            DeliveryRetryItem {
                id: "r1".to_string(),
                job_id: "job-a".to_string(),
                target: "webhook".to_string(),
                payload: "{}".to_string(),
                attempts: 1,
                max_attempts: 5,
                next_retry_at_ms: 2_000,
                last_error: Some("timeout".to_string()),
                created_at_ms: 1_000,
            },
        )
        .unwrap();
        enqueue_delivery_retry(
            &db,
            DeliveryRetryItem {
                id: "r2".to_string(),
                job_id: "job-b".to_string(),
                target: "webhook".to_string(),
                payload: "{}".to_string(),
                attempts: 1,
                max_attempts: 5,
                next_retry_at_ms: 1_500,
                last_error: None,
                created_at_ms: 1_100,
            },
        )
        .unwrap();
        enqueue_delivery_retry(
            &db,
            DeliveryRetryItem {
                id: "r3".to_string(),
                job_id: "job-c".to_string(),
                target: "webhook".to_string(),
                payload: "{}".to_string(),
                attempts: 0,
                max_attempts: 5,
                next_retry_at_ms: 5_000,
                last_error: None,
                created_at_ms: 1_200,
            },
        )
        .unwrap();
        // Exhausted item (attempts >= max_attempts) must not be returned as due.
        enqueue_delivery_retry(
            &db,
            DeliveryRetryItem {
                id: "r_exhausted".to_string(),
                job_id: "job-d".to_string(),
                target: "webhook".to_string(),
                payload: "{}".to_string(),
                attempts: 5,
                max_attempts: 5,
                next_retry_at_ms: 1_000,
                last_error: Some("permanent".to_string()),
                created_at_ms: 900,
            },
        )
        .unwrap();

        let due: Vec<String> = list_due_retries(&db, 2_500)
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(due, vec!["r2", "r1"]);

        assert!(mark_retry_done(&db, "r2").unwrap());
        assert!(!mark_retry_done(&db, "r2").unwrap());
        let due_after: Vec<String> = list_due_retries(&db, 2_500)
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(due_after, vec!["r1"]);

        for i in 0..105 {
            record_cron_incident(&db, "job-ring", "error", &format!("incident {i}")).unwrap();
        }
        let incidents = list_cron_incidents(&db);
        assert_eq!(incidents.len(), MAX_CRON_INCIDENTS);
        assert_eq!(incidents[0].message, "incident 5");
        assert_eq!(incidents[99].message, "incident 104");

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
