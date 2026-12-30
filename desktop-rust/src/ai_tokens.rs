use crate::alarm::{is_quiet_time, AlarmEngine};
use crate::crypto::read_named_secret;
use crate::db::AppDatabase;
use crate::events::{AppEvent, EventBus};
use crate::finance::today_local_ymd;
use crate::models::{AiProviderAccount, AiProviderAccountInput, AiUsageSnapshot, NotchToastPayload};
use crate::win32_notch::is_fullscreen_or_busy_active;
use chrono::{Datelike, Local, SecondsFormat, TimeZone, Utc};
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(crate) const MAX_JSON_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_IMAGE_BYTES: usize = 512 * 1024;

pub(crate) fn shared_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .user_agent(format!("AWAKEN-Desktop/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| format!("Gagal membuat HTTP client: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

pub(crate) async fn read_response_capped(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err(format!("Respons melebihi batas {max_bytes} byte."));
        }
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Gagal membaca respons: {}", e.without_url()))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("Respons melebihi batas {max_bytes} byte."));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

pub(crate) async fn read_json_capped(resp: reqwest::Response) -> Result<Value, String> {
    let bytes = read_response_capped(resp, MAX_JSON_BYTES).await?;
    serde_json::from_slice(&bytes).map_err(|e| format!("JSON tidak valid: {e}"))
}

pub(crate) fn sanitize_reqwest_err(e: reqwest::Error) -> String {
    e.without_url().to_string()
}

pub(crate) fn is_https_url(url: &str) -> bool {
    url.trim().to_ascii_lowercase().starts_with("https://")
}

pub fn default_base_url(provider: &str) -> &'static str {
    match provider {
        "openrouter" => "https://openrouter.ai/api/v1",
        "deepseek" => "https://api.deepseek.com",
        "openai_admin" => "https://api.openai.com/v1",
        "anthropic_admin" => "https://api.anthropic.com/v1",
        "groq" => "https://api.groq.com/openai/v1",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta",
        _ => "",
    }
}

pub fn provider_display_name(provider: &str) -> &'static str {
    match provider {
        "openrouter" => "OpenRouter",
        "deepseek" => "DeepSeek",
        "openai_admin" => "OpenAI Admin",
        "anthropic_admin" => "Anthropic Admin",
        "groq" => "Groq",
        "gemini" => "Gemini API",
        _ => "AI Provider",
    }
}

pub fn compute_remaining_pct(
    balance_usd: Option<f64>,
    spent_usd: Option<f64>,
    limit_usd: Option<f64>,
    tokens_remaining: Option<i64>,
    tokens_limit: Option<i64>,
) -> Option<f64> {
    if let Some(lim) = limit_usd.filter(|v| *v > 0.0) {
        if let Some(bal) = balance_usd {
            return Some((bal / lim * 100.0).clamp(0.0, 100.0));
        }
        if let Some(spent) = spent_usd {
            return Some(((lim - spent).max(0.0) / lim * 100.0).clamp(0.0, 100.0));
        }
    }
    if let (Some(bal), Some(spent)) = (balance_usd, spent_usd) {
        let total = bal + spent;
        if total > 0.0 {
            return Some((bal / total * 100.0).clamp(0.0, 100.0));
        }
    }
    if let (Some(rem), Some(lim)) = (tokens_remaining, tokens_limit.filter(|v| *v > 0)) {
        return Some((rem as f64 / lim as f64 * 100.0).clamp(0.0, 100.0));
    }
    None
}

pub fn should_trigger_low_quota_alert(
    account: &AiProviderAccount,
    snap: &AiUsageSnapshot,
    today_ymd: &str,
) -> bool {
    if !account.enabled || snap.status != "ok" {
        return false;
    }
    let Some(pct) = snap.remaining_pct else {
        return false;
    };
    if pct > account.alert_threshold_pct {
        return false;
    }
    account.last_alerted_date.as_deref() != Some(today_ymd)
}

fn val_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn val_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64)),
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .ok()
            .or_else(|| s.trim().parse::<f64>().ok().map(|f| f.round() as i64)),
        _ => None,
    }
}

fn header_i64(headers: &HeaderMap, key: &str) -> Option<i64> {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i64>().ok())
}

