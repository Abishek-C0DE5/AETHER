//! Real-time AETHER Optimizer Daemon.
//! Combines `FocusHook` (zero-polling focus detection), `FocusStateMachine`, `SafetyWhitelist`,
//! and real Win32 process control with a strict Clean Exit Guarantee.

use crate::focus_hook::FocusHook;
use crate::state_machine::{
    AppState, EngineAction, FocusStateMachine, ObservedApp, OptimizerConfig, OptimizerMode,
    ParkTrigger,
};
use crate::whitelist::{AppRule, ProtectionReason, SafetyWhitelist};
use crate::win32::{self, SystemMemoryStats};
use crossbeam_channel::{select, tick, Receiver, Sender};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct SavedProcessState {
    original_priority: Option<u32>,
}

/// Complete live telemetry snapshot streamed to the AETHER HUD UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub enabled: bool,
    pub is_elevated: bool,
    pub memory: SystemMemoryStats,
    pub config: OptimizerConfig,
    /// Currently active RAM reclaimed across all apps currently in Stasis.
    pub active_reclaimed_bytes: u64,
    /// Cumulative RAM reclaimed across this AETHER session.
    pub session_reclaimed_bytes: u64,
    pub stasis_count: usize,
    pub focused_exe: Option<String>,
    pub apps: Vec<AppTelemetry>,
    pub tracked_modified_pids: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppTelemetry {
    pub exe_key: String,
    pub exe_name: String,
    pub title: String,
    pub primary_pid: u32,
    pub pid_count: usize,
    pub state: AppState,
    pub rule: AppRule,
    pub protection_reason: ProtectionReason,
    pub protection_label: String,
    pub hard_locked: bool,
    pub eco_qos_active: bool,
    pub boosted_active: bool,
    pub priority_label: String,
    pub working_set_bytes: u64,
    pub pre_trim_working_set_bytes: u64,
    pub reclaimed_bytes: u64,
    pub cooldown_remaining_secs: u64,
    pub cooldown_total_secs: u64,
    pub last_park_trigger: Option<ParkTrigger>,
    pub icon_data_url: Option<String>,
}

enum DaemonCommand {
    SetEnabled(bool),
    SetMode(OptimizerMode),
    UpdateConfig(OptimizerConfig),
    SetAppRule { exe_name: String, rule: AppRule },
    ManualPark { exe_key: String },
    ManualRestore { exe_key: String },
    TriggerBoostLaunch { target_exe_hint: Option<String> },
    Shutdown,
}

pub struct AetherDaemon {
    cmd_tx: Sender<DaemonCommand>,
    latest_snapshot: Arc<RwLock<TelemetrySnapshot>>,
    handle: Option<JoinHandle<()>>,
    /// Shared registry of modified PIDs so even emergency cleanup can restore every PID.
    modified_pids: Arc<RwLock<HashMap<u32, SavedProcessState>>>,
}

