import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppRule,
  OptimizerConfig,
  OptimizerMode,
  SearchResponse,
  TelemetrySnapshot,
} from './types';

export const api = {
  getSnapshot: () => invoke<TelemetrySnapshot>('get_snapshot'),

  setEnabled: (enabled: boolean) => invoke<void>('set_enabled', { enabled }),

  setMode: (mode: OptimizerMode) => invoke<void>('set_mode', { mode }),

  updateConfig: (config: OptimizerConfig) =>
    invoke<void>('update_config', { config }),

  setAppRule: (exeName: string, rule: AppRule) =>
    invoke<void>('set_app_rule', { exeName, rule }),

  manualPark: (exeKey: string) => invoke<void>('manual_park', { exeKey }),

  manualRestore: (exeKey: string) => invoke<void>('manual_restore', { exeKey }),

  searchLauncher: (query: string, limit = 10) =>
    invoke<SearchResponse>('search_launcher', { query, limit }),

  launchItem: (id: string, boostMode: boolean) =>
    invoke<void>('launch_item', { id, boostMode }),

  reindexLauncher: () => invoke<number>('reindex_launcher'),

  getDevFolders: () => invoke<string[]>('get_dev_folders'),

  addDevFolder: (folder: string) =>
    invoke<string[]>('add_dev_folder', { folder }),

  removeDevFolder: (folder: string) =>
    invoke<string[]>('remove_dev_folder', { folder }),

  toggleLauncherWindow: () => invoke<void>('toggle_launcher_window'),

  hideLauncherWindow: () => invoke<void>('hide_launcher_window'),

  minimizeWindow: () => invoke<void>('minimize_main_window'),

  hideToTray: () => invoke<void>('hide_main_to_tray'),

  onTelemetry: (cb: (snap: TelemetrySnapshot) => void): Promise<UnlistenFn> =>
    listen<TelemetrySnapshot>('aether://telemetry', (ev) => cb(ev.payload)),

  onLauncherFocus: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>('aether://launcher-focus', () => cb()),
};
