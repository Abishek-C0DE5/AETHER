use aether_engine::launcher::{fuzzy_score, LauncherCategory, LauncherIndex, LauncherItem};
use aether_engine::state_machine::{
    AppState, EngineAction, FocusStateMachine, ObservedApp, OptimizerConfig, OptimizerMode,
    ParkTrigger,
};
use aether_engine::whitelist::{AppRule, ProtectionReason, SafetyWhitelist};
use aether_engine::win32;
use std::time::{Duration, Instant};

fn make_obs(exe: &str, pid: u32, ws_mb: u64) -> ObservedApp {
    ObservedApp {
        exe_key: exe.to_ascii_lowercase(),
        exe_name: exe.to_string(),
        title: format!("{} Window", exe),
        primary_pid: pid,
        pids: vec![pid],
        working_set_bytes: ws_mb * 1024 * 1024,
    }
}

#[test]
fn whitelist_hard_locks_critical_os_and_own_pid() {
    let mut wl = SafetyWhitelist::new(4242);

    // Critical OS processes cannot be overridden to Auto or Boost
    assert!(wl.is_hard_locked(4, "System"));
    assert!(wl.is_hard_locked(800, "csrss.exe"));
    assert!(wl.is_hard_locked(900, "dwm.exe"));
    assert!(wl.is_hard_locked(1000, "explorer.exe"));
    assert!(wl.is_hard_locked(4242, "anything.exe"));

    let attempted = wl.set_rule("dwm.exe", AppRule::Auto);
    assert_eq!(attempted, AppRule::Protect);
    assert_eq!(
        wl.evaluate(900, "dwm.exe"),
        (AppRule::Protect, ProtectionReason::CriticalSystem)
    );
}

#[test]
fn whitelist_protects_audio_dev_and_security_with_user_override() {
    let mut wl = SafetyWhitelist::new(9999);

    assert_eq!(
        wl.evaluate(1111, "Spotify.exe"),
        (AppRule::Protect, ProtectionReason::AudioAndComms)
    );
    assert_eq!(
        wl.evaluate(1112, "obs64.exe"),
        (AppRule::Protect, ProtectionReason::AudioAndComms)
    );
    assert_eq!(
        wl.evaluate(1113, "cargo.exe"),
        (AppRule::Protect, ProtectionReason::DevRuntime)
    );
    assert_eq!(
        wl.evaluate(1114, "blood.exe"),
        (AppRule::Protect, ProtectionReason::DevRuntime)
    );
    assert_eq!(
        wl.evaluate(1115, "MsMpEng.exe"),
        (AppRule::Protect, ProtectionReason::Security)
    );
    assert_eq!(
        wl.evaluate(1116, "chrome.exe"),
        (AppRule::Auto, ProtectionReason::None)
    );

    // User can explicitly override soft-whitelisted apps (e.g. Spotify -> Auto)
    assert_eq!(wl.set_rule("spotify.exe", AppRule::Auto), AppRule::Auto);
    assert_eq!(
        wl.evaluate(1111, "Spotify.exe"),
        (AppRule::Auto, ProtectionReason::None)
    );

    // User can explicitly protect a regular app (e.g. chrome.exe -> Protect)
    assert_eq!(wl.set_rule("chrome.exe", AppRule::Protect), AppRule::Protect);
    assert_eq!(
        wl.evaluate(1116, "chrome.exe"),
        (AppRule::Protect, ProtectionReason::UserProtected)
    );
}

