//! AETHER Core Engine (`aether-engine`)
//!
//! Modular native Windows Win32 focus-aware RAM & CPU optimizer and ultra-fast app launcher.

pub mod daemon;
pub mod focus_hook;
pub mod launcher;
pub mod state_machine;
pub mod whitelist;
pub mod win32;

pub use daemon::{AetherDaemon, AppTelemetry, TelemetrySnapshot};
pub use launcher::{LauncherCategory, LauncherIndex, LauncherItem, SearchResponse};
pub use state_machine::{
    AppState, EngineAction, FocusStateMachine, ObservedApp, OptimizerConfig, OptimizerMode,
    ParkTrigger,
};
pub use whitelist::{AppRule, ProtectionReason, SafetyWhitelist};
pub use win32::SystemMemoryStats;
