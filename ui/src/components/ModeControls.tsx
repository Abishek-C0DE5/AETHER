import React, { useEffect, useState } from 'react';
import {
  FolderPlus,
  Gamepad2,
  Gauge,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
  X,
  Zap,
} from 'lucide-react';
import { api } from '../api';
import { OptimizerConfig, OptimizerMode } from '../types';

interface ModeControlsProps {
  config: OptimizerConfig;
  onSelectMode: (mode: OptimizerMode) => void;
  onUpdateConfig: (cfg: OptimizerConfig) => void;
}

const PRESETS: {
  id: OptimizerMode;
  title: string;
  subtitle: string;
  icon: React.FC<{ className?: string }>;
  accent: string;
}[] = [
  {
    id: 'balanced_dev',
    title: 'Balanced Dev',
    subtitle: '60s grace · 75% RAM',
    icon: Gauge,
    accent: 'from-cyan-500/20 to-cyan-500/5 border-cyan-400/50 text-cyan-200',
  },
  {
    id: 'aggressive_boost',
    title: 'Aggressive Boost',
    subtitle: '15s grace · Immediate trim',
    icon: Zap,
    accent:
      'from-violet-500/25 to-violet-500/5 border-violet-400/55 text-violet-200',
  },
  {
    id: 'gaming_heavy',
    title: 'Gaming / Heavy',
    subtitle: 'Max priority · Park all idle',
    icon: Gamepad2,
    accent:
      'from-emerald-500/25 to-emerald-500/5 border-emerald-400/55 text-emerald-200',
  },
];

