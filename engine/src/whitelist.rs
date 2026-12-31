use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// User-configurable 3-state rule for any application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum AppRule {
    /// Always prioritize when active (ABOVE_NORMAL + HighQoS) and trigger aggressive background parking as a Heavy Focus App.
    Boost,
    /// Managed automatically by AETHER cooldown & RAM pressure rules.
    Auto,
    /// Never park, throttle, or trim this application.
    Protect,
}

/// Reason why a process is protected or classified by the safety whitelist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionReason {
    /// Kernel / critical Windows OS component or AETHER itself; cannot be overridden.
    CriticalSystem,
    /// Security / Antivirus software; protected by default.
    Security,
    /// Active audio, streaming, or voice communication app; protected by default.
    AudioAndComms,
    /// Compiler, build tool, container, or dev runtime; protected by default.
    DevRuntime,
    /// Explicitly protected by user rule.
    UserProtected,
    /// Not protected; eligible for automated management.
    None,
}

impl ProtectionReason {
    pub fn label(&self) -> &'static str {
        match self {
            ProtectionReason::CriticalSystem => "Critical OS",
            ProtectionReason::Security => "Security / AV",
            ProtectionReason::AudioAndComms => "Audio / Comms",
            ProtectionReason::DevRuntime => "Dev Runtime",
            ProtectionReason::UserProtected => "User Protected",
            ProtectionReason::None => "Managed",
        }
    }
}

/// Built-in safety whitelist + user rule overrides.
#[derive(Debug, Clone)]
pub struct SafetyWhitelist {
    critical_system: HashSet<&'static str>,
    security_apps: HashSet<&'static str>,
    audio_and_comms: HashSet<&'static str>,
    dev_runtimes: HashSet<&'static str>,
    /// Keyed by lowercase executable name (e.g. "spotify.exe").
    user_overrides: HashMap<String, AppRule>,
    own_pid: u32,
}

impl SafetyWhitelist {
    pub fn new(own_pid: u32) -> Self {
        let critical_system: HashSet<&'static str> = [
            "system",
            "registry",
            "idle",
            "system idle process",
            "memory compression",
            "smss.exe",
            "csrss.exe",
            "wininit.exe",
            "services.exe",
            "lsass.exe",
            "lsaiso.exe",
            "svchost.exe",
            "winlogon.exe",
            "dwm.exe",
            "explorer.exe",
            "fontdrvhost.exe",
            "sihost.exe",
            "taskhostw.exe",
            "ctfmon.exe",
            "conhost.exe",
            "runtimebroker.exe",
            "searchhost.exe",
            "startmenuexperiencehost.exe",
            "shellexperiencehost.exe",
            "textinputhost.exe",
            "applicationframehost.exe",
            "audiodg.exe",
            "spoolsv.exe",
            "wudfhost.exe",
            "dashost.exe",
            "dllhost.exe",
            "wmiprvse.exe",
            "msdtc.exe",
            "searchindexer.exe",
            "taskmgr.exe",
            "perfmon.exe",
            "mmc.exe",
            "ntoskrnl.exe",
            "aether.exe",
            "aether-app.exe",
        ]
        .into_iter()
        .collect();

