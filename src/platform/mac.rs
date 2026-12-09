//! macOS specifics. Paths follow the shipped layout of each tool, not a guess.

use super::{AppDir, CacheRoot, Mem, Proc, Reading};
use crate::engine::{run_cmd, Manager};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const OS_LABEL: &str = "macOS";

pub fn home() -> PathBuf {
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    if let Ok(user) = std::env::var("USER") {
        let p = PathBuf::from("/Users").join(user);
        if p.is_dir() {
            return p;
        }
    }
    PathBuf::from("/tmp")
}

/// Cache folders the scanners size. Rel to home, label, owner, purge command.
const CACHES: [(&str, &str, Manager, Option<&str>); 24] = [
    (
        ".npm/_cacache",
        "npm cache",
        Manager::Npm,
        Some("npm cache clean --force"),
    ),
    (".npm/_logs", "npm logs", Manager::Npm, None),
    (
        ".pnpm-store",
        "pnpm store",
        Manager::Pnpm,
        Some("pnpm store prune"),
    ),
    (
        "Library/pnpm/store",
        "pnpm store",
        Manager::Pnpm,
        Some("pnpm store prune"),
    ),
    (
        "Library/Caches/Yarn",
        "yarn cache",
        Manager::Yarn,
        Some("yarn cache clean"),
    ),
    (
        ".yarn/cache",
        "yarn global cache",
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
        "Library/Caches/deno",
        "deno cache",
        Manager::Deno,
        Some("deno cache --reload"),
    ),
    (
        "Library/Caches/pip",
        "pip cache",
        Manager::Pip,
        Some("python3 -m pip cache purge"),
    ),
    (
        ".cache/pip",
        "pip cache",
        Manager::Pip,
        Some("python3 -m pip cache purge"),
    ),
    (".cache/uv", "uv cache", Manager::Uv, Some("uv cache clean")),
    (
        "Library/Caches/pypoetry",
        "poetry cache",
        Manager::Poetry,
        None,
    ),
    (
        ".cache/pre-commit",
        "pre-commit cache",
        Manager::Other,
        None,
    ),
    (".cache/torch", "torch hub cache", Manager::Other, None),
    (".cache/whisper", "whisper models", Manager::Other, None),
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
    (
        "Library/Caches/Homebrew",
        "homebrew download cache",
        Manager::Brew,
        Some("brew cleanup --prune=all"),
    ),
    (".cache/pipx", "pipx cache", Manager::Pipx, None),
    (
        ".composer/cache",
        "composer cache",
        Manager::Composer,
        Some("composer clear-cache"),
    ),
    (
        "Library/Caches/com.apple.dt.Xcode",
        "xcode build cache",
        Manager::Xcode,
        None,
    ),
    (".cache/huggingface", "hf hub cache", Manager::Hf, None),
];

pub fn cache_roots() -> Vec<CacheRoot> {
    let home = home();
    CACHES
        .iter()
        .map(|(rel, label, mgr, cmd)| CacheRoot {
            path: home.join(rel),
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
            dir: PathBuf::from("/Applications"),
            admin: true,
        },
        AppDir {
            dir: PathBuf::from("/Applications/Utilities"),
            admin: true,
        },
        AppDir {
            dir: home().join("Applications"),
            admin: false,
        },
    ]
}

pub fn bin_dirs() -> Vec<PathBuf> {
    let home = home();
    vec![
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join(".bun/bin"),
        home.join("go/bin"),
        home.join(".deno/bin"),
    ]
}

