use aether_engine::{
    AetherDaemon, AppRule, LauncherIndex, OptimizerConfig, OptimizerMode, SearchResponse,
    TelemetrySnapshot,
};
use parking_lot::Mutex;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, State, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct AppState {
    daemon: Mutex<AetherDaemon>,
    launcher: Arc<LauncherIndex>,
}

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> TelemetrySnapshot {
    state.daemon.lock().snapshot()
}

#[tauri::command]
fn set_enabled(state: State<'_, AppState>, enabled: bool) {
    state.daemon.lock().set_enabled(enabled);
}

#[tauri::command]
fn set_mode(state: State<'_, AppState>, mode: OptimizerMode) {
    let cfg = mode.default_config();
    let _ = state.launcher.save_config(&cfg);
    state.daemon.lock().set_mode(mode);
}

#[tauri::command]
fn update_config(state: State<'_, AppState>, config: OptimizerConfig) {
    let _ = state.launcher.save_config(&config);
    state.daemon.lock().update_config(config);
}

#[tauri::command]
fn set_app_rule(state: State<'_, AppState>, exe_name: String, rule: AppRule) {
    let _ = state.launcher.save_user_rule(&exe_name, rule);
    state.daemon.lock().set_app_rule(exe_name, rule);
}

#[tauri::command]
fn manual_park(state: State<'_, AppState>, exe_key: String) {
    state.daemon.lock().manual_park(exe_key);
}

#[tauri::command]
fn manual_restore(state: State<'_, AppState>, exe_key: String) {
    state.daemon.lock().manual_restore(exe_key);
}

#[tauri::command]
fn search_launcher(state: State<'_, AppState>, query: String, limit: Option<usize>) -> SearchResponse {
    state.launcher.search(&query, limit.unwrap_or(10))
}

#[tauri::command]
fn launch_item(state: State<'_, AppState>, id: String, boost_mode: bool) -> Result<(), String> {
    if boost_mode {
        let hint = state.launcher.get_item(&id).and_then(|it| it.exe_hint);
        state.daemon.lock().trigger_boost_launch(hint);
    }
    state.launcher.launch_by_id(&id)?;
    Ok(())
}

#[tauri::command]
fn reindex_launcher(state: State<'_, AppState>) -> Result<usize, String> {
    state.launcher.rebuild_index()
}

#[tauri::command]
fn get_dev_folders(state: State<'_, AppState>) -> Vec<String> {
    state.launcher.dev_folders()
}

#[tauri::command]
fn add_dev_folder(state: State<'_, AppState>, folder: String) -> Result<Vec<String>, String> {
    state.launcher.add_dev_folder(folder)
}

#[tauri::command]
fn remove_dev_folder(state: State<'_, AppState>, folder: String) -> Result<Vec<String>, String> {
    state.launcher.remove_dev_folder(&folder)
}

#[tauri::command]
fn toggle_launcher_window(app: AppHandle) {
    toggle_launcher(&app);
}

#[tauri::command]
fn hide_launcher_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("launcher") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn minimize_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.minimize();
    }
}

#[tauri::command]
fn hide_main_to_tray(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn toggle_launcher(app: &AppHandle) {
    let Some(win) = app.get_webview_window("launcher") else {
        return;
    };
    let visible = win.is_visible().unwrap_or(false);
    if visible {
        let _ = win.hide();
    } else {
        // Position horizontally centered in upper third of primary monitor
        if let Ok(Some(monitor)) = win.current_monitor() {
            let mon_pos = monitor.position();
            let mon_size = monitor.size();
            if let Ok(win_size) = win.outer_size() {
                let x = mon_pos.x + ((mon_size.width as i32 - win_size.width as i32) / 2);
                let y = mon_pos.y + (mon_size.height as i32 / 5);
                let _ = win.set_position(PhysicalPosition::new(x, y));
            }
        }
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.emit("aether://launcher-focus", ());
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launcher = Arc::new(
        LauncherIndex::open(LauncherIndex::default_db_path())
            .expect("Failed to open AETHER SQLite database"),
    );
    let initial_config = launcher.load_config();
    let initial_rules = launcher.load_user_rules();

    // Refresh launcher index in background so app starts instantaneously
    let launcher_bg = Arc::clone(&launcher);
    std::thread::Builder::new()
        .name("aether-indexer".to_string())
        .spawn(move || {
            let _ = launcher_bg.rebuild_index();
        })
        .ok();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();

            // Start the real Win32 focus-aware optimizer daemon
            let emit_handle = handle.clone();
            let daemon = AetherDaemon::start(
                initial_config,
                initial_rules,
                Some(Arc::new(move |snap| {
                    let _ = emit_handle.emit("aether://telemetry", snap);
                })),
            );

            app.manage(AppState {
                daemon: Mutex::new(daemon),
                launcher: Arc::clone(&launcher),
            });

            // Register global Alt + Space hotkey for the instant launcher
            let shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
            let sc_handle = handle.clone();
            let _ = app
                .global_shortcut()
                .on_shortcut(shortcut, move |_app, _sc, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_launcher(&sc_handle);
                    }
                });

            // Configure Windows System Tray
            let show_i = MenuItem::with_id(app, "show", "Open AETHER HUD", true, None::<&str>)?;
            let launcher_i = MenuItem::with_id(
                app,
                "launcher",
                "Quick Launcher (Alt + Space)",
                true,
                None::<&str>,
            )?;
            let toggle_i = MenuItem::with_id(
                app,
                "toggle_power",
                "Toggle Core (Engaged / Standby)",
                true,
                None::<&str>,
            )?;
            let quit_i = MenuItem::with_id(
                app,
                "quit",
                "Restore All & Quit AETHER",
                true,
                None::<&str>,
            )?;

            let menu = Menu::with_items(app, &[&show_i, &launcher_i, &toggle_i, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::with_id("aether-tray")
                .menu(&menu)
                .tooltip("AETHER — Focus-Aware Core (Alt+Space Launcher)")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "launcher" => toggle_launcher(app),
                    "toggle_power" => {
                        let state = app.state::<AppState>();
                        let currently_enabled = state.daemon.lock().snapshot().enabled;
                        state.daemon.lock().set_enabled(!currently_enabled);
                    }
                    "quit" => {
                        let state = app.state::<AppState>();
                        state.daemon.lock().shutdown_and_restore_all();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" || window.label() == "launcher" {
                    // Minimize smoothly to System Tray instead of killing daemon
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_enabled,
            set_mode,
            update_config,
            set_app_rule,
            manual_park,
            manual_restore,
            search_launcher,
            launch_item,
            reindex_launcher,
            get_dev_folders,
            add_dev_folder,
            remove_dev_folder,
            toggle_launcher_window,
            hide_launcher_window,
            minimize_main_window,
            hide_main_to_tray,
        ])
        .build(tauri::generate_context!())
        .expect("Failed to build AETHER Tauri application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            // Clean Exit Guarantee on every termination path
            let state = app_handle.state::<AppState>();
            state.daemon.lock().shutdown_and_restore_all();
        }
    });
}
