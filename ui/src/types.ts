export type AppRule = 'BOOST' | 'AUTO' | 'PROTECT';

export type AppState = 'focused' | 'cooling_down' | 'parked' | 'protected';

export type OptimizerMode = 'balanced_dev' | 'aggressive_boost' | 'gaming_heavy';

export type ParkTrigger =
  | 'cooldown_expired'
  | 'ram_pressure'
  | 'heavy_focus_app'
  | 'boost_launch'
  | 'manual';

export type ProtectionReason =
  | 'critical_system'
  | 'security'
  | 'audio_and_comms'
  | 'dev_runtime'
  | 'user_protected'
  | 'none';

export interface SystemMemoryStats {
  total_bytes: number;
  available_bytes: number;
  used_bytes: number;
  load_percent: number;
}

export interface OptimizerConfig {
  mode: OptimizerMode;
  cooldown_secs: number;
  ram_pressure_threshold_pct: number;
  boost_focused_priority: boolean;
  park_immediately_on_heavy_focus: boolean;
}

export interface AppTelemetry {
  exe_key: string;
  exe_name: string;
  title: string;
  primary_pid: number;
  pid_count: number;
  state: AppState;
  rule: AppRule;
  protection_reason: ProtectionReason;
  protection_label: string;
  hard_locked: boolean;
  eco_qos_active: boolean;
  boosted_active: boolean;
  priority_label: string;
  working_set_bytes: number;
  pre_trim_working_set_bytes: number;
  reclaimed_bytes: number;
  cooldown_remaining_secs: number;
  cooldown_total_secs: number;
  last_park_trigger: ParkTrigger | null;
  icon_data_url: string | null;
}

export interface TelemetrySnapshot {
  enabled: boolean;
  is_elevated: boolean;
  memory: SystemMemoryStats;
  config: OptimizerConfig;
  active_reclaimed_bytes: number;
  session_reclaimed_bytes: number;
  stasis_count: number;
  focused_exe: string | null;
  apps: AppTelemetry[];
  tracked_modified_pids: number;
}

export type LauncherCategory = 'app' | 'steam' | 'epic' | 'dev_project' | 'dev_tool';

export interface LauncherItem {
  id: string;
  name: string;
  target: string;
  args: string | null;
  working_dir: string | null;
  exe_hint: string | null;
  category: LauncherCategory;
  icon_data_url: string | null;
  launch_count: number;
}

export interface SearchResponse {
  query: string;
  elapsed_us: number;
  total_indexed: number;
  results: LauncherItem[];
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 MB';
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return `${Math.round(mb)} MB`;
  const kb = bytes / 1024;
  return `${Math.round(kb)} KB`;
}

export function formatMB(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 MB';
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  if (mb >= 10) return `${Math.round(mb)} MB`;
  return `${mb.toFixed(1)} MB`;
}

export function cleanAppName(exeName: string, title?: string): string {
  const stem = exeName.replace(/\.exe$/i, '');
  const known: Record<string, string> = {
    code: 'VS Code',
    chrome: 'Chrome',
    msedge: 'Edge',
    firefox: 'Firefox',
    brave: 'Brave',
    discord: 'Discord',
    spotify: 'Spotify',
    obs64: 'OBS Studio',
    windowsterminal: 'Terminal',
    wt: 'Terminal',
    explorer: 'Explorer',
    steam: 'Steam',
    steamwebhelper: 'Steam',
    slack: 'Slack',
    notion: 'Notion',
    figma: 'Figma',
    blender: 'Blender',
    notepad: 'Notepad',
    powershell: 'PowerShell',
    pwsh: 'PowerShell',
    cursor: 'Cursor',
    antigravity: 'Antigravity',
    devenv: 'Visual Studio',
    rider64: 'Rider',
    idea64: 'IntelliJ IDEA',
  };
  const key = stem.toLowerCase();
  if (known[key]) return known[key];
  if (stem.length <= 16) {
    return stem.charAt(0).toUpperCase() + stem.slice(1);
  }
  if (title && title.length > 0) {
    return title.slice(0, 18);
  }
  return stem.slice(0, 16);
}