/// (folder, needs admin) for things that start at login.
pub fn startup_dirs() -> Vec<(PathBuf, bool)> {
    vec![
        (home().join("Library/LaunchAgents"), false),
        (PathBuf::from("/Library/LaunchAgents"), true),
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

fn vm_stat() -> Option<String> {
    run_cmd("vm_stat", &[], Duration::from_secs(2))
}

fn page_size() -> u64 {
    let Some(text) = vm_stat() else { return 4096 };
    text.split("page size of ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(4096)
}

fn pages(text: &str, name: &str) -> u64 {
    for line in text.lines() {
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        if key.trim() != name {
            continue;
        }
        let digits: String = val.chars().filter(|c| c.is_ascii_digit()).collect();
        return digits.parse().unwrap_or(0);
    }
    0
}

pub fn mem() -> Mem {
    let page = page_size();
    let Some(text) = vm_stat() else {
        return Mem::default();
    };
    let total = run_cmd("sysctl", &["-n", "hw.memsize"], Duration::from_secs(2))
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let free_pages = pages(&text, "Pages free")
        + pages(&text, "Pages inactive")
        + pages(&text, "Pages speculative");
    let wired = pages(&text, "Pages wired down") * page;
    let purgeable = pages(&text, "Pages purgeable") * page;
    let available = free_pages * page;
    let used = total.saturating_sub(available);
    let swap =
        run_cmd("sysctl", &["-n", "vm.swapusage"], Duration::from_secs(2)).unwrap_or_default();
    let swap_total = swap_field(&swap, "total = ").unwrap_or(0);
    let swap_used = swap_field(&swap, "used = ").unwrap_or(0);
    Mem {
        total,
        free: available,
        used,
        wired,
        purgeable,
        swap_used,
        swap_total,
    }
}

/// `total = 2048.00M  used = 512.50M` -> bytes.
fn swap_field(text: &str, key: &str) -> Option<u64> {
    let rest = text.split(key).nth(1)?;
    let mut parts = rest.split_whitespace();
    let number: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or("M");
    let scale = match unit.chars().next()? {
        'K' => 1024.0,
        'M' => 1024.0 * 1024.0,
        'G' => 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    Some((number * scale) as u64)
}

pub fn procs() -> Vec<Proc> {
    let Some(text) = run_cmd(
        "ps",
        &["-axo", "pid=,rss=,pcpu=,comm="],
        Duration::from_secs(4),
    ) else {
        return Vec::new();
    };
    parse_ps(&text)
}

/// Shared with linux, whose `ps` accepts the same columns.
pub fn parse_ps(text: &str) -> Vec<Proc> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(rss), Some(cpu)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(pid), Ok(rss), Ok(cpu)) =
            (pid.parse::<u32>(), rss.parse::<u64>(), cpu.parse::<f32>())
        else {
            continue;
        };
        let comm = parts.collect::<Vec<_>>().join(" ");
        if comm.is_empty() {
            continue;
        }
        out.push(Proc {
            pid,
            rss_kb: rss,
            cpu,
            comm,
        });
    }
    out
}

pub fn gpu() -> Vec<Reading> {
    let mut out = Vec::new();
    let chip = run_cmd(
        "sysctl",
        &["-n", "machdep.cpu.brand_string"],
        Duration::from_secs(2),
    )
    .unwrap_or_else(|| "apple silicon".into());
    out.push(Reading {
        label: "chip".into(),
        value: chip.trim().to_string(),
    });

    if let Some(text) = run_cmd(
        "system_profiler",
        &["SPDisplaysDataType"],
        Duration::from_secs(8),
    ) {
        for line in text.lines() {
            let t = line.trim();
            for key in [
                "Chipset Model:",
                "Total Number of Cores:",
                "Metal Support:",
                "Vendor:",
            ] {
                if let Some(v) = t.strip_prefix(key) {
                    out.push(Reading {
                        label: key.trim_end_matches(':').to_lowercase(),
                        value: v.trim().to_string(),
                    });
                }
            }
        }
    }
    let m = mem();
    out.push(Reading {
        label: "unified memory".into(),
        value: crate::engine::fmt_bytes(m.total),
    });
    out
}

/// `purge` asks the kernel to drop purgeable pages. Returns bytes freed, which
/// is often zero on a healthy machine, and that is the honest answer.
pub fn purge() -> Option<u64> {
    let before = mem().wired;
    let script = "do shell script \"purge\" with administrator privileges";
    if !crate::engine::run_cmd_ok("osascript", &["-e", script]) {
        return None;
    }
    let after = mem().wired;
    Some(before.saturating_sub(after))
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Root command through the standard auth dialog.
pub fn admin_run(cmd: &str) -> bool {
    let script = format!(
        "do shell script \"{}\" with administrator privileges",
        cmd.replace('\\', "\\\\").replace('"', "\\\"")
    );
    crate::engine::run_cmd_ok("osascript", &["-e", &script])
}

pub fn admin_remove(path: &Path) -> bool {
    admin_run(&format!("rm -rf {}", sh_quote(&path.to_string_lossy())))
}

/// Run a shell line the way the user's own shell would.
pub fn shell(cmd: &str) -> bool {
    crate::engine::run_cmd_ok("sh", &["-c", cmd])
}

pub fn trash_dir() -> PathBuf {
    home().join(".Trash")
}

/// Move into ~/.Trash with collision-safe naming; copy across devices.
pub fn move_to_trash(path: &Path) -> anyhow::Result<()> {
    use anyhow::Context;
    let name = path.file_name().context("no file name to trash")?;
    let trash = trash_dir();
    std::fs::create_dir_all(&trash)?;
    let mut dest = trash.join(name);
    if dest.exists() {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        dest = trash.join(format!("{}-{}", name.to_string_lossy(), stamp));
    }
    match std::fs::rename(path, &dest) {
        Ok(_) => Ok(()),
        Err(_) => {
            if path.is_dir() {
                copy_tree(path, &dest)?;
                std::fs::remove_dir_all(path)?;
            } else {
                std::fs::copy(path, &dest)?;
                std::fs::remove_file(path)?;
            }
            Ok(())
        }
    }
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
    run_cmd("sw_vers", &["-productVersion"], Duration::from_secs(2))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// True when the process is still there and not a zombie. `kill -0` says yes
/// to a zombie, and a zombie holds no memory.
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