fn header_str(headers: &HeaderMap, key: &str) -> Option<String> {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn new_snapshot(account_id: &str, metric_kind: &str) -> AiUsageSnapshot {
    AiUsageSnapshot {
        id: Uuid::new_v4().to_string(),
        account_id: account_id.to_string(),
        fetched_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        status: "ok".to_string(),
        metric_kind: metric_kind.to_string(),
        balance_usd: None,
        spent_usd: None,
        limit_usd: None,
        tokens_used: None,
        tokens_remaining: None,
        tokens_limit: None,
        requests_remaining: None,
        requests_limit: None,
        remaining_pct: None,
        reset_at: None,
        error_message: None,
    }
}

fn error_snapshot(account_id: &str, metric_kind: &str, message: impl Into<String>) -> AiUsageSnapshot {
    let mut s = new_snapshot(account_id, metric_kind);
    s.status = "error".to_string();
    s.error_message = Some(message.into());
    s
}

pub fn parse_openrouter_usage(
    account_id: &str,
    credits_json: Option<&Value>,
    key_json: Option<&Value>,
    monthly_budget_usd: Option<f64>,
) -> Result<AiUsageSnapshot, String> {
    let credits_data = credits_json.and_then(|v| v.get("data"));
    let key_data = key_json.and_then(|v| v.get("data"));

    if credits_data.is_none() && key_data.is_none() {
        return Err("Respons OpenRouter tidak memuat data kredit atau limit.".into());
    }

    let mut snap = new_snapshot(account_id, "balance_usd");
    let key_limit = key_data.and_then(|d| d.get("limit")).and_then(val_f64);
    let key_remaining = key_data
        .and_then(|d| d.get("limit_remaining"))
        .and_then(val_f64);
    let key_usage = key_data
        .and_then(|d| {
            d.get("usage_monthly")
                .or_else(|| d.get("usage"))
                .or_else(|| d.get("usage_daily"))
        })
        .and_then(val_f64);

    if let Some(cd) = credits_data {
        let total_credits = cd.get("total_credits").and_then(val_f64);
        let total_usage = cd.get("total_usage").and_then(val_f64);
        if let (Some(total), Some(used)) = (total_credits, total_usage) {
            snap.balance_usd = Some((total - used).max(0.0));
            snap.spent_usd = Some(used.max(0.0));
            snap.limit_usd = monthly_budget_usd
                .filter(|v| *v > 0.0)
                .or_else(|| key_limit.filter(|v| *v > 0.0))
                .or_else(|| Some(total).filter(|v| *v > 0.0));
        }
    }

    if snap.balance_usd.is_none() {
        snap.balance_usd = key_remaining.map(|v| v.max(0.0));
        snap.spent_usd = key_usage.map(|v| v.max(0.0));
        snap.limit_usd = monthly_budget_usd
            .filter(|v| *v > 0.0)
            .or_else(|| key_limit.filter(|v| *v > 0.0));
    }

    if snap.balance_usd.is_none() && snap.spent_usd.is_none() {
        return Err("Field kredit OpenRouter tidak ditemukan dalam respons API.".into());
    }

    snap.remaining_pct = compute_remaining_pct(
        snap.balance_usd,
        snap.spent_usd,
        snap.limit_usd,
        snap.tokens_remaining,
        snap.tokens_limit,
    );
    Ok(snap)
}

pub fn parse_deepseek_usage(
    account_id: &str,
    balance_json: &Value,
    monthly_budget_usd: Option<f64>,
) -> Result<AiUsageSnapshot, String> {
    let infos = balance_json
        .get("balance_infos")
        .and_then(Value::as_array)
        .ok_or_else(|| "Respons DeepSeek tidak memuat balance_infos.".to_string())?;
    let selected = infos
        .iter()
        .find(|item| {
            item.get("currency")
                .and_then(Value::as_str)
                .is_some_and(|c| c.eq_ignore_ascii_case("USD"))
        })
        .or_else(|| infos.first())
        .ok_or_else(|| "Daftar balance DeepSeek kosong.".to_string())?;

    let total_balance = selected
        .get("total_balance")
        .and_then(val_f64)
        .ok_or_else(|| "Field total_balance DeepSeek tidak valid.".to_string())?;
    let granted = selected.get("granted_balance").and_then(val_f64).unwrap_or(0.0);
    let topped_up = selected.get("topped_up_balance").and_then(val_f64).unwrap_or(0.0);

    let mut snap = new_snapshot(account_id, "balance_usd");
    snap.balance_usd = Some(total_balance.max(0.0));
    snap.limit_usd = monthly_budget_usd
        .filter(|v| *v > 0.0)
        .or_else(|| {
            let combined = (granted + topped_up).max(total_balance);
            if combined > 0.0 { Some(combined) } else { None }
        });
    snap.remaining_pct = compute_remaining_pct(
        snap.balance_usd,
        snap.spent_usd,
        snap.limit_usd,
        None,
        None,
    );
    Ok(snap)
}

pub fn parse_openai_admin_usage(
    account_id: &str,
    costs_json: &Value,
    usage_json: Option<&Value>,
    monthly_budget_usd: Option<f64>,
    token_quota_limit: Option<i64>,
) -> Result<AiUsageSnapshot, String> {
    let buckets = costs_json
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Respons OpenAI Costs tidak memuat array data.".to_string())?;

    let mut spent_usd = 0.0_f64;
    for bucket in buckets {
        if let Some(results) = bucket.get("results").and_then(Value::as_array) {
            for r in results {
                if let Some(amount) = r.get("amount").and_then(|a| a.get("value")).and_then(val_f64) {
                    spent_usd += amount.max(0.0);
                }
            }
        }
    }

    let mut tokens_used: Option<i64> = None;
    if let Some(uj) = usage_json.and_then(|v| v.get("data")).and_then(Value::as_array) {
        let mut total_tok = 0_i64;
        for bucket in uj {
            if let Some(results) = bucket.get("results").and_then(Value::as_array) {
                for r in results {
                    let input = r.get("input_tokens").and_then(val_i64).unwrap_or(0);
                    let output = r.get("output_tokens").and_then(val_i64).unwrap_or(0);
                    total_tok += input.max(0) + output.max(0);
                }
            }
        }
        tokens_used = Some(total_tok);
    }

    let mut snap = new_snapshot(account_id, "spend_usd");
    snap.spent_usd = Some(spent_usd);
    snap.limit_usd = monthly_budget_usd.filter(|v| *v > 0.0);
    snap.balance_usd = snap.limit_usd.map(|lim| (lim - spent_usd).max(0.0));
    snap.tokens_used = tokens_used;
    snap.tokens_limit = token_quota_limit.filter(|v| *v > 0);
    snap.tokens_remaining = match (snap.tokens_limit, snap.tokens_used) {
        (Some(lim), Some(used)) => Some((lim - used).max(0)),
        _ => None,
    };
    snap.remaining_pct = compute_remaining_pct(
        snap.balance_usd,
        snap.spent_usd,
        snap.limit_usd,
        snap.tokens_remaining,
        snap.tokens_limit,
    );
    Ok(snap)
}

pub fn parse_anthropic_admin_usage(
    account_id: &str,
    cost_json: &Value,
    usage_json: Option<&Value>,
    monthly_budget_usd: Option<f64>,
    token_quota_limit: Option<i64>,
) -> Result<AiUsageSnapshot, String> {
    let buckets = cost_json
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Respons Anthropic Cost Report tidak memuat array data.".to_string())?;

    let mut spent_usd = 0.0_f64;
    for bucket in buckets {
        if let Some(results) = bucket.get("results").and_then(Value::as_array) {
            for r in results {
                if let Some(amt) = r.get("amount").and_then(val_f64) {
                    // Anthropic cost_report returns amounts in USD cents.
                    spent_usd += amt.max(0.0) / 100.0;
                }
            }
        } else if let Some(amt) = bucket.get("amount").and_then(val_f64) {
            spent_usd += amt.max(0.0) / 100.0;
        }
    }

    let mut tokens_used: Option<i64> = None;
    if let Some(uj) = usage_json.and_then(|v| v.get("data")).and_then(Value::as_array) {
        let mut total_tok = 0_i64;
        for bucket in uj {
            if let Some(results) = bucket.get("results").and_then(Value::as_array) {
                for r in results {
                    let uncached = r.get("uncached_input_tokens").and_then(val_i64).unwrap_or(0);
                    let cache_read = r.get("cache_read_input_tokens").and_then(val_i64).unwrap_or(0);
                    let cache_create = r
                        .get("cache_creation")
                        .map(|cc| {
                            cc.get("ephemeral_1h_input_tokens")
                                .and_then(val_i64)
                                .unwrap_or(0)
                                + cc
                                    .get("ephemeral_5m_input_tokens")
                                    .and_then(val_i64)
                                    .unwrap_or(0)
                        })
                        .unwrap_or(0);
                    let legacy_in = r.get("input_tokens").and_then(val_i64).unwrap_or(0);
                    let output = r.get("output_tokens").and_then(val_i64).unwrap_or(0);
                    let input_sum = if uncached + cache_read + cache_create > 0 {
                        uncached + cache_read + cache_create
                    } else {
                        legacy_in
                    };
                    total_tok += input_sum.max(0) + output.max(0);
                }
            }
        }
        tokens_used = Some(total_tok);
    }

    let mut snap = new_snapshot(account_id, "spend_usd");
    snap.spent_usd = Some(spent_usd);
    snap.limit_usd = monthly_budget_usd.filter(|v| *v > 0.0);
    snap.balance_usd = snap.limit_usd.map(|lim| (lim - spent_usd).max(0.0));
    snap.tokens_used = tokens_used;
    snap.tokens_limit = token_quota_limit.filter(|v| *v > 0);
    snap.tokens_remaining = match (snap.tokens_limit, snap.tokens_used) {
        (Some(lim), Some(used)) => Some((lim - used).max(0)),
        _ => None,
    };
    snap.remaining_pct = compute_remaining_pct(
        snap.balance_usd,
        snap.spent_usd,
        snap.limit_usd,
        snap.tokens_remaining,
        snap.tokens_limit,
    );
    Ok(snap)
}

pub fn parse_rate_limit_provider_usage(
    account_id: &str,
    headers: &HeaderMap,
    token_quota_limit: Option<i64>,
    requests_verified: bool,
) -> AiUsageSnapshot {
    let mut snap = new_snapshot(account_id, "rate_limit_tokens");
    let hdr_tok_rem = header_i64(headers, "x-ratelimit-remaining-tokens");
    let hdr_tok_lim = header_i64(headers, "x-ratelimit-limit-tokens");
    let hdr_req_rem = header_i64(headers, "x-ratelimit-remaining-requests");
    let hdr_req_lim = header_i64(headers, "x-ratelimit-limit-requests");

    snap.tokens_remaining = hdr_tok_rem;
    snap.tokens_limit = hdr_tok_lim.or_else(|| token_quota_limit.filter(|v| *v > 0));
    snap.tokens_used = match (snap.tokens_limit, snap.tokens_remaining) {
        (Some(lim), Some(rem)) => Some((lim - rem).max(0)),
        _ => None,
    };
    snap.requests_remaining = hdr_req_rem;
    snap.requests_limit = hdr_req_lim;
    snap.reset_at = header_str(headers, "x-ratelimit-reset-tokens")
        .or_else(|| header_str(headers, "x-ratelimit-reset-requests"));
    snap.remaining_pct = compute_remaining_pct(
        None,
        None,
        None,
        snap.tokens_remaining,
        snap.tokens_limit,
    )
    .or_else(|| match (hdr_req_rem, hdr_req_lim) {
        (Some(rem), Some(lim)) if lim > 0 => {
            Some((rem as f64 / lim as f64 * 100.0).clamp(0.0, 100.0))
        }
        _ => None,
    });

    if !requests_verified {
        snap.status = "error".to_string();
        snap.error_message = Some("Terkena rate limit provider (HTTP 429).".into());
    }
    snap
}

fn utc_month_bounds() -> (String, String, i64, i64) {
    let now = Utc::now();
    let start = Utc
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .single()
        .unwrap_or(now);
    (
        start.to_rfc3339_opts(SecondsFormat::Secs, true),
        now.to_rfc3339_opts(SecondsFormat::Secs, true),
        start.timestamp(),
        now.timestamp().max(start.timestamp() + 1),
    )
}

fn resolve_base_url(provider: &str, custom: Option<&str>) -> Result<String, String> {
    let raw = custom
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(|| default_base_url(provider).to_string());
    if raw.is_empty() {
        return Err("Base URL provider kosong.".into());
    }
    if !is_https_url(&raw) {
        return Err("Base URL provider wajib menggunakan https://.".into());
    }
    Ok(raw)
}

async fn fetch_anthropic_paginated(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
    start_iso: &str,
    end_iso: &str,
) -> Result<Value, String> {
    let mut all_data: Vec<Value> = Vec::new();
    let mut page_cursor: Option<String> = None;
    let mut seen_cursors = std::collections::HashSet::new();

    for _ in 0..12 {
        let mut req = client
            .get(url)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .query(&[
                ("starting_at", start_iso),
                ("ending_at", end_iso),
                ("bucket_width", "1d"),
                ("limit", "31"),
            ]);
        if let Some(ref cursor) = page_cursor {
            req = req.query(&[("page", cursor.as_str())]);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Gagal terhubung ke Anthropic Admin: {}", sanitize_reqwest_err(e)))?;
        if !resp.status().is_success() {
            return Err(map_auth_error("anthropic_admin", resp.status().as_u16()));
        }
        let json = read_json_capped(resp).await?;
        if let Some(arr) = json.get("data").and_then(Value::as_array) {
            all_data.extend(arr.iter().cloned());
        }
        let has_more = json.get("has_more").and_then(Value::as_bool).unwrap_or(false);
        let next = json
            .get("next_page")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if has_more {
            if let Some(cursor) = next {
                if seen_cursors.insert(cursor.clone()) {
                    page_cursor = Some(cursor);
                    continue;
                }
            }
        }
        break;
    }

    Ok(serde_json::json!({ "data": all_data }))
}

fn map_auth_error(provider: &str, status: u16) -> String {
    match (provider, status) {
        ("openai_admin", 401 | 403) => {
            "Akses ditolak (401/403). OpenAI Usage/Costs membutuhkan Admin API Key (sk-admin-...).".into()
        }
        ("anthropic_admin", 401 | 403) => {
            "Akses ditolak (401/403). Anthropic Usage/Cost membutuhkan Admin API Key (sk-ant-admin...).".into()
        }
        (_, 401 | 403) => {
            format!("API Key ditolak atau tidak memiliki izin (HTTP {status}).")
        }
        _ => format!("Provider mengembalikan status HTTP {status}."),
    }
}

pub async fn fetch_live_snapshot(
    account: &AiProviderAccount,
    api_key: &str,
) -> AiUsageSnapshot {
    let metric_kind = match account.provider.as_str() {
        "openrouter" | "deepseek" => "balance_usd",
        "openai_admin" | "anthropic_admin" => "spend_usd",
        _ => "rate_limit_tokens",
    };

    let client = match shared_http_client() {
        Ok(c) => c,
        Err(e) => return error_snapshot(&account.id, metric_kind, e),
    };
    let base = match resolve_base_url(&account.provider, account.base_url.as_deref()) {
        Ok(b) => b,
        Err(e) => return error_snapshot(&account.id, metric_kind, e),
    };

    match account.provider.as_str() {
        "openrouter" => {
            let credits_resp = client
                .get(format!("{base}/credits"))
                .bearer_auth(api_key)
                .send()
                .await;

            let mut credits_json: Option<Value> = None;
            let mut last_err: Option<String> = None;
            match credits_resp {
                Ok(r) if r.status().is_success() => {
                    credits_json = read_json_capped(r).await.ok();
                }
                Ok(r) => {
                    let code = r.status().as_u16();
                    if code == 401 || code == 403 {
                        return error_snapshot(&account.id, metric_kind, map_auth_error("openrouter", code));
                    }
                    last_err = Some(map_auth_error("openrouter", code));
                }
                Err(e) => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        format!("Gagal terhubung ke OpenRouter: {}", sanitize_reqwest_err(e)),
                    );
                }
            }

            let key_json = match client
                .get(format!("{base}/auth/key"))
                .bearer_auth(api_key)
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => read_json_capped(r).await.ok(),
                Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        map_auth_error("openrouter", r.status().as_u16()),
                    );
                }
                _ => None,
            };

            match parse_openrouter_usage(
                &account.id,
                credits_json.as_ref(),
                key_json.as_ref(),
                account.monthly_budget_usd,
            ) {
                Ok(snap) => snap,
                Err(e) => error_snapshot(&account.id, metric_kind, last_err.unwrap_or(e)),
            }
        }
        "deepseek" => {
            let resp = match client
                .get(format!("{base}/user/balance"))
                .bearer_auth(api_key)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        format!("Gagal terhubung ke DeepSeek: {}", sanitize_reqwest_err(e)),
                    )
                }
            };
            let code = resp.status().as_u16();
            if !resp.status().is_success() {
                return error_snapshot(&account.id, metric_kind, map_auth_error("deepseek", code));
            }
            match read_json_capped(resp).await {
                Ok(json) => match parse_deepseek_usage(&account.id, &json, account.monthly_budget_usd) {
                    Ok(snap) => snap,
                    Err(e) => error_snapshot(&account.id, metric_kind, e),
                },
                Err(e) => error_snapshot(
                    &account.id,
                    metric_kind,
                    format!("Gagal membaca JSON saldo DeepSeek: {e}"),
                ),
            }
        }
        "openai_admin" => {
            let (_, _, start_ts, end_ts) = utc_month_bounds();
            let mut req = client
                .get(format!("{base}/organization/costs"))
                .bearer_auth(api_key)
                .query(&[
                    ("start_time", start_ts.to_string()),
                    ("end_time", end_ts.to_string()),
                    ("bucket_width", "1d".to_string()),
                    ("limit", "31".to_string()),
                ]);
            if let Some(org) = account.org_or_project_id.as_deref() {
                req = req.header("OpenAI-Organization", org);
            }
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        format!("Gagal terhubung ke OpenAI Admin: {}", sanitize_reqwest_err(e)),
                    )
                }
            };
            if !resp.status().is_success() {
                return error_snapshot(
                    &account.id,
                    metric_kind,
                    map_auth_error("openai_admin", resp.status().as_u16()),
                );
            }
            let costs_json = match read_json_capped(resp).await {
                Ok(j) => j,
                Err(e) => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        format!("Gagal membaca biaya OpenAI: {e}"),
                    )
                }
            };

            let mut usage_req = client
                .get(format!("{base}/organization/usage/completions"))
                .bearer_auth(api_key)
                .query(&[
                    ("start_time", start_ts.to_string()),
                    ("end_time", end_ts.to_string()),
                    ("bucket_width", "1d".to_string()),
                    ("limit", "31".to_string()),
                ]);
            if let Some(org) = account.org_or_project_id.as_deref() {
                usage_req = usage_req.header("OpenAI-Organization", org);
            }
            let usage_json = match usage_req.send().await {
                Ok(r) if r.status().is_success() => read_json_capped(r).await.ok(),
                _ => None,
            };

            match parse_openai_admin_usage(
                &account.id,
                &costs_json,
                usage_json.as_ref(),
                account.monthly_budget_usd,
                account.token_quota_limit,
            ) {
                Ok(snap) => snap,
                Err(e) => error_snapshot(&account.id, metric_kind, e),
            }
        }
        "anthropic_admin" => {
            let (start_iso, end_iso, _, _) = utc_month_bounds();
            let cost_url = format!("{base}/organizations/cost_report");
            let cost_json =
                match fetch_anthropic_paginated(client, &cost_url, api_key, &start_iso, &end_iso)
                    .await
                {
                    Ok(j) => j,
                    Err(e) => return error_snapshot(&account.id, metric_kind, e),
                };

            let usage_url = format!("{base}/organizations/usage_report/messages");
            let usage_json =
                fetch_anthropic_paginated(client, &usage_url, api_key, &start_iso, &end_iso)
                    .await
                    .ok();

            match parse_anthropic_admin_usage(
                &account.id,
                &cost_json,
                usage_json.as_ref(),
                account.monthly_budget_usd,
                account.token_quota_limit,
            ) {
                Ok(snap) => snap,
                Err(e) => error_snapshot(&account.id, metric_kind, e),
            }
        }
        "groq" => {
            let resp = match client
                .get(format!("{base}/models"))
                .bearer_auth(api_key)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        format!("Gagal terhubung ke Groq: {}", sanitize_reqwest_err(e)),
                    )
                }
            };
            let code = resp.status().as_u16();
            if resp.status().is_success() {
                parse_rate_limit_provider_usage(
                    &account.id,
                    resp.headers(),
                    account.token_quota_limit,
                    true,
                )
            } else if code == 429 {
                parse_rate_limit_provider_usage(
                    &account.id,
                    resp.headers(),
                    account.token_quota_limit,
                    false,
                )
            } else {
                error_snapshot(&account.id, metric_kind, map_auth_error("groq", code))
            }
        }
        "gemini" => {
            let resp = match client
                .get(format!("{base}/models"))
                .header("x-goog-api-key", api_key)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    return error_snapshot(
                        &account.id,
                        metric_kind,
                        format!("Gagal terhubung ke Gemini API: {}", sanitize_reqwest_err(e)),
                    )
                }
            };
            let code = resp.status().as_u16();
            if resp.status().is_success() {
                parse_rate_limit_provider_usage(
                    &account.id,
                    resp.headers(),
                    account.token_quota_limit,
                    true,
                )
            } else if code == 429 {
                parse_rate_limit_provider_usage(
                    &account.id,
                    resp.headers(),
                    account.token_quota_limit,
                    false,
                )
            } else {
                error_snapshot(&account.id, metric_kind, map_auth_error("gemini", code))
            }
        }
        other => error_snapshot(
            &account.id,
            metric_kind,
            format!("Provider tidak dikenal: {other}"),
        ),
    }
}

