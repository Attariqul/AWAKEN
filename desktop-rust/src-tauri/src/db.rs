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
        // Keep all project data on drive D: per workspace AGENTS.md rules.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return Ok(dir.join("data"));
            }
        }
        Ok(PathBuf::from(r"D:\laporan antigravity\projects\AWAKEN\desktop-rust\data"))
    }

    fn configure_and_migrate(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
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

            CREATE INDEX IF NOT EXISTS idx_wallets_updated_at ON wallets(updated_at);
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
        let raw = serde_json::to_string(config).map_err(|e| e.to_string())?;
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

    pub fn update_wallet(&self, id: &str, name: &str, wallet_type: &str, initial_balance: i64, is_archived: bool) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Nama dompet tidak boleh kosong.".into());
        }
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE wallets SET name = ?1, type = ?2, initial_balance = ?3, is_archived = ?4, updated_at = ?5, updated_by_device = ?6
             WHERE id = ?7",
            params![trimmed, wallet_type, initial_balance, if is_archived { 1 } else { 0 }, now, self.local_device_id, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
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
                "SELECT id, wallet_id, transfer_to_wallet_id, tx_type, category, amount, tx_date, note, created_at, updated_at, deleted_at, updated_by_device
                 FROM transactions WHERE deleted_at IS NULL ORDER BY tx_date DESC, created_at DESC",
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
        let now = Self::now_utc_iso();
        let tx = Transaction {
            id: Uuid::new_v4().to_string(),
            wallet_id: wallet_id.to_string(),
            transfer_to_wallet_id: target,
            tx_type: tx_type.to_string(),
            category: trimmed_cat.to_string(),
            amount,
            tx_date: tx_date.to_string(),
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
        let now = Self::now_utc_iso();
        let habit = Habit {
            id: Uuid::new_v4().to_string(),
            title: trimmed.to_string(),
            category: category.trim().to_string(),
            schedule_type: schedule_type.to_string(),
            schedule_config,
            start_date: start_date.to_string(),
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
        let now = Self::now_utc_iso();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM habit_logs WHERE habit_id = ?1 AND log_date = ?2 AND deleted_at IS NULL",
                params![habit_id, log_date],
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
                params![id, habit_id, log_date, status, note, now, self.local_device_id],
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
        let now = Self::now_utc_iso();
        let alarm = Alarm {
            id: Uuid::new_v4().to_string(),
            title: trimmed.to_string(),
            time_hhmm: time_hhmm.trim().to_string(),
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
            let key = format!("{}_{}_{}", input.day_of_week, input.start_time.trim(), title.to_lowercase());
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
                    input.start_time.trim(),
                    input.end_time.trim(),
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
                let Some(id) = sanitized.get("id").and_then(|v| v.as_str()).map(str::to_string) else {
                    skipped += 1;
                    continue;
                };
                let Some(inc_updated_at) = sanitized.get("updated_at").and_then(|v| v.as_str()).map(str::to_string) else {
                    skipped += 1;
                    continue;
                };
                let inc_device = sanitized
                    .get("updated_by_device")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let existing: Option<(String, String)> = tx
                    .query_row(
                        &format!("SELECT updated_at, updated_by_device FROM {table} WHERE id = ?1"),
                        [&id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;

                if let Some((ex_ts, ex_dev)) = existing {
                    let cmp = inc_updated_at.cmp(&ex_ts).then_with(|| inc_device.cmp(&ex_dev));
                    if cmp != std::cmp::Ordering::Greater {
                        skipped += 1;
                        continue;
                    }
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
                    if table == "habit_logs" && sanitized.get("deleted_at").map(|v| v.is_null()).unwrap_or(true) {
                        if let (Some(hid), Some(ld)) = (
                            sanitized.get("habit_id").and_then(|v| v.as_str()),
                            sanitized.get("log_date").and_then(|v| v.as_str()),
                        ) {
                            let conflict: Option<(String, String, String)> = tx
                                .query_row(
                                    "SELECT id, updated_at, updated_by_device FROM habit_logs WHERE habit_id = ?1 AND log_date = ?2 AND deleted_at IS NULL",
                                    params![hid, ld],
                                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                                )
                                .optional()
                                .map_err(|e| e.to_string())?;
                            if let Some((cid, cts, cdev)) = conflict {
                                if inc_updated_at.cmp(&cts).then_with(|| inc_device.cmp(&cdev)) == std::cmp::Ordering::Greater {
                                    tx.execute("DELETE FROM habit_logs WHERE id = ?1", [cid]).map_err(|e| e.to_string())?;
                                } else {
                                    skipped += 1;
                                    continue;
                                }
                            }
                        }
                    }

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
