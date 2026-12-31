import React, { useEffect, useRef, useState } from 'react';
import {
  AppWindow,
  CornerDownLeft,
  FolderCode,
  Gamepad2,
  Search,
  Terminal,
  Zap,
} from 'lucide-react';
import { api } from '../api';
import { LauncherCategory, LauncherItem, SearchResponse } from '../types';

function categoryBadge(cat: LauncherCategory) {
  switch (cat) {
    case 'steam':
      return {
        label: 'STEAM',
        cls: 'bg-sky-500/20 text-sky-300 border-sky-400/35',
        Icon: Gamepad2,
      };
    case 'epic':
      return {
        label: 'EPIC',
        cls: 'bg-violet-500/20 text-violet-300 border-violet-400/35',
        Icon: Gamepad2,
      };
    case 'dev_project':
      return {
        label: 'DEV',
        cls: 'bg-emerald-500/20 text-emerald-300 border-emerald-400/35',
        Icon: FolderCode,
      };
    case 'dev_tool':
      return {
        label: 'TOOL',
        cls: 'bg-amber-500/20 text-amber-300 border-amber-400/35',
        Icon: Terminal,
      };
    default:
      return {
        label: 'APP',
        cls: 'bg-cyan-500/15 text-cyan-300 border-cyan-400/30',
        Icon: AppWindow,
      };
  }
}