#[derive(Clone)]
pub struct AiTokenMonitor {
    db: AppDatabase,
    alarm: AlarmEngine,
    last_polled: Arc<Mutex<HashMap<String, Instant>>>,
}

impl AiTokenMonitor {
    pub fn new(db: AppDatabase, alarm: AlarmEngine) -> Self {
        Self {
            db,
            alarm,
            last_polled: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn start(&self, rt: &tokio::runtime::Handle, events: EventBus) {
        let monitor = self.clone();
        rt.spawn(async move {
            tokio::time::sleep(Duration::from_secs(4)).await;
            let _ = monitor.poll_due_accounts(&events).await;
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let _ = monitor.poll_due_accounts(&events).await;
            }
        });
    }

    async fn poll_due_accounts(&self, events: &EventBus) -> Result<(), String> {
        let items = self.db.get_ai_accounts()?;
        for item in items {
            if !item.account.enabled {
                continue;
            }
            let is_due = {
                let guard = self.last_polled.lock().map_err(|e| e.to_string())?;
                match guard.get(&item.account.id) {
                    Some(prev) => {
                        prev.elapsed().as_secs() >= item.account.refresh_interval_sec.max(60) as u64
                    }
                    None => true,
                }
            };
            if is_due {
                let _ = self.refresh_account(events, &item.account.id).await;
            }
        }
        Ok(())
    }

    pub async fn test_connection(&self, input: &AiProviderAccountInput) -> Result<AiUsageSnapshot, String> {
        let raw_key = input
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                input
                    .id
                    .as_deref()
                    .and_then(|id| {
                        read_named_secret(&self.db.secrets_fallback_path(), &format!("ai_key:{id}"))
                    })
            })
            .ok_or_else(|| "API Key belum diisi atau tidak ditemukan di vault.".to_string())?;

