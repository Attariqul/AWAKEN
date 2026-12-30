use crate::db::AppDatabase;
use crate::events::{AppEvent, EventBus};
use crate::finance;
use crate::models::{Alarm, IslandNotificationItem, QuietHoursConfig};
use crate::sync::SyncManager;
use crate::win32_notch;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use rodio::{Decoder, OutputStream, Sink, Source};
use std::collections::HashSet;
use std::io::Cursor;
use std::sync::{mpsc, Arc, Mutex};
use uuid::Uuid;

enum AudioCmd {
    StartLoop,
    Stop,
}

#[derive(Clone)]
pub struct AlarmEngine {
    db: AppDatabase,
    sync: SyncManager,
    events: EventBus,
    audio_tx: mpsc::Sender<AudioCmd>,
    state: Arc<Mutex<AlarmRuntime>>,
}

struct AlarmRuntime {
    active_ringing_alarm: Option<Alarm>,
    snoozes: Vec<(Alarm, NaiveDateTime)>,
    fired_minute_keys: HashSet<String>,
    fired_reminder_keys: HashSet<String>,
    last_cleanup_date: String,
    notifications: Vec<IslandNotificationItem>,
}

impl AlarmEngine {
    pub fn new(db: AppDatabase, sync: SyncManager, events: EventBus) -> Self {
        let (audio_tx, audio_rx) = mpsc::channel::<AudioCmd>();
        std::thread::spawn(move || run_audio_worker(audio_rx));

        Self {
            db,
            sync,
            events,
            audio_tx,
            state: Arc::new(Mutex::new(AlarmRuntime {
                active_ringing_alarm: None,
                snoozes: Vec::new(),
                fired_minute_keys: HashSet::new(),
                fired_reminder_keys: HashSet::new(),
                last_cleanup_date: String::new(),
                notifications: Vec::new(),
            })),
        }
    }

    pub fn start_background_loops(&self, rt: &tokio::runtime::Handle) {
        let engine = self.clone();
        rt.spawn(async move {
            let mut reminder_tick = 0u32;
            loop {
                engine.tick_alarms();
                if reminder_tick % 30 == 0 {
                    engine.check_reminders_and_budgets();
                }
                reminder_tick = reminder_tick.wrapping_add(1);
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        });
    }

    #[cfg(test)]
    pub fn get_active_ringing_alarm(&self) -> Option<Alarm> {
        self.state.lock().ok().and_then(|g| g.active_ringing_alarm.clone())
    }

    pub fn get_notifications(&self) -> Vec<IslandNotificationItem> {
        self.state
            .lock()
            .map(|g| g.notifications.clone())
            .unwrap_or_default()
    }

    pub fn mark_all_notifications_read(&self) {
        if let Ok(mut g) = self.state.lock() {
            for item in &mut g.notifications {
                item.is_read = true;
            }
        }
        self.emit_notifications();
    }

    pub fn dismiss_notification(&self, id: &str) {
        if let Ok(mut g) = self.state.lock() {
            g.notifications.retain(|n| n.id != id);
        }
        self.emit_notifications();
    }

    pub fn clear_all_notifications(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.notifications.retain(|n| n.kind == "alarm_ringing");
        }
        self.emit_notifications();
    }

    pub fn push_notification(&self, kind: &str, title: &str, subtitle: &str, alarm: Option<Alarm>) {
        self.push_notification_with_source(kind, title, subtitle, alarm, None);
    }

    pub fn push_app_notification(&self, app_name: &str, title: &str, subtitle: &str) -> IslandNotificationItem {
        self.push_notification_with_source(
            "app_notification",
            title,
            subtitle,
            None,
            Some(app_name.to_string()),
        )
    }

    fn push_notification_with_source(
        &self,
        kind: &str,
        title: &str,
        subtitle: &str,
        alarm: Option<Alarm>,
        source_app: Option<String>,
    ) -> IslandNotificationItem {
        let item = IslandNotificationItem {
            id: Uuid::new_v4().to_string(),
            kind: kind.to_string(),
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            timestamp: AppDatabase::now_utc_iso(),
            is_read: false,
            linked_habit_id: alarm.as_ref().and_then(|a| a.linked_habit_id.clone()),
            alarm,
            source_app,
        };
        if let Ok(mut g) = self.state.lock() {
            g.notifications.insert(0, item.clone());
            g.notifications.truncate(40);
        }
        self.emit_notifications();
        item
    }

