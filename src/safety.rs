//! Hard safety guards.
//!
//! TempSweep deletes files. These checks exist so that a bad configuration,
//! a junction, or a bug can never destroy a user's source code.

use std::path::{Component, Path, PathBuf};

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// True for symlinks **and** Windows junctions / mount points.
pub fn is_reparse_point(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        match std::fs::symlink_metadata(p) {
            Ok(m) => {
                (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
                    || m.file_type().is_symlink()
            }
            Err(_) => true, // unknown -> treat as unsafe
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::symlink_metadata(p)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(true)
    }
}

/// Lexically normalise a path: resolve `.` and `..` without touching the disk.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// True when `child` is strictly inside `root`.
pub fn is_inside(child: &Path, root: &Path) -> bool {
    let c = normalize(child);
    let r = normalize(root);
    if c == r {
        return false;
    }
    c.starts_with(&r)
}

fn lower(p: &str) -> String {
    p.to_lowercase().replace('/', "\\")
}

/// Absolute no-go zones. Nothing under these is ever deleted.
pub fn is_protected_path(p: &Path) -> bool {
    let s = lower(&p.to_string_lossy());
    let s = s.trim_end_matches('\\');

    // drive root like "c:"
    if s.len() == 2 && s.ends_with(':') {
        return true;
    }

    const PROTECTED: &[&str] = &[
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "c:\\programdata",
        "c:\\users\\default",
        "c:\\recovery",
        "c:\\system volume information",
    ];
    if PROTECTED.iter().any(|f| s == *f || s.starts_with(&format!("{f}\\"))) {
        return true;
    }

    // never delete anything that lives inside a git repository metadata dir
    if s.contains("\\.git\\") || s.ends_with("\\.git") {
        return true;
    }

    // user content folders — directly or at their root
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = lower(&PathBuf::from(home).to_string_lossy());
        let home = home.trim_end_matches('\\');
        if s == home {
            return true;
        }
        for f in [
            "\\documents",
            "\\desktop",
            "\\downloads",
            "\\pictures",
            "\\videos",
            "\\music",
            "\\onedrive",
        ] {
            if s == format!("{home}{f}") {
                return true;
            }
        }
    }

    false
}

/// A project root that is too broad to safely delete caches under.
pub fn is_dangerous_root(root: &Path) -> Option<&'static str> {
    let n = normalize(root);
    let s = lower(&n.to_string_lossy());
    let s = s.trim_end_matches('\\');

    if s.len() <= 2 && s.ends_with(':') {
        return Some("drive root");
    }
    if is_protected_path(&n) {
        return Some("protected system path");
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = lower(&PathBuf::from(home).to_string_lossy());
        let home = home.trim_end_matches('\\').to_string();
        if s == home {
            return Some("whole user profile");
        }
    }
    // need at least two path components (e.g. "D:\Projects")
    if n.components().count() < 2 {
        return Some("too broad");
    }
    None
}

/// Does a folder genuinely look like a JS project (so `node_modules` belongs to it)?
fn parent_looks_like_project(dir: &Path) -> bool {
    match dir.parent() {
        Some(parent) => parent.join("package.json").is_file(),
        None => false,
    }
}

fn looks_like_pnpm_node_modules(dir: &Path) -> bool {
    dir.join(".modules.yaml").is_file()
        || dir.join(".package-lock.json").is_file()
        || dir.join(".pnpm").is_dir()
        || dir.join("package-lock.json").is_file()
}

/// Validate a discovered artefact directory before deleting it.
/// Returns Err(reason) when the directory must be skipped.
pub fn validate_artefact(name: &str, dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err("not a directory".into());
    }
    if is_reparse_point(dir) {
        return Err("is a junction/symlink".into());
    }
    if is_protected_path(dir) {
        return Err("inside a protected path".into());
    }
    if dir.components().any(|c| c.as_os_str() == ".git") {
        return Err("inside .git".into());
    }

    match name {
        "node_modules" => {
            if !parent_looks_like_project(dir) && !looks_like_pnpm_node_modules(dir) {
                return Err("parent has no package.json — not a project".into());
            }
            if !(dir.join("package-lock.json").is_file()
                || dir.join(".package-lock.json").is_file()
                || dir.join(".modules.yaml").is_file()
                || dir.join(".pnpm").is_dir()
                || dir.join("yarn.lock").is_file()
                || std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(false))
            {
                return Err("node_modules is empty".into());
            }
        }
        ".next" | ".turbo" | ".nuxt" | "dist" | "build" => {
            if !parent_looks_like_project(dir) {
                return Err("parent has no package.json — not a build cache".into());
            }
        }
        _ => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_checks() {
        let root = Path::new(r"D:\Projects");
        assert!(is_inside(Path::new(r"D:\Projects\a\node_modules"), root));
        assert!(!is_inside(root, root));
        assert!(!is_inside(Path::new(r"D:\Projectsx\a"), root));
        assert!(!is_inside(Path::new(r"E:\Projects\a"), root));
    }

    #[test]
    fn parent_dir_cannot_escape() {
        assert!(!is_inside(
            Path::new(r"D:\Projects\..\..\Windows\System32"),
            Path::new(r"D:\Projects")
        ));
    }

    #[test]
    fn protects_system_and_home() {
        assert!(is_protected_path(Path::new(r"C:\")));
        assert!(is_protected_path(Path::new(r"C:\Windows\Temp")));
        assert!(is_protected_path(Path::new(r"C:\Program Files\foo")));
        assert!(is_protected_path(Path::new(r"C:\ProgramData\x")));
        assert!(is_protected_path(Path::new(r"D:\Projects\proj\.git\objects")));
        assert!(!is_protected_path(Path::new(
            r"C:\Users\example\AppData\Local\Temp"
        )));
    }

    #[test]
    fn rejects_wide_roots() {
        assert!(is_dangerous_root(Path::new(r"D:\")).is_some());
        assert!(is_dangerous_root(Path::new(r"C:\Windows")).is_some());
        assert!(is_dangerous_root(Path::new(r"D:\Projects")).is_none());
    }
}
