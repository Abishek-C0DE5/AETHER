//! Ultra-fast (<10ms) Windows App, Game & Dev Folder Launcher Indexer with SQLite persistence.

use crate::state_machine::OptimizerConfig;
use crate::whitelist::AppRule;
use crate::win32;
use parking_lot::RwLock;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LauncherCategory {
    App,
    Steam,
    Epic,
    DevProject,
    DevTool,
}

impl LauncherCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            LauncherCategory::App => "app",
            LauncherCategory::Steam => "steam",
            LauncherCategory::Epic => "epic",
            LauncherCategory::DevProject => "dev_project",
            LauncherCategory::DevTool => "dev_tool",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "steam" => LauncherCategory::Steam,
            "epic" => LauncherCategory::Epic,
            "dev_project" => LauncherCategory::DevProject,
            "dev_tool" => LauncherCategory::DevTool,
            _ => LauncherCategory::App,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherItem {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: Option<String>,
    pub working_dir: Option<String>,
    /// Executable filename hint (e.g. "code.exe") used to auto-boost when launched in Boost Mode.
    pub exe_hint: Option<String>,
    pub category: LauncherCategory,
    pub icon_data_url: Option<String>,
    pub launch_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub query: String,
    pub elapsed_us: u64,
    pub total_indexed: usize,
    pub results: Vec<LauncherItem>,
}

pub struct LauncherIndex {
    db_path: PathBuf,
    items: RwLock<Vec<LauncherItem>>,
    dev_folders: RwLock<Vec<String>>,
}

impl LauncherIndex {
    /// Opens (or creates) the SQLite database and loads cached launcher items into RAM for <10ms search.
    pub fn open(db_path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
        init_schema(&conn).map_err(|e| e.to_string())?;

        let items = load_items_from_db(&conn).unwrap_or_default();
        let dev_folders = load_dev_folders_from_db(&conn).unwrap_or_default();

        Ok(Self {
            db_path,
            items: RwLock::new(items),
            dev_folders: RwLock::new(dev_folders),
        })
    }