        let probe_account = AiProviderAccount {
            id: input.id.clone().unwrap_or_else(|| "probe".into()),
            provider: input.provider.trim().to_lowercase(),
            label: input.label.trim().to_string(),
            base_url: input.base_url.clone(),
            org_or_project_id: input.org_or_project_id.clone(),
            monthly_budget_usd: input.monthly_budget_usd,
            token_quota_limit: input.token_quota_limit,
            alert_threshold_pct: input.alert_threshold_pct.unwrap_or(20.0),
            refresh_interval_sec: input.refresh_interval_sec.unwrap_or(300),
            enabled: input.enabled.unwrap_or(true),
            api_key_masked: String::new(),
            last_alerted_date: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        Ok(fetch_live_snapshot(&probe_account, &raw_key).await)
    }

    pub async fn save_account(
        &self,
        events: &EventBus,
        input: AiProviderAccountInput,
    ) -> Result<AiProviderAccount, String> {
        let saved = self.db.upsert_ai_account(&input)?;
        if saved.enabled {
            let _ = self.refresh_account(events, &saved.id).await;
        } else {
            events.emit(AppEvent::AiTokensUpdated);
        }
        Ok(saved)
    }

    pub fn delete_account(&self, events: &EventBus, id: &str) -> Result<(), String> {
        self.db.delete_ai_account(id)?;
        if let Ok(mut guard) = self.last_polled.lock() {
            guard.remove(id);
        }
        events.emit(AppEvent::AiTokensUpdated);
        Ok(())
    }