    pub fn dismiss_alarm_by_id(&self, alarm_id: &str, from_remote: bool) {
        let (matched_active, alarm_for_db) = {
            let mut g = match self.state.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let matched_active = g
                .active_ringing_alarm
                .as_ref()
                .map(|a| a.id == alarm_id)
                .unwrap_or(false);
            let active_alarm = if matched_active {
                g.active_ringing_alarm.take()
            } else {
                None
            };
            let snooze_alarm = g
                .snoozes
                .iter()
                .find(|(a, _)| a.id == alarm_id)
                .map(|(a, _)| a.clone());
            g.snoozes.retain(|(a, _)| a.id != alarm_id);
            g.notifications.retain(|n| {
                n.kind != "alarm_ringing"
                    || n.alarm.as_ref().map(|x| x.id.as_str()) != Some(alarm_id)
            });
            (matched_active, active_alarm.or(snooze_alarm))
        };

        if matched_active {
            let _ = self.audio_tx.send(AudioCmd::Stop);
            win32_notch::set_alarm_ringing_flag(false);
            self.events.emit(AppEvent::AlarmCleared(alarm_id.to_string()));
        }

        let now_iso = AppDatabase::now_utc_iso();
        let _ = self.db.mark_alarm_dismissed(alarm_id, &now_iso);
        let db_alarm = alarm_for_db.or_else(|| {
            self.db
                .get_alarms()
                .ok()
                .and_then(|list| list.into_iter().find(|a| a.id == alarm_id))
        });
        if let Some(alarm) = db_alarm {
            if alarm.repeat_rule == "once" {
                let _ = self.db.set_alarm_enabled(&alarm.id, false);
            }
            if !from_remote && alarm.sync_dismiss {
                self.sync.broadcast_alarm_dismissed(&alarm.id, &now_iso);
            }
        }
        if matched_active {
            self.events.emit(AppEvent::DataChanged);
        }
        self.emit_notifications();
    }

    pub fn dismiss_active_alarm(&self, mark_habit_done: bool, from_remote: bool) -> Result<(), String> {
        let alarm_opt = {
            let mut g = self.state.lock().map_err(|e| e.to_string())?;
            let active = g.active_ringing_alarm.take();
            if let Some(ref al) = active {
                g.snoozes.retain(|(a, _)| a.id != al.id);
                g.notifications.retain(|n| n.kind != "alarm_ringing" || n.alarm.as_ref().map(|x| x.id.as_str()) != Some(&al.id));
            }
            active
        };

        let _ = self.audio_tx.send(AudioCmd::Stop);
        win32_notch::set_alarm_ringing_flag(false);

        if let Some(alarm) = alarm_opt {
            let now_iso = AppDatabase::now_utc_iso();
            self.db.mark_alarm_dismissed(&alarm.id, &now_iso)?;
            if alarm.repeat_rule == "once" {
                let _ = self.db.set_alarm_enabled(&alarm.id, false);
            }

            if mark_habit_done {
                if let Some(ref hid) = alarm.linked_habit_id {
                    if !hid.is_empty() {
                        let today = finance::today_local_ymd();
                        let _ = self.db.upsert_habit_log(
                            hid,
                            &today,
                            "done",
                            &format!("Diselesaikan dari alarm {}", alarm.title),
                        );
                    }
                }
            }

            if !from_remote && alarm.sync_dismiss {
                self.sync.broadcast_alarm_dismissed(&alarm.id, &now_iso);
            }
            self.events.emit(AppEvent::AlarmCleared(alarm.id.clone()));
            self.events.emit(AppEvent::DataChanged);
            self.emit_notifications();
        }
        Ok(())
    }

    pub fn snooze_active_alarm(&self) -> Result<(), String> {
        let alarm_opt = {
            let mut g = self.state.lock().map_err(|e| e.to_string())?;
            let active = g.active_ringing_alarm.take();
            if let Some(ref al) = active {
                let wake_at = Local::now().naive_local() + Duration::minutes(al.snooze_min.max(1));
                g.snoozes.retain(|(a, _)| a.id != al.id);
                g.snoozes.push((al.clone(), wake_at));
                g.notifications.retain(|n| n.kind != "alarm_ringing");
            }
            active
        };

        let _ = self.audio_tx.send(AudioCmd::Stop);
        win32_notch::set_alarm_ringing_flag(false);

        if let Some(alarm) = alarm_opt {
            self.events.emit(AppEvent::AlarmCleared(alarm.id.clone()));
            self.push_notification(
                "reminder",
                "Alarm Ditunda",
                &format!("{} akan berdering lagi dalam {} menit.", alarm.title, alarm.snooze_min),
                None,
            );
        }
        Ok(())
    }

