use crate::scanner;
use crate::targets::{browser_cache_dirs, Kind, Target};
use jwalk::WalkDir as JWalk;
use rayon::prelude::*;
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
};

pub struct CleanResult {
    pub label: String,
    pub files: u64,
    pub bytes: u64,
    pub skipped: u64,
    pub elapsed_ms: u128,
    pub dry_run: bool,
}

/// Delete everything under `path` in ONE parallel traversal (and the directory
/// itself when `drop_root`). Never follows links. Locked files are skipped.
fn purge(path: &Path, drop_root: bool, dry: bool) -> (u64, u64, u64) {
    if !path.exists() {
        return (0, 0, 0);
    }

    // ---- hard safety gates -------------------------------------------------
    // Never operate on a protected path, and never traverse *into* a junction:
    // deleting through a reparse point is how a "cache cleaner" wipes a project.
    if crate::safety::is_protected_path(path) {
        return (0, 0, 0);
    }
    if crate::safety::is_reparse_point(path) {
        // the link itself is harmless to remove, but its target is not ours
        if !dry && drop_root {
            let _ = std::fs::remove_dir(path);
        }
        return (0, 0, 0);
    }

    let root = crate::safety::normalize(path);
    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut skipped_links = 0u64;

    for entry in JWalk::new(path).skip_hidden(false).into_iter().flatten() {
        let ep = entry.path();

        // junctions / symlinks are counted and left completely alone
        if crate::safety::is_reparse_point(&ep) {
            skipped_links += 1;
            continue;
        }
        // belt and braces: nothing outside the target may ever be touched
        if entry.depth() > 0 && !crate::safety::is_inside(&ep, &root) {
            skipped_links += 1;
            continue;
        }

        if entry.file_type().is_dir() {
            if drop_root || entry.depth() > 0 {
                dirs.push(ep);
            }
            continue;
        }
        let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
        files.push((ep, len));
    }

    if dry {
        let bytes: u64 = files.iter().map(|(_, l)| *l).sum();
        return (files.len() as u64, bytes, skipped_links);
    }

    let results: Vec<(u64, bool)> = files
        .par_iter()
        .map(|(p, len)| match fs::remove_file(p) {
            Ok(()) => (*len, true),
            Err(_) => (0u64, false),
        })
        .collect();

    let mut bytes = 0u64;
    let mut skipped = 0u64;
    for (len, ok) in &results {
        if *ok {
            bytes += *len;
        } else {
            skipped += 1;
        }
    }

    // deepest first so parents end up empty
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in &dirs {
        let _ = fs::remove_dir(d);
    }
    if drop_root {
        let _ = fs::remove_dir_all(path);
    }

    (files.len() as u64 - skipped, bytes, skipped + skipped_links)
}

pub fn empty_recycle_bin() {
    unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        );
    }
}

/// One traversal per target — never one thread pool per child entry.
fn purge_many(paths: &[PathBuf], dry: bool) -> (u64, u64, u64) {
    let parts: Vec<(u64, u64, u64)> = paths.par_iter().map(|p| purge(p, true, dry)).collect();
    parts
        .into_iter()
        .fold((0, 0, 0), |a, r| (a.0 + r.0, a.1 + r.1, a.2 + r.2))
}

pub fn clean_target(t: &Target, roots: &[String], dry: bool) -> CleanResult {
    let start = Instant::now();
    let (files, bytes, skipped) = match t.kind {
        Kind::RecycleBin => {
            if !dry {
                empty_recycle_bin();
            }
            (0, 0, 0)
        }
        Kind::Contents if t.id == "browser_cache" => purge_many(&browser_cache_dirs(), dry),
        Kind::Contents => match &t.path {
            Some(p) if p.is_dir() => purge(p, false, dry),
            _ => (0, 0, 0),
        },
        Kind::WholeDir => match &t.path {
            Some(p) if p.is_dir() => purge(p, true, dry),
            _ => (0, 0, 0),
        },
        Kind::NamedUnderRoots => match &t.name {
            Some(name) => purge_many(&scanner::find_named_dirs(roots, name), dry),
            None => (0, 0, 0),
        },
    };

    CleanResult {
        label: t.label.clone(),
        files,
        bytes,
        skipped,
        elapsed_ms: start.elapsed().as_millis(),
        dry_run: dry,
    }
}

/// Free / total bytes for a drive root like "C:\\".
pub fn disk_usage(drive: &str) -> Option<(u64, u64)> {
    let wide: Vec<u16> = OsStr::new(drive)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    let mut total = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free as *mut u64,
            &mut total as *mut u64,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some((free, total))
    } else {
        None
    }
}

pub fn fmt_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{v:.0} {}", U[i])
    } else {
        format!("{v:.2} {}", U[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("ts_clean_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn purge_deletes_normal_tree() {
        let base = tmp("normal");
        fs::create_dir_all(base.join("sub")).unwrap();
        fs::write(base.join("sub").join("a.txt"), b"12345").unwrap();
        fs::write(base.join("b.txt"), b"12345").unwrap();

        let (files, bytes, _) = purge(&base, true, false);
        assert_eq!(files, 2);
        assert_eq!(bytes, 10);
        assert!(!base.exists(), "root should be gone");
    }

    #[test]
    fn purge_dry_run_deletes_nothing() {
        let base = tmp("dry");
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("a.txt"), b"12345").unwrap();

        let (files, bytes, _) = purge(&base, true, true);
        assert_eq!(files, 1);
        assert_eq!(bytes, 5);
        assert!(base.join("a.txt").exists(), "dry run must not delete");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn purge_refuses_protected_paths() {
        let (_f, _b, _s) = purge(Path::new(r"C:\Windows"), false, true);
        assert_eq!(_f, 0, "must refuse C:\\Windows");
    }

    /// The regression that matters: a junction inside a cache folder must never
    /// let the cleaner touch the junction's target.
    #[cfg(windows)]
    #[test]
    fn purge_never_follows_junction() {
        let victim = tmp("victim");
        let cache = tmp("cache");
        fs::create_dir_all(&victim).unwrap();
        fs::write(victim.join("precious.txt"), b"do-not-delete").unwrap();
        fs::create_dir_all(cache.join("nested")).unwrap();
        fs::write(cache.join("junk.txt"), b"junk").unwrap();

        let link = cache.join("link_to_project");
        let status = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy().to_string(),
                &victim.to_string_lossy().to_string(),
            ])
            .status();

        let created = matches!(status, Ok(s) if s.success());
        if !created {
            // environment cannot create junctions — nothing to assert
            let _ = fs::remove_dir_all(&cache);
            let _ = fs::remove_dir_all(&victim);
            return;
        }

        let _ = purge(&cache, true, false);

        assert!(
            victim.join("precious.txt").exists(),
            "FATAL: purge followed a junction and deleted project files"
        );

        let _ = fs::remove_dir_all(&victim);
        let _ = fs::remove_dir_all(&cache);
    }
}
