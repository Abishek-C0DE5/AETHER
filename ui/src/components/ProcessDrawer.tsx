import React, { useMemo, useState } from 'react';
import {
  Flame,
  RotateCcw,
  Search,
  Shield,
  Snowflake,
  Sparkles,
} from 'lucide-react';
import {
  AppRule,
  AppTelemetry,
  cleanAppName,
  formatMB,
} from '../types';

interface ProcessDrawerProps {
  apps: AppTelemetry[];
  enabled: boolean;
  onSetRule: (exeName: string, rule: AppRule) => void;
  onManualPark: (exeKey: string) => void;
  onManualRestore: (exeKey: string) => void;
}

type FilterTab = 'all' | 'parked' | 'protected' | 'boost';

export const ProcessDrawer: React.FC<ProcessDrawerProps> = ({
  apps,
  enabled,
  onSetRule,
  onManualPark,
  onManualRestore,
}) => {
  const [query, setQuery] = useState('');
  const [tab, setTab] = useState<FilterTab>('all');

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return apps.filter((app) => {
      if (tab === 'parked' && app.state !== 'parked') return false;
      if (tab === 'protected' && app.rule !== 'PROTECT') return false;
      if (tab === 'boost' && app.rule !== 'BOOST') return false;
      if (!q) return true;
      return (
        app.exe_name.toLowerCase().includes(q) ||
        app.title.toLowerCase().includes(q) ||
        cleanAppName(app.exe_name, app.title).toLowerCase().includes(q)
      );
    });
  }, [apps, query, tab]);

  return (
    <aside className="w-full lg:w-[375px] xl:w-[410px] shrink-0 flex flex-col rounded-2xl glass-panel overflow-hidden">
      {/* Header + Search */}
      <div className="p-3 border-b border-white/10 space-y-2.5">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-bold uppercase tracking-[0.16em] text-slate-200">
            Process Matrix
          </span>
          <span className="text-[10px] font-mono-tech text-cyan-300/80">
            {filtered.length} / {apps.length} apps
          </span>
        </div>

        <div className="relative">
          <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter running apps..."
            className="w-full pl-8 pr-3 py-1.5 rounded-lg bg-slate-950/75 border border-slate-700/70 text-xs text-white placeholder:text-slate-500 focus:outline-none focus:border-cyan-400/70"
          />
        </div>

        {/* Filter Pills */}
        <div className="grid grid-cols-4 gap-1">
          {(
            [
              { id: 'all', label: 'All' },
              { id: 'parked', label: 'Stasis' },
              { id: 'protected', label: 'Safe' },
              { id: 'boost', label: 'Boost' },
            ] as const
          ).map((f) => (
            <button
              key={f.id}
              onClick={() => setTab(f.id)}
              className={`py-1 rounded-md text-[10px] font-mono-tech uppercase tracking-wider transition-all cursor-pointer ${
                tab === f.id
                  ? 'bg-cyan-500/20 text-cyan-200 border border-cyan-400/40'
                  : 'bg-slate-900/60 text-slate-400 border border-transparent hover:text-slate-200'
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>
      </div>

      {/* Live App Rows */}
      <div className="flex-1 overflow-y-auto p-2 space-y-1.5">
        {filtered.length === 0 ? (
          <div className="h-32 flex items-center justify-center text-xs text-slate-500 font-mono-tech">
            No matching apps
          </div>
        ) : (
          filtered.map((app) => {
            const isParked = app.state === 'parked';
            const isFocused = app.state === 'focused';
            const isCooling = app.state === 'cooling_down' && enabled;

            return (
              <div
                key={app.exe_key}
                className={`rounded-xl p-2.5 border transition-all ${
                  isFocused
                    ? 'bg-cyan-500/10 border-cyan-400/40'
                    : isParked
                      ? 'bg-violet-500/8 border-violet-400/25'
                      : 'bg-slate-950/50 border-white/5 hover:border-white/15'
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  {/* Icon + Title */}
                  <div className="flex items-center gap-2.5 min-w-0">
                    <div className="w-7 h-7 rounded-lg bg-slate-900 border border-white/10 flex items-center justify-center shrink-0 overflow-hidden">
                      {app.icon_data_url ? (
                        <img
                          src={app.icon_data_url}
                          alt=""
                          className="w-5 h-5 object-contain"
                        />
                      ) : (
                        <span className="text-[10px] font-bold text-cyan-300">
                          {cleanAppName(app.exe_name).slice(0, 2).toUpperCase()}
                        </span>
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span className="text-xs font-semibold text-white truncate">
                          {cleanAppName(app.exe_name, app.title)}
                        </span>
                        {isFocused && (
                          <span className="px-1.5 py-0.2 rounded text-[9px] font-mono-tech bg-cyan-400/20 text-cyan-200 border border-cyan-400/40">
                            FOCUS
                          </span>
                        )}
                        {app.eco_qos_active && (
                          <span className="px-1.5 py-0.2 rounded text-[9px] font-mono-tech bg-violet-500/25 text-violet-200 border border-violet-400/40">
                            EcoQoS
                          </span>
                        )}
                      </div>
                      <div className="text-[10px] font-mono-tech text-slate-400 truncate">
                        {app.exe_name}
                        {app.pid_count > 1 ? ` · ${app.pid_count} procs` : ''}
                        {app.protection_reason !== 'none'
                          ? ` · ${app.protection_label}`
                          : ''}
                      </div>
                    </div>
                  </div>

                  {/* RAM + Reclaimed Delta */}
                  <div className="text-right shrink-0">
                    <div className="text-xs font-semibold font-mono-tech text-slate-100">
                      {formatMB(app.working_set_bytes)}
                    </div>
                    {isParked && app.reclaimed_bytes > 0 ? (
                      <div className="text-[10px] font-mono-tech text-emerald-300">
                        -{formatMB(app.reclaimed_bytes)}
                      </div>
                    ) : isCooling && app.cooldown_remaining_secs > 0 ? (
                      <div className="text-[10px] font-mono-tech text-cyan-300/80">
                        Stasis in {app.cooldown_remaining_secs}s
                      </div>
                    ) : (
                      <div className="text-[9px] font-mono-tech text-slate-500">
                        {app.priority_label}
                      </div>
                    )}
                  </div>
                </div>

                {/* Bottom row: 1-Click Boost / Auto / Protect Pill + Quick Trim/Restore */}
                <div className="mt-2 flex items-center justify-between gap-2">
                  <div className="inline-flex rounded-lg bg-slate-900/90 p-0.5 border border-white/10">
                    {(
                      [
                        {
                          rule: 'BOOST' as AppRule,
                          label: 'Boost',
                          icon: Flame,
                          cls: 'bg-amber-500/25 text-amber-200',
                        },
                        {
                          rule: 'AUTO' as AppRule,
                          label: 'Auto',
                          icon: Sparkles,
                          cls: 'bg-cyan-500/25 text-cyan-200',
                        },
                        {
                          rule: 'PROTECT' as AppRule,
                          label: 'Protect',
                          icon: Shield,
                          cls: 'bg-emerald-500/25 text-emerald-200',
                        },
                      ] as const
                    ).map(({ rule, label, icon: Icon, cls }) => {
                      const active = app.rule === rule;
                      const disabled = app.hard_locked && rule !== 'PROTECT';
                      return (
                        <button
                          key={rule}
                          disabled={disabled}
                          onClick={() => onSetRule(app.exe_name, rule)}
                          className={`px-2 py-0.5 rounded-md text-[10px] font-medium flex items-center gap-1 transition-all ${
                            active
                              ? cls
                              : 'text-slate-400 hover:text-slate-200'
                          } ${disabled ? 'opacity-30 cursor-not-allowed' : 'cursor-pointer'}`}
                        >
                          <Icon className="w-2.5 h-2.5" />
                          <span>{label}</span>
                        </button>
                      );
                    })}
                  </div>

                  {!app.hard_locked && (
                    <button
                      onClick={() =>
                        isParked
                          ? onManualRestore(app.exe_key)
                          : onManualPark(app.exe_key)
                      }
                      className={`px-2 py-0.5 rounded-md text-[10px] font-mono-tech flex items-center gap-1 border transition-colors cursor-pointer ${
                        isParked
                          ? 'bg-cyan-500/15 border-cyan-400/30 text-cyan-200 hover:bg-cyan-500/25'
                          : 'bg-violet-500/15 border-violet-400/30 text-violet-200 hover:bg-violet-500/25'
                      }`}
                    >
                      {isParked ? (
                        <>
                          <RotateCcw className="w-2.5 h-2.5" />
                          <span>Restore</span>
                        </>
                      ) : (
                        <>
                          <Snowflake className="w-2.5 h-2.5" />
                          <span>Trim</span>
                        </>
                      )}
                    </button>
                  )}
                </div>
              </div>
            );
          })
        )}
      </div>
    </aside>
  );
};
