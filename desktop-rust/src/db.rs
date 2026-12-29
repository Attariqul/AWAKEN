use crate::models::*;
use chrono::{SecondsFormat, Utc};
use rusqlite::{params, types::Value as SqlValue, Connection, OptionalExtension};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub const SYNC_TABLES: [&str; 7] = [
    "wallets",
    "transactions",
    "budgets",
    "habits",
    "habit_logs",
    "alarms",
    "schedule_items",
];

fn normalize_ymd_date(raw: &str, field_name: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .map(|d| d.format("%Y-%m-%d").to_string())
        .map_err(|_| format!("{field_name} harus berformat YYYY-MM-DD."))
}

fn normalize_hhmm_time(raw: &str, field_name: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let mut parts = trimmed.split(':');
    let (Some(hs), Some(ms), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!("{field_name} harus berformat HH:MM."));
    };
    let h: u32 = hs
        .parse()
        .map_err(|_| format!("{field_name} harus berformat HH:MM."))?;
    let m: u32 = ms
        .parse()
        .map_err(|_| format!("{field_name} harus berformat HH:MM."))?;
    if h >= 24 || m >= 60 {
        return Err(format!("{field_name} harus berformat HH:MM (00:00–23:59)."));
    }
    Ok(format!("{h:02}:{m:02}"))
}

#[derive(Clone)]
pub struct AppDatabase {
    conn: Arc<Mutex<Connection>>,
    pub local_device_id: String,
    pub local_device_name: String,
    pub local_platform: String,
    pub data_dir: PathBuf,
}

impl AppDatabase {
    pub fn now_utc_iso() -> String {
        Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    pub fn open_default() -> Result<Self, String> {
        let base_dir = Self::resolve_data_dir()?;
        std::fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Gagal membuat folder data di D:: {e}"))?;
        let db_path = base_dir.join("awaken.db");
        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Gagal membuka awaken.db: {e}"))?;
        Self::configure_and_migrate(&conn)?;
        Self::bootstrap_identity(conn, base_dir, None, None, None)
    }

    #[allow(dead_code)]
    pub fn open_in_memory(
        device_id: Option<&str>,
        device_name: Option<&str>,
        platform: Option<&str>,
    ) -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Gagal membuka in-memory DB: {e}"))?;
        Self::configure_and_migrate(&conn)?;
        Self::bootstrap_identity(
            conn,
            std::env::temp_dir(),
            device_id,
            device_name,
            platform,
        )
    }

