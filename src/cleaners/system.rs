use crate::cleaners::{dir_item, home_dir, item};
use crate::engine::{Category, DeleteKind, Item, Risk};
use rayon::prelude::*;
use std::path::PathBuf;

/// Folders holding per-app caches. macOS has one Library/Caches; Linux uses
/// ~/.cache; Windows spreads them under AppData.
fn cache_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs = Vec::new();
    #[cfg(target_os = "macos")]
    dirs.push(home.join("Library/Caches"));
    #[cfg(target_os = "linux")]
    dirs.push(home.join(".cache"));
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Temp"));
        }
        dirs.push(home.join("AppData/Local/Temp"));
    }
    dirs
}

pub fn scan() -> Vec<Item> {
    let home = home_dir();
    let mut idx = 0usize;
    let mut out = Vec::new();

    // One row per top-level cache folder, sized in parallel.
    for caches in cache_dirs() {
        let children: Vec<PathBuf> = crate::cleaners::children_of(&caches)
            .into_iter()
            .filter(|c| c.is_dir())
            .filter(|c| {
                let name = c
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                // Editor and tool caches have their own section; listing them
                // twice would double the headline figure.
                !matches!(
                    name.as_str(),
                    "JetBrains"
                        | "Google"
                        | "pip"
                        | "uv"
                        | "npm"
                        | "yarn"
                        | "pnpm"
                        | "huggingface"
                        | "torch"
                        | "whisper"
                        | "pre-commit"
                        | "pypoetry"
                        | "cargo"
                        | "go-build"
                        | "deno"
                        | "bun"
                )
            })
            .collect();
        let sized: Vec<(String, PathBuf, u64)> = children
            .par_iter()
            .map(|child| {
                let name = child
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                (name, child.clone(), crate::engine::dir_size(child))
            })
            .collect();
        for (name, path, size) in sized {
            if size == 0 {
                continue;
            }
            out.push(item(
                Category::System,
                &mut idx,
                &name,
                Some(path),
                size,
                DeleteKind::Rm,
                Risk::Low,
                "user cache".into(),
            ));
        }
    }

    // Logs and crash reports, where the platform keeps them.
    let mut logs: Vec<(&str, &str)> = vec![];
    #[cfg(target_os = "macos")]
    logs.extend([
        ("Library/Logs", "user log files"),
        ("Library/Logs/DiagnosticReports", "crash reports"),
    ]);
    #[cfg(target_os = "linux")]
    logs.push((".local/share/logs", "user log files"));
    #[cfg(target_os = "windows")]
    logs.push(("AppData/Local/CrashDumps", "crash dumps"));
    for (rel, note) in logs {
        if let Some(it) = dir_item(
            Category::System,
            &mut idx,
            &home.join(rel),
            rel,
            DeleteKind::Rm,
            Risk::Low,
            note.into(),
        ) {
            out.push(it);
        }
    }

    // The trash itself, wherever it lives.
    let trash = crate::platform::trash_dir();
    if trash.exists() {
        let size = crate::engine::dir_size(&trash);
        if size > 0 {
            out.push(item(
                Category::System,
                &mut idx,
                "Trash",
                Some(trash),
                size,
                DeleteKind::Rm,
                Risk::Medium,
                "empty the trash".into(),
            ));
        }
    }

    out
}