#[test]
fn state_machine_cooldown_prevents_alt_tab_stutter_and_parks_after_grace() {
    let wl = SafetyWhitelist::new(9999);
    let mut sm = FocusStateMachine::new(OptimizerConfig {
        mode: OptimizerMode::BalancedDev,
        cooldown_secs: 60,
        ram_pressure_threshold_pct: 80,
        boost_focused_priority: false,
        park_immediately_on_heavy_focus: true,
    });

    let t0 = Instant::now();
    sm.focused_exe = Some("code.exe".to_string());

    // Initial tick registers both apps: code.exe is Focused, chrome.exe starts CoolingDown
    let actions = sm.tick(
        vec![make_obs("code.exe", 100, 400), make_obs("chrome.exe", 200, 900)],
        45,
        &wl,
        t0,
    );
    assert!(actions.is_empty());
    assert_eq!(sm.apps["code.exe"].state, AppState::Focused);
    assert_eq!(sm.apps["chrome.exe"].state, AppState::CoolingDown);

    // 30s later (inside 60s grace window): chrome.exe MUST NOT be parked (no Alt+Tab stutter)
    let t30 = t0 + Duration::from_secs(30);
    let actions = sm.tick(
        vec![make_obs("code.exe", 100, 400), make_obs("chrome.exe", 200, 900)],
        45,
        &wl,
        t30,
    );
    assert!(actions.is_empty());
    assert_eq!(sm.apps["chrome.exe"].state, AppState::CoolingDown);
    assert_eq!(sm.cooldown_remaining_secs(&sm.apps["chrome.exe"], t30), 30);

    // 61s later (past cooldown): chrome.exe gets parked cleanly
    let t61 = t0 + Duration::from_secs(61);
    let actions = sm.tick(
        vec![make_obs("code.exe", 100, 400), make_obs("chrome.exe", 200, 900)],
        45,
        &wl,
        t61,
    );
    assert_eq!(
        actions,
        vec![EngineAction::Park {
            exe_key: "chrome.exe".to_string(),
            pids: vec![200],
            reason: ParkTrigger::CooldownExpired,
        }]
    );
    assert_eq!(sm.apps["chrome.exe"].state, AppState::Parked);
    assert!(sm.apps["chrome.exe"].eco_qos_active);

    // Instant Alt+Tab back to chrome.exe immediately emits Restore
    let t62 = t0 + Duration::from_secs(62);
    let restore_actions = sm.on_focus_changed(Some("chrome.exe".to_string()), &wl, t62);
    assert_eq!(
        restore_actions,
        vec![EngineAction::Restore {
            exe_key: "chrome.exe".to_string(),
            pids: vec![200],
            boost_priority: false,
        }]
    );
    assert_eq!(sm.apps["chrome.exe"].state, AppState::Focused);
    assert!(!sm.apps["chrome.exe"].eco_qos_active);
    assert_eq!(sm.apps["code.exe"].state, AppState::CoolingDown);
}

#[test]
fn state_machine_parks_immediately_under_ram_pressure_and_heavy_focus_app() {
    let mut wl = SafetyWhitelist::new(9999);
    wl.set_rule("blender.exe", AppRule::Boost);

    let mut sm = FocusStateMachine::new(OptimizerMode::BalancedDev.default_config());
    let t0 = Instant::now();
    sm.focused_exe = Some("notepad.exe".to_string());

    // Register notepad (focused), chrome (auto), spotify (protected), blender (boost)
    let _ = sm.tick(
        vec![
            make_obs("notepad.exe", 10, 20),
            make_obs("chrome.exe", 20, 800),
            make_obs("spotify.exe", 30, 200),
            make_obs("blender.exe", 40, 1200),
        ],
        40,
        &wl,
        t0,
    );

    // Switching focus to Heavy Focus App ("blender.exe") immediately boosts blender & parks chrome & notepad,
    // while NEVER parking protected spotify.exe!
    let t2 = t0 + Duration::from_secs(2);
    let actions = sm.on_focus_changed(Some("blender.exe".to_string()), &wl, t2);
    assert!(actions.contains(&EngineAction::Restore {
        exe_key: "blender.exe".to_string(),
        pids: vec![40],
        boost_priority: true,
    }));
    assert!(actions.contains(&EngineAction::Park {
        exe_key: "chrome.exe".to_string(),
        pids: vec![20],
        reason: ParkTrigger::HeavyFocusApp,
    }));
    assert!(actions.contains(&EngineAction::Park {
        exe_key: "notepad.exe".to_string(),
        pids: vec![10],
        reason: ParkTrigger::HeavyFocusApp,
    }));
    assert!(!actions.iter().any(|a| match a {
        EngineAction::Park { exe_key, .. } => exe_key == "spotify.exe",
        _ => false,
    }));
    assert_eq!(sm.apps["spotify.exe"].state, AppState::Protected);

    // Verify RAM pressure trigger (> 75%) parks newly cooled app immediately
    let t5 = t0 + Duration::from_secs(5);
    let _ = sm.on_focus_changed(Some("notepad.exe".to_string()), &wl, t5);
    let pressure_actions = sm.tick(
        vec![
            make_obs("notepad.exe", 10, 20),
            make_obs("slack.exe", 50, 500),
        ],
        85, // >= 75% threshold
        &wl,
        t5,
    );
    assert_eq!(
        pressure_actions,
        vec![EngineAction::Park {
            exe_key: "slack.exe".to_string(),
            pids: vec![50],
            reason: ParkTrigger::RamPressure,
        }]
    );
}

