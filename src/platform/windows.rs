//! Windows specifics. There is no `ps` and no POSIX delete, so the readings come
//! from PowerShell CIM queries and removals go through the Recycle Bin API.

use super::{AppDir, CacheRoot, Mem, Proc, Reading};
use crate::engine::{run_cmd, run_cmd_ok, Manager};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const OS_LABEL: &str = "Windows";

pub fn home() -> PathBuf {
    for key in ["USERPROFILE", "HOME"] {
        if let Ok(h) = std::env::var(key) {
            if !h.is_empty() {
                return PathBuf::from(h);
            }
        }
    }
    PathBuf::from("C:\\Users\\Public")
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn local_app_data() -> PathBuf {
    env_path("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData/Local"))
}

fn app_data() -> PathBuf {
    env_path("APPDATA").unwrap_or_else(|| home().join("AppData/Roaming"))
}

fn powershell(script: &str) -> Option<String> {
    run_cmd(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
        Duration::from_secs(12),
    )
}

const CACHE_DIRS: [(&str, &str, Manager, Option<&str>); 14] = [
    (
        "npm-cache",
        "npm cache",
        Manager::Npm,
        Some("npm cache clean --force"),
    ),
    (
        "pip/Cache",
        "pip cache",
        Manager::Pip,
        Some("python -m pip cache purge"),
    ),
    ("uv", "uv cache", Manager::Uv, Some("uv cache clean")),
    (
        "pnpm",
        "pnpm store",
        Manager::Pnpm,
        Some("pnpm store prune"),
    ),
    (
        "yarn",
        "yarn cache",
        Manager::Yarn,
        Some("yarn cache clean"),
    ),
    ("bun", "bun cache", Manager::Bun, Some("bun pm cache rm")),
    ("deno", "deno cache", Manager::Deno, None),
    ("pypoetry", "poetry cache", Manager::Poetry, None),
    ("torch", "torch hub cache", Manager::Other, None),
    ("whisper", "whisper models", Manager::Other, None),
    ("huggingface", "hf hub cache", Manager::Hf, None),
    (
        "go-build",
        "go build cache",
        Manager::Go,
        Some("go clean -cache"),
    ),
    ("JetBrains", "jetbrains cache", Manager::JetBrains, None),
    ("Temp", "temp files", Manager::System, None),
];

pub fn cache_roots() -> Vec<CacheRoot> {
    let base = local_app_data();
    let mut out: Vec<CacheRoot> = CACHE_DIRS
        .iter()
        .map(|(rel, label, mgr, cmd)| CacheRoot {
            path: base.join(rel),
            label: (*label).to_string(),
            manager: *mgr,
            cmd: cmd.map(|c| c.to_string()),
        })
        .filter(|c| c.path.exists())
        .collect();
    // Cargo and the tools that follow the unix layout.
    for (path, label, mgr, cmd) in [
        (
            home().join(".cargo/registry"),
            "cargo registry (re-downloads on next build)",
            Manager::Cargo,
            None,
        ),
        (
            home().join("go/pkg/mod"),
            "go module cache",
            Manager::Go,
            Some("go clean -modcache"),
        ),
        (
            home().join(".gradle/caches"),
            "gradle cache",
            Manager::Gradle,
            None,
        ),
        (
            home().join(".m2/repository"),
            "maven repository",
            Manager::Maven,
            None,
        ),
    ] {
        if path.exists() {
            out.push(CacheRoot {
                path,
                label: label.to_string(),
                manager: mgr,
                cmd: cmd.map(|c| c.to_string()),
            });
        }
    }
    out
}

pub fn app_dirs() -> Vec<AppDir> {
    let local = local_app_data();
    vec![
        AppDir {
            dir: local.join("Programs"),
            admin: false,
        },
        AppDir {
            dir: PathBuf::from("C:\\Program Files"),
            admin: true,
        },
        AppDir {
            dir: PathBuf::from("C:\\Program Files (x86)"),
            admin: true,
        },
    ]
}

pub fn bin_dirs() -> Vec<PathBuf> {
    let home = home();
    let mut out = vec![
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join("scoop/shims"),
    ];
    if let Some(local) = env_path("LOCALAPPDATA") {
        out.push(local.join("Microsoft/WinGet/Links"));
        out.push(local.join("Programs"));
    }
    out
}

pub fn startup_dirs() -> Vec<(PathBuf, bool)> {
    vec![(
        app_data().join("Microsoft/Windows/Start Menu/Programs/Startup"),
        false,
    )]
}

pub fn disk() -> Option<(u64, u64)> {
    let text = powershell(
        "$d=Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='C:'\"; \"$($d.Size) $($d.FreeSpace)\"",
    )?;
    let mut parts = text.split_whitespace();
    let total: u64 = parts.next()?.parse().ok()?;
    let free: u64 = parts.next()?.parse().ok()?;
    Some((total, free))
}

