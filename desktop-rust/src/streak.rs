use crate::models::{Habit, HabitLog, HabitStreakReport};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::{HashMap, HashSet};

pub fn evaluate_habit(habit: &Habit, logs: &[HabitLog], today_ymd: &str) -> HabitStreakReport {
    let today = NaiveDate::parse_from_str(today_ymd, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Local::now().date_naive());
    let start = NaiveDate::parse_from_str(&habit.start_date, "%Y-%m-%d").unwrap_or(today);

    let log_by_date: HashMap<&str, &HabitLog> = logs
        .iter()
        .filter(|l| l.deleted_at.is_none() && l.habit_id == habit.id)
        .map(|l| (l.log_date.as_str(), l))
        .collect();

    let today_status = log_by_date
        .get(today_ymd)
        .map(|l| l.status.clone())
        .unwrap_or_else(|| {
            if is_due_on_date(habit, today, start) {
                "pending".to_string()
            } else {
                "rest".to_string()
            }
        });

    let month_prefix = &today_ymd[..7.min(today_ymd.len())];
    let freezes_used = log_by_date
        .values()
        .filter(|l| l.log_date.starts_with(month_prefix) && l.status == "frozen")
        .count() as i64;

    let mut current_streak = 0i64;
    let mut best_streak = 0i64;
    let mut running = 0i64;

    if start <= today {
        let mut cursor = start;
        while cursor <= today {
            let ymd = cursor.format("%Y-%m-%d").to_string();
            let due = is_due_on_date(habit, cursor, start);
            if let Some(log) = log_by_date.get(ymd.as_str()) {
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
            if let Some(log) = log_by_date.get(ymd.as_str()) {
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
        "alternate_day" => (date - start).num_days() % 2 == 0,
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