#[test]
fn real_win32_process_inspector_and_system_memory() {
    // 100% real Windows API verification (no mocks!)
    let mem = win32::get_system_memory();
    assert!(
        mem.total_bytes > 512 * 1024 * 1024,
        "Expected real system RAM > 512MB, got {}",
        mem.total_bytes
    );
    assert!(mem.used_bytes > 0);
    assert!(mem.load_percent <= 100);

    let pid = win32::current_pid();
    assert!(pid > 4);

    let (exe_name, exe_path) = win32::get_process_exe(pid).expect("Current PID must resolve exe");
    assert!(!exe_name.is_empty());
    assert!(exe_path.to_ascii_lowercase().ends_with(".exe"));

    let (ws, _priv_bytes) =
        win32::get_process_memory(pid).expect("Current PID must report real working set");
    assert!(ws > 0, "Expected non-zero working set for test runner");

    let all = win32::enumerate_all_processes();
    assert!(
        all.contains_key(&pid),
        "enumerate_all_processes should include current PID {}",
        pid
    );

    // Verify valid PNG encoding
    let rgba = vec![0u8, 240, 255, 255, 139, 92, 246, 255, 16, 185, 129, 255, 7, 9, 15, 255];
    let png = win32::encode_rgba_png(2, 2, &rgba);
    assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
}

#[test]
fn launcher_fuzzy_search_sub_10ms_and_sqlite_persistence() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("aether_test.db");
    let index = LauncherIndex::open(db_path.clone()).expect("open sqlite db");

    // Populate 2,000 realistic items and confirm <10ms search latency
    let mut items = Vec::with_capacity(2000);
    items.push(LauncherItem {
        id: "app:vscode".into(),
        name: "Visual Studio Code".into(),
        target: r"C:\Apps\Code.exe".into(),
        args: None,
        working_dir: None,
        exe_hint: Some("code.exe".into()),
        category: LauncherCategory::App,
        icon_data_url: None,
        launch_count: 12,
    });
    items.push(LauncherItem {
        id: "steam:1091500".into(),
        name: "Cyberpunk 2077".into(),
        target: "steam://rungameid/1091500".into(),
        args: None,
        working_dir: None,
        exe_hint: Some("cyberpunk2077.exe".into()),
        category: LauncherCategory::Steam,
        icon_data_url: None,
        launch_count: 3,
    });
    for i in 0..1998 {
        items.push(LauncherItem {
            id: format!("app:tool-{}", i),
            name: format!("Utility Tool Application {}", i),
            target: format!(r"C:\Tools\tool_{}.exe", i),
            args: None,
            working_dir: None,
            exe_hint: Some(format!("tool_{}.exe", i)),
            category: LauncherCategory::App,
            icon_data_url: None,
            launch_count: 0,
        });
    }
    index.set_items_for_test(items);

    // Acronym / fuzzy search for "vsc" should match "Visual Studio Code" first in <10ms
    let resp = index.search("vsc", 10);
    assert!(!resp.results.is_empty());
    assert_eq!(resp.results[0].id, "app:vscode");
    assert!(
        resp.elapsed_us < 10_000,
        "Expected <10ms search, took {}us",
        resp.elapsed_us
    );

    // Prefix match for "cyber" finds Cyberpunk 2077 first
    let resp2 = index.search("cyber", 10);
    assert_eq!(resp2.results[0].id, "steam:1091500");

    // Verify exact > prefix > subsequence scoring
    assert!(
        fuzzy_score("code", "code", None, 0).unwrap()
            > fuzzy_score("code", "code editor", None, 0).unwrap()
    );

    // Verify SQLite rule & config persistence across reopen
    index
        .save_user_rule("blender.exe", AppRule::Boost)
        .expect("save rule");
    index
        .save_config(&OptimizerMode::GamingHeavy.default_config())
        .expect("save config");

    let reopened = LauncherIndex::open(db_path).expect("reopen sqlite db");
    let rules = reopened.load_user_rules();
    assert_eq!(rules.get("blender.exe"), Some(&AppRule::Boost));
    assert_eq!(reopened.load_config().mode, OptimizerMode::GamingHeavy);
}
