import React from 'react';
import {
  Cpu,
  Minus,
  Power,
  Search,
  Shield,
  ShieldAlert,
  Sparkles,
  X,
  Zap,
} from 'lucide-react';
import { api } from '../api';
import { formatBytes, formatMB, TelemetrySnapshot } from '../types';

interface TopHudStripProps {
  snapshot: TelemetrySnapshot;
  onTogglePower: () => void;
  onOpenLauncher: () => void;
}

export const TopHudStrip: React.FC<TopHudStripProps> = ({
  snapshot,
  onTogglePower,
  onOpenLauncher,
}) => {
  const ramPct = snapshot.memory.load_percent;
  const radius = 21;
  const circumference = 2 * Math.PI * radius;
  const dashOffset = circumference - (ramPct / 100) * circumference;

  const ramColor =
    ramPct >= snapshot.config.ram_pressure_threshold_pct
      ? '#F59E0B'
      : ramPct >= 65
        ? '#8B5CF6'
        : '#00F0FF';

  return (
    <header className="w-full shrink-0 flex flex-col gap-2.5 px-4 pt-3 pb-2 z-20">
      {/* Slim custom window drag bar */}
      <div
        data-tauri-drag-region
        className="flex items-center justify-between gap-3 select-none"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-2.5 pointer-events-none"
        >
          <div className="relative flex items-center justify-center w-8 h-8 rounded-lg bg-slate-950/90 border border-cyan-400/35 glow-cyan overflow-hidden">
            <img
              src="/logo.png"
              alt="AETHER"
              className={`w-7 h-7 object-contain transition-opacity ${
                snapshot.enabled ? 'opacity-100' : 'opacity-45 grayscale'
              }`}
            />
          </div>
          <div className="flex items-baseline gap-2">
            <span className="text-sm font-bold tracking-[0.26em] text-white">
              AETHER
            </span>
            <span className="text-[10px] font-mono-tech tracking-widest uppercase text-cyan-300/70">
              FOCUS CORE v0.1
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {/* Admin / Standard privilege indicator */}
          <div
            title={
              snapshot.is_elevated
                ? 'Running with Administrator privileges — can optimize elevated & standard apps'
                : 'Running as Standard User — optimizes your user apps cleanly (Run as Admin to also trim elevated processes)'
            }
            className={`hidden sm:flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[10px] font-mono-tech tracking-wider border ${
              snapshot.is_elevated
                ? 'bg-emerald-500/10 border-emerald-400/30 text-emerald-300'
                : 'bg-slate-800/70 border-slate-600/40 text-slate-300'
            }`}
          >
            {snapshot.is_elevated ? (
              <Shield className="w-3 h-3 text-emerald-400" />
            ) : (
              <ShieldAlert className="w-3 h-3 text-amber-400" />
            )}
            <span>{snapshot.is_elevated ? 'ELEVATED' : 'STANDARD'}</span>
          </div>

          {/* Alt+Space Launcher Pill */}
          <button
            onClick={onOpenLauncher}
            className="flex items-center gap-2 px-3 py-1 rounded-full bg-slate-900/80 hover:bg-cyan-500/15 border border-cyan-400/25 hover:border-cyan-400/50 text-xs text-slate-200 transition-all cursor-pointer"
            title="Open Instant Launcher (Alt + Space)"
          >
            <Search className="w-3.5 h-3.5 text-cyan-300" />
            <span className="hidden md:inline text-[11px] font-medium">
              Launcher
            </span>
            <kbd className="px-1.5 py-0.5 text-[10px] font-mono-tech rounded bg-slate-800/90 text-cyan-300 border border-cyan-400/20">
              Alt+Space
            </kbd>
          </button>

          {/* Window controls */}
          <button
            onClick={() => api.minimizeWindow()}
            className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-white/10 transition-colors cursor-pointer"
            title="Minimize"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => api.hideToTray()}
            className="p-1.5 rounded-lg text-slate-400 hover:text-cyan-300 hover:bg-cyan-500/15 transition-colors cursor-pointer"
            title="Minimize to System Tray (AETHER keeps running silently)"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Main Top Telemetry Strip */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-2.5">
        {/* 1. Total RAM Animated Gauge */}
        <div className="glass-panel rounded-xl px-3.5 py-2.5 flex items-center gap-3">
          <div className="relative w-12 h-12 shrink-0 flex items-center justify-center">
            <svg className="w-12 h-12 -rotate-90" viewBox="0 0 52 52">
              <circle
                cx="26"
                cy="26"
                r={radius}
                fill="none"
                stroke="rgba(148, 163, 184, 0.14)"
                strokeWidth="4"
              />
              <circle
                cx="26"
                cy="26"
                r={radius}
                fill="none"
                stroke={ramColor}
                strokeWidth="4"
                strokeLinecap="round"
                strokeDasharray={circumference}
                strokeDashoffset={dashOffset}
                style={{
                  transition: 'stroke-dashoffset 0.55s ease, stroke 0.4s ease',
                  filter: `drop-shadow(0 0 6px ${ramColor})`,
                }}
              />
            </svg>
            <span className="absolute text-[11px] font-bold font-mono-tech text-white">
              {ramPct}%
            </span>
          </div>
          <div className="min-w-0">
            <div className="text-[10px] uppercase tracking-[0.14em] text-slate-400 flex items-center gap-1">
              <Cpu className="w-3 h-3 text-cyan-400" />
              <span>Total RAM</span>
            </div>
            <div className="text-sm font-semibold font-mono-tech text-white truncate">
              {formatBytes(snapshot.memory.used_bytes)}{' '}
              <span className="text-slate-400 font-normal text-xs">
                / {formatBytes(snapshot.memory.total_bytes)}
              </span>
            </div>
            <div className="text-[10px] font-mono-tech text-slate-400">
              Trigger ≥ {snapshot.config.ram_pressure_threshold_pct}%
            </div>
          </div>
        </div>

        {/* 2. RAM Reclaimed by AETHER */}
        <div className="glass-panel rounded-xl px-3.5 py-2.5 flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="text-[10px] uppercase tracking-[0.14em] text-slate-400 flex items-center gap-1">
              <Sparkles className="w-3 h-3 text-emerald-400" />
              <span>RAM Reclaimed</span>
            </div>
            <div className="text-lg font-bold font-mono-tech text-emerald-300 tracking-tight leading-tight mt-0.5">
              {formatMB(snapshot.active_reclaimed_bytes)}
            </div>
            <div className="text-[10px] font-mono-tech text-slate-400 truncate">
              Session: {formatMB(snapshot.session_reclaimed_bytes)}
            </div>
          </div>
          <div className="w-9 h-9 rounded-lg bg-emerald-500/10 border border-emerald-400/25 flex items-center justify-center shrink-0 glow-emerald">
            <Zap className="w-4 h-4 text-emerald-300" />
          </div>
        </div>

        {/* 3. Apps in Stasis */}
        <div className="glass-panel rounded-xl px-3.5 py-2.5 flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="text-[10px] uppercase tracking-[0.14em] text-slate-400">
              Apps in Stasis
            </div>
            <div className="flex items-baseline gap-2 mt-0.5">
              <span className="text-lg font-bold font-mono-tech text-violet-300 leading-tight">
                {snapshot.stasis_count}
              </span>
              <span className="text-[11px] font-mono-tech text-slate-400">
                / {snapshot.apps.length} tracked
              </span>
            </div>
            <div className="text-[10px] font-mono-tech text-slate-400 truncate">
              {snapshot.tracked_modified_pids} PIDs guarded for restore
            </div>
          </div>
          <div className="flex flex-col items-end gap-1 shrink-0">
            <span className="px-2 py-0.5 rounded-full text-[9px] font-mono-tech uppercase tracking-wider bg-violet-500/15 border border-violet-400/30 text-violet-200">
              EcoQoS
            </span>
          </div>
        </div>

        {/* 4. Master Core Power Switch */}
        <button
          onClick={onTogglePower}
          className={`rounded-xl px-3.5 py-2.5 flex items-center justify-between gap-3 transition-all duration-300 cursor-pointer border text-left ${
            snapshot.enabled
              ? 'bg-gradient-to-r from-cyan-500/18 via-cyan-500/10 to-violet-500/18 border-cyan-400/45 glow-cyan hover:border-cyan-300/70'
              : 'bg-slate-900/75 border-slate-700/60 hover:border-slate-500/70'
          }`}
        >
          <div className="min-w-0">
            <div className="text-[10px] uppercase tracking-[0.14em] text-slate-400">
              Master Core
            </div>
            <div
              className={`text-sm font-bold tracking-[0.18em] mt-0.5 ${
                snapshot.enabled ? 'text-cyan-200' : 'text-slate-400'
              }`}
            >
              {snapshot.enabled ? 'ENGAGED' : 'STANDBY'}
            </div>
            <div className="text-[10px] text-slate-400 truncate">
              {snapshot.enabled
                ? 'Zero-polling focus hook active'
                : 'All apps cleanly restored'}
            </div>
          </div>
          <div
            className={`w-10 h-10 rounded-full flex items-center justify-center transition-all shrink-0 border ${
              snapshot.enabled
                ? 'bg-cyan-400/20 border-cyan-300/70 text-cyan-200 shadow-[0_0_20px_rgba(0,240,255,0.45)]'
                : 'bg-slate-800 border-slate-600 text-slate-500'
            }`}
          >
            <Power className="w-4 h-4" />
          </div>
        </button>
      </div>
    </header>
  );
};
