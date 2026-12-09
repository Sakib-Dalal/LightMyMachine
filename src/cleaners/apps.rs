//! Uninstaller: application bundles, self-installed cli binaries and the
//! package-managed tools behind them. Nothing here is a cache, so every row is
//! a real removal and each one names the command that will run.

use crate::engine::{self, Category, DeleteKind, Item, Manager, Risk};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn bin_size(p: &Path) -> u64 {
    std::fs::symlink_metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// One row for an installed application. The shape differs per OS: `.app` on
/// macOS, `.desktop` on Linux, a program folder on Windows.
fn app_row(idx: &mut usize, path: &Path, admin: bool, out: &mut Vec<Item>) {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let is_dir = path.is_dir();

    #[cfg(target_os = "macos")]
    if ext != "app" {
        return;
    }
    #[cfg(target_os = "linux")]
    if ext != "desktop" {
        return;
    }
    #[cfg(target_os = "windows")]
    if !is_dir {
        return;
    }

    let raw = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let name = raw
        .trim_end_matches(".app")
        .trim_end_matches(".desktop")
        .to_string();
    if name.is_empty()
        || name.starts_with('.')
        || name == "LightMyMachine"
        || name == "lightmymachine"
    {
        return;
    }
    let size = if is_dir {
        engine::dir_size(path)
    } else {
        bin_size(path)
    };
    if size == 0 {
        return;
    }
    let note = if cfg!(target_os = "linux") && ext == "desktop" {
        "launcher entry · the app files stay put".to_string()
    } else {
        // The group header and the how column already say how it goes.
        "app bundle".to_string()
    };
    let mut it = crate::cleaners::item(
        Category::Apps,
        idx,
        &name,
        Some(path.to_path_buf()),
        size,
        if admin {
            DeleteKind::AdminRm
        } else {
            DeleteKind::Trash
        },
        Risk::Medium,
        note,
    );
    it.manager = Manager::App;
    out.push(it);
}

fn app_bundles(idx: &mut usize, out: &mut Vec<Item>) {
    let mut seen = 0;
    for dir in crate::platform::app_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir.dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if seen > 160 {
                break;
            }
            let path = entry.path();
            if path.is_dir() && path.extension().and_then(|e| e.to_str()) == Some("app") {
                seen += 1;
                app_row(idx, &path, dir.admin, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
                seen += 1;
                app_row(idx, &path, dir.admin, out);
            } else if path.is_dir() && cfg!(target_os = "windows") {
                seen += 1;
                app_row(idx, &path, dir.admin, out);
            }
        }
    }
}

/// Tools a person put there by hand: a single binary in a user bin folder.
/// uv and pipx put shims in the same folder, so those get their own package row
/// instead of a bare delete.
fn local_binaries(idx: &mut usize, shims: &[String], out: &mut Vec<Item>) {
    let home = engine::home();
    let dirs = [
        home.join(".local/bin"),
        home.join("bin"),
        home.join("Applications"),
    ];
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name == "lmm" || name == "lightmymachine" || name == "lightmymac" {
                continue;
            }
            if shims.iter().any(|s| s == name) {
                continue;
            }
            let mut it = crate::cleaners::item(
                Category::Apps,
                idx,
                name,
                Some(path.clone()),
                bin_size(&path),
                DeleteKind::Trash,
                Risk::Medium,
                "cli binary · moves to the trash".to_string(),
            );
            it.manager = Manager::App;
            out.push(it);
        }
    }
}

fn lines_of(cmd: &str, args: &[&str]) -> Vec<String> {
    let Some(text) = engine::run_cmd(cmd, args, Duration::from_secs(12)) else {
        return Vec::new();
    };
    text.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// `cargo install --list` prints "name v1.2.3:" then its binaries.
fn cargo_tools(idx: &mut usize, out: &mut Vec<Item>) {
    let bin_dir = engine::home().join(".cargo/bin");
    for line in lines_of("cargo", &["install", "--list"]) {
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let head = line.trim_end_matches(':');
        let Some(n) = head.split_whitespace().next().map(|s| s.to_string()) else {
            continue;
        };
        let size = bin_size(&bin_dir.join(&n));
        let mut it = crate::cleaners::item(
            Category::Apps,
            idx,
            &n,
            None,
            size,
            DeleteKind::Pkg,
            Risk::Medium,
            format!("$ cargo uninstall {n}"),
        );
        it.manager = Manager::Cargo;
        out.push(it);
    }
}

fn npm_tools(idx: &mut usize, out: &mut Vec<Item>) {
    for path in lines_of("npm", &["root", "-g"]).into_iter().take(1) {
        let root = PathBuf::from(path);
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let mut it = crate::cleaners::item(
                Category::Apps,
                idx,
                name,
                Some(path.clone()),
                engine::dir_size(&path),
                DeleteKind::Pkg,
                Risk::Medium,
                format!("$ npm rm -g {name}"),
            );
            it.manager = Manager::Npm;
            out.push(it);
        }
    }
}