    pub fn trigger_alarm_now(&self, alarm: Alarm) {
        {
            let mut g = self.state.lock().unwrap();
            g.active_ringing_alarm = Some(alarm.clone());
        }
        let _ = self.audio_tx.send(AudioCmd::StartLoop);
        win32_notch::set_alarm_ringing_flag(true);
        self.push_notification(
            "alarm_ringing",
            &alarm.title,
            if alarm.sync_dismiss {
                "Alarm berdering · Sync Dismiss aktif"
            } else {
                "Alarm berdering sekarang"
            },
            Some(alarm.clone()),
        );
        self.events.emit(AppEvent::AlarmRing(alarm));
    }

    fn tick_alarms(&self) {
        let now = Local::now().naive_local();
        let today_ymd = now.date().format("%Y-%m-%d").to_string();
        let current_hhmm = format!("{:02}:{:02}", now.hour(), now.minute());
        let minute_key_prefix = format!("{today_ymd}_{current_hhmm}");

        if let Ok(mut g) = self.state.lock() {
            if g.last_cleanup_date != today_ymd {
                g.fired_minute_keys.retain(|k| k.contains(&today_ymd));
                g.fired_reminder_keys.retain(|k| k.contains(&today_ymd));
                g.last_cleanup_date = today_ymd.clone();
            }
        }

        // 1. Check pending snoozes
        let mut due_snooze: Option<Alarm> = None;
        if let Ok(mut g) = self.state.lock() {
            if g.active_ringing_alarm.is_none() {
                if let Some(pos) = g.snoozes.iter().position(|(_, dt)| now >= *dt) {
                    due_snooze = Some(g.snoozes.remove(pos).0);
                }
            }
        }
        if let Some(al) = due_snooze {
            self.trigger_alarm_now(al);
            return;
        }

        // 2. Check scheduled alarms
        let Ok(alarms) = self.db.get_alarms() else { return; };
        let quiet = self.db.get_quiet_hours().unwrap_or_default();
        if is_quiet_time(&quiet, now) {
            return;
        }

        for alarm in alarms {
            if !alarm.enabled || alarm.deleted_at.is_some() || alarm.time_hhmm != current_hhmm {
                continue;
            }
            if !matches_repeat_rule(&alarm, now.date()) {
                continue;
            }
            let key = format!("{}_{}", alarm.id, minute_key_prefix);
            let should_fire = {
                let mut g = self.state.lock().unwrap();
                if g.active_ringing_alarm.is_some() || g.fired_minute_keys.contains(&key) {
                    false
                } else {
                    g.fired_minute_keys.insert(key);
                    true
                }
            };
            if should_fire {
                self.trigger_alarm_now(alarm);
                break;
            }
        }
    }

    pub fn check_reminders_and_budgets(&self) {
        let now = Local::now().naive_local();
        self.check_reminders_at(now);
    }

    pub fn check_reminders_at(&self, now: NaiveDateTime) {
        let today_ymd = now.date().format("%Y-%m-%d").to_string();
        let today_wd = now.date().weekday().number_from_monday() as i64;
        let now_min = (now.hour() * 60 + now.minute()) as i64;

        if let Ok(schedules) = self.db.get_schedule_items() {
            for item in schedules {
                if item.day_of_week != today_wd {
                    continue;
                }
                if let Some(start_min) = parse_hhmm_minutes(&item.start_time) {
                    let diff = start_min - now_min;
                    if diff > 0 && diff <= 15 {
                        let key = format!("sched_{today_ymd}_{}", item.id);
                        let fresh = self
                            .state
                            .lock()
                            .map(|mut g| g.fired_reminder_keys.insert(key))
                            .unwrap_or(false);
                        if fresh {
                            let loc = if item.location.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", item.location)
                            };
                            self.push_notification(
                                "reminder",
                                &format!("Jadwal dalam {diff} menit"),
                                &format!("{} ({}{loc})", item.title, item.start_time),
                                None,
                            );
                        }
                    }
                }
            }
        }