    pub fn default_db_path() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("AETHER").join("aether.db")
    }

    pub fn item_count(&self) -> usize {
        self.items.read().len()
    }

    pub fn dev_folders(&self) -> Vec<String> {
        self.dev_folders.read().clone()
    }

    pub fn add_dev_folder(&self, folder: String) -> Result<Vec<String>, String> {
        let clean = folder.trim().to_string();
        if clean.is_empty() || !Path::new(&clean).exists() {
            return Err("Folder does not exist".to_string());
        }
        let conn = Connection::open(&self.db_path).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO dev_folders (path) VALUES (?1)",
            params![clean],
        )
        .map_err(|e| e.to_string())?;
        let folders = load_dev_folders_from_db(&conn).map_err(|e| e.to_string())?;
        *self.dev_folders.write() = folders.clone();
        Ok(folders)
    }

    pub fn remove_dev_folder(&self, folder: &str) -> Result<Vec<String>, String> {
        let conn = Connection::open(&self.db_path).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM dev_folders WHERE path = ?1", params![folder])
            .map_err(|e| e.to_string())?;
        let folders = load_dev_folders_from_db(&conn).map_err(|e| e.to_string())?;
        *self.dev_folders.write() = folders.clone();
        Ok(folders)
    }

    pub fn save_user_rule(&self, exe_key: &str, rule: AppRule) -> Result<(), String> {
        let conn = Connection::open(&self.db_path).map_err(|e| e.to_string())?;
        let rule_str = serde_json::to_string(&rule).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO user_rules (exe_key, rule) VALUES (?1, ?2)",
            params![exe_key.to_ascii_lowercase(), rule_str],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_user_rules(&self) -> HashMap<String, AppRule> {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return HashMap::new();
        };
        let Ok(mut stmt) = conn.prepare("SELECT exe_key, rule FROM user_rules") else {
            return HashMap::new();
        };
        let mut map = HashMap::new();
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            for row in rows.flatten() {
                if let Ok(rule) = serde_json::from_str::<AppRule>(&row.1) {
                    map.insert(row.0, rule);
                }
            }
        }
        map
    }

    pub fn save_config(&self, cfg: &OptimizerConfig) -> Result<(), String> {
        let conn = Connection::open(&self.db_path).map_err(|e| e.to_string())?;
        let val = serde_json::to_string(cfg).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('optimizer_config', ?1)",
            params![val],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_config(&self) -> OptimizerConfig {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return OptimizerConfig::default();
        };
        let val: Result<String, _> = conn.query_row(
            "SELECT value FROM settings WHERE key = 'optimizer_config'",
            [],
            |r| r.get(0),
        );
        val.ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Scans Start Menu, Desktop, Windows App Paths, Steam, Epic Games, and Dev Folders,
    /// preserving launch counts and persisting the index to SQLite.
    pub fn rebuild_index(&self) -> Result<usize, String> {
        let existing_counts: HashMap<String, (u32, Option<String>)> = {
            self.items
                .read()
                .iter()
                .map(|it| (it.id.clone(), (it.launch_count, it.icon_data_url.clone())))
                .collect()
        };

        let mut discovered: Vec<LauncherItem> = Vec::with_capacity(256);
        let mut seen_names: HashSet<String> = HashSet::new();

        // 1. Start Menu shortcuts
        for dir in start_menu_dirs() {
            scan_shortcuts_dir(&dir, LauncherCategory::App, 4, &mut discovered, &mut seen_names);
        }

        // 2. Desktop shortcuts
        for dir in desktop_dirs() {
            scan_shortcuts_dir(&dir, LauncherCategory::App, 1, &mut discovered, &mut seen_names);
        }

        // 3. Windows App Paths Registry
        scan_registry_app_paths(&mut discovered, &mut seen_names);

        // 4. Steam Games
        scan_steam_games(&mut discovered, &mut seen_names);

        // 5. Epic Games
        scan_epic_games(&mut discovered, &mut seen_names);

        // 6. User-added Dev Folders
        let dev_dirs = self.dev_folders.read().clone();
        for dir in dev_dirs {
            scan_dev_folder(Path::new(&dir), &mut discovered, &mut seen_names);
        }

        // Restore launch counts & cached icons; extract icons lazily for new local items
        for item in &mut discovered {
            if let Some((cnt, cached_icon)) = existing_counts.get(&item.id) {
                item.launch_count = *cnt;
                item.icon_data_url = cached_icon.clone();
            }
            if item.icon_data_url.is_none()
                && !item.target.starts_with("steam://")
                && !item.target.starts_with("com.epicgames.launcher://")
            {
                let p = Path::new(&item.target);
                if p.exists() && p.is_file() {
                    item.icon_data_url = win32::extract_icon_data_url(&item.target);
                }
            }
        }

        // Persist into SQLite in a single transaction
        let mut conn = Connection::open(&self.db_path).map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM launcher_items", [])
            .map_err(|e| e.to_string())?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT OR REPLACE INTO launcher_items
                    (id, name, target, args, working_dir, exe_hint, category, icon_data_url, launch_count)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| e.to_string())?;
            for it in &discovered {
                let _ = stmt.execute(params![
                    it.id,
                    it.name,
                    it.target,
                    it.args,
                    it.working_dir,
                    it.exe_hint,
                    it.category.as_str(),
                    it.icon_data_url,
                    it.launch_count
                ]);
            }
        }
        tx.commit().map_err(|e| e.to_string())?;

        let count = discovered.len();
        *self.items.write() = discovered;
        Ok(count)
    }

    /// Inserts items directly into the in-memory index (useful for deterministic tests).
    pub fn set_items_for_test(&self, items: Vec<LauncherItem>) {
        *self.items.write() = items;
    }

    /// Sub-millisecond fuzzy search across the in-memory pre-indexed app catalog.
    pub fn search(&self, query: &str, limit: usize) -> SearchResponse {
        let start = Instant::now();
        let trimmed = query.trim();
        let guard = self.items.read();
        let total_indexed = guard.len();

        let results: Vec<LauncherItem> = if trimmed.is_empty() {
            let mut ranked: Vec<&LauncherItem> = guard.iter().collect();
            ranked.sort_by(|a, b| {
                b.launch_count
                    .cmp(&a.launch_count)
                    .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            });
            ranked.into_iter().take(limit).cloned().collect()
        } else {
            let q_lower = trimmed.to_ascii_lowercase();
            let mut scored: Vec<(i64, &LauncherItem)> = guard
                .iter()
                .filter_map(|item| {
                    let s = fuzzy_score(&q_lower, &item.name, item.exe_hint.as_deref(), item.launch_count)?;
                    Some((s, item))
                })
                .collect();
            scored.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
                    .then_with(|| a.1.name.cmp(&b.1.name))
            });
            scored
                .into_iter()
                .take(limit)
                .map(|(_, it)| it.clone())
                .collect()
        };

        SearchResponse {
            query: query.to_string(),
            elapsed_us: start.elapsed().as_micros() as u64,
            total_indexed,
            results,
        }
    }

    /// Finds an item by ID, increments its launch counter, and launches it natively on Windows.
    pub fn launch_by_id(&self, id: &str) -> Result<LauncherItem, String> {
        let item = {
            let mut guard = self.items.write();
            let found = guard
                .iter_mut()
                .find(|it| it.id == id)
                .ok_or_else(|| format!("Launcher item not found: {}", id))?;
            found.launch_count = found.launch_count.saturating_add(1);
            found.clone()
        };

        if let Ok(conn) = Connection::open(&self.db_path) {
            let _ = conn.execute(
                "UPDATE launcher_items SET launch_count = ?1 WHERE id = ?2",
                params![item.launch_count, item.id],
            );
        }

        if item.category == LauncherCategory::DevProject {
            // Try opening dev project in VS Code if available, otherwise open in Explorer
            if let Ok(status) = std::process::Command::new("cmd")
                .args(["/C", "code", &item.target])
                .spawn()
            {
                let _ = status;
                return Ok(item);
            }
        }

        win32::shell_launch(
            &item.target,
            item.args.as_deref(),
            item.working_dir.as_deref(),
        )?;
        Ok(item)
    }

    pub fn get_item(&self, id: &str) -> Option<LauncherItem> {
        self.items.read().iter().find(|it| it.id == id).cloned()
    }
}

