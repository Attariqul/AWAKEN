use crate::models::*;
use chrono::{Datelike, Duration, Local, NaiveDate};
use std::collections::HashMap;

const SHORT_WEEKDAYS: [&str; 7] = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];
const SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];
const FULL_MONTHS: [&str; 12] = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus",
    "September", "Oktober", "November", "Desember",
];

pub fn today_local_ymd() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

pub fn calculate_wallet_balance(wallet: &Wallet, transactions: &[Transaction]) -> i64 {
    let mut balance = wallet.initial_balance;
    for tx in transactions {
        if tx.deleted_at.is_some() {
            continue;
        }
        match tx.tx_type.as_str() {
            "income" if tx.wallet_id == wallet.id => balance = balance.saturating_add(tx.amount),
            "expense" if tx.wallet_id == wallet.id => balance = balance.saturating_sub(tx.amount),
            "transfer" => {
                if tx.wallet_id == wallet.id {
                    balance = balance.saturating_sub(tx.amount);
                }
                if tx.transfer_to_wallet_id.as_deref() == Some(&wallet.id) {
                    balance = balance.saturating_add(tx.amount);
                }
            }
            _ => {}
        }
    }
    balance
}

pub fn calculate_all_wallet_balances(
    wallets: &[Wallet],
    transactions: &[Transaction],
) -> HashMap<String, i64> {
    let mut out = HashMap::new();
    for w in wallets {
        if w.deleted_at.is_none() {
            out.insert(w.id.clone(), calculate_wallet_balance(w, transactions));
        }
    }
    out
}

pub fn calculate_cash_flow_summary(
    wallets: &[Wallet],
    transactions: &[Transaction],
    reference_ymd: &str,
) -> CashFlowSummary {
    let month_prefix = &reference_ymd[..7.min(reference_ymd.len())];
    let balances = calculate_all_wallet_balances(wallets, transactions);
    let deleted_wallet_ids: std::collections::HashSet<&str> = wallets
        .iter()
        .filter(|w| w.deleted_at.is_some())
        .map(|w| w.id.as_str())
        .collect();
    let mut total_balance = 0i64;
    for w in wallets {
        if w.deleted_at.is_none() && !w.is_archived {
            total_balance = total_balance.saturating_add(balances.get(&w.id).copied().unwrap_or(0));
        }
    }

    let mut monthly_income = 0i64;
    let mut monthly_expense = 0i64;
    let mut expense_by_category: HashMap<String, i64> = HashMap::new();

    for tx in transactions {
        if tx.deleted_at.is_some()
            || deleted_wallet_ids.contains(tx.wallet_id.as_str())
            || !tx.tx_date.starts_with(month_prefix)
        {
            continue;
        }
        match tx.tx_type.as_str() {
            "income" => monthly_income = monthly_income.saturating_add(tx.amount),
            "expense" => {
                monthly_expense = monthly_expense.saturating_add(tx.amount);
                let entry = expense_by_category.entry(tx.category.clone()).or_insert(0);
                *entry = entry.saturating_add(tx.amount);
            }
            _ => {}
        }
    }

    CashFlowSummary {
        total_balance,
        monthly_income,
        monthly_expense,
        net_cash_flow: monthly_income.saturating_sub(monthly_expense),
        expense_by_category,
    }
}