        if let (Ok(budgets), Ok(txs)) = (self.db.get_budgets(), self.db.get_transactions()) {
            for b in budgets {
                let prog = finance::calculate_budget_progress(&b, &txs, &today_ymd);
                if prog.health == "warning" || prog.health == "exceeded" {
                    let key = format!("budget_{today_ymd}_{}_{}", b.id, prog.health);
                    let fresh = self
                        .state
                        .lock()
                        .map(|mut g| g.fired_reminder_keys.insert(key))
                        .unwrap_or(false);
                    if fresh {
                        let pct = (prog.ratio * 100.0).round() as i64;
                        let title = if prog.health == "exceeded" {
                            format!("Anggaran {} Melebihi Batas", b.category)
                        } else {
                            format!("Anggaran {} Waspada ({pct}%)", b.category)
                        };
                        self.push_notification(
                            "notification",
                            &title,
                            &format!("Terpakai Rp {} dari Rp {}", prog.spent, prog.limit),
                            None,
                        );
                    }
                }
            }
        }
    }

    fn emit_notifications(&self) {
        let list = self.get_notifications();
        self.events.emit(AppEvent::NotificationsUpdated(list));
    }
}

pub fn is_quiet_time(quiet: &QuietHoursConfig, dt: NaiveDateTime) -> bool {
    if !quiet.enabled {
        return false;
    }
    let wd = dt.date().weekday().number_from_monday() as i32;
    let prev_wd = if wd == 1 { 7 } else { wd - 1 };
    let (Some(s), Some(e)) = (
        parse_hhmm_minutes(&quiet.start_hhmm),
        parse_hhmm_minutes(&quiet.end_hhmm),
    ) else {
        return false;
    };
    let cur = (dt.hour() * 60 + dt.minute()) as i64;
    if s <= e {
        quiet.weekdays.contains(&wd) && cur >= s && cur < e
    } else {
        (quiet.weekdays.contains(&wd) && cur >= s)
            || (quiet.weekdays.contains(&prev_wd) && cur < e)
    }
}

fn matches_repeat_rule(alarm: &Alarm, date: NaiveDate) -> bool {
    match alarm.repeat_rule.as_str() {
        "daily" => true,
        "once" => {
            if let Some(d) = alarm.repeat_config.get("date").and_then(|v| v.as_str()) {
                date.format("%Y-%m-%d").to_string() == d
            } else {
                true
            }
        }
        "alternate_day" => {
            let anchor_str = alarm
                .repeat_config
                .get("anchor_date")
                .and_then(|v| v.as_str())
                .unwrap_or(&alarm.created_at[..10.min(alarm.created_at.len())]);
            let anchor = NaiveDate::parse_from_str(anchor_str, "%Y-%m-%d").unwrap_or(date);
            (date - anchor).num_days() % 2 == 0
        }
        "specific_days" => {
            let wd = date.weekday().number_from_monday() as u64;
            alarm
                .repeat_config
                .get("weekdays")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().any(|x| x.as_u64() == Some(wd)))
                .unwrap_or(false)
        }
        _ => false,
    }
}

fn parse_hhmm_minutes(hhmm: &str) -> Option<i64> {
    let parts: Vec<&str> = hhmm.trim().split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    if (0..24).contains(&h) && (0..60).contains(&m) {
        Some(h * 60 + m)
    } else {
        None
    }
}

fn run_audio_worker(rx: mpsc::Receiver<AudioCmd>) {
    let wav_bytes = build_alarm_tone_wav();
    let mut active: Option<(OutputStream, Sink)> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            AudioCmd::StartLoop => {
                if let Some((_stream, s)) = active.take() {
                    s.stop();
                }
                // Open OutputStream lazily so changing Bluetooth/USB audio devices works cleanly.
                if let Ok((stream, handle)) = OutputStream::try_default() {
                    if let Ok(sink) = Sink::try_new(&handle) {
                        if let Ok(decoder) = Decoder::new(Cursor::new(wav_bytes.clone())) {
                            sink.append(decoder.repeat_infinite());
                            active = Some((stream, sink));
                        }
                    }
                }
            }
            AudioCmd::Stop => {
                if let Some((_stream, s)) = active.take() {
                    s.stop();
                }
            }
        }
    }
}

fn build_alarm_tone_wav() -> Vec<u8> {
    let sample_rate = 22050u32;
    let total_samples = (sample_rate as f32 * 1.6) as usize;
    let data_bytes = total_samples * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&(data_bytes as u32).to_le_bytes());

    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        let pulse = (t * 2.5) % 1.0;
        let env = if pulse < 0.08 {
            pulse / 0.08
        } else if pulse < 0.45 {
            1.0
        } else if pulse < 0.6 {
            (0.6 - pulse) / 0.15
        } else {
            0.0
        };
        let tone = 0.65 * (2.0 * std::f32::consts::PI * 880.0 * t).sin()
            + 0.35 * (2.0 * std::f32::consts::PI * 1174.66 * t).sin();
        let sample = (tone * env * 0.42 * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
    }
    buf
}
