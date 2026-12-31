import React, { useEffect, useState } from 'react';
import { api } from './api';
import { GravityCore } from './components/GravityCore';
import { ModeControls } from './components/ModeControls';
import { ProcessDrawer } from './components/ProcessDrawer';
import { TopHudStrip } from './components/TopHudStrip';
import {
  AppRule,
  OptimizerConfig,
  OptimizerMode,
  TelemetrySnapshot,
} from './types';

const INITIAL_SNAPSHOT: TelemetrySnapshot = {
  enabled: true,
  is_elevated: false,
  memory: {
    total_bytes: 0,
    available_bytes: 0,
    used_bytes: 0,
    load_percent: 0,
  },
  config: {
    mode: 'balanced_dev',
    cooldown_secs: 60,
    ram_pressure_threshold_pct: 75,
    boost_focused_priority: false,
    park_immediately_on_heavy_focus: true,
  },
  active_reclaimed_bytes: 0,
  session_reclaimed_bytes: 0,
  stasis_count: 0,
  focused_exe: null,
  apps: [],
  tracked_modified_pids: 0,
};

export const App: React.FC = () => {
  const [snapshot, setSnapshot] = useState<TelemetrySnapshot>(INITIAL_SNAPSHOT);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    api
      .getSnapshot()
      .then((snap) => setSnapshot(snap))
      .catch((e) => console.error('Initial telemetry fetch failed:', e));

    api
      .onTelemetry((snap) => setSnapshot(snap))
      .then((fn) => {
        unlisten = fn;
      })
      .catch((e) => console.error('Telemetry subscription failed:', e));

    return () => {
      unlisten?.();
    };
  }, []);

  const handleTogglePower = () => {
    api.setEnabled(!snapshot.enabled).catch(console.error);
  };

  const handleSelectMode = (mode: OptimizerMode) => {
    api.setMode(mode).catch(console.error);
  };

  const handleUpdateConfig = (cfg: OptimizerConfig) => {
    api.updateConfig(cfg).catch(console.error);
  };

  const handleSetRule = (exeName: string, rule: AppRule) => {
    api.setAppRule(exeName, rule).catch(console.error);
  };

  const handleManualPark = (exeKey: string) => {
    api.manualPark(exeKey).catch(console.error);
  };

  const handleManualRestore = (exeKey: string) => {
    api.manualRestore(exeKey).catch(console.error);
  };

  const handleOpenLauncher = () => {
    api.toggleLauncherWindow().catch(console.error);
  };

  return (
    <div className="w-full h-full hud-shell flex flex-col overflow-hidden rounded-xl border border-cyan-400/20">
      <TopHudStrip
        snapshot={snapshot}
        onTogglePower={handleTogglePower}
        onOpenLauncher={handleOpenLauncher}
      />

      <main className="flex-1 min-h-0 px-4 py-1.5 flex flex-col lg:flex-row gap-3 overflow-hidden">
        <GravityCore
          snapshot={snapshot}
          onSetRule={handleSetRule}
          onManualPark={handleManualPark}
          onManualRestore={handleManualRestore}
        />
        <ProcessDrawer
          apps={snapshot.apps}
          enabled={snapshot.enabled}
          onSetRule={handleSetRule}
          onManualPark={handleManualPark}
          onManualRestore={handleManualRestore}
        />
      </main>

      <ModeControls
        config={snapshot.config}
        onSelectMode={handleSelectMode}
        onUpdateConfig={handleUpdateConfig}
      />
    </div>
  );
};