/// Fast, high-signal fuzzy scorer: exact > prefix > word-boundary > substring > subsequence.
pub fn fuzzy_score(
    query_lower: &str,
    name: &str,
    exe_hint: Option<&str>,
    launch_count: u32,
) -> Option<i64> {
    if query_lower.is_empty() {
        return Some(launch_count as i64 * 10);
    }
    let name_lower = name.to_ascii_lowercase();
    let base_score = score_against_text(query_lower, &name_lower);
    let hint_score = exe_hint
        .map(|h| score_against_text(query_lower, &h.to_ascii_lowercase()).map(|s| s - 40))
        .flatten();

    let best = match (base_score, hint_score) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }?;

    Some(best + (launch_count.min(100) as i64 * 15))
}

fn score_against_text(query: &str, text: &str) -> Option<i64> {
    if text == query {
        return Some(10_000);
    }
    if text.starts_with(query) {
        return Some(8_000 - (text.len() as i64 - query.len() as i64).min(500));
    }
    if let Some(pos) = text.find(query) {
        let is_word_boundary = pos == 0
            || matches!(
                text.as_bytes().get(pos - 1),
                Some(b' ' | b'-' | b'_' | b'.' | b'/')
            );
        let bonus = if is_word_boundary { 6_500 } else { 5_000 };
        return Some(bonus - (pos as i64 * 10));
    }

    // Subsequence match with consecutive & word-boundary bonuses
    let q_bytes = query.as_bytes();
    let t_bytes = text.as_bytes();
    let mut qi = 0usize;
    let mut score = 2_000i64;
    let mut prev_match: Option<usize> = None;

    for (ti, &tb) in t_bytes.iter().enumerate() {
        if qi < q_bytes.len() && tb == q_bytes[qi] {
            if let Some(pm) = prev_match {
                if ti == pm + 1 {
                    score += 120; // consecutive bonus
                } else {
                    score -= ((ti - pm) as i64).min(40);
                }
            }
            if ti == 0 || matches!(t_bytes[ti - 1], b' ' | b'-' | b'_' | b'.') {
                score += 180; // word boundary acronym bonus (e.g. "vsc" -> "Visual Studio Code")
            }
            prev_match = Some(ti);
            qi += 1;
        }
    }

    if qi == q_bytes.len() {
        Some(score - (text.len() as i64 * 2))
    } else {
        None
    }
}

fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS launcher_items (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            target TEXT NOT NULL,
            args TEXT,
            working_dir TEXT,
            exe_hint TEXT,
            category TEXT NOT NULL,
            icon_data_url TEXT,
            launch_count INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS dev_folders (
            path TEXT PRIMARY KEY
        );
        CREATE TABLE IF NOT EXISTS user_rules (
            exe_key TEXT PRIMARY KEY,
            rule TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    )
}

fn load_items_from_db(conn: &Connection) -> rusqlite::Result<Vec<LauncherItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, target, args, working_dir, exe_hint, category, icon_data_url, launch_count
         FROM launcher_items",
    )?;
    let rows = stmt.query_map([], |row| {
        let cat_str: String = row.get(6)?;
        Ok(LauncherItem {
            id: row.get(0)?,
            name: row.get(1)?,
            target: row.get(2)?,
            args: row.get(3)?,
            working_dir: row.get(4)?,
            exe_hint: row.get(5)?,
            category: LauncherCategory::from_str(&cat_str),
            icon_data_url: row.get(7)?,
            launch_count: row.get(8)?,
        })
    })?;
    Ok(rows.flatten().collect())
}

fn load_dev_folders_from_db(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT path FROM dev_folders ORDER BY path ASC")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    Ok(rows.flatten().collect())
}

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        dirs.push(
            PathBuf::from(pd)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        dirs.push(
            PathBuf::from(ad)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    dirs
}

fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(up) = std::env::var("USERPROFILE") {
        dirs.push(PathBuf::from(up).join("Desktop"));
    }
    if let Ok(pub_dir) = std::env::var("PUBLIC") {
        dirs.push(PathBuf::from(pub_dir).join("Desktop"));
    }
    dirs
}

fn should_skip_shortcut(name_lower: &str) -> bool {
    name_lower.contains("uninstall")
        || name_lower.contains("readme")
        || name_lower.contains("help")
        || name_lower.contains("license")
        || name_lower.contains("manual")
        || name_lower.contains("website")
        || name_lower.contains("documentation")
        || name_lower.starts_with("visit ")
}

fn scan_shortcuts_dir(
    dir: &Path,
    category: LauncherCategory,
    max_depth: usize,
    out: &mut Vec<LauncherItem>,
    seen_names: &mut HashSet<String>,
) {
    if max_depth == 0 || !dir.exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_shortcuts_dir(&path, category, max_depth - 1, out, seen_names);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "lnk" && ext != "exe" {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = stem.trim().to_string();
        let name_lower = name.to_ascii_lowercase();
        if name.is_empty() || should_skip_shortcut(&name_lower) || !seen_names.insert(name_lower) {
            continue;
        }

        let target = path.to_string_lossy().to_string();
        let exe_hint = if ext == "exe" {
            path.file_name().map(|f| f.to_string_lossy().to_string())
        } else {
            guess_exe_hint_from_name(&name)
        };

        out.push(LauncherItem {
            id: format!("app:{}", target.to_ascii_lowercase()),
            name,
            target,
            args: None,
            working_dir: path.parent().map(|p| p.to_string_lossy().to_string()),
            exe_hint,
            category,
            icon_data_url: None,
            launch_count: 0,
        });
    }
}

