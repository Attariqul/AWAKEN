use crate::models::{Habit, HabitLog, HabitStreakReport};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::{HashMap, HashSet};

const MAX_EVAL_SPAN_DAYS: i64 = 3650;

pub fn evaluate_habit(habit: &Habit, logs: &[HabitLog], today_ymd: &str) -> HabitStreakReport {
    let today = NaiveDate::parse_from_str(today_ymd, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Local::now().date_naive());
    let start = NaiveDate::parse_from_str(&habit.start_date, "%Y-%m-%d").unwrap_or(today);

    // Keep the newest log by (updated_at, updated_by_device) when duplicates share log_date.
    let mut log_by_date: HashMap<String, &HabitLog> = HashMap::new();
    let mut earliest_log: Option<NaiveDate> = None;
    for l in logs {
        if l.deleted_at.is_some() || l.habit_id != habit.id {
            continue;
        }
        let Ok(d) = NaiveDate::parse_from_str(&l.log_date, "%Y-%m-%d") else {
            continue;
        };
        let norm = d.format("%Y-%m-%d").to_string();
        let replace = match log_by_date.get(&norm) {
            None => true,
            Some(prev) => {
                (l.updated_at.as_str(), l.updated_by_device.as_str())
                    >= (prev.updated_at.as_str(), prev.updated_by_device.as_str())
            }
        };
        if replace {
            log_by_date.insert(norm, l);
        }
        if earliest_log.map_or(true, |prev| d < prev) {
            earliest_log = Some(d);
        }
    }

    let today_norm = today.format("%Y-%m-%d").to_string();
    let today_status = log_by_date
        .get(&today_norm)
        .map(|l| l.status.clone())
        .unwrap_or_else(|| {
            if is_due_on_date(habit, today, start) {
                "pending".to_string()
            } else {
                "rest".to_string()
            }
        });

    // Rolling 7-day freeze window [today - 6 days ..= today], ignoring future dates.
    let freeze_window_start = today - Duration::days(6);
    let freezes_used = log_by_date
        .iter()
        .filter(|(ymd, l)| {
            if l.status != "frozen" {
                return false;
            }
            if let Ok(d) = NaiveDate::parse_from_str(ymd, "%Y-%m-%d") {
                d >= freeze_window_start && d <= today
            } else {
                false
            }
        })
        .count() as i64;

    let min_allowed_start = today - Duration::days(MAX_EVAL_SPAN_DAYS);
    let raw_eval_start = match earliest_log {
        Some(el) if el < start => el,
        _ => start,
    };
    let eval_start = raw_eval_start.max(min_allowed_start);

    let mut current_streak = 0i64;
    let mut best_streak = 0i64;
    let mut running = 0i64;

    if eval_start <= today {
        let mut cursor = eval_start;
        while cursor <= today {
            let ymd = cursor.format("%Y-%m-%d").to_string();
            let due = is_due_on_date(habit, cursor, start);
            if let Some(log) = log_by_date.get(&ymd) {
                match log.status.as_str() {
                    "done" => {
                        running += 1;
                        if running > best_streak {
                            best_streak = running;
                        }
                    }
                    "rest" | "frozen" => {}
                    _ => running = 0,
                }
            } else if due && cursor < today {
                running = 0;
            }
            cursor += Duration::days(1);
        }
        current_streak = running;
    }

    // 30-day completion rate
    let mut due_30 = 0i64;
    let mut done_30 = 0i64;
    for offset in 0..30 {
        let d = today - Duration::days(offset);
        if d < start {
            break;
        }
        if is_due_on_date(habit, d, start) {
            due_30 += 1;
            let ymd = d.format("%Y-%m-%d").to_string();
            if let Some(log) = log_by_date.get(&ymd) {
                if log.status == "done" {
                    done_30 += 1;
                }
            }
        }
    }
    let completion_rate_30d = if due_30 > 0 {
        done_30 as f64 / due_30 as f64
    } else {
        0.0
    };

    HabitStreakReport {
        habit_id: habit.id.clone(),
        current_streak,
        best_streak,
        freezes_used_this_month: freezes_used,
        freezes_remaining: (habit.freeze_quota - freezes_used).max(0),
        today_status,
        completion_rate_30d,
    }
}

fn is_due_on_date(habit: &Habit, date: NaiveDate, start: NaiveDate) -> bool {
    if date < start {
        return false;
    }
    match habit.schedule_type.as_str() {
        "alternate_day" => {
            let anchor = habit
                .schedule_config
                .get("anchor_date")
                .and_then(|v| v.as_str())
                .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
                .unwrap_or(start);
            (date - anchor).num_days().rem_euclid(2) == 0
        }
        "specific_days" => {
            let allowed: HashSet<u32> = habit
                .schedule_config
                .get("weekdays")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect())
                .unwrap_or_default();
            allowed.contains(&date.weekday().number_from_monday())
        }
        _ => true,
    }
}
