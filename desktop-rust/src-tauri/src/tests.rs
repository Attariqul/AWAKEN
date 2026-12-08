#[cfg(test)]
mod tests {
    use crate::crypto;
    use crate::db::AppDatabase;
    use crate::finance;
    use crate::models::ScheduleItemInput;
    use crate::streak;
    use serde_json::{json, Map, Value};
    use std::collections::HashMap;

    #[test]
    fn sqlite_v2_schema_and_lww_merge_work() {
        let db1 = AppDatabase::open_in_memory(Some("dev-a"), Some("PC A"), Some("windows")).unwrap();
        let db2 = AppDatabase::open_in_memory(Some("dev-b"), Some("HP B"), Some("android")).unwrap();

        let w = db1.create_wallet("Dompet Tunai", "cash", 500_000).unwrap();
        db1.create_transaction(&w.id, None, "expense", "Makan", 75_000, "2026-12-08", "Bakso")
            .unwrap();

        let delta = db1.get_local_delta(None).unwrap();
        let (ins, upd, skip) = db2.merge_tables(&delta).unwrap();
        assert_eq!(ins, 2);
        assert_eq!(upd, 0);
        assert_eq!(skip, 0);

        let w2 = db2.get_wallets(false).unwrap();
        let t2 = db2.get_transactions().unwrap();
        let bal = finance::calculate_all_wallet_balances(&w2, &t2);
        assert_eq!(bal.get(&w.id).copied(), Some(425_000));
    }

    #[test]
    fn finance_timeline_aggregates_all_four_timelines() {
        let db = AppDatabase::open_in_memory(Some("dev-fin"), Some("PC"), Some("windows")).unwrap();
        let w = db.create_wallet("BCA", "bank", 1_000_000).unwrap();
        db.create_transaction(&w.id, None, "income", "Gaji", 2_000_000, "2026-12-07", "").unwrap();
        db.create_transaction(&w.id, None, "expense", "Makan", 120_000, "2026-12-08", "").unwrap();
        db.create_transaction(&w.id, None, "expense", "Transport", 80_000, "2026-12-02", "").unwrap();
        db.create_transaction(&w.id, None, "income", "Bonus", 900_000, "2025-06-15", "").unwrap();

        let txs = db.get_transactions().unwrap();

        let daily = finance::calculate_timeline_series(&txs, "daily", "2026-12-09", 0);
        assert_eq!(daily.buckets.len(), 7);
        assert_eq!(daily.total_income, 2_000_000);
        assert_eq!(daily.total_expense, 120_000);

        let weekly = finance::calculate_timeline_series(&txs, "weekly", "2026-12-09", 0);
        assert_eq!(weekly.buckets.len(), 6);
        assert_eq!(weekly.total_expense, 200_000);

        let monthly = finance::calculate_timeline_series(&txs, "monthly", "2026-12-09", 0);
        assert_eq!(monthly.buckets.len(), 12);
        assert_eq!(monthly.period_title, "Tahun 2026");

        let yearly = finance::calculate_timeline_series(&txs, "yearly", "2026-12-09", 0);
        assert_eq!(yearly.buckets.len(), 5);
        assert_eq!(yearly.total_income, 2_900_000);
    }

    #[test]
    fn streak_and_schedule_batch_work() {
        let db = AppDatabase::open_in_memory(Some("dev-st"), Some("PC"), Some("windows")).unwrap();
        let h = db
            .create_habit("Olahraga", "Kesehatan", "daily", json!({}), "2026-12-06", 1)
            .unwrap();
        db.upsert_habit_log(&h.id, "2026-12-06", "done", "").unwrap();
        db.upsert_habit_log(&h.id, "2026-12-07", "done", "").unwrap();
        db.upsert_habit_log(&h.id, "2026-12-08", "done", "").unwrap();

        let logs = db.get_habit_logs().unwrap();
        let rep = streak::evaluate_habit(&h, &logs, "2026-12-08");
        assert_eq!(rep.current_streak, 3);
        assert_eq!(rep.best_streak, 3);
        assert_eq!(rep.today_status, "done");

        let (ins, skip) = db
            .import_schedule_batch(
                &[ScheduleItemInput {
                    title: "Algoritma".into(),
                    day_of_week: 2,
                    start_time: "08:00".into(),
                    end_time: "09:40".into(),
                    category: "Kuliah".into(),
                    location: "R.301".into(),
                    note: "".into(),
                    source: "manual".into(),
                    linked_alarm_id: None,
                }],
                true,
            )
            .unwrap();
        assert_eq!(ins, 1);
        assert_eq!(skip, 0);
    }