    pub async fn refresh_account(
        &self,
        events: &EventBus,
        account_id: &str,
    ) -> Result<AiUsageSnapshot, String> {
        let account = self
            .db
            .get_ai_account(account_id)?
            .ok_or_else(|| "Akun AI tidak ditemukan.".to_string())?;
        let secret_key = format!("ai_key:{}", account.id);
        let api_key = read_named_secret(&self.db.secrets_fallback_path(), &secret_key);

        let snap = match api_key {
            Some(key) if !key.trim().is_empty() => fetch_live_snapshot(&account, &key).await,
            _ => error_snapshot(
                &account.id,
                "balance_usd",
                "API Key tidak ditemukan di Credential Vault lokal.",
            ),
        };

        self.db.insert_ai_usage_snapshot(&snap)?;
        if let Ok(mut guard) = self.last_polled.lock() {
            guard.insert(account.id.clone(), Instant::now());
        }

        self.maybe_emit_low_quota_alert(events, &account, &snap);
        events.emit(AppEvent::AiTokensUpdated);
        Ok(snap)
    }

    pub async fn refresh_all(&self, events: &EventBus) -> Result<usize, String> {
        let accounts = self.db.get_ai_accounts()?;
        let mut refreshed = 0_usize;
        for item in accounts {
            if item.account.enabled {
                let _ = self.refresh_account(events, &item.account.id).await?;
                refreshed += 1;
            }
        }
        Ok(refreshed)
    }

