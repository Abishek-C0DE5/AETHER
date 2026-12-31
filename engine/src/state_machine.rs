use crate::whitelist::{AppRule, ProtectionReason, SafetyWhitelist};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Operating preset controlling cooldown duration, RAM pressure trigger, and focus priority boost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptimizerMode {
    /// 60s cooldown, 75% RAM threshold, gentle focus restoration.
    BalancedDev,
    /// 15s cooldown, 65% RAM threshold, immediate trim when pressure rises.
    AggressiveBoost,
    /// 10s cooldown, 60% RAM threshold, max focus priority (ABOVE_NORMAL) + park all non-essential.
    GamingHeavy,
}

impl OptimizerMode {
    pub fn default_config(self) -> OptimizerConfig {
        match self {
            OptimizerMode::BalancedDev => OptimizerConfig {
                mode: self,
                cooldown_secs: 60,
                ram_pressure_threshold_pct: 75,
                boost_focused_priority: false,
                park_immediately_on_heavy_focus: true,
            },
            OptimizerMode::AggressiveBoost => OptimizerConfig {
                mode: self,
                cooldown_secs: 15,
                ram_pressure_threshold_pct: 65,
                boost_focused_priority: true,
                park_immediately_on_heavy_focus: true,
            },
            OptimizerMode::GamingHeavy => OptimizerConfig {
                mode: self,
                cooldown_secs: 10,
                ram_pressure_threshold_pct: 60,
                boost_focused_priority: true,
                park_immediately_on_heavy_focus: true,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizerConfig {
    pub mode: OptimizerMode,
    /// Grace timer in seconds before an inactive background app is parked (prevents Alt+Tab stutter).
    pub cooldown_secs: u64,
    /// System RAM usage percentage (0-100) above which eligible background apps are parked immediately.
    pub ram_pressure_threshold_pct: u8,
    /// Whether focused apps receive ABOVE_NORMAL priority even if their rule is AUTO.
    pub boost_focused_priority: bool,
    /// When a user-designated BOOST ("Heavy Focus") app is focused, park eligible background apps immediately.
    pub park_immediately_on_heavy_focus: bool,
}

impl Default for OptimizerConfig {
    fn default() -> Self {
        OptimizerMode::BalancedDev.default_config()
    }
}

/// Lifecycle state of a tracked application group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppState {
    /// Currently holds foreground focus.
    Focused,
    /// Recently unfocused; counting down the grace/cooldown timer before parking.
    CoolingDown,
    /// Actively parked in Stasis (EcoQoS enabled, BELOW_NORMAL priority, working set trimmed).
    Parked,
    /// Protected by built-in safety whitelist or user PROTECT rule.
    Protected,
}

/// Snapshot of a single running application group fed into the state machine.
#[derive(Debug, Clone)]
pub struct ObservedApp {
    /// Lowercase normalized executable name (group key), e.g. "chrome.exe".
    pub exe_key: String,
    /// Display executable name, e.g. "chrome.exe".
    pub exe_name: String,
    /// Friendly window title (primary visible window).
    pub title: String,
    /// Primary window PID.
    pub primary_pid: u32,
    /// All PIDs belonging to this application group (e.g. main + renderers).
    pub pids: Vec<u32>,
    /// Current total working set bytes across all PIDs in the group.
    pub working_set_bytes: u64,
}

/// Explicit OS actions emitted by the state machine for the Win32 executor to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineAction {
    /// Park all PIDs of this app (EcoQoS ON, BELOW_NORMAL, EmptyWorkingSet).
    Park {
        exe_key: String,
        pids: Vec<u32>,
        reason: ParkTrigger,
    },
    /// Restore all PIDs of this app (EcoQoS OFF, restore original priority, optionally boost).
    Restore {
        exe_key: String,
        pids: Vec<u32>,
        boost_priority: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParkTrigger {
    CooldownExpired,
    RamPressure,
    HeavyFocusApp,
    BoostLaunch,
    Manual,
}

#[derive(Debug, Clone)]
pub struct TrackedAppRecord {
    pub exe_key: String,
    pub exe_name: String,
    pub title: String,
    pub primary_pid: u32,
    pub pids: Vec<u32>,
    pub state: AppState,
    pub rule: AppRule,
    pub protection_reason: ProtectionReason,
    pub last_focused_at: Instant,
    pub parked_at: Option<Instant>,
    pub eco_qos_active: bool,
    pub boosted_active: bool,
    pub working_set_bytes: u64,
    pub pre_trim_working_set_bytes: u64,
    pub reclaimed_bytes: u64,
    pub last_park_trigger: Option<ParkTrigger>,
}

/// Pure, deterministic cooldown & parking state machine.
pub struct FocusStateMachine {
    pub enabled: bool,
    pub config: OptimizerConfig,
    pub focused_exe: Option<String>,
    pub apps: HashMap<String, TrackedAppRecord>,
    /// Exe keys explicitly launched via Shift+Enter Boost Launch (auto-boosted once detected).
    pending_boost_launches: HashMap<String, Instant>,
}

impl FocusStateMachine {
    pub fn new(config: OptimizerConfig) -> Self {
        Self {
            enabled: true,
            config,
            focused_exe: None,
            apps: HashMap::new(),
            pending_boost_launches: HashMap::new(),
        }
    }

    pub fn set_mode(&mut self, mode: OptimizerMode) {
        self.config = mode.default_config();
    }

    pub fn update_config(&mut self, config: OptimizerConfig) {
        self.config = config;
    }

    /// Register an app launched via `Shift+Enter` Boost Mode.
    /// Immediately emits `Park` actions for all eligible non-focused background apps.
    pub fn trigger_boost_launch(
        &mut self,
        target_exe_hint: Option<&str>,
        whitelist: &SafetyWhitelist,
        now: Instant,
    ) -> Vec<EngineAction> {
        if let Some(hint) = target_exe_hint {
            let norm = SafetyWhitelist::normalize_exe(hint);
            if !norm.is_empty() {
                self.pending_boost_launches.insert(norm, now);
            }
        }
        if !self.enabled {
            return Vec::new();
        }
        let mut actions = Vec::new();
        for record in self.apps.values_mut() {
            let (rule, _) = whitelist.evaluate(record.primary_pid, &record.exe_name);
            if rule == AppRule::Protect {
                continue;
            }
            if self.focused_exe.as_deref() == Some(record.exe_key.as_str()) {
                // Even current foreground app is about to be backgrounded by the boost-launched app,
                // unless it matches the target hint.
                if let Some(hint) = target_exe_hint {
                    if SafetyWhitelist::normalize_exe(hint) == record.exe_key {
                        continue;
                    }
                }
            }
            if record.state != AppState::Parked && !record.pids.is_empty() {
                record.state = AppState::Parked;
                record.parked_at = Some(now);
                record.eco_qos_active = true;
                record.boosted_active = false;
                record.last_park_trigger = Some(ParkTrigger::BoostLaunch);
                actions.push(EngineAction::Park {
                    exe_key: record.exe_key.clone(),
                    pids: record.pids.clone(),
                    reason: ParkTrigger::BoostLaunch,
                });
            }
        }
        actions
    }

    /// Handles an instant focus switch event from `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`.
    pub fn on_focus_changed(
        &mut self,
        new_focused_exe: Option<String>,
        whitelist: &SafetyWhitelist,
        now: Instant,
    ) -> Vec<EngineAction> {
        let prev_focused = self.focused_exe.clone();
        if prev_focused == new_focused_exe {
            return Vec::new();
        }

        let mut actions = Vec::new();

        // Mark previously focused app as cooling down (unless protected)
        if let Some(prev_key) = prev_focused {
            if let Some(prev_rec) = self.apps.get_mut(&prev_key) {
                let (rule, reason) = whitelist.evaluate(prev_rec.primary_pid, &prev_rec.exe_name);
                prev_rec.rule = rule;
                prev_rec.protection_reason = reason;
                prev_rec.last_focused_at = now;
                if prev_rec.boosted_active {
                    prev_rec.boosted_active = false;
                    // Return boosted app back to normal priority while cooling down
                    if self.enabled && rule != AppRule::Protect {
                        actions.push(EngineAction::Restore {
                            exe_key: prev_rec.exe_key.clone(),
                            pids: prev_rec.pids.clone(),
                            boost_priority: false,
                        });
                    }
                }
                prev_rec.state = if rule == AppRule::Protect {
                    AppState::Protected
                } else {
                    AppState::CoolingDown
                };
            }
        }

        self.focused_exe = new_focused_exe.clone();

        // Check whether the newly focused app is a "Heavy Focus App" (rule == Boost or GamingHeavy mode or pending boost launch)
        let mut heavy_focus_active = false;

        if let Some(ref key) = new_focused_exe {
            // Expire old boost launch hints (> 30s)
            self.pending_boost_launches
                .retain(|_, ts| now.saturating_duration_since(*ts) <= Duration::from_secs(30));

            let is_pending_boost = self.pending_boost_launches.remove(key).is_some();

            if let Some(rec) = self.apps.get_mut(key) {
                let (rule, reason) = whitelist.evaluate(rec.primary_pid, &rec.exe_name);
                rec.rule = rule;
                rec.protection_reason = reason;
                rec.last_focused_at = now;

                let was_parked = rec.state == AppState::Parked || rec.eco_qos_active;
                let should_boost = self.enabled
                    && rule != AppRule::Protect
                    && (rule == AppRule::Boost
                        || is_pending_boost
                        || self.config.boost_focused_priority
                        || self.config.mode == OptimizerMode::GamingHeavy);

                heavy_focus_active = self.enabled
                    && self.config.park_immediately_on_heavy_focus
                    && (rule == AppRule::Boost
                        || is_pending_boost
                        || self.config.mode == OptimizerMode::GamingHeavy);

                rec.state = AppState::Focused;
                rec.parked_at = None;
                rec.reclaimed_bytes = 0;

                if self.enabled && (was_parked || should_boost) && rule != AppRule::Protect {
                    rec.eco_qos_active = false;
                    rec.boosted_active = should_boost;
                    actions.push(EngineAction::Restore {
                        exe_key: rec.exe_key.clone(),
                        pids: rec.pids.clone(),
                        boost_priority: should_boost,
                    });
                }
            }
        }

        // If a Heavy Focus App just gained focus, immediately park eligible background apps
        if heavy_focus_active {
            for rec in self.apps.values_mut() {
                if self.focused_exe.as_deref() == Some(rec.exe_key.as_str()) {
                    continue;
                }
                let (rule, reason) = whitelist.evaluate(rec.primary_pid, &rec.exe_name);
                rec.rule = rule;
                rec.protection_reason = reason;
                if rule == AppRule::Protect {
                    rec.state = AppState::Protected;
                    continue;
                }
                if rec.state != AppState::Parked && !rec.pids.is_empty() {
                    rec.state = AppState::Parked;
                    rec.parked_at = Some(now);
                    rec.eco_qos_active = true;
                    rec.boosted_active = false;
                    rec.last_park_trigger = Some(ParkTrigger::HeavyFocusApp);
                    actions.push(EngineAction::Park {
                        exe_key: rec.exe_key.clone(),
                        pids: rec.pids.clone(),
                        reason: ParkTrigger::HeavyFocusApp,
                    });
                }
            }
        }

        actions
    }

    /// Reconciles the current list of observed running windowed apps, evaluates cooldowns
    /// and RAM pressure threshold, and emits any needed `Park` or `Restore` actions.
    pub fn tick(
        &mut self,
        observed: Vec<ObservedApp>,
        system_ram_used_pct: u8,
        whitelist: &SafetyWhitelist,
        now: Instant,
    ) -> Vec<EngineAction> {
        let mut actions = Vec::new();
        let mut seen_keys = HashSet::with_capacity(observed.len());

        // 1. Upsert observed apps
        for obs in observed {
            seen_keys.insert(obs.exe_key.clone());
            let (rule, reason) = whitelist.evaluate(obs.primary_pid, &obs.exe_name);
            let is_focused = self.focused_exe.as_deref() == Some(obs.exe_key.as_str());

            match self.apps.get_mut(&obs.exe_key) {
                Some(rec) => {
                    rec.title = obs.title;
                    rec.primary_pid = obs.primary_pid;
                    rec.pids = obs.pids;
                    rec.working_set_bytes = obs.working_set_bytes;
                    rec.rule = rule;
                    rec.protection_reason = reason;

                    // If user switched rule to Protect while app was parked, restore it immediately!
                    if rule == AppRule::Protect {
                        if rec.state == AppState::Parked || rec.eco_qos_active || rec.boosted_active
                        {
                            rec.eco_qos_active = false;
                            rec.boosted_active = false;
                            rec.parked_at = None;
                            rec.reclaimed_bytes = 0;
                            actions.push(EngineAction::Restore {
                                exe_key: rec.exe_key.clone(),
                                pids: rec.pids.clone(),
                                boost_priority: false,
                            });
                        }
                        rec.state = if is_focused {
                            AppState::Focused
                        } else {
                            AppState::Protected
                        };
                    } else if is_focused {
                        rec.state = AppState::Focused;
                        rec.last_focused_at = now;
                    } else if rec.state == AppState::Protected {
                        // Rule was changed away from Protect -> start cooling down cleanly
                        rec.state = AppState::CoolingDown;
                        rec.last_focused_at = now;
                    }
                }
                None => {
                    let initial_state = if is_focused {
                        AppState::Focused
                    } else if rule == AppRule::Protect {
                        AppState::Protected
                    } else {
                        AppState::CoolingDown
                    };

                    // Check if newly appeared app matches a pending Shift+Enter boost launch
                    let is_pending_boost = self.pending_boost_launches.remove(&obs.exe_key).is_some();

                    let mut rec = TrackedAppRecord {
                        exe_key: obs.exe_key.clone(),
                        exe_name: obs.exe_name,
                        title: obs.title,
                        primary_pid: obs.primary_pid,
                        pids: obs.pids.clone(),
                        state: initial_state,
                        rule,
                        protection_reason: reason,
                        last_focused_at: now,
                        parked_at: None,
                        eco_qos_active: false,
                        boosted_active: false,
                        working_set_bytes: obs.working_set_bytes,
                        pre_trim_working_set_bytes: obs.working_set_bytes,
                        reclaimed_bytes: 0,
                        last_park_trigger: None,
                    };

                    if is_pending_boost && self.enabled && rule != AppRule::Protect {
                        rec.boosted_active = true;
                        rec.state = AppState::Focused;
                        actions.push(EngineAction::Restore {
                            exe_key: rec.exe_key.clone(),
                            pids: obs.pids,
                            boost_priority: true,
                        });
                    }

                    self.apps.insert(obs.exe_key, rec);
                }
            }
        }

        // 2. Prune apps that are no longer running
        self.apps.retain(|k, _| seen_keys.contains(k));

        if !self.enabled {
            return actions;
        }

        // 3. Evaluate cooldown & RAM pressure triggers
        let cooldown = Duration::from_secs(self.config.cooldown_secs);
        let under_ram_pressure = system_ram_used_pct >= self.config.ram_pressure_threshold_pct;
        let heavy_focus_active = self.config.park_immediately_on_heavy_focus
            && self
                .focused_exe
                .as_deref()
                .and_then(|k| self.apps.get(k))
                .map(|r| {
                    r.rule == AppRule::Boost || self.config.mode == OptimizerMode::GamingHeavy
                })
                .unwrap_or(false);

        for rec in self.apps.values_mut() {
            if rec.state != AppState::CoolingDown || rec.rule == AppRule::Protect {
                continue;
            }
            if self.focused_exe.as_deref() == Some(rec.exe_key.as_str()) {
                rec.state = AppState::Focused;
                continue;
            }
            if rec.pids.is_empty() {
                continue;
            }

            let elapsed = now.saturating_duration_since(rec.last_focused_at);
            let trigger = if under_ram_pressure {
                Some(ParkTrigger::RamPressure)
            } else if heavy_focus_active {
                Some(ParkTrigger::HeavyFocusApp)
            } else if elapsed >= cooldown {
                Some(ParkTrigger::CooldownExpired)
            } else {
                None
            };

            if let Some(reason) = trigger {
                rec.state = AppState::Parked;
                rec.parked_at = Some(now);
                rec.eco_qos_active = true;
                rec.boosted_active = false;
                rec.last_park_trigger = Some(reason);
                actions.push(EngineAction::Park {
                    exe_key: rec.exe_key.clone(),
                    pids: rec.pids.clone(),
                    reason,
                });
            }
        }

        actions
    }

    /// Manually park a specific app right now (ignores cooldown; still respects critical OS lock).
    pub fn manual_park(
        &mut self,
        exe_key: &str,
        whitelist: &SafetyWhitelist,
        now: Instant,
    ) -> Option<EngineAction> {
        let key = SafetyWhitelist::normalize_exe(exe_key);
        let rec = self.apps.get_mut(&key)?;
        if whitelist.is_hard_locked(rec.primary_pid, &rec.exe_name) {
            return None;
        }
        rec.state = AppState::Parked;
        rec.parked_at = Some(now);
        rec.eco_qos_active = true;
        rec.boosted_active = false;
        rec.last_park_trigger = Some(ParkTrigger::Manual);
        Some(EngineAction::Park {
            exe_key: rec.exe_key.clone(),
            pids: rec.pids.clone(),
            reason: ParkTrigger::Manual,
        })
    }

    /// Manually restore a specific parked app right now.
    pub fn manual_restore(&mut self, exe_key: &str, now: Instant) -> Option<EngineAction> {
        let key = SafetyWhitelist::normalize_exe(exe_key);
        let rec = self.apps.get_mut(&key)?;
        rec.state = if self.focused_exe.as_deref() == Some(key.as_str()) {
            AppState::Focused
        } else if rec.rule == AppRule::Protect {
            AppState::Protected
        } else {
            AppState::CoolingDown
        };
        rec.last_focused_at = now;
        rec.parked_at = None;
        rec.eco_qos_active = false;
        rec.reclaimed_bytes = 0;
        Some(EngineAction::Restore {
            exe_key: rec.exe_key.clone(),
            pids: rec.pids.clone(),
            boost_priority: rec.rule == AppRule::Boost
                && self.focused_exe.as_deref() == Some(key.as_str()),
        })
    }

    /// Records the exact real Win32 before/after working-set delta measured after a Park operation.
    pub fn record_trim_result(
        &mut self,
        exe_key: &str,
        before_bytes: u64,
        after_bytes: u64,
    ) {
        if let Some(rec) = self.apps.get_mut(exe_key) {
            rec.pre_trim_working_set_bytes = before_bytes;
            rec.working_set_bytes = after_bytes;
            rec.reclaimed_bytes = before_bytes.saturating_sub(after_bytes);
        }
    }

    /// Computes remaining cooldown seconds for a cooling-down app.
    pub fn cooldown_remaining_secs(&self, rec: &TrackedAppRecord, now: Instant) -> u64 {
        if rec.state != AppState::CoolingDown {
            return 0;
        }
        let elapsed = now.saturating_duration_since(rec.last_focused_at).as_secs();
        self.config.cooldown_secs.saturating_sub(elapsed)
    }

    /// Marks all parked/boosted apps as cleanly restored when AETHER enters Standby.
    pub fn mark_all_standby(&mut self, now: Instant) {
        self.enabled = false;
        for rec in self.apps.values_mut() {
            rec.eco_qos_active = false;
            rec.boosted_active = false;
            rec.parked_at = None;
            rec.reclaimed_bytes = 0;
            rec.last_focused_at = now;
            if rec.state == AppState::Parked {
                rec.state = if rec.rule == AppRule::Protect {
                    AppState::Protected
                } else {
                    AppState::CoolingDown
                };
            }
        }
    }
}