impl AetherDaemon {
    pub fn start(
        initial_config: OptimizerConfig,
        initial_rules: HashMap<String, AppRule>,
        on_snapshot: Option<Arc<dyn Fn(&TelemetrySnapshot) + Send + Sync>>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let own_pid = win32::current_pid();
        let is_elevated = win32::is_process_elevated();

        let initial_snap = TelemetrySnapshot {
            enabled: true,
            is_elevated,
            memory: win32::get_system_memory(),
            config: initial_config.clone(),
            active_reclaimed_bytes: 0,
            session_reclaimed_bytes: 0,
            stasis_count: 0,
            focused_exe: None,
            apps: Vec::new(),
            tracked_modified_pids: 0,
        };

        let latest_snapshot = Arc::new(RwLock::new(initial_snap));
        let snap_clone = Arc::clone(&latest_snapshot);
        let modified_pids = Arc::new(RwLock::new(HashMap::new()));
        let mod_clone = Arc::clone(&modified_pids);

        let handle = thread::Builder::new()
            .name("aether-daemon".to_string())
            .spawn(move || {
                run_daemon_loop(
                    own_pid,
                    is_elevated,
                    initial_config,
                    initial_rules,
                    cmd_rx,
                    snap_clone,
                    mod_clone,
                    on_snapshot,
                );
            })
            .ok();

        Self {
            cmd_tx,
            latest_snapshot,
            handle,
            modified_pids,
        }
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        self.latest_snapshot.read().clone()
    }

    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.cmd_tx.send(DaemonCommand::SetEnabled(enabled));
    }

    pub fn set_mode(&self, mode: OptimizerMode) {
        let _ = self.cmd_tx.send(DaemonCommand::SetMode(mode));
    }

    pub fn update_config(&self, config: OptimizerConfig) {
        let _ = self.cmd_tx.send(DaemonCommand::UpdateConfig(config));
    }

    pub fn set_app_rule(&self, exe_name: String, rule: AppRule) {
        let _ = self
            .cmd_tx
            .send(DaemonCommand::SetAppRule { exe_name, rule });
    }

    pub fn manual_park(&self, exe_key: String) {
        let _ = self.cmd_tx.send(DaemonCommand::ManualPark { exe_key });
    }

    pub fn manual_restore(&self, exe_key: String) {
        let _ = self.cmd_tx.send(DaemonCommand::ManualRestore { exe_key });
    }

    pub fn trigger_boost_launch(&self, target_exe_hint: Option<String>) {
        let _ = self
            .cmd_tx
            .send(DaemonCommand::TriggerBoostLaunch { target_exe_hint });
    }

    /// Clean Exit Guarantee: shuts down daemon loop and restores ALL modified PIDs.
    pub fn shutdown_and_restore_all(&mut self) {
        let _ = self.cmd_tx.send(DaemonCommand::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        restore_all_tracked_pids(&self.modified_pids);
    }
}

impl Drop for AetherDaemon {
    fn drop(&mut self) {
        self.shutdown_and_restore_all();
    }
}