export const ModeControls: React.FC<ModeControlsProps> = ({
  config,
  onSelectMode,
  onUpdateConfig,
}) => {
  const [tuningOpen, setTuningOpen] = useState(false);
  const [devFolders, setDevFolders] = useState<string[]>([]);
  const [newFolder, setNewFolder] = useState('');
  const [folderError, setFolderError] = useState<string | null>(null);
  const [reindexing, setReindexing] = useState(false);
  const [indexedCount, setIndexedCount] = useState<number | null>(null);

  useEffect(() => {
    if (tuningOpen) {
      api.getDevFolders().then(setDevFolders).catch(() => {});
    }
  }, [tuningOpen]);

  const handleAddFolder = async () => {
    if (!newFolder.trim()) return;
    setFolderError(null);
    try {
      const updated = await api.addDevFolder(newFolder.trim());
      setDevFolders(updated);
      setNewFolder('');
      setReindexing(true);
      const count = await api.reindexLauncher();
      setIndexedCount(count);
    } catch (e) {
      setFolderError(String(e));
    } finally {
      setReindexing(false);
    }
  };

  const handleRemoveFolder = async (folder: string) => {
    try {
      const updated = await api.removeDevFolder(folder);
      setDevFolders(updated);
      const count = await api.reindexLauncher();
      setIndexedCount(count);
    } catch {
      // ignore
    }
  };

  const handleReindex = async () => {
    setReindexing(true);
    try {
      const count = await api.reindexLauncher();
      setIndexedCount(count);
    } finally {
      setReindexing(false);
    }
  };

  return (
    <>
      <div className="shrink-0 px-4 pb-3 pt-1 flex flex-wrap items-center justify-between gap-2.5">
        {/* 3 Clean Mode Preset Pills */}
        <div className="flex flex-wrap items-center gap-2">
          {PRESETS.map((preset) => {
            const Icon = preset.icon;
            const active = config.mode === preset.id;
            return (
              <button
                key={preset.id}
                onClick={() => onSelectMode(preset.id)}
                className={`flex items-center gap-2.5 px-3.5 py-2 rounded-xl border transition-all cursor-pointer text-left ${
                  active
                    ? `bg-gradient-to-r ${preset.accent} shadow-[0_0_20px_rgba(0,240,255,0.12)]`
                    : 'bg-slate-900/60 border-slate-700/50 text-slate-300 hover:border-slate-500/70 hover:bg-slate-800/60'
                }`}
              >
                <Icon className="w-4 h-4 shrink-0" />
                <div>
                  <div className="text-xs font-semibold leading-tight">
                    {preset.title}
                  </div>
                  <div className="text-[10px] font-mono-tech opacity-75">
                    {preset.subtitle}
                  </div>
                </div>
              </button>
            );
          })}
        </div>

        {/* Fine-Tuning & Launcher Folders Button */}
        <button
          onClick={() => setTuningOpen(true)}
          className="flex items-center gap-2 px-3.5 py-2 rounded-xl glass-panel hover:border-cyan-400/45 text-xs text-slate-200 transition-all cursor-pointer"
        >
          <SlidersHorizontal className="w-3.5 h-3.5 text-cyan-300" />
          <span>Tune & Dev Folders</span>
          <span className="font-mono-tech text-[10px] text-cyan-300/80">
            {config.cooldown_secs}s / {config.ram_pressure_threshold_pct}%
          </span>
        </button>
      </div>

      {/* Tuning & Dev Folders Modal */}
      {tuningOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-sm p-4">
          <div className="w-full max-w-md rounded-2xl glass-panel-violet p-5 text-slate-100">
            <div className="flex items-center justify-between mb-4">
              <div>
                <h2 className="text-sm font-bold tracking-wider uppercase text-white">
                  Core Tuning & Launcher Index
                </h2>
                <p className="text-[11px] text-slate-400">
                  Adjust real Win32 cooldown triggers and Dev Folders for Alt+Space
                </p>
              </div>
              <button
                onClick={() => setTuningOpen(false)}
                className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-white/10 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="space-y-4">
              {/* Cooldown Slider */}
              <div>
                <div className="flex justify-between text-xs mb-1">
                  <span className="text-slate-300">Alt+Tab Grace Cooldown</span>
                  <span className="font-mono-tech text-cyan-300">
                    {config.cooldown_secs}s
                  </span>
                </div>
                <input
                  type="range"
                  min={5}
                  max={180}
                  step={5}
                  value={config.cooldown_secs}
                  onChange={(e) =>
                    onUpdateConfig({
                      ...config,
                      cooldown_secs: Number(e.target.value),
                    })
                  }
                  className="w-full accent-cyan-400 cursor-pointer"
                />
              </div>

              {/* RAM Pressure Slider */}
              <div>
                <div className="flex justify-between text-xs mb-1">
                  <span className="text-slate-300">
                    Immediate Park RAM Pressure Threshold
                  </span>
                  <span className="font-mono-tech text-violet-300">
                    {config.ram_pressure_threshold_pct}%
                  </span>
                </div>
                <input
                  type="range"
                  min={50}
                  max={95}
                  step={5}
                  value={config.ram_pressure_threshold_pct}
                  onChange={(e) =>
                    onUpdateConfig({
                      ...config,
                      ram_pressure_threshold_pct: Number(e.target.value),
                    })
                  }
                  className="w-full accent-violet-400 cursor-pointer"
                />
              </div>

              {/* Toggles */}
              <div className="flex items-center justify-between py-2 border-t border-white/10">
                <div>
                  <div className="text-xs font-medium text-slate-200">
                    Boost Focused Window Priority
                  </div>
                  <div className="text-[10px] text-slate-400">
                    Grant ABOVE_NORMAL priority + HighQoS to focused window
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.boost_focused_priority}
                  onChange={(e) =>
                    onUpdateConfig({
                      ...config,
                      boost_focused_priority: e.target.checked,
                    })
                  }
                  className="w-4 h-4 accent-cyan-400 cursor-pointer"
                />
              </div>

              {/* Dev Folders for Alt+Space Launcher */}
              <div className="pt-2 border-t border-white/10">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-semibold text-slate-200">
                    Launcher Dev Folders
                  </span>
                  <button
                    onClick={handleReindex}
                    disabled={reindexing}
                    className="flex items-center gap-1 text-[10px] font-mono-tech text-cyan-300 hover:text-cyan-200 cursor-pointer"
                  >
                    <RefreshCw
                      className={`w-3 h-3 ${reindexing ? 'animate-spin' : ''}`}
                    />
                    <span>
                      {reindexing
                        ? 'Indexing...'
                        : indexedCount !== null
                          ? `${indexedCount} indexed`
                          : 'Re-index Now'}
                    </span>
                  </button>
                </div>

                <div className="flex gap-1.5">
                  <input
                    type="text"
                    placeholder="C:\Users\you\Projects"
                    value={newFolder}
                    onChange={(e) => setNewFolder(e.target.value)}
                    onKeyDown={(e) => e.key === 'Enter' && handleAddFolder()}
                    className="flex-1 px-2.5 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700 text-xs text-white placeholder:text-slate-500 focus:outline-none focus:border-cyan-400"
                  />
                  <button
                    onClick={handleAddFolder}
                    className="px-3 py-1.5 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-400/40 text-cyan-200 text-xs font-medium flex items-center gap-1 cursor-pointer"
                  >
                    <FolderPlus className="w-3.5 h-3.5" />
                    <span>Add</span>
                  </button>
                </div>
                {folderError && (
                  <p className="text-[10px] text-amber-400 mt-1">{folderError}</p>
                )}

                <div className="mt-2 max-h-28 overflow-y-auto space-y-1">
                  {devFolders.length === 0 ? (
                    <div className="text-[10px] text-slate-500 italic">
                      No custom dev folders added yet. Start Menu, Steam, and Epic apps are indexed automatically.
                    </div>
                  ) : (
                    devFolders.map((folder) => (
                      <div
                        key={folder}
                        className="flex items-center justify-between gap-2 px-2.5 py-1 rounded-lg bg-slate-950/60 border border-white/5 text-[11px] font-mono-tech text-slate-300"
                      >
                        <span className="truncate">{folder}</span>
                        <button
                          onClick={() => handleRemoveFolder(folder)}
                          className="text-slate-500 hover:text-rose-400 cursor-pointer"
                        >
                          <Trash2 className="w-3 h-3" />
                        </button>
                      </div>
                    ))
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}
    </>
  );
};