pub fn calculate_budget_progress(
    budget: &Budget,
    transactions: &[Transaction],
    reference_ymd: &str,
) -> BudgetProgress {
    let ref_date = NaiveDate::parse_from_str(reference_ymd, "%Y-%m-%d")
        .unwrap_or_else(|_| Local::now().date_naive());

    let start_day = budget.start_day.clamp(1, 31);
    let (start_dt, end_dt) = if budget.period_type == "weekly" {
        let target_weekday = ((start_day - 1).rem_euclid(7)) as u32 + 1;
        let cur_wd = ref_date.weekday().number_from_monday();
        let offset = (cur_wd + 7 - target_weekday) % 7;
        let s = ref_date - Duration::days(offset as i64);
        (s, s + Duration::days(6))
    } else {
        let this_start = clamped_month_date(ref_date.year(), ref_date.month(), start_day as u32);
        if ref_date >= this_start {
            let (ny, nm) = if ref_date.month() == 12 {
                (ref_date.year() + 1, 1)
            } else {
                (ref_date.year(), ref_date.month() + 1)
            };
            let next_start = clamped_month_date(ny, nm, start_day as u32);
            (this_start, next_start - Duration::days(1))
        } else {
            let (py, pm) = if ref_date.month() == 1 {
                (ref_date.year() - 1, 12)
            } else {
                (ref_date.year(), ref_date.month() - 1)
            };
            let prev_start = clamped_month_date(py, pm, start_day as u32);
            (prev_start, this_start - Duration::days(1))
        }
    };

    let period_start = start_dt.format("%Y-%m-%d").to_string();
    let period_end = end_dt.format("%Y-%m-%d").to_string();
    let norm_cat = budget.category.trim().to_lowercase();
    let mut spent = 0i64;

    for tx in transactions {
        if tx.deleted_at.is_some() || tx.tx_type != "expense" {
            continue;
        }
        if tx.category.trim().to_lowercase() != norm_cat {
            continue;
        }
        if tx.tx_date >= period_start && tx.tx_date <= period_end {
            spent = spent.saturating_add(tx.amount);
        }
    }

    let ratio = if budget.limit_amount > 0 {
        spent as f64 / budget.limit_amount as f64
    } else {
        0.0
    };
    let health = if ratio >= 1.0 {
        "exceeded"
    } else if ratio >= 0.75 {
        "warning"
    } else {
        "safe"
    };

    BudgetProgress {
        budget_id: budget.id.clone(),
        category: budget.category.clone(),
        period_type: budget.period_type.clone(),
        spent,
        limit: budget.limit_amount,
        ratio,
        health: health.to_string(),
        period_start,
        period_end,
    }
}