fn guess_exe_hint_from_name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("visual studio code") {
        return Some("code.exe".to_string());
    }
    if lower.contains("google chrome") {
        return Some("chrome.exe".to_string());
    }
    if lower.contains("microsoft edge") {
        return Some("msedge.exe".to_string());
    }
    if lower.contains("firefox") {
        return Some("firefox.exe".to_string());
    }
    if lower.contains("discord") {
        return Some("discord.exe".to_string());
    }
    if lower.contains("spotify") {
        return Some("spotify.exe".to_string());
    }
    if lower.contains("blender") {
        return Some("blender.exe".to_string());
    }
    if lower.contains("obs studio") {
        return Some("obs64.exe".to_string());
    }
    if lower.contains("windows terminal") {
        return Some("windowsterminal.exe".to_string());
    }
    None
}

fn scan_registry_app_paths(out: &mut Vec<LauncherItem>, seen_names: &mut HashSet<String>) {
    #[cfg(windows)]
    unsafe {
        use windows::core::{PCWSTR, PWSTR};
        use windows::Win32::System::Registry::{
            RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
            HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
        };

        let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\0"
            .encode_utf16()
            .collect();

        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
                continue;
            }
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumKeyExW(
                    hkey,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                );
                if res.is_err() {
                    break;
                }
                idx += 1;
                let exe_key = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                if !exe_key.to_ascii_lowercase().ends_with(".exe") {
                    continue;
                }
                let mut app_hkey = HKEY::default();
                let exe_w: Vec<u16> = exe_key.encode_utf16().chain(std::iter::once(0)).collect();
                if RegOpenKeyExW(hkey, PCWSTR(exe_w.as_ptr()), 0, KEY_READ, &mut app_hkey).is_err()
                {
                    continue;
                }

                let mut val_buf = [0u8; 1024];
                let mut val_len = val_buf.len() as u32;
                let mut reg_type = REG_SZ;
                let q = RegQueryValueExW(
                    app_hkey,
                    PCWSTR::null(),
                    None,
                    Some(&mut reg_type),
                    Some(val_buf.as_mut_ptr()),
                    Some(&mut val_len),
                );
                let _ = RegCloseKey(app_hkey);

                if q.is_ok() && val_len >= 2 {
                    let u16_slice = std::slice::from_raw_parts(
                        val_buf.as_ptr() as *const u16,
                        (val_len as usize) / 2,
                    );
                    let raw_path = String::from_utf16_lossy(u16_slice)
                        .trim_matches(|c| c == '\0' || c == '"' || c == ' ')
                        .to_string();
                    if raw_path.is_empty() || !Path::new(&raw_path).exists() {
                        continue;
                    }
                    let display = Path::new(&exe_key)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&exe_key)
                        .to_string();
                    let norm = display.to_ascii_lowercase();
                    if should_skip_shortcut(&norm) || !seen_names.insert(norm) {
                        continue;
                    }
                    out.push(LauncherItem {
                        id: format!("reg:{}", raw_path.to_ascii_lowercase()),
                        name: display,
                        target: raw_path.clone(),
                        args: None,
                        working_dir: Path::new(&raw_path)
                            .parent()
                            .map(|p| p.to_string_lossy().to_string()),
                        exe_hint: Some(exe_key.to_ascii_lowercase()),
                        category: LauncherCategory::App,
                        icon_data_url: None,
                        launch_count: 0,
                    });
                }
            }
            let _ = RegCloseKey(hkey);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (out, seen_names);
    }
}

