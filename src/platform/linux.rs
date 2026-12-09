//! Linux specifics. XDG paths, /proc for memory, `ps` for processes, and the
//! freedesktop trash spec so a deleted file is still recoverable.

use super::{AppDir, CacheRoot, Mem, Proc, Reading};
use crate::engine::{run_cmd, Manager};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const OS_LABEL: &str = "Linux";

pub fn home() -> PathBuf {
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    PathBuf::from("/tmp")
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var(var)
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(fallback))
}

const CACHES: [(&str, &str, Manager, Option<&str>); 22] = [
    (
        ".npm/_cacache",
        "npm cache",
        Manager::Npm,
        Some("npm cache clean --force"),
    ),
    (".npm/_logs", "npm logs", Manager::Npm, None),
    (
        ".local/share/pnpm/store",
        "pnpm store",
        Manager::Pnpm,
        Some("pnpm store prune"),
    ),
    (
        ".cache/yarn",
        "yarn cache",
        Manager::Yarn,
        Some("yarn cache clean"),
    ),
    (
        ".bun/install/cache",
        "bun cache",
        Manager::Bun,
        Some("bun pm cache rm"),
    ),
    (
        ".cache/deno",
        "deno cache",
        Manager::Deno,
        Some("deno cache --reload"),
    ),
    (
        ".cache/pip",
        "pip cache",
        Manager::Pip,
        Some("python3 -m pip cache purge"),
    ),
    (".cache/uv", "uv cache", Manager::Uv, Some("uv cache clean")),
    (".cache/pypoetry", "poetry cache", Manager::Poetry, None),
    (
        ".cache/pre-commit",
        "pre-commit cache",
        Manager::Other,
        None,
    ),
    (".cache/torch", "torch hub cache", Manager::Other, None),
    (".cache/whisper", "whisper models", Manager::Other, None),
    (".cache/huggingface", "hf hub cache", Manager::Hf, None),
    (".gradle/caches", "gradle cache", Manager::Gradle, None),
    (".m2/repository", "maven repository", Manager::Maven, None),
    (
        "go/pkg/mod",
        "go module cache",
        Manager::Go,
        Some("go clean -modcache"),
    ),
    (
        ".cargo/registry",
        "cargo registry (re-downloads on next build)",
        Manager::Cargo,
        None,
    ),
    (".cache/pipx", "pipx cache", Manager::Pipx, None),
    (
        ".composer/cache",
        "composer cache",
        Manager::Composer,
        Some("composer clear-cache"),
    ),
    (
        "var/cache/apt/archives",
        "apt package cache",
        Manager::System,
        Some("sudo apt-get clean"),
    ),
    (".cache/flatpak", "flatpak cache", Manager::Other, None),
    (".cache/thumbnails", "thumbnail cache", Manager::Other, None),
];

pub fn cache_roots() -> Vec<CacheRoot> {
    let home = home();
    CACHES
        .iter()
        .map(|(rel, label, mgr, cmd)| CacheRoot {
            path: if let Some(stripped) = rel.strip_prefix("var/") {
                PathBuf::from("/").join("var").join(stripped)
            } else {
                home.join(rel)
            },
            label: (*label).to_string(),
            manager: *mgr,
            cmd: cmd.map(|c| c.to_string()),
        })
        .filter(|c| c.path.exists())
        .collect()
}

pub fn app_dirs() -> Vec<AppDir> {
    vec![
        AppDir {
            dir: PathBuf::from("/usr/share/applications"),
            admin: true,
        },
        AppDir {
            dir: PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            admin: true,
        },
        AppDir {
            dir: home().join(".local/share/applications"),
            admin: false,
        },
    ]
}

pub fn bin_dirs() -> Vec<PathBuf> {
    let home = home();
    vec![
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join(".bun/bin"),
        home.join("go/bin"),
        home.join(".deno/bin"),
        home.join("snap/bin"),
    ]
}

pub fn startup_dirs() -> Vec<(PathBuf, bool)> {
    vec![
        (home().join(".config/systemd/user"), false),
        (home().join(".config/autostart"), false),
        (PathBuf::from("/etc/xdg/autostart"), true),
    ]
}

pub fn disk() -> Option<(u64, u64)> {
    let out = run_cmd("df", &["-k", "/"], Duration::from_secs(2))?;
    for line in out.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 {
            let total = cols[1].parse::<u64>().ok()? * 1024;
            let free = cols[3].parse::<u64>().ok()? * 1024;
            return Some((total, free));
        }
    }
    None
}