pub fn calculate_timeline_series(
    transactions: &[Transaction],
    timeline: &str,
    reference_ymd: &str,
    period_offset: i32,
) -> FinanceTimelineSeries {
    let ref_date = NaiveDate::parse_from_str(reference_ymd, "%Y-%m-%d")
        .unwrap_or_else(|_| Local::now().date_naive());
    let ref_ymd = ref_date.format("%Y-%m-%d").to_string();

    struct BucketSpec {
        key: String,
        label: String,
        sub_label: Option<String>,
        full_label: String,
        start: String,
        end: String,
    }

    let mut specs = Vec::new();
    let period_title: String;

    match timeline {
        "weekly" => {
            let cur_mon = ref_date - Duration::days((ref_date.weekday().number_from_monday() - 1) as i64);
            let anchor_mon = cur_mon + Duration::days((period_offset as i64) * 42);
            for i in -5..=0 {
                let s = anchor_mon + Duration::days(i * 7);
                let e = s + Duration::days(6);
                specs.push(BucketSpec {
                    key: s.format("%Y-%m-%d").to_string(),
                    label: format!("{} {}", s.day(), SHORT_MONTHS[(s.month() - 1) as usize]),
                    sub_label: Some(format!("M{}", i + 6)),
                    full_label: format_range(s, e),
                    start: s.format("%Y-%m-%d").to_string(),
                    end: e.format("%Y-%m-%d").to_string(),
                });
            }
            let first = NaiveDate::parse_from_str(&specs[0].start, "%Y-%m-%d").unwrap();
            let last = NaiveDate::parse_from_str(&specs.last().unwrap().end, "%Y-%m-%d").unwrap();
            period_title = format_range(first, last);
        }
        "monthly" => {
            let year = ref_date.year() + period_offset;
            for m in 1..=12u32 {
                let s = NaiveDate::from_ymd_opt(year, m, 1).unwrap();
                let e = last_day_of_month(year, m);
                specs.push(BucketSpec {
                    key: format!("{year:04}-{m:02}"),
                    label: SHORT_MONTHS[(m - 1) as usize].to_string(),
                    sub_label: None,
                    full_label: format!("{} {year}", FULL_MONTHS[(m - 1) as usize]),
                    start: s.format("%Y-%m-%d").to_string(),
                    end: e.format("%Y-%m-%d").to_string(),
                });
            }
            period_title = format!("Tahun {year}");
        }
        "yearly" => {
            let end_year = ref_date.year() + (period_offset * 5);
            let start_year = end_year - 4;
            for y in start_year..=end_year {
                specs.push(BucketSpec {
                    key: format!("{y}"),
                    label: format!("{y}"),
                    sub_label: None,
                    full_label: format!("Tahun {y}"),
                    start: format!("{y:04}-01-01"),
                    end: format!("{y:04}-12-31"),
                });
            }
            period_title = format!("{start_year} – {end_year}");
        }
        _ => {
            // daily (Mon-Sun)
            let anchor = ref_date + Duration::days((period_offset as i64) * 7);
            let mon = anchor - Duration::days((anchor.weekday().number_from_monday() - 1) as i64);
            for i in 0..7 {
                let d = mon + Duration::days(i);
                let wd = SHORT_WEEKDAYS[(d.weekday().number_from_monday() - 1) as usize];
                let m = SHORT_MONTHS[(d.month() - 1) as usize];
                let ymd = d.format("%Y-%m-%d").to_string();
                specs.push(BucketSpec {
                    key: ymd.clone(),
                    label: wd.to_string(),
                    sub_label: Some(format!("{}/{}", d.day(), d.month())),
                    full_label: format!("{wd}, {} {m} {}", d.day(), d.year()),
                    start: ymd.clone(),
                    end: ymd,
                });
            }
            let first = NaiveDate::parse_from_str(&specs[0].start, "%Y-%m-%d").unwrap();
            let last = NaiveDate::parse_from_str(&specs.last().unwrap().end, "%Y-%m-%d").unwrap();
            period_title = format_range(first, last);
        }
    }

    let range_start = specs.first().map(|s| s.start.clone()).unwrap_or_default();
    let range_end = specs.last().map(|s| s.end.clone()).unwrap_or_default();

    let mut incomes = vec![0i64; specs.len()];
    let mut expenses = vec![0i64; specs.len()];
    let mut counts = vec![0i64; specs.len()];
    let mut total_income = 0i64;
    let mut total_expense = 0i64;
    let mut expense_by_category: HashMap<String, i64> = HashMap::new();

    for tx in transactions {
        if tx.deleted_at.is_some() || tx.tx_type == "transfer" {
            continue;
        }
        if tx.tx_date < range_start || tx.tx_date > range_end {
            continue;
        }
        if let Some(idx) = specs.iter().position(|s| tx.tx_date >= s.start && tx.tx_date <= s.end) {
            counts[idx] += 1;
            if tx.tx_type == "income" {
                incomes[idx] = incomes[idx].saturating_add(tx.amount);
                total_income = total_income.saturating_add(tx.amount);
            } else if tx.tx_type == "expense" {
                expenses[idx] = expenses[idx].saturating_add(tx.amount);
                total_expense = total_expense.saturating_add(tx.amount);
                let entry = expense_by_category.entry(tx.category.clone()).or_insert(0);
                *entry = entry.saturating_add(tx.amount);
            }
        }
    }

    let mut active_bucket_index = None;
    let mut buckets = Vec::with_capacity(specs.len());
    for (idx, s) in specs.into_iter().enumerate() {
        if active_bucket_index.is_none() && ref_ymd >= s.start && ref_ymd <= s.end {
            active_bucket_index = Some(idx);
        }
        let inc = incomes[idx];
        let exp = expenses[idx];
        buckets.push(FinanceChartBucket {
            key: s.key,
            label: s.label,
            sub_label: s.sub_label,
            full_label: s.full_label,
            start_date_ymd: s.start,
            end_date_ymd: s.end,
            income: inc,
            expense: exp,
            net: inc.saturating_sub(exp),
            transaction_count: counts[idx],
        });
    }

    FinanceTimelineSeries {
        timeline: timeline.to_string(),
        period_title,
        range_start_ymd: range_start,
        range_end_ymd: range_end,
        buckets,
        total_income,
        total_expense,
        total_net: total_income.saturating_sub(total_expense),
        expense_by_category,
        active_bucket_index,
    }
}