fn scan_steam_games(out: &mut Vec<LauncherItem>, seen_names: &mut HashSet<String>) {
    let mut library_paths = Vec::new();
    let default_steam = PathBuf::from(r"C:\Program Files (x86)\Steam");
    if default_steam.exists() {
        library_paths.push(default_steam.clone());
    }

    // Parse Steam libraryfolders.vdf to find secondary Steam libraries
    let vdf_path = default_steam.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(&vdf_path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("\"path\"") {
                let parts: Vec<&str> = trimmed.split('"').collect();
                if parts.len() >= 4 {
                    let p = PathBuf::from(parts[3].replace("\\\\", "\\"));
                    if p.exists() && !library_paths.contains(&p) {
                        library_paths.push(p);
                    }
                }
            }
        }
    }

    for lib in library_paths {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let mut appid = None;
            let mut name = None;
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with("\"appid\"") {
                    let parts: Vec<&str> = t.split('"').collect();
                    if parts.len() >= 4 {
                        appid = Some(parts[3].to_string());
                    }
                } else if t.starts_with("\"name\"") {
                    let parts: Vec<&str> = t.split('"').collect();
                    if parts.len() >= 4 {
                        name = Some(parts[3].to_string());
                    }
                }
            }
            if let (Some(id), Some(game_name)) = (appid, name) {
                let lower = game_name.to_ascii_lowercase();
                if lower.contains("steamworks common redistributables")
                    || !seen_names.insert(format!("steam:{}", lower))
                {
                    continue;
                }
                out.push(LauncherItem {
                    id: format!("steam:{}", id),
                    name: game_name,
                    target: format!("steam://rungameid/{}", id),
                    args: None,
                    working_dir: None,
                    exe_hint: None,
                    category: LauncherCategory::Steam,
                    icon_data_url: None,
                    launch_count: 0,
                });
            }
        }
    }
}

fn scan_epic_games(out: &mut Vec<LauncherItem>, seen_names: &mut HashSet<String>) {
    let Ok(pd) = std::env::var("ProgramData") else {
        return;
    };
    let manifests = PathBuf::from(pd)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let Ok(entries) = fs::read_dir(&manifests) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("item") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(display) = val.get("DisplayName").and_then(|v| v.as_str()) else {
            continue;
        };
        let ns = val
            .get("CatalogNamespace")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let item_id = val
            .get("CatalogItemId")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let app_name = val
            .get("AppName")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if ns.is_empty() || item_id.is_empty() || app_name.is_empty() {
            continue;
        }
        let key = format!("epic:{}", display.to_ascii_lowercase());
        if !seen_names.insert(key) {
            continue;
        }
        let exe_hint = val
            .get("LaunchExecutable")
            .and_then(|v| v.as_str())
            .and_then(|s| Path::new(s).file_name())
            .map(|f| f.to_string_lossy().to_ascii_lowercase());
        let launch_uri = format!(
            "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
            ns, item_id, app_name
        );
        out.push(LauncherItem {
            id: format!("epic:{}", app_name),
            name: display.to_string(),
            target: launch_uri,
            args: None,
            working_dir: None,
            exe_hint,
            category: LauncherCategory::Epic,
            icon_data_url: None,
            launch_count: 0,
        });
    }
}

fn scan_dev_folder(root: &Path, out: &mut Vec<LauncherItem>, seen_names: &mut HashSet<String>) {
    if !root.exists() || !root.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name == "node_modules" || name == "target" {
            continue;
        }
        if path.is_dir() {
            let is_project = path.join("Cargo.toml").exists()
                || path.join("package.json").exists()
                || path.join(".git").exists()
                || path.join("pyproject.toml").exists()
                || path.join("go.mod").exists();
            if is_project {
                let target = path.to_string_lossy().to_string();
                let key = format!("dev:{}", target.to_ascii_lowercase());
                if seen_names.insert(key.clone()) {
                    out.push(LauncherItem {
                        id: key,
                        name: format!("{} (Dev)", name),
                        target,
                        args: None,
                        working_dir: None,
                        exe_hint: Some("code.exe".to_string()),
                        category: LauncherCategory::DevProject,
                        icon_data_url: None,
                        launch_count: 0,
                    });
                }
            }
        } else {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "exe" | "bat" | "cmd") {
                let target = path.to_string_lossy().to_string();
                let key = format!("devtool:{}", target.to_ascii_lowercase());
                if seen_names.insert(key.clone()) {
                    out.push(LauncherItem {
                        id: key,
                        name: path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(name)
                            .to_string(),
                        target,
                        args: None,
                        working_dir: path.parent().map(|p| p.to_string_lossy().to_string()),
                        exe_hint: if ext == "exe" {
                            Some(name.to_ascii_lowercase())
                        } else {
                            None
                        },
                        category: LauncherCategory::DevTool,
                        icon_data_url: None,
                        launch_count: 0,
                    });
                }
            }
        }
    }
}