fn restore_all_tracked_pids(modified_pids: &Arc<RwLock<HashMap<u32, SavedProcessState>>>) {
    let entries: Vec<(u32, SavedProcessState)> = {
        let mut guard = modified_pids.write();
        guard.drain().collect()
    };
    for (pid, saved) in entries {
        let _ = win32::restore_pid(pid, saved.original_priority, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_daemon_loop(
    own_pid: u32,
    is_elevated: bool,
    initial_config: OptimizerConfig,
    initial_rules: HashMap<String, AppRule>,
    cmd_rx: Receiver<DaemonCommand>,
    latest_snapshot: Arc<RwLock<TelemetrySnapshot>>,
    modified_pids: Arc<RwLock<HashMap<u32, SavedProcessState>>>,
    on_snapshot: Option<Arc<dyn Fn(&TelemetrySnapshot) + Send + Sync>>,
) {
    let mut whitelist = SafetyWhitelist::new(own_pid);
    whitelist.load_user_rules(initial_rules);

    let mut sm = FocusStateMachine::new(initial_config);
    let mut focus_hook = FocusHook::start();
    let mut icon_cache: HashMap<String, Option<String>> = HashMap::new();
    let mut session_reclaimed_bytes: u64 = 0;

    // Capture initial foreground process immediately
    if let Some((fg_pid, _)) = win32::get_foreground_process() {
        if let Some((exe_name, _)) = win32::get_process_exe(fg_pid) {
            sm.focused_exe = Some(SafetyWhitelist::normalize_exe(&exe_name));
        }
    }

    // Immediate initial scan & publish
    let now = Instant::now();
    let (observed, pid_priorities, exe_paths) = collect_observed_apps(own_pid);
    let mem = win32::get_system_memory();
    let init_actions = sm.tick(observed, mem.load_percent, &whitelist, now);
    apply_actions(
        init_actions,
        &mut sm,
        &modified_pids,
        &mut session_reclaimed_bytes,
    );
    publish_snapshot(
        &sm,
        &whitelist,
        is_elevated,
        mem,
        session_reclaimed_bytes,
        &pid_priorities,
        &exe_paths,
        &mut icon_cache,
        &modified_pids,
        &latest_snapshot,
        &on_snapshot,
    );

    // 1-second housekeeping ticker for cooldown countdown & live RAM telemetry
    let ticker = tick(Duration::from_secs(1));

    loop {
        select! {
            recv(focus_hook.rx) -> msg => {
                if let Ok(ev) = msg {
                    // Drain any queued rapid Alt+Tab bursts so we act on the latest foreground window instantly
                    let mut latest = ev;
                    while let Ok(newer) = focus_hook.rx.try_recv() {
                        latest = newer;
                    }
                    let fg_exe = win32::get_process_exe(latest.pid)
                        .map(|(name, _)| SafetyWhitelist::normalize_exe(&name));
                    let now = Instant::now();
                    let actions = sm.on_focus_changed(fg_exe, &whitelist, now);
                    apply_actions(actions, &mut sm, &modified_pids, &mut session_reclaimed_bytes);

                    // Refresh telemetry promptly so Gravity Core responds instantaneously
                    let (observed, pid_priorities, exe_paths) = collect_observed_apps(own_pid);
                    let mem = win32::get_system_memory();
                    let tick_actions = sm.tick(observed, mem.load_percent, &whitelist, now);
                    apply_actions(tick_actions, &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                    publish_snapshot(
                        &sm,
                        &whitelist,
                        is_elevated,
                        mem,
                        session_reclaimed_bytes,
                        &pid_priorities,
                        &exe_paths,
                        &mut icon_cache,
                        &modified_pids,
                        &latest_snapshot,
                        &on_snapshot,
                    );
                }
            }
            recv(cmd_rx) -> msg => {
                match msg {
                    Ok(DaemonCommand::SetEnabled(enabled)) => {
                        let now = Instant::now();
                        if !enabled {
                            // Cleanly restore every modified PID when entering Standby
                            restore_all_tracked_pids(&modified_pids);
                            sm.mark_all_standby(now);
                        } else {
                            sm.enabled = true;
                        }
                    }
                    Ok(DaemonCommand::SetMode(mode)) => {
                        sm.set_mode(mode);
                    }
                    Ok(DaemonCommand::UpdateConfig(cfg)) => {
                        sm.update_config(cfg);
                    }
                    Ok(DaemonCommand::SetAppRule { exe_name, rule }) => {
                        whitelist.set_rule(&exe_name, rule);
                        let now = Instant::now();
                        let (observed, _, _) = collect_observed_apps(own_pid);
                        let mem = win32::get_system_memory();
                        let actions = sm.tick(observed, mem.load_percent, &whitelist, now);
                        apply_actions(actions, &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                    }
                    Ok(DaemonCommand::ManualPark { exe_key }) => {
                        let now = Instant::now();
                        if let Some(action) = sm.manual_park(&exe_key, &whitelist, now) {
                            apply_actions(vec![action], &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                        }
                    }
                    Ok(DaemonCommand::ManualRestore { exe_key }) => {
                        let now = Instant::now();
                        if let Some(action) = sm.manual_restore(&exe_key, now) {
                            apply_actions(vec![action], &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                        }
                    }
                    Ok(DaemonCommand::TriggerBoostLaunch { target_exe_hint }) => {
                        let now = Instant::now();
                        let actions = sm.trigger_boost_launch(
                            target_exe_hint.as_deref(),
                            &whitelist,
                            now,
                        );
                        apply_actions(actions, &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                    }
                    Ok(DaemonCommand::Shutdown) | Err(_) => {
                        focus_hook.stop();
                        restore_all_tracked_pids(&modified_pids);
                        break;
                    }
                }
                let now = Instant::now();
                let (observed, pid_priorities, exe_paths) = collect_observed_apps(own_pid);
                let mem = win32::get_system_memory();
                let actions = sm.tick(observed, mem.load_percent, &whitelist, now);
                apply_actions(actions, &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                publish_snapshot(
                    &sm,
                    &whitelist,
                    is_elevated,
                    mem,
                    session_reclaimed_bytes,
                    &pid_priorities,
                    &exe_paths,
                    &mut icon_cache,
                    &modified_pids,
                    &latest_snapshot,
                    &on_snapshot,
                );
            }
            recv(ticker) -> _ => {
                let now = Instant::now();
                let (observed, pid_priorities, exe_paths) = collect_observed_apps(own_pid);
                let mem = win32::get_system_memory();
                let actions = sm.tick(observed, mem.load_percent, &whitelist, now);
                apply_actions(actions, &mut sm, &modified_pids, &mut session_reclaimed_bytes);
                publish_snapshot(
                    &sm,
                    &whitelist,
                    is_elevated,
                    mem,
                    session_reclaimed_bytes,
                    &pid_priorities,
                    &exe_paths,
                    &mut icon_cache,
                    &modified_pids,
                    &latest_snapshot,
                    &on_snapshot,
                );
            }
        }
    }
}

/// Groups visible top-level windows with all sibling helper/renderer PIDs of the same executable.
fn collect_observed_apps(
    own_pid: u32,
) -> (Vec<ObservedApp>, HashMap<u32, u32>, HashMap<String, String>) {
    let windows = win32::enumerate_user_windows();
    let procs = win32::enumerate_all_processes();

    let mut pid_priorities = HashMap::with_capacity(procs.len());
    let mut exe_to_pids: HashMap<String, Vec<u32>> = HashMap::new();
    let mut exe_paths: HashMap<String, String> = HashMap::new();
    let mut exe_display_names: HashMap<String, String> = HashMap::new();

    for snap in procs.values() {
        pid_priorities.insert(snap.pid, snap.priority_class);
        if snap.pid == own_pid {
            continue;
        }
        let key = SafetyWhitelist::normalize_exe(&snap.exe_name);
        exe_to_pids.entry(key.clone()).or_default().push(snap.pid);
        exe_paths.entry(key.clone()).or_insert_with(|| snap.exe_path.clone());
        exe_display_names
            .entry(key)
            .or_insert_with(|| snap.exe_name.clone());
    }

    // Group visible user windows by normalized executable key
    let mut grouped_windows: HashMap<String, (u32, String, bool)> = HashMap::new();
    for win in windows {
        if win.pid == own_pid {
            continue;
        }
        let Some(psnap) = procs.get(&win.pid) else {
            continue;
        };
        let key = SafetyWhitelist::normalize_exe(&psnap.exe_name);
        // Skip Windows shell chrome hosts that don't represent user apps
        if key == "applicationframehost.exe"
            || key == "textinputhost.exe"
            || key == "shellexperiencehost.exe"
            || key == "startmenuexperiencehost.exe"
            || key == "searchhost.exe"
        {
            continue;
        }
        grouped_windows
            .entry(key)
            .and_modify(|entry| {
                // Prefer the foreground window's title & PID if multiple windows exist
                if win.is_foreground {
                    entry.0 = win.pid;
                    entry.1 = win.title.clone();
                    entry.2 = true;
                }
            })
            .or_insert((win.pid, win.title, win.is_foreground));
    }

    let mut observed = Vec::with_capacity(grouped_windows.len());
    for (exe_key, (primary_pid, title, _)) in grouped_windows {
        let pids = exe_to_pids
            .get(&exe_key)
            .cloned()
            .unwrap_or_else(|| vec![primary_pid]);
        let working_set_bytes: u64 = pids
            .iter()
            .filter_map(|pid| procs.get(pid))
            .map(|p| p.working_set_bytes)
            .sum();
        let exe_name = exe_display_names
            .get(&exe_key)
            .cloned()
            .unwrap_or_else(|| exe_key.clone());

        observed.push(ObservedApp {
            exe_key,
            exe_name,
            title,
            primary_pid,
            pids,
            working_set_bytes,
        });
    }

    (observed, pid_priorities, exe_paths)
}

fn apply_actions(
    actions: Vec<EngineAction>,
    sm: &mut FocusStateMachine,
    modified_pids: &Arc<RwLock<HashMap<u32, SavedProcessState>>>,
    session_reclaimed_bytes: &mut u64,
) {
    for action in actions {
        match action {
            EngineAction::Park { exe_key, pids, .. } => {
                let mut total_before = 0u64;
                let mut total_after = 0u64;
                let mut total_reclaimed = 0u64;

                for pid in pids {
                    if let Some(outcome) = win32::park_pid(pid) {
                        total_before = total_before.saturating_add(outcome.before_bytes);
                        total_after = total_after.saturating_add(outcome.after_bytes);
                        total_reclaimed = total_reclaimed.saturating_add(outcome.reclaimed_bytes);

                        let mut guard = modified_pids.write();
                        guard.entry(pid).or_insert(SavedProcessState {
                            original_priority: outcome.original_priority,
                        });
                    }
                }
                if total_before > 0 {
                    sm.record_trim_result(&exe_key, total_before, total_after);
                    *session_reclaimed_bytes =
                        session_reclaimed_bytes.saturating_add(total_reclaimed);
                }
            }
            EngineAction::Restore {
                pids,
                boost_priority,
                ..
            } => {
                for pid in pids {
                    let saved = if boost_priority {
                        let mut guard = modified_pids.write();
                        let entry = guard.entry(pid).or_insert_with(|| {
                            // Capture original priority before boosting
                            SavedProcessState {
                                original_priority: None,
                            }
                        });
                        entry.original_priority
                    } else {
                        modified_pids
                            .write()
                            .remove(&pid)
                            .and_then(|s| s.original_priority)
                    };
                    let _ = win32::restore_pid(pid, saved, boost_priority);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn publish_snapshot(
    sm: &FocusStateMachine,
    whitelist: &SafetyWhitelist,
    is_elevated: bool,
    memory: SystemMemoryStats,
    session_reclaimed_bytes: u64,
    pid_priorities: &HashMap<u32, u32>,
    exe_paths: &HashMap<String, String>,
    icon_cache: &mut HashMap<String, Option<String>>,
    modified_pids: &Arc<RwLock<HashMap<u32, SavedProcessState>>>,
    latest_snapshot: &Arc<RwLock<TelemetrySnapshot>>,
    on_snapshot: &Option<Arc<dyn Fn(&TelemetrySnapshot) + Send + Sync>>,
) {
    let now = Instant::now();
    let mut apps = Vec::with_capacity(sm.apps.len());
    let mut active_reclaimed_bytes = 0u64;
    let mut stasis_count = 0usize;

    for rec in sm.apps.values() {
        if rec.state == AppState::Parked {
            stasis_count += 1;
            active_reclaimed_bytes = active_reclaimed_bytes.saturating_add(rec.reclaimed_bytes);
        }

        let icon_data_url = icon_cache
            .entry(rec.exe_key.clone())
            .or_insert_with(|| {
                exe_paths
                    .get(&rec.exe_key)
                    .and_then(|p| win32::extract_icon_data_url(p))
            })
            .clone();

        let prio_val = pid_priorities.get(&rec.primary_pid).copied().unwrap_or(0);

        apps.push(AppTelemetry {
            exe_key: rec.exe_key.clone(),
            exe_name: rec.exe_name.clone(),
            title: rec.title.clone(),
            primary_pid: rec.primary_pid,
            pid_count: rec.pids.len(),
            state: rec.state,
            rule: rec.rule,
            protection_reason: rec.protection_reason,
            protection_label: rec.protection_reason.label().to_string(),
            hard_locked: whitelist.is_hard_locked(rec.primary_pid, &rec.exe_name),
            eco_qos_active: rec.eco_qos_active,
            boosted_active: rec.boosted_active,
            priority_label: win32::priority_label(prio_val).to_string(),
            working_set_bytes: rec.working_set_bytes,
            pre_trim_working_set_bytes: rec.pre_trim_working_set_bytes,
            reclaimed_bytes: rec.reclaimed_bytes,
            cooldown_remaining_secs: sm.cooldown_remaining_secs(rec, now),
            cooldown_total_secs: sm.config.cooldown_secs,
            last_park_trigger: rec.last_park_trigger,
            icon_data_url,
        });
    }

    // Deterministic sort: Focused first, then CoolingDown, Protected, Parked; tie-break by RAM desc
    apps.sort_by(|a, b| {
        let rank = |s: AppState| match s {
            AppState::Focused => 0,
            AppState::CoolingDown => 1,
            AppState::Protected => 2,
            AppState::Parked => 3,
        };
        rank(a.state)
            .cmp(&rank(b.state))
            .then_with(|| b.working_set_bytes.cmp(&a.working_set_bytes))
            .then_with(|| a.exe_key.cmp(&b.exe_key))
    });

    let snap = TelemetrySnapshot {
        enabled: sm.enabled,
        is_elevated,
        memory,
        config: sm.config.clone(),
        active_reclaimed_bytes,
        session_reclaimed_bytes,
        stasis_count,
        focused_exe: sm.focused_exe.clone(),
        apps,
        tracked_modified_pids: modified_pids.read().len(),
    };

    *latest_snapshot.write() = snap.clone();
    if let Some(cb) = on_snapshot {
        cb(&snap);
    }
}