/// Storage outside the home folder. Every row needs elevation, so the note says
/// so before the dialog appears.
pub fn system_wide() -> Vec<Item> {
    let mut idx = 10_000usize;
    let mut out = Vec::new();

    #[cfg(target_os = "macos")]
    {
        let dirs: [(&str, &str, &str); 9] = [
            (
                "/Library/Caches",
                "System caches",
                "shared caches, rebuilt on demand",
            ),
            ("/Library/Logs", "System logs", "shared log files"),
            ("/private/var/log", "Var logs", "unified logging archives"),
            ("/private/var/tmp", "System temp", "system temporary files"),
            (
                "/Library/Updates",
                "OS update downloads",
                "downloaded macOS updates",
            ),
            (
                "/private/var/db/diagnostics",
                "Diagnostic data",
                "diagnostic pipeline logs",
            ),
            (
                "/private/var/db/DiagnosticPipeline",
                "Diagnostic pipeline",
                "pipeline work data",
            ),
            (
                "/Library/Developer/CoreSimulator/Caches",
                "Simulator runtime caches",
                "simulator caches shared by all users",
            ),
            (
                "/Library/Apple/System/Library/AssetsV2",
                "System asset caches",
                "asset caches, re-downloaded by macOS",
            ),
        ];
        for (path, name, note) in dirs {
            push_admin(&mut out, &mut idx, PathBuf::from(path), name, note);
        }
        // User temp folders under /private/var/folders are user-owned.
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
            out.push(item(
                Category::System,
                &mut idx,
                "sleepimage",
                Some(sleepimage),
                size,
                DeleteKind::AdminRm,
                Risk::Medium,
                "hibernation image · rebuilds on next sleep · asks for password".into(),
            ));
        }

        // APFS local snapshots are the bulk of "System Data". tmutil reports no
        // size, so they carry 0 B and the note explains what they are.
        if let Some(list) = crate::engine::run_cmd(
            "tmutil",
            &["listlocalsnapshots", "/"],
            std::time::Duration::from_secs(5),
        ) {
            for line in list.lines() {
                let stamp = line.trim();
                if !stamp.starts_with("com.apple.") {
                    continue;
                }
                let short: String = stamp
                    .trim_start_matches("com.apple.")
                    .chars()
                    .take(30)
                    .collect();
                out.push(item(
                    Category::System,
                    &mut idx,
                    &format!("snapshot {}", short),
                    None,
                    0,
                    DeleteKind::AdminSnap,
                    Risk::Medium,
                    format!(
                        "APFS local snapshot · frees space on delete · asks for password · {}",
                        stamp
                    ),
                ));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        for (path, name, note) in [
            (
                "/var/cache/apt/archives",
                "apt archives",
                "downloaded .deb files",
            ),
            ("/var/log/journal", "system journal", "binary system logs"),
            ("/var/tmp", "system temp", "survives a reboot on purpose"),
            ("/var/log", "system logs", "text logs"),
            ("/var/cache", "system caches", "package manager caches"),
        ] {
            push_admin(&mut out, &mut idx, PathBuf::from(path), name, note);
        }
        let p = PathBuf::from(std::env::temp_dir());
        if p.is_dir() {
            let size = crate::engine::du_kb(&p);
            if size > 0 {
                out.push(item(
                    Category::System,
                    &mut idx,
                    "/tmp",
                    Some(p),
                    size,
                    DeleteKind::Rm,
                    Risk::Low,
                    "temp files, cleared on reboot".into(),
                ));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let temp = std::env::temp_dir();
        let size = crate::engine::du_kb(&temp);
        if size > 0 {
            out.push(item(
                Category::System,
                &mut idx,
                "Windows temp",
                Some(temp),
                size,
                DeleteKind::Rm,
                Risk::Low,
                "temp files, cleared on reboot".into(),
            ));
        }
        for (path, name, note) in [
            (
                "C:\\Windows\\Temp",
                "system temp",
                "shared temp, needs admin",
            ),
            (
                "C:\\Windows\\SoftwareDistribution\\Download",
                "update downloads",
                "windows update cache",
            ),
        ] {
            push_admin(&mut out, &mut idx, PathBuf::from(path), name, note);
        }
    }

    out
}

fn push_admin(out: &mut Vec<Item>, idx: &mut usize, path: PathBuf, name: &str, note: &str) {
    if !path.exists() {
        return;
    }
    let size = crate::engine::du_kb(&path);
    if size == 0 {
        return;
    }
    out.push(item(
        Category::System,
        idx,
        name,
        Some(path),
        size,
        DeleteKind::AdminRm,
        Risk::Medium,
        format!("{} · asks for password", note),
    ));
}
