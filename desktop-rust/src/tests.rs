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
        // When Windows Credential Manager succeeds, plaintext fallback JSON must NOT be created.
        #[cfg(windows)]
        assert!(
            !fallback.exists(),
            "plaintext fallback JSON tidak boleh dibuat saat keyring sukses"
        );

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

    #[test]
    fn notification_app_rules_default_off_crud_and_not_synced() {
        let db = AppDatabase::open_in_memory(Some("dev-notif"), Some("PC"), Some("windows")).unwrap();

        // Aplikasi baru wajib otomatis berstatus Notch = OFF (Opt-in)
        let (wa_init, wa_is_new) = db
            .ensure_notification_app_discovered(
                "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
                "WhatsApp",
                Some(true),
            )
            .unwrap();
        assert!(wa_is_new);
        assert!(!wa_init.show_in_notch, "Default aplikasi baru wajib show_in_notch = false");
        assert!(wa_init.auto_peek);
        assert!(wa_init.allow_windows_banner);
        assert!(!wa_init.clear_from_action_center);

        let (chrome_init, ch_is_new) = db
            .ensure_notification_app_discovered("Chrome", "Google Chrome", Some(true))
            .unwrap();
        assert!(ch_is_new);
        assert!(!chrome_init.show_in_notch);

        // Aktifkan WhatsApp (Notch ON, Banner Windows OFF) & pertahankan Chrome (Notch OFF, Banner ON)
        let mut wa_custom = wa_init.clone();
        wa_custom.show_in_notch = true;
        wa_custom.allow_windows_banner = false;
        wa_custom.clear_from_action_center = true;
        let saved_wa = db.upsert_notification_app_rule(&wa_custom).unwrap();
        assert!(saved_wa.show_in_notch);
        assert!(!saved_wa.allow_windows_banner);
        assert!(saved_wa.clear_from_action_center);

        // Pemindaian ulang tidak boleh menimpa preferensi show_in_notch pengguna
        let (wa_rediscovered, is_new_again) = db
            .ensure_notification_app_discovered(
                "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
                "WhatsApp",
                None,
            )
            .unwrap();
        assert!(!is_new_again);
        assert!(wa_rediscovered.show_in_notch);
        assert!(wa_rediscovered.clear_from_action_center);

        let all = db.get_notification_app_rules().unwrap();
        assert_eq!(all.len(), 2);

        // Pastikan notification_app_rules bersifat lokal Desktop dan TIDAK ikut payload sync Android
        let delta = db.get_local_delta(None).unwrap();
        assert!(!delta.contains_key("notification_app_rules"));
    }

    #[test]
    fn notification_aumid_parser_and_routing_matrix_with_fullscreen_guard() {
        use crate::models::NotificationAppRule;
        use crate::win_notifications::{
            evaluate_notification_routing, friendly_name_from_aumid, should_ignore_aumid,
        };

        assert_eq!(
            friendly_name_from_aumid("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"),
            "WhatsApp"
        );
        assert_eq!(friendly_name_from_aumid("Chrome"), "Google Chrome");
        assert_eq!(
            friendly_name_from_aumid("com.squirrel.Discord.Discord"),
            "Discord"
        );
        assert_eq!(
            friendly_name_from_aumid(r"C:\Program Files\MyCoolApp\MyCoolApp.exe"),
            "My Cool App"
        );
        assert!(should_ignore_aumid("Nerium.AWAKEN.Desktop_abc123!AwakenDesktop"));
        assert!(should_ignore_aumid("com.nerium.awaken.desktop"));
        assert!(!should_ignore_aumid("Chrome"));

        let mut rule = NotificationAppRule {
            app_id: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into(),
            display_name: "WhatsApp".into(),
            show_in_notch: false,
            auto_peek: true,
            allow_windows_banner: true,
            clear_from_action_center: false,
            updated_at: "2026-12-09T00:00:00Z".into(),
        };

        // 1. Notch OFF -> diabaikan penuh
        let off_res = evaluate_notification_routing(&rule, false, false);
        assert!(!off_res.add_to_notch_inbox);
        assert!(!off_res.trigger_auto_peek);
        assert!(!off_res.remove_from_action_center);

        // 2. Notch ON + Normal Desktop -> masuk tab Notifikasi + Auto-Peek aktif
        rule.show_in_notch = true;
        rule.allow_windows_banner = false;
        rule.clear_from_action_center = true;
        let normal_res = evaluate_notification_routing(&rule, false, false);
        assert!(normal_res.add_to_notch_inbox);
        assert!(normal_res.trigger_auto_peek);
        assert!(normal_res.remove_from_action_center);

        // 3. Notch ON + Game Fullscreen -> tetap masuk tab Notifikasi secara senyap (tanpa Auto-Peek)
        let fullscreen_res = evaluate_notification_routing(&rule, true, false);
        assert!(fullscreen_res.add_to_notch_inbox);
        assert!(!fullscreen_res.trigger_auto_peek);

        // 4. Notch ON + Jam Hening -> tetap masuk tab Notifikasi secara senyap (tanpa Auto-Peek)
        let quiet_res = evaluate_notification_routing(&rule, false, true);
        assert!(quiet_res.add_to_notch_inbox);
        assert!(!quiet_res.trigger_auto_peek);
    }

    #[test]
    fn ai_accounts_vault_crud_snapshots_and_not_synced() {
        use crate::db::SYNC_TABLES;
        use crate::models::{AiProviderAccountInput, AiUsageSnapshot};

        assert!(!SYNC_TABLES.contains(&"ai_provider_accounts"));
        assert!(!SYNC_TABLES.contains(&"ai_usage_snapshots"));

        let db = AppDatabase::open_in_memory(Some("dev-ai"), Some("PC AI"), Some("windows")).unwrap();
        let unique_id = format!("test-ai-{}", uuid::Uuid::new_v4());
        let saved = db
            .upsert_ai_account(&AiProviderAccountInput {
                id: Some(unique_id.clone()),
                provider: "openrouter".into(),
                label: "OpenRouter Test".into(),
                api_key: Some("sk-or-v1-secret9876543210".into()),
                base_url: None,
                org_or_project_id: None,
                monthly_budget_usd: Some(25.0),
                token_quota_limit: None,
                alert_threshold_pct: Some(20.0),
                refresh_interval_sec: Some(300),
                enabled: Some(true),
            })
            .unwrap();

        assert_eq!(saved.api_key_masked, "sk-o••••3210");
        let secret = crypto::read_named_secret(
            &db.secrets_fallback_path(),
            &format!("ai_key:{}", saved.id),
        );
        assert_eq!(secret.as_deref(), Some("sk-or-v1-secret9876543210"));

        // Update without replacing API key preserves secret and masked display
        let edited = db
            .upsert_ai_account(&AiProviderAccountInput {
                id: Some(saved.id.clone()),
                provider: "openrouter".into(),
                label: "OpenRouter Renamed".into(),
                api_key: None,
                base_url: None,
                org_or_project_id: None,
                monthly_budget_usd: Some(30.0),
                token_quota_limit: None,
                alert_threshold_pct: Some(15.0),
                refresh_interval_sec: Some(600),
                enabled: Some(true),
            })
            .unwrap();
        assert_eq!(edited.label, "OpenRouter Renamed");
        assert_eq!(edited.api_key_masked, "sk-o••••3210");

        let snap = AiUsageSnapshot {
            id: "snap-1".into(),
            account_id: saved.id.clone(),
            fetched_at: "2026-12-09T10:00:00Z".into(),
            status: "ok".into(),
            metric_kind: "balance_usd".into(),
            balance_usd: Some(18.5),
            spent_usd: Some(6.5),
            limit_usd: Some(25.0),
            tokens_used: None,
            tokens_remaining: None,
            tokens_limit: None,
            requests_remaining: None,
            requests_limit: None,
            remaining_pct: Some(74.0),
            reset_at: None,
            error_message: None,
        };
        db.insert_ai_usage_snapshot(&snap).unwrap();

        let list = db.get_ai_accounts().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].latest.as_ref().unwrap().balance_usd, Some(18.5));

        let delta = db.get_local_delta(None).unwrap();
        assert!(!delta.contains_key("ai_provider_accounts"));
        assert!(!delta.contains_key("ai_usage_snapshots"));

        db.delete_ai_account(&saved.id).unwrap();
        assert!(db.get_ai_accounts().unwrap().is_empty());
        assert!(crypto::read_named_secret(
            &db.secrets_fallback_path(),
            &format!("ai_key:{}", saved.id)
        )
        .is_none());
    }

    #[test]
    fn ai_provider_parsers_and_low_quota_alert_work() {
        use crate::ai_tokens::{
            parse_anthropic_admin_usage, parse_deepseek_usage, parse_openai_admin_usage,
            parse_openrouter_usage, parse_rate_limit_provider_usage,
            should_trigger_low_quota_alert,
        };
        use crate::models::AiProviderAccount;
        use reqwest::header::{HeaderMap, HeaderValue};

        let or_credits = json!({ "data": { "total_credits": 20.0, "total_usage": 17.0 } });
        let or_snap = parse_openrouter_usage("acc-1", Some(&or_credits), None, None).unwrap();
        assert!((or_snap.balance_usd.unwrap() - 3.0).abs() < 1e-6);
        assert!((or_snap.remaining_pct.unwrap() - 15.0).abs() < 1e-6);

        let ds_json = json!({
            "is_available": true,
            "balance_infos": [{
                "currency": "USD",
                "total_balance": "12.50",
                "granted_balance": "5.00",
                "topped_up_balance": "10.00"
            }]
        });
        let ds_snap = parse_deepseek_usage("acc-2", &ds_json, Some(25.0)).unwrap();
        assert!((ds_snap.balance_usd.unwrap() - 12.5).abs() < 1e-6);
        assert!((ds_snap.remaining_pct.unwrap() - 50.0).abs() < 1e-6);

        let oai_costs = json!({
            "data": [{ "results": [{ "amount": { "value": 4.25, "currency": "usd" } }] }]
        });
        let oai_usage = json!({
            "data": [{ "results": [{ "input_tokens": 12000, "output_tokens": 3000 }] }]
        });
        let oai_snap =
            parse_openai_admin_usage("acc-3", &oai_costs, Some(&oai_usage), Some(20.0), None)
                .unwrap();
        assert!((oai_snap.spent_usd.unwrap() - 4.25).abs() < 1e-6);
        assert_eq!(oai_snap.tokens_used, Some(15000));
        assert!((oai_snap.remaining_pct.unwrap() - 78.75).abs() < 1e-6);

        let ant_costs = json!({
            "data": [{ "results": [{ "amount": "600", "currency": "USD" }] }]
        });
        let ant_usage = json!({
            "data": [{ "results": [{ "uncached_input_tokens": 5000, "output_tokens": 1500 }] }]
        });
        let ant_snap =
            parse_anthropic_admin_usage("acc-4", &ant_costs, Some(&ant_usage), Some(30.0), None)
                .unwrap();
        assert!((ant_snap.spent_usd.unwrap() - 6.0).abs() < 1e-6);
        assert_eq!(ant_snap.tokens_used, Some(6500));
        assert!((ant_snap.remaining_pct.unwrap() - 80.0).abs() < 1e-6);

        let ant_frac = json!({
            "data": [{ "results": [{ "amount": "125.50", "currency": "USD" }] }]
        });
        let ant_frac_snap =
            parse_anthropic_admin_usage("acc-4b", &ant_frac, None, Some(10.0), None).unwrap();
        assert!((ant_frac_snap.spent_usd.unwrap() - 1.255).abs() < 1e-6);

        let mut hdrs = HeaderMap::new();
        hdrs.insert("x-ratelimit-remaining-tokens", HeaderValue::from_static("15000"));
        hdrs.insert("x-ratelimit-limit-tokens", HeaderValue::from_static("100000"));
        hdrs.insert("x-ratelimit-remaining-requests", HeaderValue::from_static("28"));
        hdrs.insert("x-ratelimit-limit-requests", HeaderValue::from_static("30"));
        hdrs.insert("x-ratelimit-reset-tokens", HeaderValue::from_static("12s"));
        let rl_snap = parse_rate_limit_provider_usage("acc-5", &hdrs, None, true);
        assert_eq!(rl_snap.tokens_remaining, Some(15000));
        assert_eq!(rl_snap.tokens_used, Some(85000));
        assert!((rl_snap.remaining_pct.unwrap() - 15.0).abs() < 1e-6);

        let mut acc = AiProviderAccount {
            id: "acc-1".into(),
            provider: "openrouter".into(),
            label: "OpenRouter".into(),
            base_url: None,
            org_or_project_id: None,
            monthly_budget_usd: None,
            token_quota_limit: None,
            alert_threshold_pct: 20.0,
            refresh_interval_sec: 300,
            enabled: true,
            api_key_masked: "sk-o••••1234".into(),
            last_alerted_date: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert!(should_trigger_low_quota_alert(&acc, &or_snap, "2026-12-09"));
        acc.last_alerted_date = Some("2026-12-09".into());
        assert!(!should_trigger_low_quota_alert(&acc, &or_snap, "2026-12-09"));
    }

    #[test]
    fn event_bus_delivers_events_to_multiple_subscribers() {
        use crate::events::{AppEvent, EventBus, ShortcutAction};
        let bus = EventBus::new();
        let rx_island = bus.subscribe_island();
        let rx_console = bus.subscribe_console();

        bus.emit(AppEvent::DataChanged);
        bus.emit(AppEvent::Shortcut(ShortcutAction::ToggleExpand));

        assert!(matches!(rx_island.try_recv(), Ok(AppEvent::DataChanged)));
        assert!(matches!(
            rx_island.try_recv(),
            Ok(AppEvent::Shortcut(ShortcutAction::ToggleExpand))
        ));
        assert!(matches!(rx_console.try_recv(), Ok(AppEvent::DataChanged)));
        assert!(matches!(
            rx_console.try_recv(),
            Ok(AppEvent::Shortcut(ShortcutAction::ToggleExpand))
        ));

        bus.unsubscribe_console();
        bus.emit(AppEvent::AiTokensUpdated);
        assert!(matches!(rx_island.try_recv(), Ok(AppEvent::AiTokensUpdated)));
        assert!(rx_console.try_recv().is_err());
    }

    #[test]
    fn shell_overlay_classes_never_trigger_fullscreen_hide() {
        use crate::win_sys::is_windows_shell_overlay_class;
        for cls in [
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "TaskSwitcherWnd",
            "ForegroundStaging",
            "Windows.UI.Core.CoreWindow",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Progman",
            "WorkerW",
        ] {
            assert!(is_windows_shell_overlay_class(cls), "expected shell overlay: {cls}");
        }
        for app_cls in ["Chrome_WidgetWin_1", "UnrealWindow", "UnityWndClass", "SDL_app"] {
            assert!(
                !is_windows_shell_overlay_class(app_cls),
                "real app must not be treated as shell overlay: {app_cls}"
            );
        }
    }

    #[test]
    fn island_renderer_all_states_and_ultra_mini_never_panic() {
        use crate::app_core::IslandSettings;
        use crate::island_ui::{CanvasMode, IslandRenderer, IslandTab, IslandViewModel};
        use crate::island_win::mock_snapshot;
        use crate::models::NotchToastPayload;

        let snap = mock_snapshot();
        let mut renderer = IslandRenderer::new();
        let mut hits = Vec::new();
        let dpi = 1.25f32;

        for notch_mode in [true, false] {
            let mut vm = IslandViewModel::new(IslandSettings {
                theme_mode: "dark".into(),
                notch_mode,
                monitor_mode: "primary".into(),
                fullscreen_auto_hide: true,
                auto_start: false,
                ..Default::default()
            });
            vm.snapshot = Some(snap.clone());
            vm.privacy = snap.media_privacy.clone();

            // Compact, Ultra-Mini, Narrow transition sizes
            for (w, h) in [(48.0f32, 9.0f32), (78.0, 9.0), (140.0, 28.0), (284.0, 36.0)] {
                vm.cur_w = w;
                vm.cur_h = h;
                vm.cur_r = h * 0.5;
                let (lw, lh) = IslandViewModel::canvas_logical_size(CanvasMode::Compact);
                let fb_w = (lw * dpi).round() as u32;
                let fb_h = (lh * dpi).round() as u32;
                let mut buf = vec![0u8; (fb_w * fb_h * 4) as usize];
                renderer.render_to_bgra(&vm, dpi, CanvasMode::Compact, &mut buf, fb_w, fb_h, &mut hits);
            }

            // Peek, Toast, Alarm
            vm.hovered = true;
            vm.cur_w = 360.0; vm.cur_h = 76.0; vm.cur_r = 22.0;
            let (lw, lh) = IslandViewModel::canvas_logical_size(CanvasMode::Toast);
            let fb_w = (lw * dpi).round() as u32;
            let fb_h = (lh * dpi).round() as u32;
            let mut buf = vec![0u8; (fb_w * fb_h * 4) as usize];
            renderer.render_to_bgra(&vm, dpi, CanvasMode::Toast, &mut buf, fb_w, fb_h, &mut hits);

            vm.hovered = false;
            vm.push_toast(NotchToastPayload {
                id: "t1".into(),
                app_id: "WhatsApp".into(),
                app_name: "WhatsApp".into(),
                title: "Halo".into(),
                body: "Pesan uji toast native".into(),
                timestamp: String::new(),
            });
            vm.cur_w = 396.0; vm.cur_h = 118.0; vm.cur_r = 24.0;
            renderer.render_to_bgra(&vm, dpi, CanvasMode::Toast, &mut buf, fb_w, fb_h, &mut hits);

            vm.toast_queue.clear();
            vm.active_alarm = snap.alarms.first().cloned();
            vm.cur_w = 414.0; vm.cur_h = 128.0; vm.cur_r = 26.0;
            renderer.render_to_bgra(&vm, dpi, CanvasMode::Toast, &mut buf, fb_w, fb_h, &mut hits);

            // All 4 Expanded tabs
            vm.active_alarm = None;
            vm.expanded = true;
            vm.cur_w = 544.0; vm.cur_h = 346.0; vm.cur_r = 26.0;
            let (flw, flh) = IslandViewModel::canvas_logical_size(CanvasMode::Full);
            let ffw = (flw * dpi).round() as u32;
            let ffh = (flh * dpi).round() as u32;
            let mut fbuf = vec![0u8; (ffw * ffh * 4) as usize];
            for tab in IslandTab::ALL {
                vm.active_tab = tab;
                renderer.render_to_bgra(&vm, dpi, CanvasMode::Full, &mut fbuf, ffw, ffh, &mut hits);
                assert!(!hits.is_empty(), "expanded tab {tab:?} must expose hit targets");
            }
        }
    }

    #[test]
    fn console_renderer_all_pages_and_charts_never_panic() {
        use crate::app_core::IslandSettings;
        use crate::console_ui::{ConsoleRenderer, ConsoleVm, DEFAULT_CONSOLE_H, DEFAULT_CONSOLE_W};
        use crate::events::ConsoleTab;
        use crate::island_win::mock_snapshot;
        use crate::models::{AiUsageSnapshot, FinanceChartBucket, FinanceTimelineSeries, PairingSessionInfo};

        let snap = mock_snapshot();
        let mut renderer = ConsoleRenderer::new();
        let mut hits = Vec::new();
        let lw = DEFAULT_CONSOLE_W;
        let lh = DEFAULT_CONSOLE_H;
        let dpi = 1.0f32;
        let fb_w = lw as u32;
        let fb_h = lh as u32;
        let mut buf = vec![0u8; (fb_w * fb_h * 4) as usize];

        let tabs = [
            ConsoleTab::Dashboard,
            ConsoleTab::Finance,
            ConsoleTab::Habits,
            ConsoleTab::Alarms,
            ConsoleTab::Notifications,
            ConsoleTab::AiTokens,
            ConsoleTab::Sync,
            ConsoleTab::Settings,
        ];

        for mode in ["dark", "light"] {
            let mut vm = ConsoleVm::new(IslandSettings {
                theme_mode: mode.into(),
                notch_mode: true,
                monitor_mode: "primary".into(),
                fullscreen_auto_hide: true,
                auto_start: false,
                ..Default::default()
            });
            vm.snapshot = Some(snap.clone());
            vm.finance_series = Some(FinanceTimelineSeries {
                timeline: "monthly".into(),
                period_title: "Tahun 2026".into(),
                range_start_ymd: "2026-01-01".into(),
                range_end_ymd: "2026-12-31".into(),
                buckets: (1..=6)
                    .map(|m| FinanceChartBucket {
                        key: format!("{m}"),
                        label: format!("B{m}"),
                        sub_label: None,
                        full_label: format!("Bulan {m}"),
                        start_date_ymd: String::new(),
                        end_date_ymd: String::new(),
                        income: 2_000_000,
                        expense: 1_100_000,
                        net: 900_000,
                        transaction_count: 4,
                    })
                    .collect(),
                total_income: 12_000_000,
                total_expense: 6_600_000,
                total_net: 5_400_000,
                expense_by_category: snap.cash_flow.expense_by_category.clone(),
                active_bucket_index: Some(5),
            });
            vm.ai_history = vec![
                AiUsageSnapshot {
                    id: "1".into(),
                    account_id: "ai-1".into(),
                    fetched_at: String::new(),
                    status: "ok".into(),
                    metric_kind: "balance_usd".into(),
                    balance_usd: Some(20.0),
                    spent_usd: None,
                    limit_usd: Some(25.0),
                    tokens_used: None,
                    tokens_remaining: None,
                    tokens_limit: None,
                    requests_remaining: None,
                    requests_limit: None,
                    remaining_pct: Some(80.0),
                    reset_at: None,
                    error_message: None,
                },
                AiUsageSnapshot {
                    id: "2".into(),
                    account_id: "ai-1".into(),
                    fetched_at: String::new(),
                    status: "ok".into(),
                    metric_kind: "balance_usd".into(),
                    balance_usd: Some(15.0),
                    spent_usd: None,
                    limit_usd: Some(25.0),
                    tokens_used: None,
                    tokens_remaining: None,
                    tokens_limit: None,
                    requests_remaining: None,
                    requests_limit: None,
                    remaining_pct: Some(60.0),
                    reset_at: None,
                    error_message: None,
                },
            ];
            vm.pairing = Some(PairingSessionInfo {
                pin: "123456".into(),
                expires_at: String::new(),
                remaining_seconds: 40,
                attempts_used: 0,
                max_attempts: 3,
                is_locked: false,
                host_device_id: "pc".into(),
                host_device_name: "PC".into(),
                host_platform: "windows".into(),
                port: 54321,
                host_ips: vec!["192.168.1.2".into()],
                qr_payload: r#"{"v":1,"ip":"192.168.1.2","port":54321,"pin":"123456"}"#.into(),
            });

            for tab in tabs {
                vm.tab = tab;
                renderer.render_to_bgra(&vm, lw, lh, dpi, &mut buf, fb_w, fb_h, &mut hits);
                assert!(!hits.is_empty(), "console tab {tab:?} ({mode}) must render hits");
            }
        }
    }

    #[test]
    fn media_clock_anti_timewarp_pause_resume_and_stale_track_change() {
        use crate::win_media::{MediaClock, MediaSnapshot};
        use std::time::{Duration, Instant};

        let snap_at = |raw_pos: f64, upd_ticks: i64, now_ticks: i64, playing: bool, sampled_at: Instant| {
            MediaSnapshot {
                available: true,
                title: "Nights".into(),
                artist: "Frank Ocean".into(),
                album: "Blonde".into(),
                app: "Spotify.exe".into(),
                duration: 307.0,
                playing,
                playback_rate: 1.0,
                raw_position: raw_pos,
                last_updated_ticks: upd_ticks,
                sampled_utc_ticks: now_ticks,
                has_timeline: true,
                sampled_at,
                ..Default::default()
            }
        };

        let t0 = Instant::now();
        let base_ticks: i64 = 134_400_000_000_000_000;
        let mut clock = MediaClock::default();

        // Start playing at 60.0s
        let s1 = snap_at(60.0, base_ticks, base_ticks, true, t0);
        assert!(clock.apply(&s1, true, t0));
        assert!((clock.position(t0, 307.0) - 60.0).abs() < 0.01);

        // Pause at +2s -> 62.0s
        let t_pause = t0 + Duration::from_secs(2);
        let pause_ticks = base_ticks + 20_000_000;
        let s_pause = snap_at(62.0, pause_ticks, pause_ticks, false, t_pause);
        assert!(clock.apply(&s_pause, false, t_pause));
        assert!((clock.position(t_pause + Duration::from_secs(15), 307.0) - 62.0).abs() < 0.01);

        // Resume 15s later with stale pause_ticks -> must NOT warp to 77.0s
        let t_resume = t_pause + Duration::from_secs(15);
        let resume_ticks = pause_ticks + 150_000_000;
        let s_resume_stale = snap_at(62.02, pause_ticks, resume_ticks, true, t_resume);
        clock.apply(&s_resume_stale, false, t_resume);
        let pos_after_resume = clock.position(t_resume, 307.0);
        assert!(
            (pos_after_resume - 62.02).abs() < 0.1,
            "pause/resume timewarp detected: {pos_after_resume:.2}s"
        );

        // Track change carrying previous song's IDENTICAL stale (raw_pos, last_updated_ticks) -> must reset to 0.0s
        let t_next = t_resume + Duration::from_secs(2);
        let mut s_next_stale = snap_at(62.02, pause_ticks, resume_ticks + 20_000_000, true, t_next);
        s_next_stale.title = "Self Control".into();
        s_next_stale.duration = 249.0;
        assert!(clock.apply(&s_next_stale, true, t_next));
        assert!(clock.position(t_next, 249.0) < 0.1);
    }

    #[test]
    fn parse_lrc_enhanced_tags_and_multi_timestamps() {
        use crate::lyrics::{active_lyric_index, parse_lrc};

        let lines = parse_lrc(
            "[01:02.50]Second\n[00:10.00][00:20.00]<00:10.00>Repeat <00:10.50>word\n",
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "Repeat word");
        assert!((lines[0].seconds - 10.0).abs() < 0.01);
        assert!((lines[1].seconds - 20.0).abs() < 0.01);
        assert_eq!(lines[2].text, "Second");
        assert_eq!(active_lyric_index(&lines, 9.0), None);
        assert_eq!(active_lyric_index(&lines, 10.0), Some(0));
        assert_eq!(active_lyric_index(&lines, 21.0), Some(1));
        assert_eq!(active_lyric_index(&lines, 63.0), Some(2));
    }

    #[test]
    fn lyric_sync_store_persistence_and_default_cleanup() {
        use crate::lyrics::LyricSyncStore;

        let dir = std::env::temp_dir().join(format!(
            "awaken_lyric_sync_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let mut store = LyricSyncStore::default();
        store.set("Nights", "Frank Ocean", -1.4, 2);
        store.save(&dir).expect("save lyric-sync.json");

        let reloaded = LyricSyncStore::load(&dir);
        let pref = reloaded
            .get("nights ", " FRANK OCEAN")
            .expect("case-insensitive lookup");
        assert!((pref.offset - (-1.4)).abs() < 0.01);
        assert_eq!(pref.candidate_idx, 2);

        let mut s2 = reloaded;
        s2.set("Nights", "Frank Ocean", 0.0, 0);
        assert!(s2.get("Nights", "Frank Ocean").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_track_query_and_lrclib_scoring_rejects_variants_and_overflow() {
        use crate::lyrics::{clean_track_query, score_lrclib_candidate};

        assert_eq!(
            clean_track_query("Frank Ocean - Nights (Official Music Video) | 4K"),
            "Frank Ocean - Nights"
        );
        assert_eq!(clean_track_query("Artist - Topic"), "Artist");

        let good_lrc = "[00:10.00]Line one\n[00:30.00]Line two\n[01:50.00]Line three\n";
        let overflow_lrc = "[00:10.00]One\n[01:00.00]Two\n[05:30.00]Past end\n";
        let studio = score_lrclib_candidate(
            "Nights Frank Ocean",
            "Nights",
            "Frank Ocean",
            "Blonde",
            180.0,
            "Nights",
            "Frank Ocean",
            "Blonde",
            180.0,
            good_lrc,
            0,
        )
        .expect("studio candidate must score");
        let sped_up = score_lrclib_candidate(
            "Nights Frank Ocean",
            "Nights",
            "Frank Ocean",
            "Blonde",
            180.0,
            "Nights (Sped Up)",
            "Frank Ocean",
            "",
            180.0,
            good_lrc,
            1,
        )
        .expect("sped up still valid but penalized");
        assert!(studio < sped_up, "studio ({studio}) must beat sped up ({sped_up})");
        assert!(
            score_lrclib_candidate(
                "Nights Frank Ocean",
                "Nights",
                "Frank Ocean",
                "",
                180.0,
                "Nights",
                "Frank Ocean",
                "",
                180.0,
                overflow_lrc,
                0
            )
            .is_none(),
            "overflowing lyric timestamps must be rejected"
        );
    }

    #[test]
    fn is_active_download_file_ignores_stale_and_accepts_growing() {
        use crate::win_sys::is_active_download_file;

        assert!(!is_active_download_file("old.exe.crdownload", 4096, Some(4096), Some(7200)));
        assert!(!is_active_download_file("stale.zip.part", 1024, None, Some(120)));
        assert!(!is_active_download_file("done.pdf", 9999, None, Some(1)));
        assert!(is_active_download_file("fresh.zip.crdownload", 500_000, None, Some(5)));
        assert!(is_active_download_file("growing.mp4.part", 2_000_000, Some(1_500_000), Some(90)));
    }

    #[test]
    fn phase2_island_renderer_handles_hud_lyrics_music_and_controls() {
        use crate::app_core::IslandSettings;
        use crate::events::HudKind;
        use crate::island_ui::{CanvasMode, ControlSubTab, IslandRenderer, IslandTab, IslandViewModel};
        use crate::island_win::mock_snapshot;
        use crate::lyrics::parse_lrc;
        use crate::win_audio::AudioOutputDevice;
        use crate::win_media::{DecodedCover, MediaSnapshot};
        use crate::win_sys::SystemStats;

        let mut renderer = IslandRenderer::new();
        let mut hits = Vec::new();
        let mut vm = IslandViewModel::new(IslandSettings::default());
        vm.snapshot = Some(mock_snapshot());
        vm.album_cover = Some(DecodedCover {
            sig: 1,
            width: 64,
            height: 64,
            premul_rgba: vec![128u8; 64 * 64 * 4],
        });
        vm.media = MediaSnapshot {
            available: true,
            title: "Nights".into(),
            artist: "Frank Ocean".into(),
            app: "Spotify.exe".into(),
            duration: 240.0,
            playing: true,
            has_timeline: true,
            ..Default::default()
        };
        vm.media_pos = 15.0;
        vm.lyric_lines = parse_lrc("[00:10.00]Hello\n[00:14.00]World\n[00:20.00]Again\n");
        vm.lyric_translations = vec!["Halo".into(), "Dunia".into(), "Lagi".into()];
        vm.settings.lyrics_translate = true;
        vm.recompute_active_lyric();

        // Lyrics strip
        let (lw, lh) = IslandViewModel::canvas_logical_size(CanvasMode::LyricsStrip);
        let mut buf = vec![0u8; (lw as usize) * (lh as usize) * 4];
        let (tw, th, tr) = vm.target_geometry();
        vm.cur_w = tw; vm.cur_h = th; vm.cur_r = tr;
        renderer.render_to_bgra(&vm, 1.0, CanvasMode::LyricsStrip, &mut buf, lw as u32, lh as u32, &mut hits);
        assert!(!hits.is_empty());

        // HUD variants
        for hud in [
            HudKind::Volume { pct: 50, muted: false },
            HudKind::Brightness { pct: 80 },
            HudKind::Charger { plugged: true, battery_pct: Some(75) },
            HudKind::AudioDevice { name: "AirPods Pro".into(), is_bluetooth: true, battery_pct: Some(90) },
        ] {
            vm.push_hud(hud);
            let (tw, th, tr) = vm.target_geometry();
            vm.cur_w = tw; vm.cur_h = th; vm.cur_r = tr;
            renderer.render_to_bgra(&vm, 1.0, CanvasMode::LyricsStrip, &mut buf, lw as u32, lh as u32, &mut hits);
        }

        // Expanded Music & Controls sub-tabs
        vm.active_hud = None;
        vm.expanded = true;
        vm.sys_stats = SystemStats { cpu_pct: 32, ram_pct: 55, ram_used_gb: 8.8, ram_total_gb: 16.0 };
        vm.audio_devices = vec![AudioOutputDevice {
            id: "1".into(),
            name: "Speakers".into(),
            is_default: true,
            is_bluetooth: false,
            battery_pct: None,
        }];
        let (tw, th, tr) = vm.target_geometry();
        vm.cur_w = tw; vm.cur_h = th; vm.cur_r = tr;
        let (flw, flh) = IslandViewModel::canvas_logical_size(CanvasMode::Full);
        let mut fbuf = vec![0u8; (flw as usize) * (flh as usize) * 4];

        vm.active_tab = IslandTab::Music;
        renderer.render_to_bgra(&vm, 1.0, CanvasMode::Full, &mut fbuf, flw as u32, flh as u32, &mut hits);
        assert!(!hits.is_empty());

        vm.active_tab = IslandTab::Controls;
        for st in [ControlSubTab::System, ControlSubTab::Audio, ControlSubTab::Downloads] {
            vm.control_subtab = st;
            renderer.render_to_bgra(&vm, 1.0, CanvasMode::Full, &mut fbuf, flw as u32, flh as u32, &mut hits);
            assert!(!hits.is_empty());
        }
    }

    #[test]
    fn generate_brand_icon_assets_writes_valid_png_and_ico() {
        let dir = std::env::temp_dir().join(format!(
            "awaken_icon_gen_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        crate::gfx::generate_brand_icon_assets(&dir).expect("generate icons");
        let png = std::fs::read(dir.join("icon.png")).expect("read icon.png");
        let ico = std::fs::read(dir.join("icon.ico")).expect("read icon.ico");
        assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]), "valid PNG signature");
        assert_eq!(&ico[0..4], &[0, 0, 1, 0], "valid ICO header");
        let count = u16::from_le_bytes([ico[4], ico[5]]);
        assert_eq!(count, 7, "7 multi-resolution frames (16..256)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn screen_time_format_duration_and_friendly_process_names() {
        use crate::screen_time::{format_duration_id, friendly_process_name};

        assert_eq!(format_duration_id(0), "0m");
        assert_eq!(format_duration_id(2280), "38m");
        assert_eq!(format_duration_id(7200), "2j");
        assert_eq!(format_duration_id(16920), "4j 42m");
        assert_eq!(friendly_process_name(r"C:\Program Files\Microsoft VS Code\Code.exe"), "VS Code");
        assert_eq!(friendly_process_name("chrome.exe"), "Chrome");
        assert_eq!(friendly_process_name("WindowsTerminal.exe"), "Terminal");
        assert_eq!(friendly_process_name("customapp.exe"), "Customapp");
    }

    #[test]
    fn screen_time_daily_upsert_and_14d_summary_math() {
        use crate::db::AppDatabase;
        use std::collections::HashMap;

        let db = AppDatabase::open_in_memory(Some("pc-test"), Some("PC"), Some("windows"))
            .expect("open in-memory db");

        let mut d1_apps = HashMap::new();
        d1_apps.insert("VS Code".into(), 3600i64);
        d1_apps.insert("Chrome".into(), 1800i64);
        db.add_screen_time("2026-12-20", 5400, &d1_apps).unwrap();

        let mut d2_apps = HashMap::new();
        d2_apps.insert("VS Code".into(), 4800i64);
        d2_apps.insert("Spotify".into(), 1200i64);
        db.add_screen_time("2026-12-27", 6000, &d2_apps).unwrap();

        let mut d2_more = HashMap::new();
        d2_more.insert("VS Code".into(), 600i64);
        db.add_screen_time("2026-12-27", 600, &d2_more).unwrap();

        let sum = db.get_screen_time_summary("2026-12-27", 14).unwrap();
        assert_eq!(sum.points.len(), 14);
        assert_eq!(sum.total_14d_seconds, 12000);
        assert_eq!(sum.today_seconds, 6600);
        assert_eq!(sum.top_apps_today[0].app_name, "VS Code");
        assert_eq!(sum.top_apps_today[0].active_seconds, 5400);
        assert!(sum.delta_pct > 20.0, "expected positive 7d delta, got {}", sum.delta_pct);
    }

    #[test]
    fn spring_physics_converges_and_is_framerate_invariant() {
        use crate::anim::{Spring, ISLAND_COLLAPSE, ISLAND_EXPAND};

        let run = |hz: usize, total_sec: f32, spec| -> (f32, f32, f32) {
            let dt = 1.0 / hz as f32;
            let mut s = Spring::new(284.0);
            let mut max_val = s.value;
            let mut at_150 = 0.0;
            let steps = (total_sec * hz as f32).round() as usize;
            let step_150 = (0.15 * hz as f32).round() as usize;
            for i in 1..=steps {
                s.step_spec(560.0, spec, dt);
                assert!(s.value.is_finite() && s.velocity.is_finite());
                if s.value > max_val {
                    max_val = s.value;
                }
                if i == step_150 {
                    at_150 = s.value;
                }
            }
            (at_150, max_val, s.value)
        };

        let (e60, max60, end60) = run(60, 0.8, ISLAND_EXPAND);
        let (e120, max120, end120) = run(120, 0.8, ISLAND_EXPAND);
        let (e240, max240, end240) = run(240, 0.8, ISLAND_EXPAND);

        assert!((e60 - e120).abs() < 1.0, "60Hz vs 120Hz drift: {e60} vs {e120}");
        assert!((e120 - e240).abs() < 1.0, "120Hz vs 240Hz drift: {e120} vs {e240}");
        assert!((end60 - 560.0).abs() < 0.1 && (end120 - 560.0).abs() < 0.1 && (end240 - 560.0).abs() < 0.1);
        assert!(max60 <= 560.0 * 1.05 && max120 <= 560.0 * 1.05 && max240 <= 560.0 * 1.05);

        // Collapse must be critically damped with zero meaningful overshoot below target.
        let mut c = Spring::new(560.0);
        let mut min_val = c.value;
        for _ in 0..90 {
            c.step_spec(284.0, ISLAND_COLLAPSE, 1.0 / 60.0);
            if c.value < min_val {
                min_val = c.value;
            }
        }
        assert!(min_val >= 284.0 - 0.15, "collapse overshot too far: {min_val}");
        assert!((c.value - 284.0).abs() < 0.1);
    }

    #[test]
    fn island_and_console_animations_settle_to_zero_idle_cpu() {
        use crate::app_core::IslandSettings;
        use crate::console_ui::{ConsoleVm, FormKind};
        use crate::events::ConsoleTab;
        use crate::island_ui::{CanvasMode, IslandViewModel};
        use crate::screen_time::{ScreenTimePoint, ScreenTimeSummary};

        let mut ivm = IslandViewModel::new(IslandSettings::default());
        assert!(!ivm.is_animating());
        ivm.expanded = true;
        assert!(ivm.is_animating());
        for _ in 0..90 {
            ivm.step_animation(1.0 / 60.0);
        }
        assert!(!ivm.is_animating(), "island expand must settle cleanly");
        assert_eq!(ivm.cur_w, 560.0);
        assert_eq!(ivm.cur_h, 366.0);
        assert_eq!(ivm.tab_fade, 1.0);

        ivm.expanded = false;
        assert!(ivm.is_animating());
        for _ in 0..90 {
            ivm.step_animation(1.0 / 60.0);
        }
        assert!(!ivm.is_animating(), "island collapse must settle cleanly");
        assert_eq!(ivm.cur_w, 284.0);
        assert_eq!(ivm.cur_h, 36.0);
        assert_eq!(ivm.canvas_mode(), CanvasMode::Compact);

        let mut cvm = ConsoleVm::new(IslandSettings::default());
        cvm.screen_time = Some(ScreenTimeSummary {
            points: (0..14)
                .map(|i| ScreenTimePoint {
                    date_ymd: format!("2026-12-{:02}", 15 + i),
                    short_label: format!("{} Des", 15 + i),
                    full_label: format!("{} Des 2026", 15 + i),
                    active_seconds: 3600 * ((i % 5) + 1) as i64,
                    top_app: "VS Code".into(),
                })
                .collect(),
            ..Default::default()
        });
        cvm.snap_animations();
        assert!(!cvm.is_animating());

        cvm.tab = ConsoleTab::Settings;
        cvm.scroll_target_y = 240.0;
        cvm.settings.hud_osd = !cvm.settings.hud_osd;
        cvm.screen_time_selected_idx = Some(4);
        cvm.form = FormKind::AddHabit;
        assert!(cvm.is_animating());
        for _ in 0..90 {
            cvm.step_animation(1.0 / 60.0);
        }
        assert!(!cvm.is_animating(), "console animations must settle cleanly");
        assert_eq!(cvm.scroll_y, 240.0);
        let expected_toggle = if cvm.settings.hud_osd { 1.0 } else { 0.0 };
        assert_eq!(cvm.toggle_springs[0].value, expected_toggle);
        assert_eq!(cvm.form_anim.value, 1.0);
    }

    #[test]
    fn discord_jockie_parser_handles_all_formats_and_timestamps() {
        use crate::discord_jockie::{
            parse_discord_ui_lines, parse_jockie_text, DiscordJockieEvent,
        };

        // Standard "Started playing **Title** by **Artist**"
        assert_eq!(
            parse_jockie_text("Jockie Music", "Started playing **Nights** by **Frank Ocean**"),
            Some(DiscordJockieEvent::Started {
                title: "Nights".into(),
                artist: "Frank Ocean".into(),
                position: None,
                duration: None,
                dedup_key: "nights::frank ocean".into(),
                cover_bytes: None,
            })
        );

        // Last " by " split, markdown link, shortcode emoji, duration, requester suffix
        assert_eq!(
            parse_jockie_text(
                "Jockie Music (1)",
                ":spotify: Started playing [Stand by Me](https://open.spotify.com/track/1) by Ben E. King (02:58) · requested by @budi"
            ),
            Some(DiscordJockieEvent::Started {
                title: "Stand by Me".into(),
                artist: "Ben E. King".into(),
                position: None,
                duration: Some(178.0),
                dedup_key: "stand by me::ben e. king".into(),
                cover_bytes: None,
            })
        );

        // Artist - Title fallback
        assert_eq!(
            parse_jockie_text("Jockie Music", "Started playing Frank Ocean - Nights"),
            Some(DiscordJockieEvent::Started {
                title: "Nights".into(),
                artist: "Frank Ocean".into(),
                position: None,
                duration: None,
                dedup_key: "nights::frank ocean".into(),
                cover_bytes: None,
            })
        );

        // m!np embed with live mm:ss / mm:ss timestamp sync
        assert_eq!(
            parse_jockie_text(
                "Jockie Music",
                "Now playing: Nights by Frank Ocean\n01:24 / 05:07"
            ),
            Some(DiscordJockieEvent::Started {
                title: "Nights".into(),
                artist: "Frank Ocean".into(),
                position: Some(84.0),
                duration: Some(307.0),
                dedup_key: "nights::frank ocean".into(),
                cover_bytes: None,
            })
        );

        // Voice channel status with music emoji
        assert_eq!(
            parse_jockie_text("", "🎵 Nights by Frank Ocean"),
            Some(DiscordJockieEvent::Started {
                title: "Nights".into(),
                artist: "Frank Ocean".into(),
                position: None,
                duration: None,
                dedup_key: "nights::frank ocean".into(),
                cover_bytes: None,
            })
        );

        // Control events
        assert_eq!(
            parse_jockie_text("Jockie Music", "Paused the player"),
            Some(DiscordJockieEvent::Paused)
        );
        assert_eq!(
            parse_jockie_text("Jockie Music", "Resumed the player"),
            Some(DiscordJockieEvent::Resumed)
        );
        assert_eq!(
            parse_jockie_text("Jockie Music", "Queue has ended, leaving soon"),
            Some(DiscordJockieEvent::Stopped)
        );

        // Split-span reverse-order UIA lines stitching
        let lines = vec![
            "Frank Ocean".to_string(),
            "by".to_string(),
            "Nights".to_string(),
            "Started playing".to_string(),
            "Jockie Music (1)".to_string(),
        ];
        assert_eq!(
            parse_discord_ui_lines(&lines),
            Some(DiscordJockieEvent::Started {
                title: "Nights".into(),
                artist: "Frank Ocean".into(),
                position: None,
                duration: None,
                dedup_key: "nights::frank ocean".into(),
                cover_bytes: None,
            })
        );

        // Regular chat messages must NOT trigger false positives
        assert_eq!(parse_jockie_text("Budi", "halo guys lagi main apa nih?"), None);
        assert_eq!(parse_jockie_text("Andi", "playing valorant malam ini"), None);
        assert_eq!(parse_jockie_text("Sari", "paused sebentar ya mau makan"), None);
    }

    #[test]
    fn discord_jockie_session_clock_seek_hydration_and_stop() {
        use crate::discord_jockie::{DiscordJockieEvent, DiscordJockieSession};
        use std::time::{Duration, Instant};

        let t0 = Instant::now();
        let mut sess = DiscordJockieSession::default();
        assert!(!sess.active);

        let ev = DiscordJockieEvent::Started {
            title: "Nights".into(),
            artist: "Frank Ocean".into(),
            position: None,
            duration: None,
            dedup_key: "nights::frank ocean".into(),
            cover_bytes: None,
        };
        assert!(sess.apply_event(ev.clone(), t0));
        assert!(sess.active && sess.playing);
        assert!((sess.current_position(t0) - 1.0).abs() < 0.01);

        // Duplicate Started event with no position must be ignored
        assert!(!sess.apply_event(ev, t0 + Duration::from_secs(3)));

        // Advance clock by 10s
        let t10 = t0 + Duration::from_secs(10);
        assert!((sess.current_position(t10) - 11.0).abs() < 0.01);

        // Hydrate real duration from LRCLIB/NetEase
        assert!(sess.hydrate_duration(307.0));
        assert_eq!(sess.duration, 307.0);

        // Nudge +5s & seek to 50%
        sess.nudge(5.0, t10);
        assert!((sess.current_position(t10) - 16.0).abs() < 0.01);
        sess.seek_ratio(0.5, t10);
        assert!((sess.current_position(t10) - 153.5).abs() < 0.05);

        // Pause freezes playhead
        sess.toggle_pause(t10);
        assert!(!sess.playing);
        let t20 = t10 + Duration::from_secs(10);
        assert!((sess.current_position(t20) - 153.5).abs() < 0.05);

        // m!np resync re-anchors playhead and resumes
        let resync = DiscordJockieEvent::Started {
            title: "Nights".into(),
            artist: "Frank Ocean".into(),
            position: Some(90.0),
            duration: Some(307.0),
            dedup_key: "nights::frank ocean".into(),
            cover_bytes: None,
        };
        assert!(sess.apply_event(resync, t20));
        assert!(sess.playing);
        assert!((sess.current_position(t20) - 90.0).abs() < 0.05);

        // Stop clears active session
        assert!(sess.apply_event(DiscordJockieEvent::Stopped, t20));
        assert!(!sess.active && !sess.playing);
    }

    #[test]
    fn discord_jockie_notification_interceptor_emits_even_when_toast_disabled() {
        use crate::alarm::AlarmEngine;
        use crate::db::AppDatabase;
        use crate::discord_jockie::DiscordJockieEvent;
        use crate::events::{AppEvent, EventBus};
        use crate::models::NotificationAppRule;
        use crate::sync::SyncManager;
        use crate::win_notifications::WinNotificationRouter;

        let db = AppDatabase::open_in_memory(Some("pc-jockie"), Some("PC"), Some("windows"))
            .expect("open in-memory db");
        let events = EventBus::new();
        let rx = events.subscribe_island();
        let sync = SyncManager::new(db.clone(), events.clone());
        let alarm = AlarmEngine::new(db.clone(), sync, events.clone());
        let router = WinNotificationRouter::new(db.clone(), alarm)
            .with_discord_jockie_flag(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));

        let aumid = "com.squirrel.Discord.Discord";
        db.upsert_notification_app_rule(&NotificationAppRule {
            app_id: aumid.into(),
            display_name: "Discord".into(),
            show_in_notch: false,
            auto_peek: false,
            allow_windows_banner: true,
            clear_from_action_center: false,
            updated_at: String::new(),
        })
        .unwrap();

        let (_rule, outcome) = router
            .route_incoming_notification(
                &events,
                aumid,
                Some("Discord"),
                "Jockie Music (#music)",
                "Started playing Nights by Frank Ocean",
            )
            .expect("route discord notif");

        assert!(!outcome.add_to_notch_inbox, "Discord toast must stay disabled");
        match rx.try_recv() {
            Ok(AppEvent::DiscordJockie(DiscordJockieEvent::Started {
                title, artist, ..
            })) => {
                assert_eq!(title, "Nights");
                assert_eq!(artist, "Frank Ocean");
            }
            other => panic!("expected DiscordJockie Started event, got {other:?}"),
        }
    }

    #[test]
    fn shazam_fft_signature_crc_and_binary_header_valid() {
        use crate::shazam::{crc32_ieee, SignatureGenerator, SAMPLE_RATE_HZ};
        use base64::Engine;

        let n = (SAMPLE_RATE_HZ as usize) * 4;
        let mut pcm = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / SAMPLE_RATE_HZ as f64;
            let env = 0.55 + 0.45 * (2.0 * std::f64::consts::PI * 1.8 * t).sin();
            let sig = 0.35 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()
                + 0.30 * (2.0 * std::f64::consts::PI * 880.0 * t).sin()
                + 0.25 * (2.0 * std::f64::consts::PI * 1760.0 * t).sin()
                + 0.20 * (2.0 * std::f64::consts::PI * 3520.0 * t).sin();
            pcm.push((sig * env * 12000.0) as i16);
        }

        let mut gen = SignatureGenerator::new();
        gen.process_samples(&pcm);
        let non_empty_bands = gen.bands.iter().filter(|b| !b.is_empty()).count();
        assert!(
            non_empty_bands >= 2,
            "expected >=2 active bands, got {non_empty_bands} ({:?})",
            gen.bands.iter().map(Vec::len).collect::<Vec<_>>()
        );

        let bin = gen.encode_binary();
        let uri = gen.encode_uri();
        assert!(uri.starts_with("data:audio/vnd.shazam.sig;base64,"));
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(uri.strip_prefix("data:audio/vnd.shazam.sig;base64,").unwrap())
            .unwrap();
        assert_eq!(bin, decoded);
        assert!(bin.len() >= 56);

        let read_u32 = |off: usize| u32::from_le_bytes(bin[off..off + 4].try_into().unwrap());
        assert_eq!(read_u32(0), 0xCAFE_2580);
        assert_eq!(read_u32(4), crc32_ieee(&bin[8..]));
        assert_eq!(read_u32(8), (bin.len() - 48) as u32);
        assert_eq!(read_u32(12), 0x9411_9C00);
        assert_eq!(read_u32(28), 3u32 << 27);
        assert_eq!(read_u32(44), 0x007C_0000);
        assert_eq!(read_u32(48), 0x4000_0000);
        assert_eq!(read_u32(52), (bin.len() - 48) as u32);
    }

    // -----------------------------------------------------------------------
    // Fase 0 (v3.2.2) Audit Hardening Regression Tests
    // -----------------------------------------------------------------------

    #[test]
    fn v322_probe_cooldown_and_jockie_default_off() {
        use crate::app_core::IslandSettings;
        use crate::db::AppDatabase;
        use crate::discord_jockie::ProbeCooldown;
        use std::time::{Duration, Instant};

        // P0 #1: init without Instant::now() - Duration underflow panic even at <60s uptime
        let mut cd = ProbeCooldown::new();
        assert!(cd.is_ready(Duration::from_secs(60)));
        cd.mark(Instant::now());
        assert!(!cd.is_ready(Duration::from_secs(60)));

        // P0 #2: discord_jockie_lyrics must default to opt-in (false) across serde, Default, and load
        assert!(!IslandSettings::default().discord_jockie_lyrics);
        let parsed: IslandSettings = serde_json::from_str(
            r#"{"theme_mode":"dark","notch_mode":true,"monitor_mode":"primary","fullscreen_auto_hide":true,"auto_start":false}"#,
        )
        .unwrap();
        assert!(!parsed.discord_jockie_lyrics);
        let db = AppDatabase::open_in_memory(Some("pc-def"), Some("PC"), Some("windows")).unwrap();
        assert!(!IslandSettings::load(&db).discord_jockie_lyrics);
    }

    #[test]
    fn v322_backup_unified_envelope_and_legacy_flat_compat() {
        use aes_gcm::{
            aead::{Aead, KeyInit},
            Aes256Gcm, Nonce,
        };
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        use pbkdf2::pbkdf2_hmac;
        use sha2::Sha256;

        let plain = r#"{"tables":{"wallets":[{"id":"w-1","name":"Tunai"}]}}"#;
        let pass = "awaken-golden-2026";
        let enc = crypto::encrypt_backup_json(pass, plain).unwrap();
        let val: Value = serde_json::from_str(&enc).unwrap();
        assert_eq!(val["format"], "awaken-encrypted-backup-v1");
        assert_eq!(val["iterations"], 100_000);
        assert!(val.get("envelope").is_some());
        assert_eq!(crypto::decrypt_backup_json(pass, &enc).unwrap(), plain);

        // Legacy flat desktop format (awaken_encrypted_backup_v1) stays decryptable
        let salt = [0x11u8; 16];
        let iv = [0x22u8; 12];
        let mut key = [0u8; 32];
        pbkdf2_hmac::<Sha256>(pass.as_bytes(), &salt, 100_000, &mut key);
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let mut combined = cipher.encrypt(Nonce::from_slice(&iv), plain.as_bytes()).unwrap();
        let tag = combined.split_off(combined.len() - 16);
        let legacy = json!({
            "format": "awaken_encrypted_backup_v1",
            "kdf": "pbkdf2_sha256",
            "iterations": 100_000,
            "salt": STANDARD.encode(salt),
            "iv": STANDARD.encode(iv),
            "ciphertext": STANDARD.encode(&combined),
            "tag": STANDARD.encode(&tag),
        })
        .to_string();
        assert_eq!(crypto::decrypt_backup_json(pass, &legacy).unwrap(), plain);

        // Shared cross-platform golden vector (byte-for-byte identical in test/aes_hmac_crypto_test.dart)
        let golden = r#"{"format":"awaken-encrypted-backup-v1","salt":"AQEBAQEBAQEBAQEBAQEBAQ==","iterations":100000,"envelope":{"nonce":"golden-nonce-v322","ts":1765000000,"iv":"AgICAgICAgICAgIC","ciphertext":"j7oZKra00uL5/DHJPNQ5L9Qoqu5KPRg1GpJl18FdCHqjo05BQGthMmkRQhV+ietYvV9xi3fLhL02q+YZcUtp11o03HLatGjJlsWjKy0lMhDvxuCqMbv81axbX/3256J9XQ+lPkW12TAO7Oyg76p44oQ/82kw9gEL4fcSnyXYUhck5s9uZRehq2NnrOdBBXCYd4Q2F2Lyxlzjmq/JysBaJQsBuymHebFpuMt1OJpsROLf3oH2GjpjBRnJcZ5J0wreAzUO5F6QPzFKJcILaxnlHMaokl+bU2/8uj7wulx3f3baxXg95wzUppaGPGzsEq+dR29cLK+I5EFm","tag":"JJ1caMdKle5PmqAOPdecXA==","hmac":"w/vaTqMeJh7WAsNNw6D7PeRFs3evlbCTp6vKE8OoiHQ="}}"#;
        let expected_golden_plain = r#"{"tables":{"wallets":[{"id":"w-gold-1","name":"Dompet Emas","type":"cash","initial_balance":123000,"is_archived":0,"created_at":"2026-12-01T00:00:00.000Z","updated_at":"2026-12-01T00:00:00.000Z","deleted_at":null,"updated_by_device":"golden-dev"}]}}"#;
        assert_eq!(crypto::decrypt_backup_json(pass, golden).unwrap(), expected_golden_plain);
    }

    #[test]
    fn v322_sync_watermark_overlap_and_habit_log_resurrection() {
        use crate::db::AppDatabase;
        use crate::sync::apply_watermark_overlap;

        assert_eq!(apply_watermark_overlap(None, 35), None);
        assert_eq!(apply_watermark_overlap(Some(""), 35), None);
        let shifted = apply_watermark_overlap(Some("2026-12-29T10:00:15.000Z"), 35).unwrap();
        assert_eq!(shifted, "2026-12-29T09:59:40.000Z");

        // Clock skew -15s row is still included when overlap is applied
        let row_ts = "2026-12-29T10:00:00.000Z";
        assert!(row_ts > shifted.as_str());

        let db = AppDatabase::open_in_memory(Some("pc-m"), Some("PC"), Some("windows")).unwrap();
        let habit = db
            .create_habit("Lari", "Sehat", "daily", json!({}), "2026-12-01", 2)
            .unwrap();
        db.upsert_habit_log(&habit.id, "2026-12-20", "done", "lokal")
            .unwrap();
        let local_id = db.get_habit_logs().unwrap()[0].id.clone();

        // Incoming tombstoned row gets inserted, then resurrected via UPDATE against active local row
        let mut incoming = HashMap::new();
        let tomb = json!({
            "id": "log-resurrect-1",
            "habit_id": habit.id,
            "log_date": "2026-12-20",
            "status": "done",
            "note": "remote tomb",
            "created_at": "2026-12-20T01:00:00.000Z",
            "updated_at": "2026-12-20T01:00:00.000Z",
            "deleted_at": "2026-12-20T01:05:00.000Z",
            "updated_by_device": "android-1"
        })
        .as_object()
        .unwrap()
        .clone();
        incoming.insert("habit_logs".to_string(), vec![tomb]);
        db.merge_tables(&incoming).unwrap();

        let resurrected = json!({
            "id": "log-resurrect-1",
            "habit_id": habit.id,
            "log_date": "2026-12-20",
            "status": "done",
            "note": "remote resurrect",
            "created_at": "2026-12-20T01:00:00.000Z",
            "updated_at": "2999-01-01T00:00:00.000Z",
            "deleted_at": "",
            "updated_by_device": "android-1"
        })
        .as_object()
        .unwrap()
        .clone();
        // Empty-string updated_by_device must be skipped
        let bad = json!({
            "id": "bad-row",
            "habit_id": habit.id,
            "log_date": "2026-12-21",
            "status": "done",
            "updated_at": "2999-01-01T00:00:00.000Z",
            "updated_by_device": ""
        })
        .as_object()
        .unwrap()
        .clone();
        let mut incoming2 = HashMap::new();
        incoming2.insert("habit_logs".to_string(), vec![resurrected, bad]);
        let (_ins, upd, skip) = db.merge_tables(&incoming2).unwrap();
        assert_eq!(upd, 1);
        assert_eq!(skip, 1);
        let active = db.get_habit_logs().unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, "log-resurrect-1");

        // Losing local row must be tombstoned (NOT hard-deleted!)
        let delta = db.get_local_delta(None).unwrap();
        let all_logs = &delta["habit_logs"];
        let old_row = all_logs.iter().find(|r| r["id"] == local_id).expect("row lama harus jadi tombstone");
        assert!(!old_row["deleted_at"].is_null());
    }

    #[test]
    fn v322_alarm_remote_dismiss_and_overnight_quiet_hours() {
        use crate::alarm::{is_quiet_time, AlarmEngine};
        use crate::db::AppDatabase;
        use crate::events::EventBus;
        use crate::models::QuietHoursConfig;
        use crate::sync::SyncManager;
        use chrono::NaiveDateTime;

        let q = QuietHoursConfig {
            enabled: true,
            start_hhmm: "22:00".into(),
            end_hhmm: "06:00".into(),
            weekdays: vec![1], // Monday night -> Tuesday 05:59
        };
        let mon_early = NaiveDateTime::parse_from_str("2026-04-06 05:30:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let mon_night = NaiveDateTime::parse_from_str("2026-04-06 23:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let tue_early = NaiveDateTime::parse_from_str("2026-04-07 05:30:00", "%Y-%m-%d %H:%M:%S").unwrap();
        assert!(!is_quiet_time(&q, mon_early), "Senin 05:30 milik Minggu malam");
        assert!(is_quiet_time(&q, mon_night));
        assert!(is_quiet_time(&q, tue_early), "Selasa 05:30 milik Senin malam");

        let db = AppDatabase::open_in_memory(Some("pc-alm"), Some("PC"), Some("windows")).unwrap();
        let events = EventBus::new();
        let sync = SyncManager::new(db.clone(), events.clone());
        let engine = AlarmEngine::new(db.clone(), sync, events);

        let a1 = db.create_alarm("Once", "07:00", "once", json!({}), 5, true, None).unwrap();
        let a2 = db.create_alarm("Other", "08:00", "daily", json!({}), 5, true, None).unwrap();
        engine.trigger_alarm_now(a1.clone());
        assert_eq!(engine.get_active_ringing_alarm().unwrap().id, a1.id);

        // Dismissing a different id must NOT stop a1
        engine.dismiss_alarm_by_id(&a2.id, true);
        assert_eq!(engine.get_active_ringing_alarm().unwrap().id, a1.id);

        // Dismissing a1 remotely clears active alarm and disables 'once' alarm
        engine.dismiss_alarm_by_id(&a1.id, true);
        assert!(engine.get_active_ringing_alarm().is_none());
        let saved_a1 = db.get_alarms().unwrap().into_iter().find(|a| a.id == a1.id).unwrap();
        assert!(!saved_a1.enabled);
    }

    #[test]
    fn v322_schedule_import_csv_excel_float_and_time_tokens() {
        use crate::schedule_import::{excel_fraction_to_hhmm, extract_hhmm_tokens, parse_csv_str};

        assert_eq!(excel_fraction_to_hhmm(0.5), "12:00");
        assert_eq!(excel_fraction_to_hhmm(0.375), "09:00");
        assert_eq!(
            extract_hhmm_tokens("Pertemuan 1: 08:00-09:40 Ruang 301"),
            vec!["08:00".to_string(), "09:40".to_string()]
        );
        assert_eq!(
            crate::schedule_import::parse_time_range("Pertemuan 1: 08:00-09:40 Ruang 3.01"),
            (Some("08:00".to_string()), Some("09:40".to_string()))
        );
        // Headerless CSV with UTF-8 BOM must NOT drop row 0
        let csv_data = "\u{feff}Basis Data;Senin;08:00;09:40;Kuliah;Lab 1\nJaringan;Selasa;10:00;11:40;Kuliah;Lab 2\n";
        let items = parse_csv_str(csv_data);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Basis Data");
        assert_eq!(items[0].start_time, "08:00");
    }

    #[test]
    fn v322_streak_finance_db_and_modal_click_block() {
        use crate::console_ui::{hit_test, ConsoleRenderer, ConsoleVm, FormKind};
        use crate::db::AppDatabase;
        use crate::finance::{calculate_budget_progress, calculate_cash_flow_summary, export_transactions_csv};
        use crate::models::{Budget, Habit, HabitLog, Transaction, Wallet};
        use crate::streak::evaluate_habit;
        use crate::win_notifications::set_registry_app_banner;

        // Streak: rolling 7-day freeze, anchor_date, duplicate tie-break
        let h = Habit {
            id: "h-1".into(),
            title: "Gym".into(),
            category: "Sehat".into(),
            schedule_type: "alternate_day".into(),
            schedule_config: json!({ "anchor_date": "2026-12-02" }),
            start_date: "2026-12-01".into(),
            freeze_quota: 2,
            is_archived: false,
            created_at: "2026-12-01T00:00:00Z".into(),
            updated_at: "2026-12-01T00:00:00Z".into(),
            deleted_at: None,
            updated_by_device: "pc".into(),
        };
        let logs = vec![
            HabitLog {
                id: "l-old".into(),
                habit_id: "h-1".into(),
                log_date: "2026-12-02".into(),
                status: "missed".into(),
                note: String::new(),
                created_at: "2026-12-02T01:00:00Z".into(),
                updated_at: "2026-12-02T01:00:00Z".into(),
                deleted_at: None,
                updated_by_device: "pc".into(),
            },
            HabitLog {
                id: "l-new".into(),
                habit_id: "h-1".into(),
                log_date: "2026-12-02".into(),
                status: "done".into(),
                note: String::new(),
                created_at: "2026-12-02T01:00:00Z".into(),
                updated_at: "2026-12-02T05:00:00Z".into(),
                deleted_at: None,
                updated_by_device: "pc".into(),
            },
            HabitLog {
                id: "l-frz-old".into(),
                habit_id: "h-1".into(),
                log_date: "2026-12-01".into(),
                status: "frozen".into(),
                note: String::new(),
                created_at: "2026-12-01T00:00:00Z".into(),
                updated_at: "2026-12-01T00:00:00Z".into(),
                deleted_at: None,
                updated_by_device: "pc".into(),
            },
            HabitLog {
                id: "l-frz-recent".into(),
                habit_id: "h-1".into(),
                log_date: "2026-12-20".into(),
                status: "frozen".into(),
                note: String::new(),
                created_at: "2026-12-20T00:00:00Z".into(),
                updated_at: "2026-12-20T00:00:00Z".into(),
                deleted_at: None,
                updated_by_device: "pc".into(),
            },
        ];
        let rep = evaluate_habit(&h, &logs, "2026-12-22");
        assert_eq!(rep.freezes_used_this_month, 1, "freeze 2026-12-01 di luar window 7 hari");
        assert_eq!(rep.today_status, "pending", "anchor_date 2026-12-02 -> 2026-12-22 due");
        assert_eq!(rep.best_streak, 1, "log updated_at terbaru ('done') harus menang");

        // Finance: CSV formula neutralization, deleted wallet exclusion, start_day clamp, saturating math
        let w_active = Wallet {
            id: "w-1".into(),
            name: "Tunai".into(),
            wallet_type: "cash".into(),
            initial_balance: i64::MAX - 10,
            is_archived: false,
            created_at: String::new(),
            updated_at: String::new(),
            deleted_at: None,
            updated_by_device: "pc".into(),
        };
        let w_del = Wallet {
            id: "w-del".into(),
            name: "Hapus".into(),
            wallet_type: "cash".into(),
            initial_balance: 0,
            is_archived: false,
            created_at: String::new(),
            updated_at: String::new(),
            deleted_at: Some("2026-12-05T00:00:00Z".into()),
            updated_by_device: "pc".into(),
        };
        let txs = vec![
            Transaction {
                id: "t-1".into(),
                wallet_id: "w-1".into(),
                transfer_to_wallet_id: None,
                tx_type: "expense".into(),
                category: "=CMD|calc".into(),
                amount: 1000,
                tx_date: "2026-12-10".into(),
                note: "+danger".into(),
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc".into(),
            },
            Transaction {
                id: "t-del".into(),
                wallet_id: "w-del".into(),
                transfer_to_wallet_id: None,
                tx_type: "income".into(),
                category: "Bonus".into(),
                amount: 500_000,
                tx_date: "2026-12-10".into(),
                note: String::new(),
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc".into(),
            },
        ];
        let cf = calculate_cash_flow_summary(&[w_active.clone(), w_del.clone()], &txs, "2026-12-22");
        assert_eq!(cf.monthly_income, 0);
        assert_eq!(cf.monthly_expense, 1000);
        let csv_out = export_transactions_csv(&[w_active, w_del], &txs);
        assert!(csv_out.contains("'=CMD|calc"));
        assert!(csv_out.contains("'+danger"));
        assert!(!csv_out.contains("t-del"));

        let b = Budget {
            id: "b-1".into(),
            category: "Makan".into(),
            period_type: "monthly".into(),
            limit_amount: 100_000,
            start_day: -5,
            created_at: String::new(),
            updated_at: String::new(),
            deleted_at: None,
            updated_by_device: "pc".into(),
        };
        let prog = calculate_budget_progress(&b, &[], "2026-12-15");
        assert_eq!(prog.period_start, "2026-12-01");

        // DB: validation & pruning & https base_url
        let db = AppDatabase::open_in_memory(Some("pc-v"), Some("PC"), Some("windows")).unwrap();
        let w = db.create_wallet("Cash", "cash", 0).unwrap();
        assert!(db.create_transaction(&w.id, None, "expense", "Makan", 1000, "2026/12/10", "").is_err());
        assert!(db.create_alarm("Pagi", "7:00", "daily", json!({}), 5, true, None).is_ok());
        assert_eq!(db.get_alarms().unwrap()[0].time_hhmm, "07:00");
        assert!(db.create_alarm("Bad", "25:99", "daily", json!({}), 5, true, None).is_err());
        for i in 0..310 {
            db.add_sync_log("peer", i, 0, "success", "test").unwrap();
        }
        assert!(db.get_sync_logs(500).unwrap().len() <= 300);

        // Registry NUL injection guard (Windows-only registry backend)
        #[cfg(windows)]
        assert!(set_registry_app_banner("App\0Bad", true, true).is_err());

        // P0 #10: Console modal backdrop clears background hits
        let mut renderer = ConsoleRenderer::new();
        let mut vm = ConsoleVm::new(crate::app_core::IslandSettings::default());
        vm.form = FormKind::AddWallet;
        let mut fb = vec![0u8; 1160 * 740 * 4];
        let mut hits = Vec::new();
        renderer.render_to_bgra(&vm, 1160.0, 740.0, 1.0, &mut fb, 1160, 740, &mut hits);
        assert!(hit_test(&hits, 40.0, 200.0).is_none(), "klik luar modal tidak boleh menembus sidebar");

        // P0 #9: SyncManager disconnect_peer_ws & verify_ws_token failure does not burn nonce
        let sync_mgr = crate::sync::SyncManager::new(
            AppDatabase::open_in_memory(Some("pc-s"), Some("PC"), Some("windows")).unwrap(),
            crate::events::EventBus::new(),
        );
        let (ws_tx, ws_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        sync_mgr.test_insert_ws_client("peer-drop", ws_tx);
        sync_mgr.disconnect_peer_ws("peer-drop");
        assert_eq!(sync_mgr.test_ws_client_count(), 0);
        assert!(ws_rx.is_closed());
        let bad_secret = [0xAAu8; 32];
        assert!(!crypto::verify_ws_token(&bad_secret, "p1", 1_765_000_000, "n-1", "deadbeef"));
        assert!(sync_mgr.test_mark_nonce_if_fresh("ws:p1:n-1"));

        // P0 #10: Empty/mismatched SystemGlyph bitmap never panics in Canvas::draw_text
        let mut g_pm = tiny_skia::Pixmap::new(64, 32).unwrap();
        let mut g_fonts = crate::gfx::FontBook::new();
        let mut g_canvas = crate::gfx::Canvas::new(&mut g_pm, 1.0);
        g_canvas.draw_text(&mut g_fonts, "A\u{2764}\u{1F600}", 2.0, 20.0, crate::gfx::FontFace::InterReg, 14.0, crate::gfx::Rgba::hex(0xFFFFFF, 255));

        // P0 #3: https:// enforcement
        assert!(crate::ai_tokens::is_https_url("https://api.example.com"));
        assert!(!crate::ai_tokens::is_https_url("http://api.example.com"));
    }

    #[test]
    fn v330_taskbar_appbar_rect_grouping_and_settings_defaults() {
        use crate::app_core::IslandSettings;
        use crate::db::AppDatabase;
        use crate::taskbar_sys::{
            compute_appbar_rect, display_name_from_app_key, group_taskbar_items, RunningWindow,
        };
        use crate::win_sys::MonitorRect;

        let defaults = IslandSettings::default();
        assert!(defaults.custom_taskbar_enabled, "locked decision: default ON");
        assert!(defaults.taskbar_hide_windows_bar);
        assert_eq!(defaults.taskbar_height, 46);
        assert!(defaults.taskbar_show_sys_stats);
        assert_eq!(
            defaults.taskbar_pinned_apps,
            vec!["awaken:console".to_string(), "awaken:explorer".to_string()]
        );

        let db = AppDatabase::open_in_memory(Some("pc-tb"), Some("PC"), Some("windows")).unwrap();
        let mut s = IslandSettings::load(&db);
        assert!(s.custom_taskbar_enabled);
        s.custom_taskbar_enabled = false;
        s.taskbar_height = 52;
        s.explorer_show_hidden = true;
        s.explorer_favorites = vec!["D:\\laporan antigravity".into()];
        s.save(&db).unwrap();
        let loaded = IslandSettings::load(&db);
        assert!(!loaded.custom_taskbar_enabled);
        assert_eq!(loaded.taskbar_height, 52);
        assert!(loaded.explorer_show_hidden);
        assert_eq!(loaded.explorer_favorites, vec!["D:\\laporan antigravity".to_string()]);

        let mon = MonitorRect { index: 1, left: 0, top: 0, right: 1920, bottom: 1080, is_primary: true };
        let rect = compute_appbar_rect(mon, 46);
        assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (0, 1034, 1920, 1080));
        assert_eq!(rect.width(), 1920);
        assert_eq!(rect.height(), 46);

        let pinned = vec!["awaken:console".into(), "awaken:explorer".into(), "C:\\Apps\\Code.exe".into()];
        let running = vec![
            RunningWindow {
                hwnd: 10, pid: 100, title: "main.rs".into(), exe_path: "C:\\Apps\\Code.exe".into(),
                app_key: "c:\\apps\\code.exe".into(), is_minimized: false, is_active: true,
            },
            RunningWindow {
                hwnd: 11, pid: 100, title: "lib.rs".into(), exe_path: "C:\\Apps\\Code.exe".into(),
                app_key: "c:\\apps\\code.exe".into(), is_minimized: true, is_active: false,
            },
            RunningWindow {
                hwnd: 12, pid: 200, title: "Browser".into(), exe_path: "C:\\Apps\\Chrome.exe".into(),
                app_key: "c:\\apps\\chrome.exe".into(), is_minimized: false, is_active: false,
            },
        ];
        let grouped = group_taskbar_items(&pinned, &running);
        assert_eq!(grouped.len(), 4);
        assert_eq!(grouped[2].windows.len(), 2);
        assert!(grouped[2].active);
        assert!(grouped[2].pinned);
        assert!(!grouped[3].pinned);
        assert_eq!(display_name_from_app_key("c:\\apps\\code.exe", None), "Code");
    }

    #[test]
    fn v330_taskbar_renderer_dark_and_light_never_panic() {
        use crate::taskbar_sys::{RunningWindow, TaskbarItem};
        use crate::taskbar_ui::{hit_test, TaskbarAction, TaskbarRenderer, TaskbarViewModel};

        let mut renderer = TaskbarRenderer::new();
        let (lw, lh) = (1280.0f32, 46.0f32);
        let mut bgra = vec![0u8; (lw as usize) * (lh as usize) * 4];
        let mut hits = Vec::new();
        for is_dark in [true, false] {
            let mut vm = TaskbarViewModel {
                is_dark,
                items: vec![
                    TaskbarItem {
                        app_key: "awaken:console".into(),
                        display_name: "AWAKEN".into(),
                        exe_path: String::new(),
                        pinned: true,
                        windows: vec![],
                        active: false,
                    },
                    TaskbarItem {
                        app_key: "awaken:explorer".into(),
                        display_name: "File Explorer".into(),
                        exe_path: String::new(),
                        pinned: true,
                        windows: vec![RunningWindow {
                            hwnd: 1, pid: 1, title: "D:\\".into(), exe_path: String::new(),
                            app_key: "awaken:explorer".into(), is_minimized: false, is_active: true,
                        }],
                        active: true,
                    },
                ],
                battery_pct: Some(80),
                ac_plugged: true,
                unread_notifications: 3,
                hover_pos: Some((640.0, 23.0)),
                ..Default::default()
            };
            renderer.render_to_bgra(&mut vm, lw, lh, 1.0, &mut bgra, lw as u32, lh as u32, &mut hits);
            assert!(matches!(hit_test(&hits, 24.0, 23.0), Some(TaskbarAction::StartConsole)));
            assert!(matches!(hit_test(&hits, 64.0, 23.0), Some(TaskbarAction::OpenExplorer)));
            assert!(matches!(hit_test(&hits, lw - 3.0, 23.0), Some(TaskbarAction::ShowDesktop)));
            assert!(
                !hits.iter().any(|h| h.action == TaskbarAction::AppClick("awaken:console".into())),
                "unlaunched pinned apps must not appear in center zone"
            );
            assert!(
                hits.iter().any(|h| h.action == TaskbarAction::AppClick("awaken:explorer".into())),
                "running app must appear in center zone"
            );
        }
    }

    #[test]
    fn v330_explorer_natural_sort_breadcrumbs_validation_and_search() {
        use crate::explorer_fs::{
            classify_file_kind, create_new_folder, filter_entries_instant, natural_cmp,
            read_directory, rename_entry, search_recursive_cancellable, sort_entries,
            split_breadcrumbs, validate_windows_filename, FileKind, FsEntry, SortColumn, SortOrder,
        };
        use std::cmp::Ordering;
        use std::path::Path;
        use std::sync::{atomic::{AtomicU64, Ordering as AOrd}, Arc};

        assert_eq!(natural_cmp("file2.txt", "file10.txt"), Ordering::Less);
        assert_eq!(natural_cmp("Alpha", "alpha"), Ordering::Equal);
        assert_eq!(classify_file_kind(Path::new("main.rs"), false), FileKind::Code);
        assert_eq!(classify_file_kind(Path::new("dir"), true), FileKind::Folder);

        #[cfg(windows)]
        let sample_path = Path::new(r"D:\laporan antigravity\projects\AWAKEN");
        #[cfg(not(windows))]
        let sample_path = Path::new("/home/user/projects/AWAKEN");
        let segs = split_breadcrumbs(sample_path);
        assert!(segs.len() >= 3);
        assert_eq!(segs.last().unwrap().label, "AWAKEN");

        assert!(validate_windows_filename("Folder Baru").is_ok());
        assert!(validate_windows_filename("").is_err());
        assert!(validate_windows_filename("CON").is_err());
        assert!(validate_windows_filename("bad:name").is_err());
        assert!(validate_windows_filename("trail.").is_err());

        let mut list = vec![
            FsEntry { name: "file10.txt".into(), path: "file10.txt".into(), is_dir: false, is_hidden: false, size: 100, modified_epoch: 1, modified_label: String::new(), kind: FileKind::Document },
            FsEntry { name: "zeta".into(), path: "zeta".into(), is_dir: true, is_hidden: false, size: 0, modified_epoch: 1, modified_label: String::new(), kind: FileKind::Folder },
            FsEntry { name: "file2.txt".into(), path: "file2.txt".into(), is_dir: false, is_hidden: false, size: 20, modified_epoch: 2, modified_label: String::new(), kind: FileKind::Document },
        ];
        sort_entries(&mut list, SortColumn::Name, SortOrder::Asc);
        assert_eq!(list[0].name, "zeta");
        assert_eq!(list[1].name, "file2.txt");
        assert_eq!(list[2].name, "file10.txt");
        assert_eq!(filter_entries_instant(&list, "file2").len(), 1);

        // Temp filesystem CRUD + cancellable recursive search
        let tmp = std::env::temp_dir().join(format!("awaken_exp_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let created = create_new_folder(&tmp, "SubA").unwrap();
        let renamed = rename_entry(&created, "SubB").unwrap();
        std::fs::write(renamed.join("needle_target.txt"), b"hello").unwrap();
        let rd = read_directory(&tmp, false).unwrap();
        assert_eq!(rd.len(), 1);
        assert_eq!(rd[0].name, "SubB");

        let gen = Arc::new(AtomicU64::new(1));
        let found = search_recursive_cancellable(&tmp, "needle_target", false, &gen, 1, 4, 20);
        assert_eq!(found.len(), 1);
        gen.store(2, AOrd::Relaxed);
        let cancelled = search_recursive_cancellable(&tmp, "needle_target", false, &gen, 1, 4, 20);
        assert!(cancelled.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v330_explorer_renderer_virtualized_list_and_modal_never_panic() {
        use crate::explorer_fs::{FileKind, FsEntry};
        use crate::explorer_ui::{
            hit_test, ExplorerAction, ExplorerModal, ExplorerRenderer, ExplorerViewModel,
        };
        use std::path::PathBuf;

        let mut renderer = ExplorerRenderer::new();
        let (lw, lh) = (1120.0f32, 700.0f32);
        let mut bgra = vec![0u8; (lw as usize) * (lh as usize) * 4];
        let mut hits = Vec::new();
        let mut vm = ExplorerViewModel::new(PathBuf::from("."), true);
        vm.current_mut().all_entries = (0..1200)
            .map(|i| FsEntry {
                name: format!("item_{i}.rs"),
                path: PathBuf::from(format!("item_{i}.rs")),
                is_dir: false,
                is_hidden: false,
                size: i as u64 * 10,
                modified_epoch: 1767000000,
                modified_label: "29/12/2026 22:00".into(),
                kind: FileKind::Code,
            })
            .collect();
        vm.current_mut().visible_entries = vm.current().all_entries.clone();
        vm.current_mut().scroll_y = 6400.0;
        renderer.render_to_bgra(&vm, lw, lh, 1.0, &mut bgra, lw as u32, lh as u32, &mut hits);
        assert!(hits.len() < 120, "virtualized list must emit only viewport hits");

        // Modal overlay clears background hits so clicks cannot pierce through
        vm.modal = ExplorerModal::NewFolder;
        vm.modal_input = "TestFolder".into();
        renderer.render_to_bgra(&vm, lw, lh, 1.0, &mut bgra, lw as u32, lh as u32, &mut hits);
        assert!(hit_test(&hits, 40.0, 200.0).is_none());
        assert!(matches!(hit_test(&hits, (lw - 400.0) * 0.5 + 340.0, (lh - 156.0) * 0.5 + 123.0), Some(ExplorerAction::SubmitModal)));
    }

    #[test]
    fn v340_launcher_math_eval_and_commands() {
        use crate::launcher::{eval_math_expr, format_calc_result};
        assert_eq!(format_calc_result(eval_math_expr("= (150000 + 50000) * 12").unwrap()), "2400000");
        assert_eq!(format_calc_result(eval_math_expr("10 / 4").unwrap()), "2.5");
        assert_eq!(format_calc_result(eval_math_expr("= -5 + 12 % 5").unwrap()), "-3");
        assert!(eval_math_expr("10 / 0").is_none());
        assert!(eval_math_expr("hello world").is_none());
        assert!(eval_math_expr("2 + ").is_none());
    }

    #[test]
    fn v340_explorer_virtual_zip_browse_and_zipslip_guard() {
        use crate::explorer_fs::{
            extract_zip_entries, make_virtual_zip_path, parse_virtual_zip_path,
            read_zip_directory, split_breadcrumbs,
        };
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        let tmp = std::env::temp_dir().join(format!("awaken_zip_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let archive = tmp.join("demo.zip");
        {
            let f = std::fs::File::create(&archive).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opt = SimpleFileOptions::default();
            zw.start_file("readme.md", opt).unwrap();
            zw.write_all(b"hello").unwrap();
            zw.start_file("src/main.rs", opt).unwrap();
            zw.write_all(b"fn main() {}").unwrap();
            zw.finish().unwrap();
        }

        let vz_root = make_virtual_zip_path(&archive, "");
        assert_eq!(parse_virtual_zip_path(&vz_root).unwrap().inner_dir, "");
        let root_items = read_zip_directory(&archive, "").unwrap();
        assert_eq!(root_items.len(), 2);
        assert!(root_items.iter().any(|e| e.is_dir && e.name == "src"));
        assert!(root_items.iter().any(|e| !e.is_dir && e.name == "readme.md"));

        let sub_items = read_zip_directory(&archive, "src").unwrap();
        assert_eq!(sub_items.len(), 1);
        assert_eq!(sub_items[0].name, "main.rs");

        let crumbs = split_breadcrumbs(&make_virtual_zip_path(&archive, "src"));
        assert_eq!(crumbs.last().unwrap().label, "src");

        let out_dir = tmp.join("out");
        assert_eq!(extract_zip_entries(&archive, &out_dir, 1024 * 1024).unwrap(), 2);
        assert!(out_dir.join("src/main.rs").is_file());

        // Zip-Slip archive must be rejected
        let evil_zip = tmp.join("evil.zip");
        {
            let f = std::fs::File::create(&evil_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opt = SimpleFileOptions::default();
            zw.start_file("../escape.txt", opt).unwrap();
            zw.write_all(b"boom").unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_zip_entries(&evil_zip, &tmp.join("evil_out"), 1024 * 1024).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v340_file_index_search_and_exclusions() {
        use crate::file_index::FileIndex;

        let tmp = std::env::temp_dir().join(format!("awaken_idx_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(tmp.join("projects")).unwrap();
        std::fs::create_dir_all(tmp.join("node_modules/pkg")).unwrap();
        std::fs::write(tmp.join("projects/alpha_notes.md"), b"ok").unwrap();
        std::fs::write(tmp.join("node_modules/pkg/alpha_notes.md"), b"skip").unwrap();

        let idx = FileIndex::new();
        idx.load_for_test(vec![tmp.clone()]);
        assert!(idx.covers_path(&tmp.join("projects")));
        let found = idx.search_files("alpha notes", None, 10);
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("projects\\alpha_notes.md") || found[0].path.ends_with("projects/alpha_notes.md"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v340_launcher_and_start_menu_renderers_never_panic() {
        use crate::file_index::StartAppEntry;
        use crate::launcher::{LauncherAction, LauncherItem, LauncherKind, LauncherRenderer, LAUNCHER_H, LAUNCHER_W};
        use crate::start_menu::{hit_test, StartMenuAction, StartMenuRenderer, START_H, START_W};
        use std::path::PathBuf;

        let mut lr = LauncherRenderer::new();
        let mut lbuf = vec![0u8; (LAUNCHER_W as usize) * (LAUNCHER_H as usize) * 4];
        let mut lhits = Vec::new();
        let litems = vec![LauncherItem {
            kind: LauncherKind::Calc,
            title: "= 120".into(),
            subtitle: "Salin".into(),
            action: LauncherAction::CopyText("120".into()),
        }];
        for dark in [true, false] {
            lr.render_to_bgra("= 10*12", &litems, 0, None, dark, 1.0, &mut lbuf, LAUNCHER_W as u32, LAUNCHER_H as u32, &mut lhits);
            assert_eq!(lhits.len(), 1);
        }

        let mut sr = StartMenuRenderer::new();
        let mut sbuf = vec![0u8; (START_W as usize) * (START_H as usize) * 4];
        let mut shits = Vec::new();
        let apps = vec![StartAppEntry {
            name: "Discord".into(),
            name_lower: "discord".into(),
            target_path: PathBuf::from("Discord.lnk"),
        }];
        for dark in [true, false] {
            sr.render_to_bgra("", &apps, 0.0, None, None, dark, 1.0, &mut sbuf, START_W as u32, START_H as u32, &mut shits);
            assert!(matches!(hit_test(&shits, 40.0, 88.0), Some(StartMenuAction::OpenConsole)));
        }
    }

    #[test]
    fn v350_linux_parsers_desktop_entries_proc_trash_and_mpris() {
        use crate::linux_sys::{
            format_trashinfo, parse_desktop_entry, parse_mpris_metadata, parse_proc_meminfo,
            parse_proc_mounts, parse_wpctl_volume,
        };

        // .desktop parsing (valid app, field code strip, NoDisplay skip)
        let ok_entry = "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox %u\n";
        let parsed = parse_desktop_entry(ok_entry).expect("valid desktop entry");
        assert_eq!(parsed.name, "Firefox");
        assert_eq!(parsed.exec, "firefox");
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Hidden\nExec=x\nNoDisplay=true\n").is_none());

        // /proc/meminfo
        let mem = "MemTotal:       16384000 kB\nMemFree:         2048000 kB\nMemAvailable:    8192000 kB\n";
        let (pct, used_gb, total_gb) = parse_proc_meminfo(mem);
        assert_eq!(pct, 50);
        assert!((used_gb - total_gb * 0.5).abs() < 0.1);

        // /proc/mounts
        let mounts = "tmpfs /run tmpfs rw 0 0\n/dev/nvme0n1p3 / btrfs rw 0 0\n/dev/nvme0n1p2 /boot ext4 rw 0 0\n/dev/sda1 /mnt/Data\\040Disk ntfs3 rw 0 0\n";
        let parsed_mounts = parse_proc_mounts(mounts);
        assert_eq!(parsed_mounts.len(), 2);
        assert_eq!(parsed_mounts[0].1, "/");
        assert_eq!(parsed_mounts[1].1, "/mnt/Data Disk");

        // wpctl volume
        assert_eq!(parse_wpctl_volume("Volume: 0.65"), Some((0.65, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.40 [MUTED]"), Some((0.40, true)));
        assert_eq!(parse_wpctl_volume("Invalid"), None);

        // MPRIS metadata
        let mpris = "Playing\tNights\tFrank Ocean\tBlonde\t45000000\t307000000\n";
        let (title, artist, album, playing, pos, dur) =
            parse_mpris_metadata(mpris).expect("valid mpris");
        assert_eq!(title, "Nights");
        assert_eq!(artist, "Frank Ocean");
        assert_eq!(album, "Blonde");
        assert!(playing);
        assert!((pos - 45.0).abs() < 0.01);
        assert!((dur - 307.0).abs() < 0.01);

        // FreeDesktop .trashinfo
        let ti = format_trashinfo("/home/user/My File.txt", "2026-12-30T01:00:00");
        assert!(ti.contains("Path=/home/user/My%20File.txt\n"));
        assert!(ti.contains("DeletionDate=2026-12-30T01:00:00\n"));

        // Ensure Fedora KDE shell scripts stay strictly LF (no CRLF).
        let pack_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("linux")
            .join("fedora-kde");
        for name in ["install-fedora-kde.sh", "uninstall-fedora-kde.sh"] {
            let p = pack_dir.join(name);
            let bytes = std::fs::read(&p).expect("read shell script");
            assert!(!bytes.contains(&b'\r'), "{name} must use LF line endings");
        }
    }

    #[test]
    fn v351_wcag_aa_palette_contrast_dark_and_light() {
        use crate::gfx::{contrast_ratio, ThemePalette};

        for (mode, pal) in [("dark", ThemePalette::dark()), ("light", ThemePalette::light())] {
            let surfaces = [
                ("canvas", pal.canvas),
                ("surface", pal.surface),
                ("surface_subtle", pal.surface_subtle),
                ("surface_elevated", pal.surface_elevated),
            ];
            let fgs = [
                ("text_primary", pal.text_primary),
                ("text_secondary", pal.text_secondary),
                ("text_muted", pal.text_muted),
                ("accent", pal.accent),
                ("warning", pal.warning),
                ("danger", pal.danger),
            ];
            for (sname, bg) in surfaces {
                for (fname, fg) in fgs {
                    let ratio = contrast_ratio(fg, bg);
                    assert!(
                        ratio >= 4.5,
                        "{mode} {fname} on {sname} contrast {ratio:.2} < 4.5"
                    );
                }
            }
            let accent_soft_ratio = contrast_ratio(pal.accent, pal.accent_soft);
            assert!(
                accent_soft_ratio >= 4.5,
                "{mode} accent on accent_soft contrast {accent_soft_ratio:.2} < 4.5"
            );
        }
    }

    #[test]
    fn v351_kdotool_uuid_id_map_roundtrip() {
        use crate::linux_sys::KdotoolIdMap;

        let mut map = KdotoolIdMap::default();
        let u1 = "{a1b2c3d4-e5f6-7890-abcd-ef1234567890}";
        let u2 = "{b2c3d4e5-f6a7-8901-bcde-f12345678901}";
        let h1 = map.register(u1, 0);
        let h2 = map.register(u2, 1);
        let h3 = map.register("424242", 2);
        assert!(h1 > 0 && h2 > 0);
        assert_ne!(h1, h2);
        assert_eq!(h3, 424242);
        assert_eq!(map.resolve(h1).as_deref(), Some(u1));
        assert_eq!(map.resolve(h2).as_deref(), Some(u2));
        assert_eq!(map.resolve(h3).as_deref(), Some("424242"));
        assert_eq!(map.register(u1, 99), h1);
        assert_eq!(map.resolve(9999999), None);
        map.clear();
        assert_eq!(map.resolve(h1), None);
    }

    #[test]
    fn v351_explorer_zip_bomb_streaming_cap() {
        use crate::explorer_fs::extract_zip_entries;
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        let tmp = std::env::temp_dir().join(format!("awaken_zipcap_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let archive = tmp.join("big.zip");
        {
            let f = std::fs::File::create(&archive).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opt = SimpleFileOptions::default();
            zw.start_file("payload.bin", opt).unwrap();
            zw.write_all(&vec![b'A'; 4096]).unwrap();
            zw.finish().unwrap();
        }
        let out_dir = tmp.join("out");
        let res = extract_zip_entries(&archive, &out_dir, 1024);
        assert!(res.is_err(), "extraction exceeding cap must fail");
        assert!(!out_dir.join("payload.bin").exists(), "partial output must be removed");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v351_taskbar_hovered_system_button_keys() {
        use crate::taskbar_ui::{TaskbarAction, TaskbarHit, TaskbarViewModel};

        let cases = [
            (TaskbarAction::StartConsole, "__start"),
            (TaskbarAction::OpenExplorer, "__exp"),
            (TaskbarAction::Search, "__search"),
            (TaskbarAction::Notifications, "__notif"),
            (TaskbarAction::ToggleMute, "__vol"),
            (TaskbarAction::AppClick("firefox".into()), "firefox"),
        ];
        for (act, expected_key) in cases {
            let mut vm = TaskbarViewModel::default();
            vm.items.push(crate::taskbar_sys::TaskbarItem {
                app_key: "firefox".into(),
                display_name: "Firefox".into(),
                exe_path: String::new(),
                pinned: false,
                windows: Vec::new(),
                active: false,
            });
            let hits = vec![TaskbarHit {
                x: 0.0,
                y: 0.0,
                w: 40.0,
                h: 40.0,
                action: act,
            }];
            vm.hover_pos = Some((10.0, 10.0));
            let key = vm.hovered_app_key(&hits);
            assert_eq!(key.as_deref(), Some(expected_key));
            assert!(vm.step_animations(0.016, key.as_deref()));
            assert!(vm.hover_anim.get(expected_key).copied().unwrap_or(0.0) > 0.0);
        }
    }

    #[test]
    fn v351_console_sidebar_no_overlap_at_min_height() {
        use crate::app_core::IslandSettings;
        use crate::console_ui::{ConsoleAction, ConsoleRenderer, ConsoleVm};
        use crate::island_win::mock_snapshot;

        let mut vm = ConsoleVm::new(IslandSettings::default());
        vm.snapshot = Some(mock_snapshot());
        let mut renderer = ConsoleRenderer::new();
        let (w, h) = (900u32, 520u32);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let mut hits = Vec::new();
        renderer.render_to_bgra(&vm, w as f32, h as f32, 1.0, &mut buf, w, h, &mut hits);

        let theme_hit = hits
            .iter()
            .find(|hit| hit.action == ConsoleAction::ToggleTheme)
            .expect("theme toggle hit");
        for hit in &hits {
            if matches!(hit.action, ConsoleAction::Nav(_) | ConsoleAction::OpenExplorer) {
                let overlap_x = hit.x < theme_hit.x + theme_hit.w && hit.x + hit.w > theme_hit.x;
                let overlap_y = hit.y < theme_hit.y + theme_hit.h && hit.y + hit.h > theme_hit.y;
                assert!(!(overlap_x && overlap_y), "sidebar hit {:?} overlaps theme button", hit.action);
            }
        }
    }

    #[test]
    fn v351_fedora_kde_assets_and_shortcuts_consistent() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let pack = root.join("linux").join("fedora-kde");
        assert!(root.join("desktop-rust/icons/icon.png").is_file());

        let install = std::fs::read_to_string(pack.join("install-fedora-kde.sh")).unwrap();
        assert!(install.contains("desktop-rust/icons/icon.png"));
        assert!(!install.contains("assets/icon/app_icon.png"));
        assert!(install.contains("xdg-mime default awaken-explorer.desktop"));
        assert!(install.contains("id.awaken.Desktop"));
        assert!(install.contains("qdbus-qt6"));
        assert!(install.contains("/KWin reconfigure"));

        let explorer_desk = std::fs::read_to_string(pack.join("awaken-explorer.desktop")).unwrap();
        assert!(explorer_desk.contains("X-KDE-Shortcuts=Meta+E"));

        for rel in [
            "android/README.md",
            "linux/README.md",
            "windows/README.md",
            "windows/install-windows.ps1",
            "windows/uninstall-windows.ps1",
            "scripts/bump_version.sh",
        ] {
            assert!(root.join(rel).is_file(), "missing 3-platform asset: {rel}");
        }

        let uninstall = std::fs::read_to_string(pack.join("uninstall-fedora-kde.sh")).unwrap();
        assert!(uninstall.contains("kglobalshortcutsrc"));
        assert!(uninstall.contains("/KWin reconfigure"));

        let kksrc = std::fs::read_to_string(pack.join("kwin/awaken-kde-shortcuts.kksrc")).unwrap();
        assert!(kksrc.contains("[awaken-desktop.desktop][Global Shortcuts]"));
        assert!(!kksrc.contains("[awaken-console.desktop]"));

        let colors = std::fs::read_to_string(pack.join("themes/AwakenObsidianCarbon.colors")).unwrap();
        assert!(colors.contains("BackgroundNormal=14,14,17"));
        assert!(colors.contains("BackgroundNormal=34,197,94"));
        assert!(colors.contains("ForegroundInactive=145,145,155"));
        assert!(!colors.contains("113,113,122"));

        for rel in [
            "install-fedora-kde.sh",
            "uninstall-fedora-kde.sh",
            "awaken-desktop.desktop",
            "awaken-explorer.desktop",
            "kwin/awaken-kde-shortcuts.kksrc",
            "kwin/awaken-window-rules.kwinrule",
            "systemd/awaken-desktop.service",
            "themes/AwakenObsidianCarbon.colors",
            "README.md",
        ] {
            let bytes = std::fs::read(pack.join(rel)).unwrap();
            assert!(!bytes.contains(&b'\r'), "{rel} must use LF line endings");
        }
    }

    #[test]
    fn v360_linux_kwin_and_device_parsers() {
        use crate::linux_icons::{
            argb32_be_to_premul_pixmap, parse_desktop_icon_name, rgba_bytes_to_premul_pixmap,
        };
        use crate::linux_kwin::{
            escape_js_string, parse_bluetoothctl_devices, parse_bluetoothctl_show,
            parse_kwin_desktop_file_app_key, parse_nmcli_dev_status, parse_nmcli_wifi_list,
            NetworkKind,
        };
        use crate::explorer_ops::parse_lsblk_json;

        assert_eq!(
            parse_kwin_desktop_file_app_key("id.awaken.desktop", "", ""),
            "awaken:console"
        );
        assert_eq!(
            parse_kwin_desktop_file_app_key("id.awaken.explorer", "", ""),
            "awaken:explorer"
        );
        assert_eq!(
            parse_kwin_desktop_file_app_key("google-chrome", "Google-chrome", ""),
            "google-chrome"
        );
        assert_eq!(
            parse_desktop_icon_name("[Desktop Entry]\nName=Foo\nIcon=org.foo.Bar\n"),
            Some("org.foo.Bar".to_string())
        );

        // Icon conversion helpers
        let rgba = vec![255, 100, 50, 128, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 0];
        let pm = rgba_bytes_to_premul_pixmap(2, 2, 8, &rgba, 4).expect("rgba icon");
        assert_eq!(pm.width(), 4);
        assert_eq!(pm.data()[3], 128);
        let argb = vec![128, 200, 100, 50, 255, 0, 128, 255, 255, 1, 2, 3, 0, 0, 0, 0];
        let pm2 = argb32_be_to_premul_pixmap(2, 2, &argb, 4).expect("argb icon");
        assert_eq!(pm2.height(), 4);

        // Network & Bluetooth parsers
        let net = parse_nmcli_dev_status(
            "wifi:connected:Nenek\nloopback:connected (externally):lo\nethernet:unavailable:\n",
            true,
        );
        assert_eq!(net.kind, NetworkKind::Wifi);
        assert_eq!(net.ssid, "Nenek");
        assert!(net.wifi_enabled);

        let wifis = parse_nmcli_wifi_list("*:82:WPA2:Nenek\n :55:WPA2:Office\\:5G\n :20:--:Open\n");
        assert_eq!(wifis.len(), 3);
        assert!(wifis[0].active);
        assert_eq!(wifis[1].ssid, "Office:5G");
        assert!(!wifis[2].secured);

        assert!(parse_bluetoothctl_show("Controller AA:BB\n\tPowered: yes\n"));
        assert!(!parse_bluetoothctl_show("Controller AA:BB\n\tPowered: no\n"));
        let bt_devs = parse_bluetoothctl_devices(
            "Device 11:22:33:44:55:66 Buds\nDevice AA:BB:CC:DD:EE:FF Mouse\n",
            "Device 11:22:33:44:55:66 Buds\n",
        );
        assert_eq!(bt_devs[0].name, "Buds");
        assert!(bt_devs[0].connected);
        assert!(!bt_devs[1].connected);

        assert_eq!(escape_js_string("a'b\\c\n"), "a\\'b\\\\c\\n");

        // lsblk JSON parser
        let lsblk = r#"{
            "blockdevices": [
                {"name":"zram0","fstype":"swap","size":8000000000,"mountpoint":"[SWAP]","rm":false,"hotplug":false,"path":"/dev/zram0"},
                {"name":"nvme0n1","fstype":null,"size":512000000000,"mountpoint":null,"rm":false,"hotplug":false,"children":[
                    {"name":"nvme0n1p1","fstype":"vfat","size":200000000,"mountpoint":"/boot/efi","rm":false,"hotplug":false,"path":"/dev/nvme0n1p1"},
                    {"name":"nvme0n1p5","label":"New Volume","fstype":"ntfs","size":222000000000,"mountpoint":null,"rm":false,"hotplug":false,"path":"/dev/nvme0n1p5"},
                    {"name":"nvme0n1p7","label":"fedora","fstype":"btrfs","size":45000000000,"mountpoint":"/home","rm":false,"hotplug":false,"path":"/dev/nvme0n1p7"}
                ]}
            ]
        }"#;
        let devs = parse_lsblk_json(lsblk);
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].label, "New Volume");
        assert!(devs[0].mountpoint.is_none());
        assert!(devs[1].is_system);
    }

    #[test]
    fn v360_explorer_ops_copy_move_duplicate_undo_and_uri() {
        use crate::explorer_ops::{
            duplicate_paths, find_first_conflict, paste_paths, perform_undo, resolve_explorer_arg,
            ClipboardMode, ConflictPolicy, ExplorerUndoOp,
        };
        let tmp = std::env::temp_dir().join(format!("awaken_ops_test_{}", uuid::Uuid::new_v4()));
        let src_dir = tmp.join("src");
        let dst_dir = tmp.join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();
        let f1 = src_dir.join("hello world.txt");
        std::fs::write(&f1, b"hello").unwrap();

        // URI decoding & file select
        let uri = format!("file://{}", f1.to_string_lossy().replace(' ', "%20"));
        let (dir, sel) = resolve_explorer_arg(&uri);
        assert_eq!(dir, src_dir);
        assert_eq!(sel, Some(f1.clone()));

        // Copy + conflict detection + auto-rename
        let (n, _undo) = paste_paths(
            std::slice::from_ref(&f1),
            &dst_dir,
            ClipboardMode::Copy,
            ConflictPolicy::AutoRename,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            find_first_conflict(std::slice::from_ref(&f1), &dst_dir),
            Some("hello world.txt".to_string())
        );

        let dups = duplicate_paths(&[dst_dir.join("hello world.txt")]).unwrap();
        assert_eq!(dups.len(), 1);
        assert!(dups[0].exists());

        // Move + Undo
        let (m, undo_opt) = paste_paths(
            &[dups[0].clone()],
            &src_dir,
            ClipboardMode::Cut,
            ConflictPolicy::AutoRename,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(m, 1);
        assert!(!dups[0].exists());
        let msg = perform_undo(undo_opt.unwrap()).unwrap();
        assert!(msg.contains("dibatalkan"));
        assert!(dups[0].exists());

        // Rename undo
        let renamed = dst_dir.join("renamed.txt");
        std::fs::rename(&dups[0], &renamed).unwrap();
        let _ = perform_undo(ExplorerUndoOp::Renamed {
            from: dups[0].clone(),
            to: renamed.clone(),
        })
        .unwrap();
        assert!(dups[0].exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v360_explorer_archive_zip_compress_extract_and_trashinfo() {
        use crate::explorer_ops::{compress_to_zip, extract_archive_any, parse_trashinfo};
        let tmp = std::env::temp_dir().join(format!("awaken_arc_test_{}", uuid::Uuid::new_v4()));
        let folder = tmp.join("pkg");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("a.txt"), b"alpha").unwrap();
        std::fs::write(folder.join("sub/b.txt"), b"beta").unwrap();

        let zip_path = tmp.join("out.zip");
        let n = compress_to_zip(std::slice::from_ref(&folder), &zip_path).unwrap();
        assert_eq!(n, 2);

        let ext_dir = tmp.join("extracted");
        let msg = extract_archive_any(&zip_path, &ext_dir).unwrap();
        assert!(msg.contains("2"));
        assert_eq!(std::fs::read(ext_dir.join("pkg/a.txt")).unwrap(), b"alpha");
        assert_eq!(std::fs::read(ext_dir.join("pkg/sub/b.txt")).unwrap(), b"beta");

        let info = "[Trash Info]\nPath=/home/u/My%20File.txt\nDeletionDate=2026-12-30T15:00:00\n";
        let (orig, dt) = parse_trashinfo(info).unwrap();
        assert_eq!(orig, std::path::PathBuf::from("/home/u/My File.txt"));
        assert_eq!(dt, "2026-12-30T15:00:00");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v360_taskbar_popups_and_enhanced_bar_render_dark_light() {
        use crate::linux_kwin::{
            BluetoothStatus, BtDevice, NetworkKind, NetworkStatus, SniTrayItem, VirtualDesktopInfo,
            WifiNetwork,
        };
        use crate::taskbar_popups::{
            CalendarRenderer, CalendarVm, QuickSettingsRenderer, QuickSettingsVm, TaskbarMenuKind,
            TaskbarPopupRenderer, CALENDAR_H, CALENDAR_W,
        };
        use crate::taskbar_sys::{RunningWindow, TaskbarItem};
        use crate::taskbar_ui::{TaskbarRenderer, TaskbarViewModel};

        let mut tb_r = TaskbarRenderer::new();
        let mut pop_r = TaskbarPopupRenderer::new();
        let mut qs_r = QuickSettingsRenderer::new();
        let mut cal_r = CalendarRenderer::new();

        for is_dark in [true, false] {
            let mut vm = TaskbarViewModel {
                is_dark,
                virtual_desktops: vec![
                    VirtualDesktopInfo { index: 1, id: "d1".into(), name: "Desktop 1".into(), is_current: true },
                    VirtualDesktopInfo { index: 2, id: "d2".into(), name: "Desktop 2".into(), is_current: false },
                ],
                sni_items: vec![SniTrayItem {
                    service: ":1.50".into(),
                    object_path: "/StatusNotifierItem".into(),
                    id: "App".into(),
                    title: "App".into(),
                    icon_name: "".into(),
                    status: "Active".into(),
                    icon_pixmap: None,
                }],
                network: NetworkStatus {
                    kind: NetworkKind::Wifi,
                    ssid: "Nenek".into(),
                    wifi_enabled: true,
                    signal_pct: 80,
                },
                bt_powered: true,
                bt_connected_name: Some("Buds".into()),
                battery_pct: Some(77),
                items: vec![TaskbarItem {
                    app_key: "chrome".into(),
                    display_name: "Chrome".into(),
                    exe_path: String::new(),
                    pinned: false,
                    windows: vec![RunningWindow {
                        hwnd: 10,
                        pid: 10,
                        title: "Tab".into(),
                        exe_path: String::new(),
                        app_key: "chrome".into(),
                        is_minimized: false,
                        is_active: true,
                    }],
                    active: true,
                }],
                ..Default::default()
            };
            let mut bgra = vec![0u8; 1920 * 46 * 4];
            let mut hits = Vec::new();
            tb_r.render_to_bgra(&mut vm, 1920.0, 46.0, 1.0, &mut bgra, 1920, 46, &mut hits);
            assert!(!hits.is_empty());

            let kind = TaskbarMenuKind::AppContext {
                app_key: "chrome".into(),
                display_name: "Chrome".into(),
                exe_path: String::new(),
                pinned: false,
                windows: vm.items[0].windows.clone(),
            };
            let (pw, ph) = TaskbarPopupRenderer::compute_size(&kind);
            let mut pbuf = vec![0u8; (pw as usize) * (ph as usize) * 4];
            let mut phits = Vec::new();
            pop_r.render_to_bgra(&kind, is_dark, None, pw, ph, 1.0, &mut pbuf, pw as u32, ph as u32, &mut phits);
            assert!(!phits.is_empty());

            let qvm = QuickSettingsVm {
                is_dark,
                network: vm.network.clone(),
                wifi_list: vec![WifiNetwork { ssid: "Nenek".into(), signal: 80, secured: true, active: true }],
                wifi_expanded: true,
                bt: BluetoothStatus {
                    powered: true,
                    connected_name: Some("Buds".into()),
                    devices: vec![BtDevice { mac: "11:22".into(), name: "Buds".into(), connected: true }],
                },
                bt_expanded: true,
                volume_pct: Some(60),
                brightness_pct: Some(80),
                battery_pct: Some(77),
                ..Default::default()
            };
            let (qw, qh) = QuickSettingsRenderer::compute_size(&qvm);
            let mut qbuf = vec![0u8; (qw as usize) * (qh as usize) * 4];
            let mut qhits = Vec::new();
            qs_r.render_to_bgra(&qvm, qw, qh, 1.0, &mut qbuf, qw as u32, qh as u32, &mut qhits);
            assert!(!qhits.is_empty());

            let cvm = CalendarVm {
                is_dark,
                agenda_lines: vec![("08:00".into(), "Kuliah".into())],
                ..Default::default()
            };
            let mut cbuf = vec![0u8; (CALENDAR_W as usize) * (CALENDAR_H as usize) * 4];
            let mut chits = Vec::new();
            cal_r.render_to_bgra(&cvm, CALENDAR_W, CALENDAR_H, 1.0, &mut cbuf, CALENDAR_W as u32, CALENDAR_H as u32, &mut chits);
            assert!(!chits.is_empty());
        }
    }

    #[test]
    fn v360_explorer_grid_split_preview_context_and_properties_render() {
        use crate::explorer_fs::{FileKind, FsEntry};
        use crate::explorer_ops::{FilePropertiesInfo, TRASH_VIRTUAL_PATH};
        use crate::explorer_ui::{
            ContextMenuCommand, ContextMenuItem, ExplorerContextMenu, ExplorerModal,
            ExplorerRenderer, ExplorerTab, ExplorerViewMode, ExplorerViewModel, PreviewData,
            DEFAULT_EXPLORER_H, DEFAULT_EXPLORER_W,
        };
        let mut r = ExplorerRenderer::new();
        let mut bgra = vec![0u8; (DEFAULT_EXPLORER_W as usize) * (DEFAULT_EXPLORER_H as usize) * 4];
        let mut hits = Vec::new();
        let entry = FsEntry {
            name: "main.rs".into(),
            path: std::path::PathBuf::from("/tmp/main.rs"),
            is_dir: false,
            is_hidden: false,
            size: 1024,
            modified_epoch: 100,
            modified_label: "30/12/2026 15:00".into(),
            kind: FileKind::Code,
        };

        for is_dark in [true, false] {
            let mut vm = ExplorerViewModel::new(std::path::PathBuf::from("/tmp"), is_dark);
            vm.view_mode = ExplorerViewMode::Grid;
            vm.show_preview_panel = true;
            vm.trash_count = 2;
            vm.preview_data = Some(PreviewData {
                path: entry.path.clone(),
                image: None,
                text_lines: vec!["fn main() {}".into()],
                mime_type: "text/x-rust".into(),
                unix_mode: Some(0o644),
                modified_label: "30/12/2026".into(),
                size_bytes: 1024,
                is_dir: false,
            });
            let mut right = ExplorerTab::new(std::path::PathBuf::from(TRASH_VIRTUAL_PATH));
            right.visible_entries = vec![entry.clone()];
            vm.current_mut().visible_entries = vec![entry.clone()];
            vm.current_mut().split_pane = Some(Box::new(right));
            vm.context_menu = Some(ExplorerContextMenu {
                x: 320.0,
                y: 220.0,
                target_path: Some(entry.path.clone()),
                items: vec![ContextMenuItem {
                    label: "Salin".into(),
                    cmd: Some(ContextMenuCommand::Copy),
                    shortcut: "Ctrl+C",
                    danger: false,
                }],
                show_open_with: false,
            });
            r.render_to_bgra(&vm, DEFAULT_EXPLORER_W, DEFAULT_EXPLORER_H, 1.0, &mut bgra, DEFAULT_EXPLORER_W as u32, DEFAULT_EXPLORER_H as u32, &mut hits);
            assert!(!hits.is_empty());

            vm.modal = ExplorerModal::Properties(FilePropertiesInfo {
                path: entry.path.clone(),
                name: "main.rs".into(),
                is_dir: false,
                is_symlink: false,
                symlink_target: None,
                mime_type: "text/x-rust".into(),
                size_bytes: 1024,
                dir_items: None,
                calculating_size: false,
                unix_mode: Some(0o644),
                owner: "uid:1000 gid:1000".into(),
                modified_label: "30/12/2026 15:00".into(),
            });
            r.render_to_bgra(&vm, DEFAULT_EXPLORER_W, DEFAULT_EXPLORER_H, 1.0, &mut bgra, DEFAULT_EXPLORER_W as u32, DEFAULT_EXPLORER_H as u32, &mut hits);
            assert!(!hits.is_empty());
        }
    }
}