fn sanitize_csv_cell(val: &str) -> String {
    let trimmed = val.trim_start();
    if let Some(first) = val.chars().next() {
        if matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r') {
            return format!("'{val}");
        }
    }
    if let Some(first) = trimmed.chars().next() {
        if matches!(first, '=' | '+' | '-' | '@') {
            return format!("'{val}");
        }
    }
    val.to_string()
}

pub fn export_transactions_csv(wallets: &[Wallet], transactions: &[Transaction]) -> String {
    let active_wallets: Vec<&Wallet> = wallets.iter().filter(|w| w.deleted_at.is_none()).collect();
    let names: HashMap<&str, &str> = active_wallets
        .iter()
        .map(|w| (w.id.as_str(), w.name.as_str()))
        .collect();
    let deleted_ids: std::collections::HashSet<&str> = wallets
        .iter()
        .filter(|w| w.deleted_at.is_some())
        .map(|w| w.id.as_str())
        .collect();
    let mut wtr = csv::Writer::from_writer(Vec::new());
    let _ = wtr.write_record([
        "id", "tanggal", "tipe", "dompet", "dompet_tujuan", "kategori", "nominal", "catatan",
    ]);
    for tx in transactions {
        if tx.deleted_at.is_some() || deleted_ids.contains(tx.wallet_id.as_str()) {
            continue;
        }
        let src = sanitize_csv_cell(names.get(tx.wallet_id.as_str()).copied().unwrap_or(&tx.wallet_id));
        let dst = tx
            .transfer_to_wallet_id
            .as_deref()
            .map(|id| sanitize_csv_cell(names.get(id).copied().unwrap_or(id)))
            .unwrap_or_default();
        let cat = sanitize_csv_cell(&tx.category);
        let note = sanitize_csv_cell(&tx.note);
        let amt = tx.amount.to_string();
        let _ = wtr.write_record([
            tx.id.as_str(),
            tx.tx_date.as_str(),
            tx.tx_type.as_str(),
            src.as_str(),
            dst.as_str(),
            cat.as_str(),
            amt.as_str(),
            note.as_str(),
        ]);
    }
    String::from_utf8(wtr.into_inner().unwrap_or_default()).unwrap_or_default()
}

fn clamped_month_date(year: i32, month: u32, desired_day: u32) -> NaiveDate {
    let last = last_day_of_month(year, month).day();
    NaiveDate::from_ymd_opt(year, month, desired_day.clamp(1, last)).unwrap()
}

fn last_day_of_month(year: i32, month: u32) -> NaiveDate {
    if month == 12 {
        NaiveDate::from_ymd_opt(year, 12, 31).unwrap()
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap() - Duration::days(1)
    }
}

fn format_range(start: NaiveDate, end: NaiveDate) -> String {
    let sm = SHORT_MONTHS[(start.month() - 1) as usize];
    let em = SHORT_MONTHS[(end.month() - 1) as usize];
    if start.year() != end.year() {
        format!("{} {sm} {} – {} {em} {}", start.day(), start.year(), end.day(), end.year())
    } else if start.month() != end.month() {
        format!("{} {sm} – {} {em} {}", start.day(), end.day(), end.year())
    } else {
        format!("{}–{} {em} {}", start.day(), end.day(), end.year())
    }
}