pub fn mem() -> Mem {
    let text = powershell(
        "$o=Get-CimInstance Win32_OperatingSystem; \"$($o.TotalVisibleMemorySize) $($o.FreePhysicalMemory) $($o.TotalVirtualMemorySize) $($o.FreeVirtualMemory)\"",
    )
    .unwrap_or_default();
    let nums: Vec<u64> = text
        .split_whitespace()
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    let kb = |i: usize| nums.get(i).copied().unwrap_or(0) * 1024;
    let total = kb(0);
    let free = kb(1);
    let swap_total = kb(2).saturating_sub(total);
    let swap_used = swap_total.saturating_sub(kb(3));
    Mem {
        total,
        free,
        used: total.saturating_sub(free),
        wired: 0,
        purgeable: 0,
        swap_used,
        swap_total,
    }
}

/// `tasklist /FO CSV /NH` is far quicker than a CIM query and carries the
/// working set, which is the number the picker needs.
pub fn procs() -> Vec<Proc> {
    let Some(text) = run_cmd("tasklist", &["/FO", "CSV", "/NH"], Duration::from_secs(8)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let cols: Vec<String> = line
            .split("\",\"")
            .map(|c| c.trim_matches('"').to_string())
            .collect();
        if cols.len() < 5 {
            continue;
        }
        let Ok(pid) = cols[1].parse::<u32>() else {
            continue;
        };
        let mem: u64 = cols[4]
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0);
        out.push(Proc {
            pid,
            rss_kb: mem,
            cpu: 0.0,
            comm: cols[0].clone(),
        });
    }
    out
}

pub fn gpu() -> Vec<Reading> {
    let text = powershell(
        "Get-CimInstance Win32_VideoController | Select-Object -Property Name,AdapterRAM,DriverVersion | ConvertTo-Csv -NoTypeInformation",
    )
    .unwrap_or_default();
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate().skip(1) {
        let cols: Vec<String> = line
            .split("\",\"")
            .map(|c| c.trim_matches('"').to_string())
            .collect();
        if cols.len() < 3 {
            continue;
        }
        out.push(Reading {
            label: format!("gpu {}", n),
            value: cols[0].clone(),
        });
        if let Ok(bytes) = cols[1].parse::<u64>() {
            if bytes > 0 {
                out.push(Reading {
                    label: "vram".into(),
                    value: crate::engine::fmt_bytes(bytes),
                });
            }
        }
        out.push(Reading {
            label: "driver".into(),
            value: cols[2].clone(),
        });
    }
    if out.is_empty() {
        out.push(Reading {
            label: "gpu".into(),
            value: "no readable gpu telemetry".into(),
        });
    }
    out
}

/// Windows has no purge equivalent. The working set can only be trimmed per
/// process, so this stays refused.
pub fn purge() -> Option<u64> {
    None
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// Start an elevated command and wait for it. The UAC prompt is the point.
pub fn admin_run(cmd: &str) -> bool {
    let script = format!(
        "$p = Start-Process -FilePath 'cmd.exe' -ArgumentList '/c {}' -Verb RunAs -PassThru -Wait; exit $p.ExitCode",
        ps_quote(cmd)
    );
    run_cmd_ok("powershell", &["-NoProfile", "-Command", &script])
}

pub fn admin_remove(path: &Path) -> bool {
    admin_run(&format!("rmdir /s /q \"{}\"", path.display()))
}

pub fn shell(cmd: &str) -> bool {
    run_cmd_ok("cmd", &["/C", cmd])
}

pub fn trash_dir() -> PathBuf {
    // There is no path to the Recycle Bin; the API call is the whole story.
    home().join("$Recycle.Bin")
}

/// Delete through the shell so the file lands in the Recycle Bin, not in the
/// void. This is the only delete that offers an undo on Windows.
pub fn move_to_trash(path: &Path) -> anyhow::Result<()> {
    let is_dir = path.is_dir();
    let quoted = ps_quote(&path.to_string_lossy());
    let method = if is_dir {
        "DeleteDirectory"
    } else {
        "DeleteFile"
    };
    let script = format!(
        "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::{method}('{quoted}','OnlyErrorDialogs','SendToRecycleBin')"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        anyhow::bail!(
            "recycle bin refused: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
    }
}

pub fn os_version() -> String {
    powershell("(Get-CimInstance Win32_OperatingSystem).Caption")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "windows".into())
}

pub fn process_alive(pid: u32) -> bool {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output();
    match out {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout);
            text.contains(&pid.to_string())
        }
        Err(_) => false,
    }
}

pub fn signal(pid: u32, _hard: bool) -> bool {
    // taskkill /T takes the children with it, which is what a build or a model
    // server needs; /F because Windows has no SIGTERM.
    run_cmd_ok("taskkill", &["/PID", &pid.to_string(), "/T", "/F"])
}