/// pipx writes a shim named after the tool into a user bin folder.
fn pipx_tools(idx: &mut usize, out: &mut Vec<Item>, shims: &mut Vec<String>) {
    for line in lines_of("pipx", &["list", "--short"]) {
        let Some(name) = line.split_whitespace().next() else {
            continue;
        };
        if name.is_empty() || name.starts_with('-') {
            continue;
        }
        shims.push(name.to_string());
        let mut it = crate::cleaners::item(
            Category::Apps,
            idx,
            name,
            None,
            0,
            DeleteKind::Pkg,
            Risk::Medium,
            format!("$ pipx uninstall {name}"),
        );
        it.manager = Manager::Pipx;
        out.push(it);
    }
}

fn uv_tools(idx: &mut usize, out: &mut Vec<Item>, shims: &mut Vec<String>) {
    for line in lines_of("uv", &["tool", "list"]) {
        if line.ends_with(':') || line.starts_with('-') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else { continue };
        if !parts.next().map(|v| v.starts_with('v')).unwrap_or(false) {
            continue;
        }
        shims.push(name.to_string());
        let mut it = crate::cleaners::item(
            Category::Apps,
            idx,
            name,
            None,
            0,
            DeleteKind::Pkg,
            Risk::Medium,
            format!("$ uv tool uninstall {name}"),
        );
        it.manager = Manager::Uv;
        out.push(it);
    }
}

#[cfg(target_os = "macos")]
fn brew_packages(idx: &mut usize, out: &mut Vec<Item>) {
    let Some(cellar) = lines_of("brew", &["--cellar"]).into_iter().next() else {
        return;
    };
    let cellar = PathBuf::from(cellar);
    for flag in ["--formula", "--cask"] {
        for name in lines_of("brew", &["list", flag]).into_iter().take(300) {
            if name.starts_with('-') {
                continue;
            }
            let dir = cellar.join(&name);
            let size = if dir.exists() {
                engine::dir_size(&dir)
            } else {
                0
            };
            let mut it = crate::cleaners::item(
                Category::Apps,
                idx,
                &name,
                Some(dir),
                size,
                DeleteKind::Pkg,
                Risk::Medium,
                format!("$ brew uninstall {flag} {name}"),
            );
            it.manager = Manager::Brew;
            out.push(it);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn brew_packages(_idx: &mut usize, _out: &mut Vec<Item>) {}

/// Scoop keeps one folder per app under its root; `scoop uninstall` is the
/// clean path and it also removes the shim.
#[cfg(target_os = "windows")]
fn scoop_packages(idx: &mut usize, out: &mut Vec<Item>) {
    for line in lines_of("scoop", &["list"]).into_iter().skip(3) {
        let Some(name) = line.split_whitespace().next() else {
            continue;
        };
        if name.starts_with('-') || name.is_empty() {
            continue;
        }
        let mut it = crate::cleaners::item(
            Category::Apps,
            idx,
            name,
            None,
            0,
            DeleteKind::Pkg,
            Risk::Medium,
            format!("$ scoop uninstall {name}"),
        );
        it.manager = Manager::Scoop;
        out.push(it);
    }
}

#[cfg(not(target_os = "windows"))]
fn scoop_packages(_idx: &mut usize, _out: &mut Vec<Item>) {}

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();
    app_bundles(&mut idx, &mut out);
    let mut shims: Vec<String> = Vec::new();
    pipx_tools(&mut idx, &mut out, &mut shims);
    uv_tools(&mut idx, &mut out, &mut shims);
    local_binaries(&mut idx, &shims, &mut out);
    cargo_tools(&mut idx, &mut out);
    npm_tools(&mut idx, &mut out);
    brew_packages(&mut idx, &mut out);
    scoop_packages(&mut idx, &mut out);
    out
}