    #[test]
    fn crypto_ecdh_aes_gcm_hmac_and_backup_roundtrip() {
        let alice = crypto::generate_ephemeral_keypair();
        let bob = crypto::generate_ephemeral_keypair();
        let pin = "482910";

        let s_alice = crypto::derive_pairing_shared_secret(&alice.secret, &bob.public_bytes, pin).unwrap();
        let s_bob = crypto::derive_pairing_shared_secret(&bob.secret, &alice.public_bytes, pin).unwrap();
        assert_eq!(s_alice, s_bob);

        let proof = crypto::compute_pair_proof(&s_alice, "dev-1", pin);
        assert!(crypto::verify_pair_proof(&s_bob, "dev-1", pin, &proof));

        let env = crypto::encrypt_and_sign(&s_alice, "POST", "/api/v1/sync", "{\"ok\":true}", 1_765_000_000).unwrap();
        let clear = crypto::verify_and_decrypt(&s_bob, "POST", "/api/v1/sync", &env).unwrap();
        assert_eq!(clear, "{\"ok\":true}");

        let ws_tok = crypto::compute_ws_token(&s_alice, "dev-1", 1_765_000_000, "abc");
        assert!(crypto::verify_ws_token(&s_bob, "dev-1", 1_765_000_000, "abc", &ws_tok));

        let backup = crypto::encrypt_backup_json("rahasia123", "{\"tables\":{}}").unwrap();
        let restored = crypto::decrypt_backup_json("rahasia123", &backup).unwrap();
        assert_eq!(restored, "{\"tables\":{}}");
        assert!(crypto::decrypt_backup_json("salah123", &backup).is_err());

        // Ensure unused HashMap/Map helpers compile cleanly
        let _unused: HashMap<String, Vec<Map<String, Value>>> = HashMap::new();
    }

    #[test]
    fn secret_store_persists_and_ws_token_matches_dart_padding() {
        let dir = std::env::current_dir().unwrap().join("target").join("test_tmp");
        let _ = std::fs::create_dir_all(&dir);
        let fallback = dir.join("secrets_fallback_test.json");
        let _ = std::fs::remove_file(&fallback);

        let dev_id = "test-android-peer-1234";
        let secret = [0x5Au8; 32];
        crypto::save_peer_secret(&fallback, dev_id, &secret).unwrap();

        let loaded = crypto::read_peer_secret(&fallback, dev_id).expect("secret harus terbaca kembali");
        assert_eq!(loaded, secret);
        assert!(fallback.exists(), "fallback JSON harus tertulis di D:");

        crypto::delete_peer_secret(&fallback, dev_id);
        let _ = std::fs::remove_file(&fallback);

        let ws_tok = crypto::compute_ws_token(&secret, dev_id, 1_765_000_000, "nonce123");
        assert_eq!(ws_tok.len(), 44);
        assert!(ws_tok.ends_with('='));
        assert!(crypto::verify_ws_token(&secret, dev_id, 1_765_000_000, "nonce123", &ws_tok));
        assert!(crypto::verify_ws_token(
            &secret,
            dev_id,
            1_765_000_000,
            "nonce123",
            ws_tok.trim_end_matches('='),
        ));
    }

    #[test]
    fn media_privacy_name_parser_and_read_work() {
        assert_eq!(
            crate::media_privacy::format_consent_app_name(
                r"C:#Users#Mbud#AppData#Local#Discord#app-1.0.9267#Discord.exe"
            ),
            "Discord"
        );
        assert_eq!(
            crate::media_privacy::format_consent_app_name(
                r"C:#Program Files#Google#Chrome#Application#chrome.exe"
            ),
            "chrome"
        );
        assert_eq!(
            crate::media_privacy::format_consent_app_name("5319275A.WhatsAppDesktop_cv1g1gvanyjgm"),
            "WhatsAppDesktop"
        );
        assert_eq!(
            crate::media_privacy::format_consent_app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"),
            "WindowsCamera"
        );
        let status = crate::media_privacy::read_media_privacy_status();
        assert_eq!(status.mic_active, !status.mic_apps.is_empty());
        assert_eq!(status.camera_active, !status.camera_apps.is_empty());
    }

    #[test]
    fn cargo_pkg_version_is_valid_semver() {
        let ver = env!("CARGO_PKG_VERSION");
        assert!(!ver.is_empty(), "CARGO_PKG_VERSION tidak boleh kosong");
        let parts: Vec<&str> = ver.split('.').collect();
        assert_eq!(parts.len(), 3, "Versi harus berformat SemVer MAJOR.MINOR.PATCH: {ver}");
        for part in parts {
            assert!(
                part.parse::<u32>().is_ok(),
                "Komponen versi harus numerik: {part} (dalam {ver})"
            );
        }
    }
}