export const LauncherOverlay: React.FC = () => {
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [resp, setResp] = useState<SearchResponse>({
    query: '',
    elapsed_us: 0,
    total_indexed: 0,
    results: [],
  });
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [launching, setLaunching] = useState(false);

  const runSearch = async (q: string) => {
    try {
      const res = await api.searchLauncher(q, 9);
      setResp(res);
      setSelectedIndex(0);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    runSearch('');
    inputRef.current?.focus();

    let unlisten: (() => void) | undefined;
    api
      .onLauncherFocus(() => {
        setQuery('');
        runSearch('');
        setTimeout(() => {
          inputRef.current?.focus();
          inputRef.current?.select();
        }, 15);
      })
      .then((fn) => {
        unlisten = fn;
      });

    const onBlur = () => {
      api.hideLauncherWindow().catch(() => {});
    };
    window.addEventListener('blur', onBlur);

    return () => {
      unlisten?.();
      window.removeEventListener('blur', onBlur);
    };
  }, []);

  useEffect(() => {
    runSearch(query);
  }, [query]);

  const executeLaunch = async (item: LauncherItem | undefined, boostMode: boolean) => {
    if (!item || launching) return;
    setLaunching(true);
    try {
      await api.launchItem(item.id, boostMode);
      setQuery('');
      await api.hideLauncherWindow();
    } catch (e) {
      console.error('Launch failed:', e);
    } finally {
      setLaunching(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      api.hideLauncherWindow().catch(() => {});
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIndex((i) =>
        resp.results.length ? (i + 1) % resp.results.length : 0
      );
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIndex((i) =>
        resp.results.length
          ? (i - 1 + resp.results.length) % resp.results.length
          : 0
      );
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      executeLaunch(resp.results[selectedIndex], e.shiftKey);
    }
  };

  const speedLabel =
    resp.elapsed_us < 1000
      ? `${resp.elapsed_us}µs`
      : `${(resp.elapsed_us / 1000).toFixed(1)}ms`;

  return (
    <div
      className="w-full h-full p-2.5 flex flex-col justify-start bg-transparent"
      onKeyDown={handleKeyDown}
    >
      <div className="launcher-glass rounded-2xl overflow-hidden flex flex-col w-full">
        {/* Razor-thin glowing energy header line */}
        <div className="h-[2px] w-full bg-gradient-to-r from-cyan-400 via-violet-500 to-emerald-400" />

        {/* Search Input Bar */}
        <div className="flex items-center gap-3 px-4 py-3.5 border-b border-white/10">
          <Search className="w-5 h-5 text-cyan-300 shrink-0" />
          <input
            ref={inputRef}
            autoFocus
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Launch apps, games, or dev projects..."
            className="flex-1 bg-transparent text-base text-white placeholder:text-slate-500 focus:outline-none"
          />
          <div className="flex items-center gap-1.5 text-[10px] font-mono-tech text-slate-400 shrink-0">
            <span className="text-cyan-300">{speedLabel}</span>
            <span>·</span>
            <span>{resp.total_indexed} indexed</span>
          </div>
        </div>

        {/* Fuzzy Search Results */}
        <div className="max-h-[340px] overflow-y-auto p-2 space-y-1">
          {resp.results.length === 0 ? (
            <div className="py-10 text-center text-xs font-mono-tech text-slate-500">
              No matching apps or projects found
            </div>
          ) : (
            resp.results.map((item, idx) => {
              const active = idx === selectedIndex;
              const badge = categoryBadge(item.category);
              const CatIcon = badge.Icon;

              return (
                <div
                  key={item.id}
                  onMouseEnter={() => setSelectedIndex(idx)}
                  onClick={(e) => executeLaunch(item, e.shiftKey)}
                  className={`flex items-center justify-between gap-3 px-3 py-2.5 rounded-xl transition-all cursor-pointer border ${
                    active
                      ? 'bg-gradient-to-r from-cyan-500/18 via-violet-500/12 to-transparent border-cyan-400/45 shadow-[0_0_20px_rgba(0,240,255,0.1)]'
                      : 'bg-transparent border-transparent hover:bg-white/5'
                  }`}
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-8 h-8 rounded-lg bg-slate-900/90 border border-white/10 flex items-center justify-center shrink-0 overflow-hidden">
                      {item.icon_data_url ? (
                        <img
                          src={item.icon_data_url}
                          alt=""
                          className="w-6 h-6 object-contain"
                        />
                      ) : (
                        <CatIcon className="w-4 h-4 text-cyan-300" />
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="text-sm font-medium text-white truncate">
                        {item.name}
                      </div>
                      <div className="text-[10px] font-mono-tech text-slate-400 truncate">
                        {item.target}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    <span
                      className={`px-1.5 py-0.5 rounded text-[9px] font-mono-tech border ${badge.cls}`}
                    >
                      {badge.label}
                    </span>
                    {active && (
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          executeLaunch(item, true);
                        }}
                        title="Launch in Focus Boost Mode (parks background apps immediately)"
                        className="px-2 py-1 rounded-lg bg-violet-500/25 hover:bg-violet-500/40 border border-violet-400/50 text-violet-100 text-[10px] font-semibold flex items-center gap-1 cursor-pointer"
                      >
                        <Zap className="w-3 h-3 text-cyan-300" />
                        <span>Boost</span>
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>

        {/* Footer Keybind Hints */}
        <div className="px-4 py-2.5 bg-slate-950/80 border-t border-white/10 flex items-center justify-between text-[11px]">
          <div className="flex items-center gap-3 text-slate-400">
            <span className="flex items-center gap-1">
              <kbd className="px-1.5 py-0.5 rounded bg-slate-800 border border-white/10 font-mono-tech text-[10px] text-slate-200 flex items-center gap-0.5">
                <CornerDownLeft className="w-2.5 h-2.5" /> Enter
              </kbd>
              <span>Launch</span>
            </span>
            <span className="flex items-center gap-1 text-cyan-200">
              <kbd className="px-1.5 py-0.5 rounded bg-violet-500/25 border border-violet-400/50 font-mono-tech text-[10px] text-cyan-200 shadow-[0_0_12px_rgba(139,92,246,0.4)]">
                Shift + Enter
              </kbd>
              <span className="font-medium text-violet-200">
                Boost Launch
              </span>
            </span>
          </div>
          <span className="font-mono-tech text-[10px] text-slate-500">
            ESC to close
          </span>
        </div>
      </div>
    </div>
  );
};
