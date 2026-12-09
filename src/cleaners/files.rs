use crate::cleaners::{home_dir, item};
use crate::engine::{Category, DeleteKind, Item, Risk};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use walkdir::WalkDir;

const SKIP_DIRS: [&str; 7] = [
    "Library",
    ".Trash",
    ".git",
    "node_modules",
    ".cache",
    "target",
    ".venv",
];
const BIG: u64 = 100 * 1024 * 1024;

fn walk_root(root: &PathBuf) -> Vec<(PathBuf, u64)> {
    let mut local = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(7)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            !e.file_type().is_dir()
                || !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref())
        })
    {
        let Ok(e) = entry else { continue };
        if !e.file_type().is_file() {
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        if size > BIG {
            local.push((e.path().to_path_buf(), size));
        }
    }
    local
}

/// Top 100 files over 100 MB under home. Each top-level folder is walked on its
/// own thread, which is the difference between a twenty second scan and a quick one.
pub fn large_files() -> Vec<Item> {
    let home = home_dir();
    let roots: Vec<PathBuf> = std::fs::read_dir(&home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            !SKIP_DIRS.contains(&name.as_str())
        })
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();

    let mut found: Vec<(PathBuf, u64)> = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = roots
            .into_iter()
            .map(|root| s.spawn(move || walk_root(&root)))
            .collect();
        for h in handles {
            if let Ok(v) = h.join() {
                found.extend(v);
            }
        }
    });
    found.sort_by(|a, b| b.1.cmp(&a.1));

    let mut idx = 0usize;
    found
        .into_iter()
        .take(100)
        .map(|(path, size)| {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let parent = path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            item(
                Category::Files,
                &mut idx,
                &name,
                Some(path),
                size,
                DeleteKind::Trash,
                Risk::Medium,
                format!("large file | {}", parent),
            )
        })
        .collect()
}

/// Duplicate files over 1 MB in Downloads, Desktop and Documents.
/// Size bucket first, then hash only within buckets; hashing runs in parallel.
pub fn duplicates() -> Vec<Item> {
    let home = home_dir();
    let mut idx = 0usize;

    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    std::thread::scope(|s| {
        let roots: Vec<PathBuf> = ["Downloads", "Desktop", "Documents"]
            .iter()
            .map(|d| home.join(d))
            .filter(|p| p.is_dir())
            .collect();
        let handles: Vec<_> = roots
            .into_iter()
            .map(|root| {
                s.spawn(move || {
                    let mut local = Vec::new();
                    for entry in WalkDir::new(&root)
                        .max_depth(6)
                        .follow_links(false)
                        .into_iter()
                        .flatten()
                    {
                        if !entry.file_type().is_file() {
                            continue;
                        }
                        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                        if size > 1024 * 1024 {
                            local.push((size, entry.path().to_path_buf()));
                        }
                    }
                    local
                })
            })
            .collect();
        for h in handles {
            if let Ok(v) = h.join() {
                for (size, path) in v {
                    by_size.entry(size).or_default().push(path);
                }
            }
        }
    });

    let buckets: Vec<Vec<PathBuf>> = by_size.into_values().filter(|v| v.len() > 1).collect();
    let pairs: Vec<(PathBuf, PathBuf)> = buckets
        .par_iter()
        .flat_map_iter(|paths| {
            let mut by_hash: HashMap<u64, Vec<PathBuf>> = HashMap::new();
            for p in paths {
                if let Some(h) = hash_file(p) {
                    by_hash.entry(h).or_default().push(p.clone());
                }
            }
            let mut local = Vec::new();
            for (_h, group) in by_hash {
                if group.len() < 2 {
                    continue;
                }
                let keeper = group[0].clone();
                for dup in &group[1..] {
                    local.push((dup.clone(), keeper.clone()));
                }
            }
            local
        })
        .collect();

    let mut out: Vec<Item> = pairs
        .into_iter()
        .map(|(dup, keeper)| {
            let name = dup
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let size = crate::engine::file_size(&dup);
            item(
                Category::Duplicates,
                &mut idx,
                &name,
                Some(dup),
                size,
                DeleteKind::Trash,
                Risk::Medium,
                format!("duplicate of {}", keeper.display()),
            )
        })
        .collect();
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}

fn hash_file(p: &std::path::Path) -> Option<u64> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::Hasher;
    use std::io::Read;
    let mut f = std::fs::File::open(p).ok()?;
    let mut hasher = DefaultHasher::new();
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.write(&buf[..n]);
    }
    Some(hasher.finish())
}