        let security_apps: HashSet<&'static str> = [
            "msmpeng.exe",
            "mpdefendercoreservice.exe",
            "nissrv.exe",
            "securityhealthservice.exe",
            "securityhealthsystray.exe",
            "smartscreen.exe",
            "avp.exe",
            "avpui.exe",
            "avgui.exe",
            "avastui.exe",
            "bdagent.exe",
            "ekrn.exe",
            "mbamservice.exe",
            "csfalconservice.exe",
            "sentinelagent.exe",
        ]
        .into_iter()
        .collect();

        let audio_and_comms: HashSet<&'static str> = [
            "obs64.exe",
            "obs32.exe",
            "obs.exe",
            "streamlabs obs.exe",
            "spotify.exe",
            "discord.exe",
            "discordptb.exe",
            "discordcanary.exe",
            "teams.exe",
            "ms-teams.exe",
            "zoom.exe",
            "voicemeeter.exe",
            "voicemeeterpro.exe",
            "voicemeeter8.exe",
            "audacity.exe",
            "nvidia broadcast.exe",
            "rtxvoice.exe",
            "tidal.exe",
            "foobar2000.exe",
            "vlc.exe",
        ]
        .into_iter()
        .collect();

        let dev_runtimes: HashSet<&'static str> = [
            "node.exe",
            "cargo.exe",
            "rustc.exe",
            "rust-analyzer.exe",
            "ffmpeg.exe",
            "ffprobe.exe",
            "docker.exe",
            "dockerd.exe",
            "com.docker.backend.exe",
            "vmmem",
            "vmmemwsl",
            "wsl.exe",
            "wslhost.exe",
            "blood.exe",
            "clang.exe",
            "clang++.exe",
            "cl.exe",
            "link.exe",
            "lld-link.exe",
            "msbuild.exe",
            "javac.exe",
            "java.exe",
            "gradle.exe",
            "go.exe",
            "python.exe",
            "pythonw.exe",
            "pytest.exe",
            "deno.exe",
            "bun.exe",
            "git.exe",
            "esbuild.exe",
            "tsc.exe",
            "vite.exe",
        ]
        .into_iter()
        .collect();

        Self {
            critical_system,
            security_apps,
            audio_and_comms,
            dev_runtimes,
            user_overrides: HashMap::new(),
            own_pid,
        }
    }

    pub fn normalize_exe(exe_name: &str) -> String {
        exe_name.trim().to_ascii_lowercase()
    }

    /// Returns true if the process is hard-locked as a critical OS process or AETHER itself.
    pub fn is_hard_locked(&self, pid: u32, exe_name: &str) -> bool {
        if pid <= 4 || pid == self.own_pid {
            return true;
        }
        let norm = Self::normalize_exe(exe_name);
        self.critical_system.contains(norm.as_str())
    }

    /// Returns the built-in classification before applying user overrides.
    pub fn builtin_reason(&self, pid: u32, exe_name: &str) -> ProtectionReason {
        if self.is_hard_locked(pid, exe_name) {
            return ProtectionReason::CriticalSystem;
        }
        let norm = Self::normalize_exe(exe_name);
        if self.security_apps.contains(norm.as_str()) {
            return ProtectionReason::Security;
        }
        if self.audio_and_comms.contains(norm.as_str()) {
            return ProtectionReason::AudioAndComms;
        }
        if self.dev_runtimes.contains(norm.as_str()) {
            return ProtectionReason::DevRuntime;
        }
        ProtectionReason::None
    }

    /// Sets a user override rule for an executable name.
    /// Hard-locked critical OS processes cannot be downgraded from Protect.
    pub fn set_rule(&mut self, exe_name: &str, rule: AppRule) -> AppRule {
        let norm = Self::normalize_exe(exe_name);
        if self.critical_system.contains(norm.as_str()) {
            return AppRule::Protect;
        }
        self.user_overrides.insert(norm, rule);
        rule
    }

    pub fn remove_rule(&mut self, exe_name: &str) {
        let norm = Self::normalize_exe(exe_name);
        self.user_overrides.remove(&norm);
    }

    pub fn all_user_rules(&self) -> &HashMap<String, AppRule> {
        &self.user_overrides
    }

    pub fn load_user_rules(&mut self, rules: HashMap<String, AppRule>) {
        self.user_overrides.clear();
        for (exe, rule) in rules {
            self.set_rule(&exe, rule);
        }
    }

    /// Resolves the effective rule and protection reason for a running process.
    pub fn evaluate(&self, pid: u32, exe_name: &str) -> (AppRule, ProtectionReason) {
        if self.is_hard_locked(pid, exe_name) {
            return (AppRule::Protect, ProtectionReason::CriticalSystem);
        }
        let norm = Self::normalize_exe(exe_name);
        if let Some(&override_rule) = self.user_overrides.get(&norm) {
            let reason = match override_rule {
                AppRule::Protect => {
                    let builtin = self.builtin_reason(pid, exe_name);
                    if builtin != ProtectionReason::None {
                        builtin
                    } else {
                        ProtectionReason::UserProtected
                    }
                }
                _ => ProtectionReason::None,
            };
            return (override_rule, reason);
        }
        let builtin = self.builtin_reason(pid, exe_name);
        if builtin != ProtectionReason::None {
            (AppRule::Protect, builtin)
        } else {
            (AppRule::Auto, ProtectionReason::None)
        }
    }

    /// Convenience helper: returns true if this process must NOT be parked/trimmed.
    pub fn is_protected(&self, pid: u32, exe_name: &str) -> bool {
        let (rule, _) = self.evaluate(pid, exe_name);
        rule == AppRule::Protect
    }
}
