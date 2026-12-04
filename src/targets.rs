use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// delete everything inside, keep the folder itself
    Contents,
    /// delete the folder and everything in it
    WholeDir,
    /// search each project root for a folder with this name and delete it
    NamedUnderRoots,
    RecycleBin,
}

#[derive(Clone)]
pub struct Target {
    pub id: String,
    pub label: String,
    pub path: Option<PathBuf>,
    pub kind: Kind,
    /// folder name to search for when kind == NamedUnderRoots
    pub name: Option<String>,
    pub enabled: bool,
    pub dangerous: bool,
    pub exists: bool,
    pub size: u64,
    pub note: String,
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

pub fn build_targets(roots: &[String]) -> Vec<Target> {
    let local = env_path("LOCALAPPDATA");
    let user = env_path("USERPROFILE");

    let mut t: Vec<Target> = Vec::new();

    let mut push = |id: &str,
                    label: &str,
                    path: Option<PathBuf>,
                    kind: Kind,
                    name: Option<&str>,
                    dangerous: bool,
                    note: &str| {
        let exists = match kind {
            Kind::RecycleBin => true,
            Kind::NamedUnderRoots => roots.iter().any(|r| PathBuf::from(r).is_dir()),
            _ => path.as_ref().map(|p| p.exists()).unwrap_or(false),
        };
        t.push(Target {
            id: id.to_string(),
            label: label.to_string(),
            path,
            kind,
            name: name.map(|s| s.to_string()),
            enabled: true,
            dangerous,
            exists,
            size: 0,
            note: note.to_string(),
        });
    };

    push(
        "user_temp",
        "User Temp (%TEMP%)",
        local.as_ref().map(|p| p.join("Temp")),
        Kind::Contents,
        None,
        false,
        "sabse bada junk often — browser profiles, installers",
    );

    push(
        "windows_temp",
        "Windows Temp",
        Some(PathBuf::from("C:\\Windows\\Temp")),
        Kind::Contents,
        None,
        false,
        "Windows temp — some files may be in use",
    );

    push(
        "gradle",
        ".gradle cache",
        user.as_ref().map(|p| p.join(".gradle")),
        Kind::WholeDir,
        None,
        false,
        "Android/Gradle build cache — rebuilt on the next build",
    );

    push(
        "npm_cache",
        "npm cache (_cacache)",
        local.as_ref().map(|p| p.join("npm-cache")),
        Kind::WholeDir,
        None,
        false,
        "npm packages cache",
    );

    push(
        "pnpm_store",
        "pnpm store",
        local.as_ref().map(|p| p.join("pnpm").join("store")),
        Kind::WholeDir,
        None,
        false,
        "shared package store — re-downloaded on the next install",
    );

    push(
        "pnpm_cache",
        "pnpm cache",
        local.as_ref().map(|p| p.join("pnpm-cache")),
        Kind::WholeDir,
        None,
        false,
        "pnpm metadata cache",
    );

    push(
        "uv_cache",
        "uv (Python) cache",
        local.as_ref().map(|p| p.join("uv").join("cache")),
        Kind::WholeDir,
        None,
        false,
        "Python package download cache",
    );

    push(
        "user_cache",
        "~/.cache (codex, opencode, hf)",
        user.as_ref().map(|p| p.join(".cache")),
        Kind::WholeDir,
        None,
        false,
        "CLI tools ka runtime cache",
    );

    push(
        "browser_cache",
        "Browser caches (Chrome/Edge/Firefox)",
        None,
        Kind::Contents,
        None,
        false,
        "Chrome/Edge/Firefox cache folders",
    );

    push(
        "crash_dumps",
        "Crash dumps",
        local.as_ref().map(|p| p.join("CrashDumps")),
        Kind::WholeDir,
        None,
        false,
        "app crash dumps",
    );

    push(
        "recycle_bin",
        "Recycle Bin",
        None,
        Kind::RecycleBin,
        None,
        false,
        "Empties the Windows Recycle Bin",
    );

    push(
        "next_cache",
        "Next.js .next caches",
        None,
        Kind::NamedUnderRoots,
        Some(".next"),
        false,
        "project roots ke andar .next build caches",
    );

    push(
        "turbo_cache",
        "Turborepo .turbo caches",
        None,
        Kind::NamedUnderRoots,
        Some(".turbo"),
        false,
        "Turborepo build cache",
    );

    push(
        "node_modules",
        "node_modules (ALL projects)",
        None,
        Kind::NamedUnderRoots,
        Some("node_modules"),
        true,
        "⚠ deletes dependencies — you will need to run pnpm install again",
    );

    t
}

/// Directories that hold browser cache for the current user.
pub fn browser_cache_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Some(local) = env_path("LOCALAPPDATA") else {
        return dirs;
    };
    let Some(roaming) = env_path("APPDATA") else {
        return dirs;
    };

    let chrome_root = local.join("Google").join("Chrome").join("User Data");
    for profile in ["Default", "Profile 1", "Profile 2", "Profile 3"] {
        for sub in ["Cache", "Code Cache", "GPUCache", "Service Worker"] {
            dirs.push(chrome_root.join(profile).join(sub));
        }
    }
    dirs.push(chrome_root.join("GrShaderCache"));
    dirs.push(chrome_root.join("ShaderCache"));

    let edge_root = local.join("Microsoft").join("Edge").join("User Data");
    for profile in ["Default", "Profile 1"] {
        for sub in ["Cache", "Code Cache", "GPUCache"] {
            dirs.push(edge_root.join(profile).join(sub));
        }
    }

    let ff = roaming.join("Mozilla").join("Firefox").join("Profiles");
    if let Ok(entries) = std::fs::read_dir(&ff) {
        for e in entries.flatten() {
            dirs.push(e.path().join("cache2"));
        }
    }

    dirs.retain(|p| p.is_dir());
    dirs
}
