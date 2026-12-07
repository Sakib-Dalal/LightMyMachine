use crate::cleaners::{children_of, dir_item, item, home_dir};
use crate::engine::{Category, DeleteKind, Item, Risk};
use rayon::prelude::*;
use std::path::PathBuf;

pub fn scan() -> Vec<Item> {
    let home = home_dir();
    let mut idx = 0usize;
    let mut out = Vec::new();

    // User caches: each top-level child of ~/Library/Caches is one item.
    // Sized in parallel: every child is an independent tree.
    let caches = home.join("Library/Caches");
    // Editor and SDK caches have their own tab; skipping them here stops the
    // same gigabytes showing up twice.
    let children: Vec<PathBuf> = children_of(&caches)
        .into_iter()
        .filter(|c| c.is_dir())
        .filter(|c| {
            let name = c.file_name().unwrap_or_default().to_string_lossy();
            name != "JetBrains" && name != "Google"
        })
        .collect();
    let sized: Vec<(String, PathBuf, u64)> = children
        .par_iter()
        .map(|child| {
            let name = child.file_name().unwrap_or_default().to_string_lossy().to_string();
            (name, child.clone(), crate::engine::dir_size(child))
        })
        .collect();
    for (name, path, size) in sized {
        if size == 0 {
            continue;
        }
        out.push(item(Category::System, &mut idx, &name, Some(path), size, DeleteKind::Rm, Risk::Low, "user cache".into()));
    }

    // Logs and crash reports.
    for (rel, note) in [
        ("Library/Logs", "user log files"),
        ("Library/Logs/DiagnosticReports", "crash reports"),
    ] {
        if let Some(it) = dir_item(Category::System, &mut idx, &home.join(rel), rel, DeleteKind::Rm, Risk::Low, note.into()) {
            out.push(it);
        }
    }

    // Trash itself.
    let trash = home.join(".Trash");
    if trash.exists() {
        let size = crate::engine::dir_size(&trash);
        out.push(item(Category::System, &mut idx, "Trash", Some(trash), size, DeleteKind::Rm, Risk::Medium, "empty the trash".into()));
    }

    out
}

/// System-level storage outside the home folder: /Library and /private/var.
/// These belong to root, so removal goes through the macOS admin prompt.
/// Sizes come from du as the current user, which cannot read some root-only
/// subfolders, so they are lower bounds.
pub fn system_wide() -> Vec<Item> {
    let mut idx = 10_000usize;
    let mut out = Vec::new();

    let dirs: [(&str, &str, &str); 9] = [
        ("/Library/Caches", "System caches", "shared caches, rebuilt on demand"),
        ("/Library/Logs", "System logs", "shared log files"),
        ("/private/var/log", "Var logs", "unified logging archives"),
        ("/private/var/tmp", "System temp", "system temporary files"),
        ("/Library/Updates", "OS update downloads", "downloaded macOS updates"),
        ("/private/var/db/diagnostics", "Diagnostic data", "diagnostic pipeline logs"),
        ("/private/var/db/DiagnosticPipeline", "Diagnostic pipeline", "pipeline work data"),
        ("/Library/Developer/CoreSimulator/Caches", "Simulator runtime caches", "simulator caches shared by all users"),
        ("/Library/Apple/System/Library/AssetsV2", "System asset caches", "asset caches, re-downloaded by macOS"),
    ];
    for (path, name, note) in dirs {
        let p = PathBuf::from(path);
        if !p.exists() {
            continue;
        }
        let size = crate::engine::du_kb(&p);
        if size == 0 {
            continue;
        }
        out.push(item(Category::System, &mut idx, name, Some(p), size, DeleteKind::AdminRm, Risk::Medium, format!("{} · asks for password", note)));
    }

    // User temp folders under /private/var/folders are user-owned, no password needed.
    if let Some(tmp) = std::env::temp_dir().parent().map(|p| p.to_path_buf()) {
        for sub in ["T", "C"] {
            let p = tmp.join(sub);
            if p.is_dir() {
                let size = crate::engine::du_kb(&p);
                if size > 0 {
                    out.push(item(
                        Category::System,
                        &mut idx,
                        &format!("temp files ({})", sub),
                        Some(p),
                        size,
                        DeleteKind::Rm,
                        Risk::Low,
                        "per-user temp, also cleared on reboot".into(),
                    ));
                }
            }
        }
    }

    let sleepimage = PathBuf::from("/private/var/vm/sleepimage");
    if sleepimage.exists() {
        let size = crate::engine::file_size(&sleepimage);
        out.push(item(Category::System, &mut idx, "sleepimage", Some(sleepimage), size, DeleteKind::AdminRm, Risk::Medium, "hibernation image · rebuilds on next sleep · asks for password".into()));
    }

    // APFS local snapshots are the bulk of "System Data". tmutil reports no size,
    // so they carry 0 B and the note explains what they are.
    if let Some(list) = crate::engine::run_cmd("tmutil", &["listlocalsnapshots", "/"], std::time::Duration::from_secs(5)) {
        for line in list.lines() {
            let stamp = line.trim();
            if !stamp.starts_with("com.apple.") {
                continue;
            }
            let short: String = stamp.trim_start_matches("com.apple.").chars().take(30).collect();
            out.push(item(
                Category::System,
                &mut idx,
                &format!("snapshot {}", short),
                None,
                0,
                DeleteKind::AdminSnap,
                Risk::Medium,
                format!("APFS local snapshot · frees space on delete · asks for password · {}", stamp),
            ));
        }
    }

    out
}