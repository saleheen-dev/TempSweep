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
            "next_cache",
            "turbo_cache",
        ] {
            enabled.insert(id.to_string(), true);
        }
        // Not cache: these hold data the user may still want back, so they are
        // opt-in. Emptying the Recycle Bin is not something a cleaner should do
        // on a first run.
        enabled.insert("node_modules".to_string(), false);
        enabled.insert("recycle_bin".to_string(), false);

        Settings {
            enabled,
            project_roots: Vec::new(),
            custom_folders: Vec::new(),
            auto_enabled: false,
            auto_interval_minutes: 360,
            clean_on_start: false,
            dry_run: false,
            use_task_scheduler: true,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Emptying the Recycle Bin is not cache cleanup — it destroys files the user
    /// may still want back. It must never be on by default.
    #[test]
    fn destructive_targets_are_opt_in() {
        let s = Settings::default();
        assert_eq!(
            s.enabled.get("recycle_bin"),
            Some(&false),
            "recycle_bin must default to false"
        );
        assert_eq!(
            s.enabled.get("node_modules"),
            Some(&false),
            "node_modules must default to false"
        );
        assert!(!s.clean_on_start, "clean_on_start must default to false");
    }

    #[test]
    fn cache_targets_are_on_by_default() {
        let s = Settings::default();
        for id in ["user_temp", "gradle", "npm_cache", "browser_cache"] {
            assert_eq!(
                s.enabled.get(id),
                Some(&true),
                "{id} should be enabled by default"
            );
        }
    }

    /// No guessing. A fresh install must not point the `.next` / `.turbo` /
    /// `node_modules` targets at folders the user never chose.
    #[test]
    fn project_roots_start_empty() {
        let s = Settings::default();
        assert!(
            s.project_roots.is_empty(),
            "project roots must start empty, got {:?}",
            s.project_roots
        );
    }
}
