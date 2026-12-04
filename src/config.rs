use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// target id -> enabled
    pub enabled: HashMap<String, bool>,
    /// project roots to search for .next / .turbo / node_modules
    pub project_roots: Vec<String>,
    /// extra folders the user added
    pub custom_folders: Vec<String>,
    pub auto_enabled: bool,
    pub auto_interval_minutes: u64,
    pub clean_on_start: bool,
    pub dry_run: bool,
    /// keep the Task Scheduler entry in sync with auto_enabled
    pub use_task_scheduler: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut enabled = HashMap::new();
        for id in [
            "user_temp",
            "windows_temp",
            "gradle",
            "npm_cache",
            "pnpm_store",
            "pnpm_cache",
            "uv_cache",
            "user_cache",
            "browser_cache",
            "crash_dumps",
            "recycle_bin",
            "next_cache",
            "turbo_cache",
        ] {
            enabled.insert(id.to_string(), true);
        }
        enabled.insert("node_modules".to_string(), false);

        Settings {
            enabled,
            project_roots: default_project_roots(),
            custom_folders: Vec::new(),
            auto_enabled: false,
            auto_interval_minutes: 360,
            clean_on_start: false,
            dry_run: false,
            use_task_scheduler: true,
        }
    }
}

fn default_project_roots() -> Vec<String> {
    // Only real code folders — scanning a whole drive for .next/.turbo takes minutes.
    const CANDIDATES: &[&str] = &[
        "workspace",
        "Projects",
        "projects",
        "dev",
        "code",
        "src",
        "repos",
        "repositories",
    ];
    let mut roots: Vec<String> = Vec::new();
    for drive in ["C:\\", "D:\\", "E:\\"] {
        let base = PathBuf::from(drive);
        if !base.is_dir() {
            continue;
        }
        for name in CANDIDATES {
            let candidate = base.join(name);
            if candidate.is_dir() {
                roots.push(candidate.to_string_lossy().to_string());
            }
        }
    }
    roots.dedup();
    roots
}

pub fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("dev", "tempsweep", "tempsweep")
        .map(|d| d.config_dir().join("config.json"))
}

pub fn load() -> Settings {
    let Some(path) = config_path() else {
        return Settings::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub fn save(s: &Settings) {
    let Some(path) = config_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(path, text);
    }
}
