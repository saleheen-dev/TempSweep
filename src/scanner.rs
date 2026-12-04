use crate::targets::{Kind, Target};
use jwalk::WalkDir as JWalk;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Folders we never need to look inside when hunting for build artefacts.
const NOISE: &[&str] = &[
    "$RECYCLE.BIN",
    "System Volume Information",
    "AppData",
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    ".git",
    "$WinREAgent",
    "Recovery",
];

/// Fast parallel size measurement.
pub fn dir_size(path: &Path) -> u64 {
    JWalk::new(path)
        .skip_hidden(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Find every directory called `name` under `roots` (parallel, junction-safe,
/// prunes noise folders and never descends into a match).
pub fn find_named_dirs(roots: &[String], name: &str) -> Vec<PathBuf> {
    let hits: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let target = name.to_string();

    for root in roots {
        let root_path = PathBuf::from(root);
        if !root_path.is_dir() {
            continue;
        }
        // Refuse absurdly broad roots — deleting caches under C:\ or a whole
        // user profile is never intended.
        if crate::safety::is_dangerous_root(&root_path).is_some() {
            continue;
        }

        let hits_c = Arc::clone(&hits);
        let tname = target.clone();
        for entry in JWalk::new(&root_path)
            .skip_hidden(false)
            .max_depth(6)
            .process_read_dir(move |_depth, _path, _state, children| {
                children.retain(|c| {
                    let Ok(e) = c else { return false };
                    if e.file_type().is_symlink() {
                        return false;
                    }
                    if !e.file_type().is_dir() {
                        return false;
                    }
                    let nm = e.file_name().to_string_lossy().to_string();
                    if nm.eq_ignore_ascii_case(&tname) {
                        if let Ok(mut v) = hits_c.lock() {
                            v.push(e.path());
                        }
                        return false; // do not descend into the match itself
                    }
                    !NOISE.iter().any(|n| nm.eq_ignore_ascii_case(n))
                });
            })
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let _ = entry;
        }
    }

    // NOTE: never use Arc::try_unwrap here — jwalk may still hold the closure
    // (and its Arc clone) on a worker thread, which would silently yield an
    // empty result. Lock and clone instead.
    let mut found = {
        let guard = hits.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };

    found.sort_by_key(|p| p.components().count());
    found.dedup();
    let mut kept: Vec<PathBuf> = Vec::new();
    for p in found {
        if !kept.iter().any(|k| p.starts_with(k)) {
            kept.push(p);
        }
    }

    // Final gate: a folder is only returned if it really looks like a build
    // artefact belonging to a project (package.json parent, not a junction,
    // not inside a protected path or a .git directory).
    kept.retain(|p| crate::safety::validate_artefact(&target, p).is_ok());
    kept
}

fn target_paths(t: &Target, roots: &[String]) -> Vec<PathBuf> {
    match t.kind {
        Kind::RecycleBin => Vec::new(),
        Kind::NamedUnderRoots => match &t.name {
            Some(name) => find_named_dirs(roots, name),
            None => Vec::new(),
        },
        Kind::Contents | Kind::WholeDir => match &t.path {
            Some(p) if p.is_dir() => vec![p.clone()],
            _ => Vec::new(),
        },
    }
}

fn measure_one(t: &Target, roots: &[String]) -> u64 {
    match t.kind {
        Kind::RecycleBin => 0,
        Kind::Contents if t.id == "browser_cache" => crate::targets::browser_cache_dirs()
            .par_iter()
            .map(|p| dir_size(p))
            .sum(),
        _ => target_paths(t, roots)
            .par_iter()
            .map(|p| dir_size(p))
            .sum(),
    }
}

/// Measure all targets in parallel.
pub fn measure_all(targets: &[Target], roots: &[String]) -> Vec<(String, u64)> {
    targets
        .par_iter()
        .map(|t| (t.id.clone(), measure_one(t, roots)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_named_dirs_under_root() {
        let base = std::env::temp_dir().join(format!("ts_find_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        // a build cache is only accepted when its parent is a real project
        let web = base.join("p1").join("apps").join("web");
        fs::create_dir_all(web.join(".next")).unwrap();
        fs::write(web.join("package.json"), br#"{"name":"web"}"#).unwrap();
        fs::write(web.join(".next").join("x.txt"), b"hi").unwrap();

        let shared = base.join("p2");
        fs::create_dir_all(shared.join(".turbo")).unwrap();
        fs::write(shared.join("package.json"), br#"{"name":"p2"}"#).unwrap();
        fs::write(shared.join(".turbo").join("y.txt"), b"hi").unwrap();

        // decoy: a .next with no project around it must be ignored
        let decoy = base.join("not_a_project").join(".next");
        fs::create_dir_all(&decoy).unwrap();
        fs::write(decoy.join("z.txt"), b"hi").unwrap();

        let roots = vec![base.to_string_lossy().to_string()];

        let next = find_named_dirs(&roots, ".next");
        assert_eq!(next.len(), 1, "expected exactly one .next, got {next:?}");
        assert!(next[0].starts_with(web), "wrong .next picked: {:?}", next);

        let turbo = find_named_dirs(&roots, ".turbo");
        assert_eq!(turbo.len(), 1, "expected exactly one .turbo, got {turbo:?}");

        assert!(dir_size(&next[0]) > 0, "size of .next should be > 0");

        let missing = find_named_dirs(&roots, "definitely_not_here");
        assert!(missing.is_empty());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ignores_artefacts_without_a_project() {
        let base = std::env::temp_dir().join(format!("ts_decoy_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let nm = base.join("random").join("node_modules");
        fs::create_dir_all(&nm).unwrap();
        fs::write(nm.join("junk.txt"), b"hi").unwrap();

        let roots = vec![base.to_string_lossy().to_string()];
        let found = find_named_dirs(&roots, "node_modules");
        assert!(
            found.is_empty(),
            "node_modules without package.json must be ignored: {found:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn refuses_drive_root() {
        let roots = vec!["C:\\".to_string()];
        assert!(find_named_dirs(&roots, "node_modules").is_empty());
    }
}