    fn resolve_data_dir() -> Result<PathBuf, String> {
        // Keep all project data relative to executable directory (Drive D:).
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return Ok(dir.join("data"));
            }
        }
        Ok(std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("data"))
    }

    fn configure_and_migrate(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS app_meta (
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS paired_devices (
              device_id TEXT PRIMARY KEY,
              device_name TEXT NOT NULL,
              platform TEXT NOT NULL CHECK (platform IN ('android', 'windows', 'linux')),
              last_ip TEXT,
              last_port INTEGER NOT NULL DEFAULT 54321,
              last_sync_at TEXT,
              paired_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS wallets (
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              type TEXT NOT NULL CHECK (type IN ('cash', 'ewallet', 'bank', 'savings')),
              initial_balance INTEGER NOT NULL DEFAULT 0,
              is_archived INTEGER NOT NULL DEFAULT 0,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS transactions (
              id TEXT PRIMARY KEY,
              wallet_id TEXT NOT NULL REFERENCES wallets(id) ON DELETE RESTRICT,
              transfer_to_wallet_id TEXT REFERENCES wallets(id) ON DELETE RESTRICT,
              tx_type TEXT NOT NULL CHECK (tx_type IN ('income', 'expense', 'transfer')),
              category TEXT NOT NULL,
              amount INTEGER NOT NULL CHECK (amount > 0),
              tx_date TEXT NOT NULL,
              note TEXT NOT NULL DEFAULT '',
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS budgets (
              id TEXT PRIMARY KEY,
              category TEXT NOT NULL,
              period_type TEXT NOT NULL CHECK (period_type IN ('weekly', 'monthly')),
              limit_amount INTEGER NOT NULL CHECK (limit_amount > 0),
              start_day INTEGER NOT NULL DEFAULT 1,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS habits (
              id TEXT PRIMARY KEY,
              title TEXT NOT NULL,
              category TEXT NOT NULL DEFAULT 'general',
              schedule_type TEXT NOT NULL CHECK (schedule_type IN ('daily', 'alternate_day', 'specific_days')),
              schedule_config TEXT NOT NULL DEFAULT '{}',
              start_date TEXT NOT NULL,
              freeze_quota INTEGER NOT NULL DEFAULT 1,
              is_archived INTEGER NOT NULL DEFAULT 0,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS habit_logs (
              id TEXT PRIMARY KEY,
              habit_id TEXT NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
              log_date TEXT NOT NULL,
              status TEXT NOT NULL CHECK (status IN ('done', 'rest', 'missed', 'frozen')),
              note TEXT NOT NULL DEFAULT '',
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS alarms (
              id TEXT PRIMARY KEY,
              title TEXT NOT NULL,
              time_hhmm TEXT NOT NULL,
              repeat_rule TEXT NOT NULL CHECK (repeat_rule IN ('once', 'daily', 'alternate_day', 'specific_days')),
              repeat_config TEXT NOT NULL DEFAULT '{}',
              enabled INTEGER NOT NULL DEFAULT 1,
              snooze_min INTEGER NOT NULL DEFAULT 5 CHECK (snooze_min >= 1),
              sync_dismiss INTEGER NOT NULL DEFAULT 1,
              linked_habit_id TEXT REFERENCES habits(id) ON DELETE SET NULL,
              last_dismissed_at TEXT,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sync_logs (
              id TEXT PRIMARY KEY,
              peer_device_id TEXT NOT NULL,
              synced_at TEXT NOT NULL,
              pushed_count INTEGER NOT NULL DEFAULT 0,
              pulled_count INTEGER NOT NULL DEFAULT 0,
              status TEXT NOT NULL CHECK (status IN ('success', 'rejected', 'error')),
              detail TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS schedule_items (
              id TEXT PRIMARY KEY,
              title TEXT NOT NULL,
              day_of_week INTEGER NOT NULL CHECK (day_of_week >= 1 AND day_of_week <= 7),
              start_time TEXT NOT NULL,
              end_time TEXT NOT NULL DEFAULT '',
              category TEXT NOT NULL DEFAULT 'Umum',
              location TEXT NOT NULL DEFAULT '',
              note TEXT NOT NULL DEFAULT '',
              source TEXT NOT NULL DEFAULT 'manual',
              linked_alarm_id TEXT REFERENCES alarms(id) ON DELETE SET NULL,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              deleted_at TEXT,
              updated_by_device TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS notification_app_rules (
              app_id TEXT PRIMARY KEY,
              display_name TEXT NOT NULL,
              show_in_notch INTEGER NOT NULL DEFAULT 0,
              auto_peek INTEGER NOT NULL DEFAULT 1,
              allow_windows_banner INTEGER NOT NULL DEFAULT 1,
              clear_from_action_center INTEGER NOT NULL DEFAULT 0,
              updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_provider_accounts (
              id TEXT PRIMARY KEY,
              provider TEXT NOT NULL,
              label TEXT NOT NULL,
              base_url TEXT,
              org_or_project_id TEXT,
              monthly_budget_usd REAL,
              token_quota_limit INTEGER,
              alert_threshold_pct REAL NOT NULL DEFAULT 20.0,
              refresh_interval_sec INTEGER NOT NULL DEFAULT 300,
              enabled INTEGER NOT NULL DEFAULT 1,
              api_key_masked TEXT NOT NULL DEFAULT '',
              last_alerted_date TEXT,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_usage_snapshots (
              id TEXT PRIMARY KEY,
              account_id TEXT NOT NULL,
              fetched_at TEXT NOT NULL,
              status TEXT NOT NULL,
              metric_kind TEXT NOT NULL,
              balance_usd REAL,
              spent_usd REAL,
              limit_usd REAL,
              tokens_used INTEGER,
              tokens_remaining INTEGER,
              tokens_limit INTEGER,
              requests_remaining INTEGER,
              requests_limit INTEGER,
              remaining_pct REAL,
              reset_at TEXT,
              error_message TEXT,
              FOREIGN KEY(account_id) REFERENCES ai_provider_accounts(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_ai_snapshots_acc_time ON ai_usage_snapshots(account_id, fetched_at DESC);

            CREATE TABLE IF NOT EXISTS screen_time_daily (
              date_ymd TEXT PRIMARY KEY,
              active_seconds INTEGER NOT NULL DEFAULT 0,
              top_apps_json TEXT NOT NULL DEFAULT '{}',
              updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_wallets_updated_at ON wallets(updated_at);
            CREATE INDEX IF NOT EXISTS idx_notif_rules_display_name ON notification_app_rules(display_name COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_transactions_wallet_date ON transactions(wallet_id, tx_date);
            CREATE INDEX IF NOT EXISTS idx_transactions_updated_at ON transactions(updated_at);
            CREATE INDEX IF NOT EXISTS idx_budgets_updated_at ON budgets(updated_at);
            CREATE INDEX IF NOT EXISTS idx_habits_updated_at ON habits(updated_at);
            CREATE UNIQUE INDEX IF NOT EXISTS uq_habit_log_active ON habit_logs(habit_id, log_date) WHERE deleted_at IS NULL;
            CREATE INDEX IF NOT EXISTS idx_habit_logs_updated_at ON habit_logs(updated_at);
            CREATE INDEX IF NOT EXISTS idx_alarms_updated_at ON alarms(updated_at);
            CREATE INDEX IF NOT EXISTS idx_sync_logs_synced_at ON sync_logs(synced_at DESC);
            CREATE INDEX IF NOT EXISTS idx_schedule_items_updated_at ON schedule_items(updated_at);
            ",
        )
        .map_err(|e| format!("Gagal inisialisasi skema SQLite: {e}"))
    }

    fn bootstrap_identity(
        conn: Connection,
        data_dir: PathBuf,
        override_id: Option<&str>,
        override_name: Option<&str>,
        override_platform: Option<&str>,
    ) -> Result<Self, String> {
        let mut device_id = Self::read_meta_conn(&conn, "local_device_id")?;
        if device_id.is_none() || override_id.is_some() {
            let val = override_id
                .map(str::to_string)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            Self::write_meta_conn(&conn, "local_device_id", &val)?;
            device_id = Some(val);
        }

        let mut device_name = Self::read_meta_conn(&conn, "local_device_name")?;
        if device_name.is_none() || override_name.is_some() {
            let default_host = std::env::var("COMPUTERNAME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "AWAKEN Windows".to_string());
            let val = override_name.map(str::to_string).unwrap_or(default_host);
            Self::write_meta_conn(&conn, "local_device_name", &val)?;
            device_name = Some(val);
        }

        let mut platform = Self::read_meta_conn(&conn, "local_device_platform")?;
        if platform.is_none() || override_platform.is_some() {
            let val = override_platform.unwrap_or("windows").to_string();
            Self::write_meta_conn(&conn, "local_device_platform", &val)?;
            platform = Some(val);
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            local_device_id: device_id.unwrap(),
            local_device_name: device_name.unwrap(),
            local_platform: platform.unwrap(),
            data_dir,
        })
    }

    fn read_meta_conn(conn: &Connection, key: &str) -> Result<Option<String>, String> {
        conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())
    }

    fn write_meta_conn(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
        conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        Self::read_meta_conn(&conn, key)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        Self::write_meta_conn(&conn, key, value)
    }

    pub fn get_quiet_hours(&self) -> Result<QuietHoursConfig, String> {
        if let Some(raw) = self.get_meta("quiet_hours_config")? {
            if let Ok(cfg) = serde_json::from_str::<QuietHoursConfig>(&raw) {
                return Ok(cfg);
            }
        }
        Ok(QuietHoursConfig::default())
    }

    pub fn save_quiet_hours(&self, config: &QuietHoursConfig) -> Result<(), String> {
        let mut norm = config.clone();
        norm.start_hhmm = normalize_hhmm_time(&config.start_hhmm, "Jam mulai hening")?;
        norm.end_hhmm = normalize_hhmm_time(&config.end_hhmm, "Jam selesai hening")?;
        let raw = serde_json::to_string(&norm).map_err(|e| e.to_string())?;
        self.set_meta("quiet_hours_config", &raw)
    }

    // -------------------------------------------------------------------------
    // Wallets
    // -------------------------------------------------------------------------
    pub fn get_wallets(&self, include_archived: bool) -> Result<Vec<Wallet>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let sql = if include_archived {
            "SELECT id, name, type, initial_balance, is_archived, created_at, updated_at, deleted_at, updated_by_device
             FROM wallets WHERE deleted_at IS NULL ORDER BY created_at ASC"
        } else {
            "SELECT id, name, type, initial_balance, is_archived, created_at, updated_at, deleted_at, updated_by_device
             FROM wallets WHERE deleted_at IS NULL AND is_archived = 0 ORDER BY created_at ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Wallet {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    wallet_type: r.get(2)?,
                    initial_balance: r.get(3)?,
                    is_archived: r.get::<_, i64>(4)? != 0,
                    created_at: r.get(5)?,
                    updated_at: r.get(6)?,
                    deleted_at: r.get(7)?,
                    updated_by_device: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_wallet(&self, name: &str, wallet_type: &str, initial_balance: i64) -> Result<Wallet, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Nama dompet tidak boleh kosong.".into());
        }
        let now = Self::now_utc_iso();
        let wallet = Wallet {
            id: Uuid::new_v4().to_string(),
            name: trimmed.to_string(),
            wallet_type: wallet_type.to_string(),
            initial_balance,
            is_archived: false,
            created_at: now.clone(),
            updated_at: now,
            deleted_at: None,
            updated_by_device: self.local_device_id.clone(),
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO wallets (id, name, type, initial_balance, is_archived, created_at, updated_at, deleted_at, updated_by_device)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, NULL, ?7)",
            params![
                wallet.id,
                wallet.name,
                wallet.wallet_type,
                wallet.initial_balance,
                wallet.created_at,
                wallet.updated_at,
                wallet.updated_by_device
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(wallet)
    }

    pub fn soft_delete_wallet(&self, id: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE wallets SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Transactions & Budgets
    // -------------------------------------------------------------------------
    pub fn get_transactions(&self) -> Result<Vec<Transaction>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.wallet_id, t.transfer_to_wallet_id, t.tx_type, t.category, t.amount, t.tx_date, t.note, t.created_at, t.updated_at, t.deleted_at, t.updated_by_device
                 FROM transactions t
                 JOIN wallets w ON w.id = t.wallet_id
                 WHERE t.deleted_at IS NULL AND w.deleted_at IS NULL
                 ORDER BY t.tx_date DESC, t.created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Transaction {
                    id: r.get(0)?,
                    wallet_id: r.get(1)?,
                    transfer_to_wallet_id: r.get(2)?,
                    tx_type: r.get(3)?,
                    category: r.get(4)?,
                    amount: r.get(5)?,
                    tx_date: r.get(6)?,
                    note: r.get(7)?,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                    deleted_at: r.get(10)?,
                    updated_by_device: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_transaction(
        &self,
        wallet_id: &str,
        transfer_to_wallet_id: Option<&str>,
        tx_type: &str,
        category: &str,
        amount: i64,
        tx_date: &str,
        note: &str,
    ) -> Result<Transaction, String> {
        if amount <= 0 {
            return Err("Nominal transaksi harus lebih dari 0.".into());
        }
        let trimmed_cat = category.trim();
        if trimmed_cat.is_empty() {
            return Err("Kategori transaksi wajib diisi.".into());
        }
        let target = if tx_type == "transfer" {
            let t = transfer_to_wallet_id.filter(|s| !s.is_empty())
                .ok_or_else(|| "Transfer wajib memilih dompet tujuan.".to_string())?;
            if t == wallet_id {
                return Err("Dompet sumber dan tujuan tidak boleh sama.".into());
            }
            Some(t.to_string())
        } else {
            None
        };
        let norm_date = normalize_ymd_date(tx_date, "Tanggal transaksi")?;
        let now = Self::now_utc_iso();
        let tx = Transaction {
            id: Uuid::new_v4().to_string(),
            wallet_id: wallet_id.to_string(),
            transfer_to_wallet_id: target,
            tx_type: tx_type.to_string(),
            category: trimmed_cat.to_string(),
            amount,
            tx_date: norm_date,
            note: note.trim().to_string(),
            created_at: now.clone(),
            updated_at: now,
            deleted_at: None,
            updated_by_device: self.local_device_id.clone(),
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO transactions (id, wallet_id, transfer_to_wallet_id, tx_type, category, amount, tx_date, note, created_at, updated_at, deleted_at, updated_by_device)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11)",
            params![
                tx.id,
                tx.wallet_id,
                tx.transfer_to_wallet_id,
                tx.tx_type,
                tx.category,
                tx.amount,
                tx.tx_date,
                tx.note,
                tx.created_at,
                tx.updated_at,
                tx.updated_by_device
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(tx)
    }

    pub fn soft_delete_transaction(&self, id: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE transactions SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_budgets(&self) -> Result<Vec<Budget>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, category, period_type, limit_amount, start_day, created_at, updated_at, deleted_at, updated_by_device
                 FROM budgets WHERE deleted_at IS NULL ORDER BY category ASC, created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Budget {
                    id: r.get(0)?,
                    category: r.get(1)?,
                    period_type: r.get(2)?,
                    limit_amount: r.get(3)?,
                    start_day: r.get(4)?,
                    created_at: r.get(5)?,
                    updated_at: r.get(6)?,
                    deleted_at: r.get(7)?,
                    updated_by_device: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_budget(&self, category: &str, period_type: &str, limit_amount: i64, start_day: i64) -> Result<Budget, String> {
        let trimmed = category.trim();
        if trimmed.is_empty() {
            return Err("Kategori anggaran tidak boleh kosong.".into());
        }
        if limit_amount <= 0 {
            return Err("Batas anggaran harus > 0.".into());
        }
        let now = Self::now_utc_iso();
        let b = Budget {
            id: Uuid::new_v4().to_string(),
            category: trimmed.to_string(),
            period_type: period_type.to_string(),
            limit_amount,
            start_day: start_day.clamp(1, 31),
            created_at: now.clone(),
            updated_at: now,
            deleted_at: None,
            updated_by_device: self.local_device_id.clone(),
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO budgets (id, category, period_type, limit_amount, start_day, created_at, updated_at, deleted_at, updated_by_device)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8)",
            params![b.id, b.category, b.period_type, b.limit_amount, b.start_day, b.created_at, b.updated_at, b.updated_by_device],
        )
        .map_err(|e| e.to_string())?;
        Ok(b)
    }

    pub fn soft_delete_budget(&self, id: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE budgets SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Habits & Logs
    // -------------------------------------------------------------------------
    pub fn get_habits(&self, include_archived: bool) -> Result<Vec<Habit>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let sql = if include_archived {
            "SELECT id, title, category, schedule_type, schedule_config, start_date, freeze_quota, is_archived, created_at, updated_at, deleted_at, updated_by_device
             FROM habits WHERE deleted_at IS NULL ORDER BY created_at ASC"
        } else {
            "SELECT id, title, category, schedule_type, schedule_config, start_date, freeze_quota, is_archived, created_at, updated_at, deleted_at, updated_by_device
             FROM habits WHERE deleted_at IS NULL AND is_archived = 0 ORDER BY created_at ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let raw_cfg: String = r.get(4)?;
                let cfg = serde_json::from_str(&raw_cfg).unwrap_or_else(|_| Value::Object(Map::new()));
                Ok(Habit {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: r.get(2)?,
                    schedule_type: r.get(3)?,
                    schedule_config: cfg,
                    start_date: r.get(5)?,
                    freeze_quota: r.get(6)?,
                    is_archived: r.get::<_, i64>(7)? != 0,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                    deleted_at: r.get(10)?,
                    updated_by_device: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_habit(
        &self,
        title: &str,
        category: &str,
        schedule_type: &str,
        schedule_config: Value,
        start_date: &str,
        freeze_quota: i64,
    ) -> Result<Habit, String> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err("Nama habit wajib diisi.".into());
        }
        let norm_start = normalize_ymd_date(start_date, "Tanggal mulai habit")?;
        let now = Self::now_utc_iso();
        let habit = Habit {
            id: Uuid::new_v4().to_string(),
            title: trimmed.to_string(),
            category: category.trim().to_string(),
            schedule_type: schedule_type.to_string(),
            schedule_config,
            start_date: norm_start,
            freeze_quota: freeze_quota.max(0),
            is_archived: false,
            created_at: now.clone(),
            updated_at: now,
            deleted_at: None,
            updated_by_device: self.local_device_id.clone(),
        };
        let cfg_str = serde_json::to_string(&habit.schedule_config).unwrap_or_else(|_| "{}".into());
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO habits (id, title, category, schedule_type, schedule_config, start_date, freeze_quota, is_archived, created_at, updated_at, deleted_at, updated_by_device)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, NULL, ?10)",
            params![
                habit.id,
                habit.title,
                habit.category,
                habit.schedule_type,
                cfg_str,
                habit.start_date,
                habit.freeze_quota,
                habit.created_at,
                habit.updated_at,
                habit.updated_by_device
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(habit)
    }

    pub fn soft_delete_habit(&self, id: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE habits SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_habit_logs(&self) -> Result<Vec<HabitLog>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, habit_id, log_date, status, note, created_at, updated_at, deleted_at, updated_by_device
                 FROM habit_logs WHERE deleted_at IS NULL ORDER BY log_date DESC, updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(HabitLog {
                    id: r.get(0)?,
                    habit_id: r.get(1)?,
                    log_date: r.get(2)?,
                    status: r.get(3)?,
                    note: r.get(4)?,
                    created_at: r.get(5)?,
                    updated_at: r.get(6)?,
                    deleted_at: r.get(7)?,
                    updated_by_device: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_habit_log(&self, habit_id: &str, log_date: &str, status: &str, note: &str) -> Result<(), String> {
        let norm_date = normalize_ymd_date(log_date, "Tanggal log habit")?;
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM habit_logs WHERE habit_id = ?1 AND log_date = ?2 AND deleted_at IS NULL",
                params![habit_id, &norm_date],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(id) = existing_id {
            conn.execute(
                "UPDATE habit_logs SET status = ?1, note = ?2, updated_at = ?3, updated_by_device = ?4 WHERE id = ?5",
                params![status, note, now, self.local_device_id, id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            let id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO habit_logs (id, habit_id, log_date, status, note, created_at, updated_at, deleted_at, updated_by_device)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, NULL, ?7)",
                params![id, habit_id, &norm_date, status, note, now, self.local_device_id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Alarms
    // -------------------------------------------------------------------------
    pub fn get_alarms(&self) -> Result<Vec<Alarm>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, time_hhmm, repeat_rule, repeat_config, enabled, snooze_min, sync_dismiss, linked_habit_id, last_dismissed_at, created_at, updated_at, deleted_at, updated_by_device
                 FROM alarms WHERE deleted_at IS NULL ORDER BY time_hhmm ASC, created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let raw_cfg: String = r.get(4)?;
                let cfg = serde_json::from_str(&raw_cfg).unwrap_or_else(|_| Value::Object(Map::new()));
                Ok(Alarm {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    time_hhmm: r.get(2)?,
                    repeat_rule: r.get(3)?,
                    repeat_config: cfg,
                    enabled: r.get::<_, i64>(5)? != 0,
                    snooze_min: r.get(6)?,
                    sync_dismiss: r.get::<_, i64>(7)? != 0,
                    linked_habit_id: r.get(8)?,
                    last_dismissed_at: r.get(9)?,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                    deleted_at: r.get(12)?,
                    updated_by_device: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_alarm(
        &self,
        title: &str,
        time_hhmm: &str,
        repeat_rule: &str,
        repeat_config: Value,
        snooze_min: i64,
        sync_dismiss: bool,
        linked_habit_id: Option<&str>,
    ) -> Result<Alarm, String> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err("Judul alarm wajib diisi.".into());
        }
        let norm_time = normalize_hhmm_time(time_hhmm, "Waktu alarm")?;
        let now = Self::now_utc_iso();
        let alarm = Alarm {
            id: Uuid::new_v4().to_string(),
            title: trimmed.to_string(),
            time_hhmm: norm_time,
            repeat_rule: repeat_rule.to_string(),
            repeat_config,
            enabled: true,
            snooze_min: snooze_min.clamp(1, 60),
            sync_dismiss,
            linked_habit_id: linked_habit_id.filter(|s| !s.is_empty()).map(str::to_string),
            last_dismissed_at: None,
            created_at: now.clone(),
            updated_at: now,
            deleted_at: None,
            updated_by_device: self.local_device_id.clone(),
        };
        let cfg_str = serde_json::to_string(&alarm.repeat_config).unwrap_or_else(|_| "{}".into());
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO alarms (id, title, time_hhmm, repeat_rule, repeat_config, enabled, snooze_min, sync_dismiss, linked_habit_id, last_dismissed_at, created_at, updated_at, deleted_at, updated_by_device)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?8, NULL, ?9, ?10, NULL, ?11)",
            params![
                alarm.id,
                alarm.title,
                alarm.time_hhmm,
                alarm.repeat_rule,
                cfg_str,
                alarm.snooze_min,
                if alarm.sync_dismiss { 1 } else { 0 },
                alarm.linked_habit_id,
                alarm.created_at,
                alarm.updated_at,
                alarm.updated_by_device
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(alarm)
    }

    pub fn set_alarm_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE alarms SET enabled = ?1, updated_at = ?2, updated_by_device = ?3 WHERE id = ?4",
            params![if enabled { 1 } else { 0 }, now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_alarm_dismissed(&self, id: &str, dismissed_at_utc: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE alarms SET last_dismissed_at = ?1, updated_at = ?2, updated_by_device = ?3 WHERE id = ?4",
            params![dismissed_at_utc, now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn soft_delete_alarm(&self, id: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE alarms SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Schedule Items
    // -------------------------------------------------------------------------
    pub fn get_schedule_items(&self) -> Result<Vec<ScheduleItem>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, day_of_week, start_time, end_time, category, location, note, source, linked_alarm_id, created_at, updated_at, deleted_at, updated_by_device
                 FROM schedule_items WHERE deleted_at IS NULL ORDER BY day_of_week ASC, start_time ASC, title ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ScheduleItem {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    day_of_week: r.get(2)?,
                    start_time: r.get(3)?,
                    end_time: r.get(4)?,
                    category: r.get(5)?,
                    location: r.get(6)?,
                    note: r.get(7)?,
                    source: r.get(8)?,
                    linked_alarm_id: r.get(9)?,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                    deleted_at: r.get(12)?,
                    updated_by_device: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn import_schedule_batch(&self, inputs: &[ScheduleItemInput], skip_duplicates: bool) -> Result<(usize, usize), String> {
        let existing = self.get_schedule_items()?;
        let mut existing_keys: HashSet<String> = existing
            .into_iter()
            .map(|e| format!("{}_{}_{}", e.day_of_week, e.start_time.trim(), e.title.trim().to_lowercase()))
            .collect();

        let now = Self::now_utc_iso();
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut inserted = 0usize;
        let mut skipped = 0usize;

        for input in inputs {
            let title = input.title.trim();
            if title.is_empty() || input.day_of_week < 1 || input.day_of_week > 7 {
                skipped += 1;
                continue;
            }
            let Ok(norm_start) = normalize_hhmm_time(&input.start_time, "Waktu mulai") else {
                skipped += 1;
                continue;
            };
            let norm_end = if input.end_time.trim().is_empty() {
                String::new()
            } else {
                match normalize_hhmm_time(&input.end_time, "Waktu selesai") {
                    Ok(v) => v,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
            };
            let key = format!("{}_{}_{}", input.day_of_week, norm_start, title.to_lowercase());
            if skip_duplicates && existing_keys.contains(&key) {
                skipped += 1;
                continue;
            }
            existing_keys.insert(key);
            let id = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO schedule_items (id, title, day_of_week, start_time, end_time, category, location, note, source, linked_alarm_id, created_at, updated_at, deleted_at, updated_by_device)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, NULL, ?12)",
                params![
                    id,
                    title,
                    input.day_of_week,
                    norm_start,
                    norm_end,
                    if input.category.trim().is_empty() { "Umum" } else { input.category.trim() },
                    input.location.trim(),
                    input.note.trim(),
                    if input.source.trim().is_empty() { "manual" } else { input.source.trim() },
                    input.linked_alarm_id,
                    now,
                    self.local_device_id
                ],
            )
            .map_err(|e| e.to_string())?;
            inserted += 1;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok((inserted, skipped))
    }

    pub fn soft_delete_schedule_item(&self, id: &str) -> Result<(), String> {
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE schedule_items SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Paired Devices, Sync Logs, & LWW Merge
    // -------------------------------------------------------------------------
    pub fn get_paired_devices(&self) -> Result<Vec<PairedDevice>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT device_id, device_name, platform, last_ip, last_port, last_sync_at, paired_at FROM paired_devices ORDER BY paired_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(PairedDevice {
                    device_id: r.get(0)?,
                    device_name: r.get(1)?,
                    platform: r.get(2)?,
                    last_ip: r.get(3)?,
                    last_port: r.get(4)?,
                    last_sync_at: r.get(5)?,
                    paired_at: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_paired_device(&self, peer: &PairedDevice) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO paired_devices (device_id, device_name, platform, last_ip, last_port, last_sync_at, paired_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(device_id) DO UPDATE SET
               device_name = excluded.device_name,
               platform = excluded.platform,
               last_ip = excluded.last_ip,
               last_port = excluded.last_port,
               last_sync_at = COALESCE(excluded.last_sync_at, paired_devices.last_sync_at)",
            params![
                peer.device_id,
                peer.device_name,
                peer.platform,
                peer.last_ip,
                peer.last_port,
                peer.last_sync_at,
                peer.paired_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_peer_last_sync(&self, device_id: &str, watermark: &str, ip: Option<&str>, port: Option<i64>) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE paired_devices SET last_sync_at = ?1, last_ip = COALESCE(?2, last_ip), last_port = COALESCE(?3, last_port) WHERE device_id = ?4",
            params![watermark, ip, port, device_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_paired_device(&self, device_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM paired_devices WHERE device_id = ?1", [device_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_sync_log(&self, peer_device_id: &str, pushed: i64, pulled: i64, status: &str, detail: &str) -> Result<(), String> {
        let id = Uuid::new_v4().to_string();
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO sync_logs (id, peer_device_id, synced_at, pushed_count, pulled_count, status, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, peer_device_id, now, pushed, pulled, status, detail],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM sync_logs
             WHERE id NOT IN (
               SELECT id FROM sync_logs ORDER BY synced_at DESC LIMIT 300
             )",
            [],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_sync_logs(&self, limit: usize) -> Result<Vec<SyncLog>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, peer_device_id, synced_at, pushed_count, pulled_count, status, detail FROM sync_logs ORDER BY synced_at DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([limit as i64], |r| {
                Ok(SyncLog {
                    id: r.get(0)?,
                    peer_device_id: r.get(1)?,
                    synced_at: r.get(2)?,
                    pushed_count: r.get(3)?,
                    pulled_count: r.get(4)?,
                    status: r.get(5)?,
                    detail: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_local_delta(&self, since_utc: Option<&str>) -> Result<HashMap<String, Vec<Map<String, Value>>>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut out = HashMap::new();
        for table in SYNC_TABLES {
            let mut rows = Vec::new();
            let sql = if since_utc.is_some() {
                format!("SELECT * FROM {table} WHERE updated_at > ?1 ORDER BY updated_at ASC")
            } else {
                format!("SELECT * FROM {table} ORDER BY updated_at ASC")
            };
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let col_names: Vec<String> = stmt.column_names().into_iter().map(str::to_string).collect();
            let mut mapper = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Map<String, Value>> {
                let mut map = Map::new();
                for (idx, col) in col_names.iter().enumerate() {
                    let val = match row.get_ref(idx)? {
                        rusqlite::types::ValueRef::Null => Value::Null,
                        rusqlite::types::ValueRef::Integer(i) => Value::Number(i.into()),
                        rusqlite::types::ValueRef::Real(f) => serde_json::Number::from_f64(f)
                            .map(Value::Number)
                            .unwrap_or(Value::Null),
                        rusqlite::types::ValueRef::Text(bytes) => {
                            Value::String(String::from_utf8_lossy(bytes).to_string())
                        }
                        rusqlite::types::ValueRef::Blob(_) => Value::Null,
                    };
                    map.insert(col.clone(), val);
                }
                Ok(map)
            };
            let mapped = if let Some(since) = since_utc {
                stmt.query_map([since], &mut mapper).map_err(|e| e.to_string())?
            } else {
                stmt.query_map([], &mut mapper).map_err(|e| e.to_string())?
            };
            for item in mapped {
                rows.push(item.map_err(|e| e.to_string())?);
            }
            out.insert(table.to_string(), rows);
        }
        Ok(out)
    }

    pub fn merge_tables(&self, incoming: &HashMap<String, Vec<Map<String, Value>>>) -> Result<(i64, i64, i64), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut inserted = 0i64;
        let mut updated = 0i64;
        let mut skipped = 0i64;

        for table in SYNC_TABLES {
            let Some(rows) = incoming.get(table) else { continue; };
            let allowed = allowed_columns(table);
            for raw_row in rows {
                let mut sanitized = Map::new();
                for (k, v) in raw_row {
                    if allowed.contains(&k.as_str()) {
                        sanitized.insert(k.clone(), v.clone());
                    }
                }
                let Some(id) = sanitized
                    .get("id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                else {
                    skipped += 1;
                    continue;
                };
                let Some(inc_updated_at) = sanitized
                    .get("updated_at")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                else {
                    skipped += 1;
                    continue;
                };
                let Some(inc_device) = sanitized
                    .get("updated_by_device")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                else {
                    skipped += 1;
                    continue;
                };

                // Normalize empty-string deleted_at to SQL NULL (active)
                if sanitized.get("deleted_at").and_then(|v| v.as_str()) == Some("") {
                    sanitized.insert("deleted_at".to_string(), Value::Null);
                }

                let existing: Option<(String, String)> = tx
                    .query_row(
                        &format!("SELECT updated_at, updated_by_device FROM {table} WHERE id = ?1"),
                        [&id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;

                if let Some((ex_ts, ex_dev)) = existing.as_ref() {
                    let cmp = inc_updated_at.cmp(ex_ts).then_with(|| inc_device.cmp(ex_dev));
                    if cmp != std::cmp::Ordering::Greater {
                        skipped += 1;
                        continue;
                    }
                }

                // Resolve uq_habit_log_active conflict for BOTH INSERT and UPDATE (resurrection) paths.
                if table == "habit_logs"
                    && sanitized.get("deleted_at").map(|v| v.is_null()).unwrap_or(true)
                {
                    let (Some(hid), Some(ld)) = (
                        sanitized
                            .get("habit_id")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty()),
                        sanitized
                            .get("log_date")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty()),
                    ) else {
                        skipped += 1;
                        continue;
                    };
                    let conflict: Option<(String, String, String)> = tx
                        .query_row(
                            "SELECT id, updated_at, updated_by_device FROM habit_logs
                             WHERE habit_id = ?1 AND log_date = ?2 AND deleted_at IS NULL AND id != ?3
                             LIMIT 1",
                            params![hid, ld, &id],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                        )
                        .optional()
                        .map_err(|e| e.to_string())?;
                    if let Some((cid, cts, cdev)) = conflict {
                        if inc_updated_at.cmp(&cts).then_with(|| inc_device.cmp(&cdev))
                            == std::cmp::Ordering::Greater
                        {
                            // Soft-delete losing local row with tombstone so peer converges cleanly.
                            tx.execute(
                                "UPDATE habit_logs SET deleted_at = ?1, updated_at = ?1, updated_by_device = ?2 WHERE id = ?3",
                                params![&inc_updated_at, &inc_device, &cid],
                            )
                            .map_err(|e| e.to_string())?;
                        } else {
                            // Persist losing incoming row as tombstone to stop resurrection loops.
                            sanitized.insert("deleted_at".to_string(), Value::String(cts.clone()));
                            sanitized.insert("updated_at".to_string(), Value::String(cts));
                            sanitized.insert("updated_by_device".to_string(), Value::String(cdev));
                            if existing.is_some() {
                                let cols: Vec<String> = sanitized.keys().filter(|k| k.as_str() != "id").cloned().collect();
                                if !cols.is_empty() {
                                    let sets: Vec<String> = cols.iter().enumerate().map(|(i, c)| format!("{c} = ?{}", i + 1)).collect();
                                    let mut values: Vec<SqlValue> = cols.iter().map(|c| json_to_sql(&sanitized[c])).collect();
                                    values.push(SqlValue::Text(id.clone()));
                                    let sql = format!("UPDATE {table} SET {} WHERE id = ?{}", sets.join(", "), values.len());
                                    tx.execute(&sql, rusqlite::params_from_iter(values)).map_err(|e| e.to_string())?;
                                }
                            } else {
                                let cols: Vec<String> = sanitized.keys().cloned().collect();
                                let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
                                let values: Vec<SqlValue> = cols.iter().map(|c| json_to_sql(&sanitized[c])).collect();
                                let sql = format!("INSERT INTO {table} ({}) VALUES ({})", cols.join(", "), placeholders.join(", "));
                                tx.execute(&sql, rusqlite::params_from_iter(values)).map_err(|e| e.to_string())?;
                            }
                            skipped += 1;
                            continue;
                        }
                    }
                }

                if existing.is_some() {
                    let cols: Vec<String> = sanitized.keys().filter(|k| k.as_str() != "id").cloned().collect();
                    if cols.is_empty() {
                        skipped += 1;
                        continue;
                    }
                    let sets: Vec<String> = cols.iter().enumerate().map(|(i, c)| format!("{c} = ?{}", i + 1)).collect();
                    let mut values: Vec<SqlValue> = cols.iter().map(|c| json_to_sql(&sanitized[c])).collect();
                    values.push(SqlValue::Text(id.clone()));
                    let sql = format!("UPDATE {table} SET {} WHERE id = ?{}", sets.join(", "), values.len());
                    tx.execute(&sql, rusqlite::params_from_iter(values)).map_err(|e| e.to_string())?;
                    updated += 1;
                } else {
                    let cols: Vec<String> = sanitized.keys().cloned().collect();
                    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
                    let values: Vec<SqlValue> = cols.iter().map(|c| json_to_sql(&sanitized[c])).collect();
                    let sql = format!("INSERT INTO {table} ({}) VALUES ({})", cols.join(", "), placeholders.join(", "));
                    tx.execute(&sql, rusqlite::params_from_iter(values)).map_err(|e| e.to_string())?;
                    inserted += 1;
                }
            }
        }

        tx.commit().map_err(|e| e.to_string())?;
        Ok((inserted, updated, skipped))
    }

    pub fn export_all_for_backup(&self) -> Result<Value, String> {
        let delta = self.get_local_delta(None)?;
        Ok(serde_json::json!({
            "version": 2,
            "exported_at_utc": Self::now_utc_iso(),
            "device_id": self.local_device_id,
            "tables": delta,
        }))
    }

    pub fn secrets_fallback_path(&self) -> PathBuf {
        Path::new(&self.data_dir).join(".secrets.json")
    }

    // -------------------------------------------------------------------------
    // Desktop Per-App Notification Routing Rules (Local Only — Not Synced)
    // -------------------------------------------------------------------------
    pub fn get_notification_app_rules(&self) -> Result<Vec<NotificationAppRule>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT app_id, display_name, show_in_notch, auto_peek, allow_windows_banner, clear_from_action_center, updated_at
                 FROM notification_app_rules
                 ORDER BY display_name COLLATE NOCASE ASC, app_id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(NotificationAppRule {
                    app_id: r.get(0)?,
                    display_name: r.get(1)?,
                    show_in_notch: r.get::<_, i64>(2)? != 0,
                    auto_peek: r.get::<_, i64>(3)? != 0,
                    allow_windows_banner: r.get::<_, i64>(4)? != 0,
                    clear_from_action_center: r.get::<_, i64>(5)? != 0,
                    updated_at: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_notification_app_rule(&self, app_id: &str) -> Result<Option<NotificationAppRule>, String> {
        let trimmed = app_id.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT app_id, display_name, show_in_notch, auto_peek, allow_windows_banner, clear_from_action_center, updated_at
             FROM notification_app_rules WHERE app_id = ?1",
            [trimmed],
            |r| {
                Ok(NotificationAppRule {
                    app_id: r.get(0)?,
                    display_name: r.get(1)?,
                    show_in_notch: r.get::<_, i64>(2)? != 0,
                    auto_peek: r.get::<_, i64>(3)? != 0,
                    allow_windows_banner: r.get::<_, i64>(4)? != 0,
                    clear_from_action_center: r.get::<_, i64>(5)? != 0,
                    updated_at: r.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    /// Mendaftarkan aplikasi baru secara otomatis dengan default terkunci:
    /// `show_in_notch = false` (Opt-in / Nyalakan Manual) agar Dynamic Notch bebas spam.
    /// Jika sudah ada, preferensi `show_in_notch`, `auto_peek`, dan `clear_from_action_center` dipertahankan.
    pub fn ensure_notification_app_discovered(
        &self,
        app_id: &str,
        display_name: &str,
        registry_allow_banner: Option<bool>,
    ) -> Result<(NotificationAppRule, bool), String> {
        let trimmed_id = app_id.trim();
        if trimmed_id.is_empty() {
            return Err("AUMID aplikasi tidak boleh kosong.".into());
        }
        let clean_name = {
            let t = display_name.trim();
            if t.is_empty() { trimmed_id } else { t }
        };

        if let Some(mut existing) = self.get_notification_app_rule(trimmed_id)? {
            let mut changed = false;
            if (existing.display_name.is_empty() || existing.display_name == existing.app_id)
                && clean_name != existing.app_id
            {
                existing.display_name = clean_name.to_string();
                changed = true;
            }
            if let Some(reg_banner) = registry_allow_banner {
                if existing.allow_windows_banner != reg_banner {
                    existing.allow_windows_banner = reg_banner;
                    changed = true;
                }
            }
            if changed {
                existing.updated_at = Self::now_utc_iso();
                let conn = self.conn.lock().map_err(|e| e.to_string())?;
                conn.execute(
                    "UPDATE notification_app_rules
                     SET display_name = ?1, allow_windows_banner = ?2, updated_at = ?3
                     WHERE app_id = ?4",
                    params![
                        existing.display_name,
                        if existing.allow_windows_banner { 1 } else { 0 },
                        existing.updated_at,
                        existing.app_id,
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
            return Ok((existing, false));
        }

        let now = Self::now_utc_iso();
        let rule = NotificationAppRule {
            app_id: trimmed_id.to_string(),
            display_name: clean_name.to_string(),
            show_in_notch: false, // Default wajib OFF sesuai PRD 4.1
            auto_peek: true,
            allow_windows_banner: registry_allow_banner.unwrap_or(true),
            clear_from_action_center: false,
            updated_at: now,
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO notification_app_rules
             (app_id, display_name, show_in_notch, auto_peek, allow_windows_banner, clear_from_action_center, updated_at)
             VALUES (?1, ?2, 0, 1, ?3, 0, ?4)",
            params![
                rule.app_id,
                rule.display_name,
                if rule.allow_windows_banner { 1 } else { 0 },
                rule.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok((rule, true))
    }

    pub fn upsert_notification_app_rule(
        &self,
        rule: &NotificationAppRule,
    ) -> Result<NotificationAppRule, String> {
        let trimmed_id = rule.app_id.trim();
        if trimmed_id.is_empty() {
            return Err("AUMID aplikasi tidak boleh kosong.".into());
        }
        let clean_name = {
            let t = rule.display_name.trim();
            if t.is_empty() { trimmed_id } else { t }
        };
        let updated = NotificationAppRule {
            app_id: trimmed_id.to_string(),
            display_name: clean_name.to_string(),
            show_in_notch: rule.show_in_notch,
            auto_peek: rule.auto_peek,
            allow_windows_banner: rule.allow_windows_banner,
            clear_from_action_center: rule.clear_from_action_center,
            updated_at: Self::now_utc_iso(),
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO notification_app_rules
             (app_id, display_name, show_in_notch, auto_peek, allow_windows_banner, clear_from_action_center, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(app_id) DO UPDATE SET
               display_name = excluded.display_name,
               show_in_notch = excluded.show_in_notch,
               auto_peek = excluded.auto_peek,
               allow_windows_banner = excluded.allow_windows_banner,
               clear_from_action_center = excluded.clear_from_action_center,
               updated_at = excluded.updated_at",
            params![
                updated.app_id,
                updated.display_name,
                if updated.show_in_notch { 1 } else { 0 },
                if updated.auto_peek { 1 } else { 0 },
                if updated.allow_windows_banner { 1 } else { 0 },
                if updated.clear_from_action_center { 1 } else { 0 },
                updated.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(updated)
    }

    pub fn get_ai_account(&self, id: &str) -> Result<Option<AiProviderAccount>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, provider, label, base_url, org_or_project_id, monthly_budget_usd,
                    token_quota_limit, alert_threshold_pct, refresh_interval_sec, enabled,
                    api_key_masked, last_alerted_date, created_at, updated_at
             FROM ai_provider_accounts WHERE id = ?1",
            params![id],
            |r| {
                Ok(AiProviderAccount {
                    id: r.get(0)?,
                    provider: r.get(1)?,
                    label: r.get(2)?,
                    base_url: r.get(3)?,
                    org_or_project_id: r.get(4)?,
                    monthly_budget_usd: r.get(5)?,
                    token_quota_limit: r.get(6)?,
                    alert_threshold_pct: r.get(7)?,
                    refresh_interval_sec: r.get(8)?,
                    enabled: r.get::<_, i64>(9)? != 0,
                    api_key_masked: r.get(10)?,
                    last_alerted_date: r.get(11)?,
                    created_at: r.get(12)?,
                    updated_at: r.get(13)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn get_ai_accounts(&self) -> Result<Vec<AiAccountWithLatest>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "WITH latest AS (
                   SELECT id, account_id, fetched_at, status, metric_kind, balance_usd, spent_usd,
                          limit_usd, tokens_used, tokens_remaining, tokens_limit,
                          requests_remaining, requests_limit, remaining_pct, reset_at, error_message,
                          ROW_NUMBER() OVER (PARTITION BY account_id ORDER BY fetched_at DESC, rowid DESC) AS rn
                   FROM ai_usage_snapshots
                 )
                 SELECT a.id, a.provider, a.label, a.base_url, a.org_or_project_id, a.monthly_budget_usd,
                        a.token_quota_limit, a.alert_threshold_pct, a.refresh_interval_sec, a.enabled,
                        a.api_key_masked, a.last_alerted_date, a.created_at, a.updated_at,
                        s.id, s.account_id, s.fetched_at, s.status, s.metric_kind, s.balance_usd, s.spent_usd,
                        s.limit_usd, s.tokens_used, s.tokens_remaining, s.tokens_limit,
                        s.requests_remaining, s.requests_limit, s.remaining_pct, s.reset_at, s.error_message
                 FROM ai_provider_accounts a
                 LEFT JOIN latest s ON s.account_id = a.id AND s.rn = 1
                 ORDER BY a.enabled DESC, a.label COLLATE NOCASE ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                let account = AiProviderAccount {
                    id: r.get(0)?,
                    provider: r.get(1)?,
                    label: r.get(2)?,
                    base_url: r.get(3)?,
                    org_or_project_id: r.get(4)?,
                    monthly_budget_usd: r.get(5)?,
                    token_quota_limit: r.get(6)?,
                    alert_threshold_pct: r.get(7)?,
                    refresh_interval_sec: r.get(8)?,
                    enabled: r.get::<_, i64>(9)? != 0,
                    api_key_masked: r.get(10)?,
                    last_alerted_date: r.get(11)?,
                    created_at: r.get(12)?,
                    updated_at: r.get(13)?,
                };
                let snap_id: Option<String> = r.get(14)?;
                let latest = snap_id.map(|sid| -> rusqlite::Result<AiUsageSnapshot> {
                    Ok(AiUsageSnapshot {
                        id: sid,
                        account_id: r.get(15)?,
                        fetched_at: r.get(16)?,
                        status: r.get(17)?,
                        metric_kind: r.get(18)?,
                        balance_usd: r.get(19)?,
                        spent_usd: r.get(20)?,
                        limit_usd: r.get(21)?,
                        tokens_used: r.get(22)?,
                        tokens_remaining: r.get(23)?,
                        tokens_limit: r.get(24)?,
                        requests_remaining: r.get(25)?,
                        requests_limit: r.get(26)?,
                        remaining_pct: r.get(27)?,
                        reset_at: r.get(28)?,
                        error_message: r.get(29)?,
                    })
                }).transpose()?;
                Ok(AiAccountWithLatest { account, latest })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_ai_account(&self, input: &AiProviderAccountInput) -> Result<AiProviderAccount, String> {
        let provider = input.provider.trim().to_lowercase();
        let supported = [
            "openrouter",
            "deepseek",
            "openai_admin",
            "anthropic_admin",
            "groq",
            "gemini",
        ];
        if !supported.contains(&provider.as_str()) {
            return Err(format!("Provider AI tidak didukung: {provider}"));
        }
        let label = input.label.trim();
        if label.is_empty() {
            return Err("Nama/label akun AI tidak boleh kosong.".into());
        }

        let id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let existing = self.get_ai_account(&id)?;
        let raw_key = input.api_key.as_deref().map(str::trim).unwrap_or("");
        let api_key_masked = if !raw_key.is_empty() {
            let secret_key = format!("ai_key:{id}");
            crate::crypto::save_named_secret(&self.secrets_fallback_path(), &secret_key, raw_key)?;
            crate::crypto::mask_api_key(raw_key)
        } else if let Some(ref prev) = existing {
            prev.api_key_masked.clone()
        } else {
            return Err("API Key wajib diisi untuk akun AI baru.".into());
        };

        let now = Self::now_utc_iso();
        let created_at = existing
            .as_ref()
            .map(|a| a.created_at.clone())
            .unwrap_or_else(|| now.clone());
        let last_alerted_date = existing.as_ref().and_then(|a| a.last_alerted_date.clone());
        let base_url = input
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref url) = base_url {
            if !crate::ai_tokens::is_https_url(url) {
                return Err("Base URL kustom wajib menggunakan https://.".into());
            }
        }
        let org_or_project_id = input
            .org_or_project_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let alert_threshold_pct = input
            .alert_threshold_pct
            .unwrap_or_else(|| existing.as_ref().map(|a| a.alert_threshold_pct).unwrap_or(20.0))
            .clamp(1.0, 99.0);
        let refresh_interval_sec = input
            .refresh_interval_sec
            .unwrap_or_else(|| existing.as_ref().map(|a| a.refresh_interval_sec).unwrap_or(300))
            .clamp(60, 86400);
        let enabled = input
            .enabled
            .unwrap_or_else(|| existing.as_ref().map(|a| a.enabled).unwrap_or(true));

        let saved = AiProviderAccount {
            id: id.clone(),
            provider,
            label: label.to_string(),
            base_url,
            org_or_project_id,
            monthly_budget_usd: input.monthly_budget_usd.filter(|v| *v > 0.0),
            token_quota_limit: input.token_quota_limit.filter(|v| *v > 0),
            alert_threshold_pct,
            refresh_interval_sec,
            enabled,
            api_key_masked,
            last_alerted_date,
            created_at,
            updated_at: now,
        };

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO ai_provider_accounts
             (id, provider, label, base_url, org_or_project_id, monthly_budget_usd,
              token_quota_limit, alert_threshold_pct, refresh_interval_sec, enabled,
              api_key_masked, last_alerted_date, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
               provider = excluded.provider,
               label = excluded.label,
               base_url = excluded.base_url,
               org_or_project_id = excluded.org_or_project_id,
               monthly_budget_usd = excluded.monthly_budget_usd,
               token_quota_limit = excluded.token_quota_limit,
               alert_threshold_pct = excluded.alert_threshold_pct,
               refresh_interval_sec = excluded.refresh_interval_sec,
               enabled = excluded.enabled,
               api_key_masked = excluded.api_key_masked,
               updated_at = excluded.updated_at",
            params![
                saved.id,
                saved.provider,
                saved.label,
                saved.base_url,
                saved.org_or_project_id,
                saved.monthly_budget_usd,
                saved.token_quota_limit,
                saved.alert_threshold_pct,
                saved.refresh_interval_sec,
                if saved.enabled { 1 } else { 0 },
                saved.api_key_masked,
                saved.last_alerted_date,
                saved.created_at,
                saved.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(saved)
    }

    pub fn delete_ai_account(&self, id: &str) -> Result<(), String> {
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute("DELETE FROM ai_provider_accounts WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
        crate::crypto::delete_named_secret(&self.secrets_fallback_path(), &format!("ai_key:{id}"));
        Ok(())
    }

    pub fn insert_ai_usage_snapshot(&self, snap: &AiUsageSnapshot) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO ai_usage_snapshots
             (id, account_id, fetched_at, status, metric_kind, balance_usd, spent_usd,
              limit_usd, tokens_used, tokens_remaining, tokens_limit,
              requests_remaining, requests_limit, remaining_pct, reset_at, error_message)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                snap.id,
                snap.account_id,
                snap.fetched_at,
                snap.status,
                snap.metric_kind,
                snap.balance_usd,
                snap.spent_usd,
                snap.limit_usd,
                snap.tokens_used,
                snap.tokens_remaining,
                snap.tokens_limit,
                snap.requests_remaining,
                snap.requests_limit,
                snap.remaining_pct,
                snap.reset_at,
                snap.error_message,
            ],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM ai_usage_snapshots
             WHERE account_id = ?1
               AND id NOT IN (
                 SELECT id FROM ai_usage_snapshots
                 WHERE account_id = ?1
                 ORDER BY fetched_at DESC
                 LIMIT 90
               )",
            params![snap.account_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_ai_usage_history(
        &self,
        account_id: &str,
        limit: usize,
    ) -> Result<Vec<AiUsageSnapshot>, String> {
        let cap = limit.clamp(1, 90) as i64;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, account_id, fetched_at, status, metric_kind, balance_usd, spent_usd,
                        limit_usd, tokens_used, tokens_remaining, tokens_limit,
                        requests_remaining, requests_limit, remaining_pct, reset_at, error_message
                 FROM ai_usage_snapshots
                 WHERE account_id = ?1
                 ORDER BY fetched_at DESC
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let mut items: Vec<AiUsageSnapshot> = stmt
            .query_map(params![account_id, cap], |r| {
                Ok(AiUsageSnapshot {
                    id: r.get(0)?,
                    account_id: r.get(1)?,
                    fetched_at: r.get(2)?,
                    status: r.get(3)?,
                    metric_kind: r.get(4)?,
                    balance_usd: r.get(5)?,
                    spent_usd: r.get(6)?,
                    limit_usd: r.get(7)?,
                    tokens_used: r.get(8)?,
                    tokens_remaining: r.get(9)?,
                    tokens_limit: r.get(10)?,
                    requests_remaining: r.get(11)?,
                    requests_limit: r.get(12)?,
                    remaining_pct: r.get(13)?,
                    reset_at: r.get(14)?,
                    error_message: r.get(15)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        items.reverse();
        Ok(items)
    }

    pub fn mark_ai_account_alerted(&self, id: &str, ymd: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE ai_provider_accounts SET last_alerted_date = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, ymd, Self::now_utc_iso()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_screen_time(
        &self,
        date_ymd: &str,
        add_seconds: i64,
        app_deltas: &HashMap<String, i64>,
    ) -> Result<(), String> {
        if add_seconds <= 0 {
            return Ok(());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing: Option<(i64, String)> = conn
            .query_row(
                "SELECT active_seconds, top_apps_json FROM screen_time_daily WHERE date_ymd = ?1",
                params![date_ymd],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let (prev_secs, mut apps_map): (i64, HashMap<String, i64>) = match existing {
            Some((s, json)) => (
                s,
                serde_json::from_str::<HashMap<String, i64>>(&json).unwrap_or_default(),
            ),
            None => (0, HashMap::new()),
        };
        for (k, v) in app_deltas {
            if *v > 0 && !k.trim().is_empty() {
                *apps_map.entry(k.clone()).or_insert(0) += *v;
            }
        }
        let next_secs = prev_secs + add_seconds;
        let apps_json = serde_json::to_string(&apps_map).unwrap_or_else(|_| "{}".to_string());
        conn.execute(
            "INSERT INTO screen_time_daily (date_ymd, active_seconds, top_apps_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(date_ymd) DO UPDATE SET
               active_seconds = excluded.active_seconds,
               top_apps_json = excluded.top_apps_json,
               updated_at = excluded.updated_at",
            params![date_ymd, next_secs, apps_json, Self::now_utc_iso()],
        )
        .map_err(|e| e.to_string())?;
        let cutoff = (chrono::NaiveDate::parse_from_str(date_ymd, "%Y-%m-%d")
            .unwrap_or_else(|_| chrono::Local::now().date_naive())
            - chrono::Duration::days(90))
        .format("%Y-%m-%d")
        .to_string();
        let _ = conn.execute(
            "DELETE FROM screen_time_daily WHERE date_ymd < ?1",
            params![cutoff],
        );
        Ok(())
    }

    pub fn get_screen_time_summary(
        &self,
        today_ymd: &str,
        days: usize,
    ) -> Result<crate::screen_time::ScreenTimeSummary, String> {
        use crate::screen_time::{AppUsageItem, ScreenTimePoint, ScreenTimeSummary};
        use chrono::{Datelike, NaiveDate};

        let n = days.clamp(7, 31);
        let today = NaiveDate::parse_from_str(today_ymd, "%Y-%m-%d")
            .unwrap_or_else(|_| chrono::Local::now().date_naive());
        let start = today - chrono::Duration::days((n - 1) as i64);
        let start_ymd = start.format("%Y-%m-%d").to_string();
        let end_ymd = today.format("%Y-%m-%d").to_string();

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT date_ymd, active_seconds, top_apps_json
                 FROM screen_time_daily
                 WHERE date_ymd >= ?1 AND date_ymd <= ?2",
            )
            .map_err(|e| e.to_string())?;
        let mut by_date: HashMap<String, (i64, HashMap<String, i64>)> = HashMap::new();
        let rows = stmt
            .query_map(params![start_ymd, end_ymd], |r| {
                let d: String = r.get(0)?;
                let s: i64 = r.get(1)?;
                let j: String = r.get(2)?;
                Ok((d, s, j))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (d, s, j) = row.map_err(|e| e.to_string())?;
            let map = serde_json::from_str::<HashMap<String, i64>>(&j).unwrap_or_default();
            by_date.insert(d, (s.max(0), map));
        }

        let mon_short = |m: u32| match m {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "Mei",
            6 => "Jun",
            7 => "Jul",
            8 => "Agu",
            9 => "Sep",
            10 => "Okt",
            11 => "Nov",
            12 => "Des",
            _ => "",
        };
        let wd_short = |d: NaiveDate| match d.weekday().number_from_monday() {
            1 => "Sen",
            2 => "Sel",
            3 => "Rab",
            4 => "Kam",
            5 => "Jum",
            6 => "Sab",
            _ => "Min",
        };

        let mut points = Vec::with_capacity(n);
        let mut total_14d_seconds: i64 = 0;
        let mut agg_14d: HashMap<String, i64> = HashMap::new();
        let mut today_apps_map: HashMap<String, i64> = HashMap::new();
        let mut today_seconds: i64 = 0;
        let mut prev_7d: i64 = 0;
        let mut last_7d: i64 = 0;

        for i in 0..n {
            let d = start + chrono::Duration::days(i as i64);
            let ymd = d.format("%Y-%m-%d").to_string();
            let (secs, apps) = by_date.remove(&ymd).unwrap_or_default();
            let top_app = apps
                .iter()
                .max_by_key(|(_, v)| *v)
                .map(|(k, _)| k.clone())
                .unwrap_or_default();
            for (k, v) in &apps {
                if *v > 0 {
                    *agg_14d.entry(k.clone()).or_insert(0) += *v;
                }
            }
            if i + 1 == n {
                today_seconds = secs;
                today_apps_map = apps;
            }
            if n >= 14 {
                if i < n - 7 {
                    prev_7d += secs;
                } else {
                    last_7d += secs;
                }
            }
            total_14d_seconds += secs;
            points.push(ScreenTimePoint {
                date_ymd: ymd,
                short_label: format!("{} {}", d.day(), mon_short(d.month())),
                full_label: format!("{}, {} {}", wd_short(d), d.day(), mon_short(d.month())),
                active_seconds: secs,
                top_app,
            });
        }

        let active_days = points.iter().filter(|p| p.active_seconds > 0).count().max(1) as i64;
        let avg_daily_seconds = total_14d_seconds / active_days;
        let delta_pct = if prev_7d > 0 {
            ((last_7d - prev_7d) as f64 / prev_7d as f64) * 100.0
        } else {
            0.0
        };
        let today_vs_avg_pct = if avg_daily_seconds > 0 {
            ((today_seconds - avg_daily_seconds) as f64 / avg_daily_seconds as f64) * 100.0
        } else {
            0.0
        };

        let to_sorted = |map: HashMap<String, i64>| -> Vec<AppUsageItem> {
            let mut v: Vec<AppUsageItem> = map
                .into_iter()
                .filter(|(_, s)| *s > 0)
                .map(|(app_name, active_seconds)| AppUsageItem {
                    app_name,
                    active_seconds,
                })
                .collect();
            v.sort_by(|a, b| b.active_seconds.cmp(&a.active_seconds));
            v.truncate(6);
            v
        };

        Ok(ScreenTimeSummary {
            total_14d_seconds,
            today_seconds,
            avg_daily_seconds,
            delta_pct,
            today_vs_avg_pct,
            points,
            top_apps_today: to_sorted(today_apps_map),
            top_apps_14d: to_sorted(agg_14d),
        })
    }
}

fn json_to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                SqlValue::Real(f)
            } else {
                SqlValue::Null
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Array(_) | Value::Object(_) => SqlValue::Text(v.to_string()),
    }
}

fn allowed_columns(table: &str) -> &'static [&'static str] {
    match table {
        "wallets" => &["id", "name", "type", "initial_balance", "is_archived", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        "transactions" => &["id", "wallet_id", "transfer_to_wallet_id", "tx_type", "category", "amount", "tx_date", "note", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        "budgets" => &["id", "category", "period_type", "limit_amount", "start_day", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        "habits" => &["id", "title", "category", "schedule_type", "schedule_config", "start_date", "freeze_quota", "is_archived", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        "habit_logs" => &["id", "habit_id", "log_date", "status", "note", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        "alarms" => &["id", "title", "time_hhmm", "repeat_rule", "repeat_config", "enabled", "snooze_min", "sync_dismiss", "linked_habit_id", "last_dismissed_at", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        "schedule_items" => &["id", "title", "day_of_week", "start_time", "end_time", "category", "location", "note", "source", "linked_alarm_id", "created_at", "updated_at", "deleted_at", "updated_by_device"],
        _ => &[],
    }
}