    fn maybe_emit_low_quota_alert(
        &self,
        events: &EventBus,
        account: &AiProviderAccount,
        snap: &AiUsageSnapshot,
    ) {
        let today = today_local_ymd();
        if !should_trigger_low_quota_alert(account, snap, &today) {
            return;
        }
        if is_fullscreen_or_busy_active() {
            return;
        }
        if let Ok(quiet) = self.db.get_quiet_hours() {
            if is_quiet_time(&quiet, Local::now().naive_local()) {
                return;
            }
        }
        let pct = snap.remaining_pct.unwrap_or(0.0);
        let title = format!("Kuota AI Menipis: {}", account.label);
        let detail = if let Some(bal) = snap.balance_usd {
            format!(
                "{} tersisa {:.0}% (${bal:.2}).",
                provider_display_name(&account.provider),
                pct
            )
        } else if let Some(rem) = snap.tokens_remaining {
            format!(
                "{} tersisa {:.0}% ({rem} token).",
                provider_display_name(&account.provider),
                pct
            )
        } else {
            format!(
                "{} berada di bawah ambang {:.0}% (tersisa {:.0}%).",
                provider_display_name(&account.provider),
                account.alert_threshold_pct,
                pct
            )
        };

        let item = self
            .alarm
            .push_app_notification("AWAKEN AI", &title, &detail);
        let toast = NotchToastPayload {
            id: item.id,
            app_id: format!("awaken.ai_token.{}", account.id),
            app_name: "AWAKEN AI".into(),
            title,
            body: detail,
            timestamp: item.timestamp,
        };
        events.emit(AppEvent::NotchToast(toast));
        let _ = self.db.mark_ai_account_alerted(&account.id, &today);
    }
}