fn meminfo(field: &str) -> u64 {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            let kb: u64 = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

pub fn mem() -> Mem {
    let total = meminfo("MemTotal:");
    let available = meminfo("MemAvailable:");
    let cached = meminfo("Cached:") + meminfo("SReclaimable:");
    let swap_total = meminfo("SwapTotal:");
    let swap_free = meminfo("SwapFree:");
    Mem {
        total,
        free: available,
        used: total.saturating_sub(available),
        // There is no wired pool on Linux; unevictable pages are the closest
        // thing and they are not something a cleaner can hand back.
        wired: meminfo("Unevictable:"),
        purgeable: cached,
        swap_used: swap_total.saturating_sub(swap_free),
        swap_total,
    }
}

pub fn procs() -> Vec<Proc> {
    let Some(text) = run_cmd(
        "ps",
        &["-axo", "pid=,rss=,pcpu=,comm="],
        Duration::from_secs(4),
    ) else {
        return Vec::new();
    };
    super::parse_ps(&text)
}

pub fn gpu() -> Vec<Reading> {
    let mut out = Vec::new();
    if let Some(text) = run_cmd(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total,memory.used,driver_version",
            "--format=csv,noheader",
        ],
        Duration::from_secs(4),
    ) {
        for line in text.lines() {
            let cols: Vec<&str> = line.split(',').map(|c| c.trim()).collect();
            if cols.len() >= 3 {
                out.push(Reading {
                    label: "gpu".into(),
                    value: cols[0].to_string(),
                });
                out.push(Reading {
                    label: "vram".into(),
                    value: format!("{} total · {} used", cols[1], cols[2]),
                });
                if let Some(driver) = cols.get(3) {
                    out.push(Reading {
                        label: "driver".into(),
                        value: driver.to_string(),
                    });
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(text) = run_cmd("lspci", &[], Duration::from_secs(4)) {
            let mut n = 0;
            for line in text.lines() {
                if line.contains("VGA compatible controller") || line.contains("3D controller") {
                    n += 1;
                    let name = line.split(": ").nth(1).unwrap_or(line).to_string();
                    out.push(Reading {
                        label: format!("display {n}"),
                        value: name,
                    });
                }
            }
        }
    }
    if out.is_empty() {
        out.push(Reading {
            label: "gpu".into(),
            value: "no readable gpu telemetry".into(),
        });
    }
    out
}

/// No user-space equivalent of `purge`; dropping caches needs root and takes
/// the page cache from every process, so it is refused on purpose.
pub fn purge() -> Option<u64> {
    None
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// pkexec shows the desktop's own password dialog; sudo -n only works when the
/// session already has a ticket.
pub fn admin_run(cmd: &str) -> bool {
    if crate::engine::run_cmd_ok("pkexec", &["sh", "-c", cmd]) {
        return true;
    }
    crate::engine::run_cmd_ok("sudo", &["-n", "sh", "-c", cmd])
}

pub fn admin_remove(path: &Path) -> bool {
    admin_run(&format!("rm -rf {}", sh_quote(&path.to_string_lossy())))
}

pub fn shell(cmd: &str) -> bool {
    crate::engine::run_cmd_ok("sh", &["-c", cmd])
}

pub fn trash_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("Trash/files")
}

/// Move into the trash and write the .trashinfo the spec requires, so file
/// managers can offer a restore.
pub fn move_to_trash(path: &Path) -> anyhow::Result<()> {
    use anyhow::Context;
    let files = trash_dir();
    let info = xdg("XDG_DATA_HOME", ".local/share").join("Trash/info");
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let name = path
        .file_name()
        .context("no file name to trash")?
        .to_string_lossy()
        .to_string();
    let mut dest = files.join(&name);
    let mut n = 1;
    while dest.exists() {
        dest = files.join(format!("{}.{}", name, n));
        n += 1;
    }
    let entry = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        path.display(),
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S")
    );
    std::fs::write(
        info.join(format!(
            "{}.trashinfo",
            dest.file_name().unwrap().to_string_lossy()
        )),
        entry,
    )?;
    std::fs::rename(path, &dest).or_else(|_| {
        // Cross-device: copy then remove.
        if path.is_dir() {
            copy_tree(path, &dest)?;
            std::fs::remove_dir_all(path)
        } else {
            std::fs::copy(path, &dest)?;
            std::fs::remove_file(path)
        }
    })?;
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

pub fn os_version() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines().find(|l| l.starts_with("PRETTY_NAME=")).map(|l| {
                l.trim_start_matches("PRETTY_NAME=")
                    .trim_matches('"')
                    .to_string()
            })
        })
        .unwrap_or_else(|| "linux".into())
}

pub fn process_alive(pid: u32) -> bool {
    let out = Command::new("ps")
        .args(["-o", "state=", "-p", &pid.to_string()])
        .output();
    match out {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            let s = s.trim();
            !s.is_empty() && !s.starts_with('Z')
        }
        Err(_) => false,
    }
}

pub fn signal(pid: u32, hard: bool) -> bool {
    let flag = if hard { "-KILL" } else { "-TERM" };
    Command::new("kill")
        .args([flag, &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
