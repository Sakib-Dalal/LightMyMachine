use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Category {
    Build,
    Toolchains,
    Containers,
    Ai,
    Editors,
    System,
    Files,
    Duplicates,
    Versions,
    Apps,
    Memory,
    Gpu,
    Speed,
}

/// TUI splits sections into two panes of thinking: things on disk, and things
/// in flight. Mixing them made the sidebar read like one long list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Storage,
    Memory,
}

impl Zone {
    pub fn label(self) -> &'static str {
        match self {
            Zone::Storage => "storage",
            Zone::Memory => "memory",
        }
    }
}

impl Category {
    pub fn zone(self) -> Zone {
        match self {
            Category::Memory | Category::Gpu | Category::Speed => Zone::Memory,
            _ => Zone::Storage,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::Build => "Build Caches",
            Category::Toolchains => "Toolchains",
            Category::Containers => "Containers",
            Category::Ai => "AI & Data",
            Category::Editors => "Editors & IDEs",
            Category::System => "System",
            Category::Files => "Large Files",
            Category::Duplicates => "Duplicates",
            Category::Versions => "Versions",
            Category::Apps => "Apps & Tools",
            Category::Memory => "Memory",
            Category::Gpu => "GPU & VRAM",
            Category::Speed => "Speed Up",
        }
    }

    /// Narrow label for terminals too small for the full names.
    pub fn short(self) -> &'static str {
        match self {
            Category::Build => "Build",
            Category::Toolchains => "Tools",
            Category::Containers => "Ctnr",
            Category::Ai => "AI",
            Category::Editors => "IDEs",
            Category::System => "System",
            Category::Files => "Files",
            Category::Duplicates => "Dups",
            Category::Versions => "Vers",
            Category::Apps => "Apps",
            Category::Memory => "RAM",
            Category::Gpu => "GPU",
            Category::Speed => "Fast",
        }
    }

    /// Single-cell glyph for the sidebar. Box drawing and geometric shapes only,
    /// so the column never shifts on a font without icon coverage.
    pub fn icon(self) -> &'static str {
        match self {
            Category::Build => "▣",
            Category::Toolchains => "⌗",
            Category::Containers => "⬡",
            Category::Ai => "✦",
            Category::Editors => "⌨",
            Category::System => "⚙",
            Category::Files => "▤",
            Category::Duplicates => "⧉",
            Category::Versions => "≡",
            Category::Apps => "▦",
            Category::Memory => "◈",
            Category::Gpu => "◭",
            Category::Speed => "⚡",
        }
    }

    /// Technical blurb under the sidebar label, one line.
    pub fn hint(self) -> &'static str {
        match self {
            Category::Build => "caches, venvs, node_modules",
            Category::Toolchains => "installed packages",
            Category::Containers => "docker images, volumes",
            Category::Ai => "models, hf hub, ollama",
            Category::Editors => "ides, simulators, sdks",
            Category::System => "logs, trash, snapshots",
            Category::Files => "biggest files on disk",
            Category::Duplicates => "same content, twice",
            Category::Versions => "old toolchain copies",
            Category::Apps => "apps, cli tools, packages",
            Category::Memory => "ram hogs, loaded models",
            Category::Gpu => "vram, gpu load, purge",
            Category::Speed => "startup items, cpu hogs",
        }
    }

    pub fn default_manager(self) -> Manager {
        match self {
            Category::Build => Manager::Other,
            Category::Toolchains => Manager::Other,
            Category::Containers => Manager::Docker,
            Category::Ai => Manager::Other,
            Category::Editors => Manager::Other,
            Category::System => Manager::System,
            Category::Files => Manager::Files,
            Category::Duplicates => Manager::Files,
            Category::Versions => Manager::Other,
            Category::Apps => Manager::App,
            Category::Memory => Manager::Other,
            Category::Gpu => Manager::Gpu,
            Category::Speed => Manager::Cpu,
        }
    }
}

/// Who owns an item. Drives the grouped subsections and, where the tool ships
/// one, the manager's own prune command instead of deleting files behind its back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Manager {
    Brew,
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Deno,
    Pip,
    Uv,
    Poetry,
    Conda,
    Cargo,
    Pipx,
    Gem,
    Composer,
    Go,
    Rustup,
    Sdkman,
    Asdf,
    Nix,
    Gradle,
    Maven,
    Docker,
    Ollama,
    Hf,
    LmStudio,
    LlamaCpp,
    Mlx,
    Comfy,
    Vllm,
    Xcode,
    Android,
    JetBrains,
    Vscode,
    System,
    Files,
    Other,
    Venv,
    App,
    Launchd,
    Systemd,
    Cpu,
    Gpu,
    Strata,
    Apt,
    Dnf,
    Pacman,
    Winget,
    Scoop,
    Choco,
}

impl Manager {
    /// Local inference engines. Stopping one is the quickest way to get ram
    /// back, so Memory picks them all with a single key.
    pub fn is_llm_runtime(self) -> bool {
        matches!(
            self,
            Manager::Ollama
                | Manager::LmStudio
                | Manager::LlamaCpp
                | Manager::Mlx
                | Manager::Vllm
                | Manager::Comfy
                | Manager::Strata
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Manager::Brew => "brew",
            Manager::Npm => "npm",
            Manager::Pnpm => "pnpm",
            Manager::Yarn => "yarn",
            Manager::Bun => "bun",
            Manager::Deno => "deno",
            Manager::Pip => "pip",
            Manager::Uv => "uv",
            Manager::Poetry => "poetry",
            Manager::Conda => "conda",
            Manager::Cargo => "cargo",
            Manager::Pipx => "pipx",
            Manager::Gem => "gem",
            Manager::Composer => "composer",
            Manager::Rustup => "rustup",
            Manager::Sdkman => "sdkman",
            Manager::Asdf => "asdf",
            Manager::Nix => "nix",
            Manager::Go => "go",
            Manager::Gradle => "gradle",
            Manager::Maven => "maven",
            Manager::Docker => "docker",
            Manager::Ollama => "ollama",
            Manager::Hf => "huggingface",
            Manager::LmStudio => "lmstudio",
            Manager::LlamaCpp => "llama.cpp",
            Manager::Mlx => "mlx",
            Manager::Comfy => "comfyui",
            Manager::Vllm => "vllm",
            Manager::Xcode => "xcode",
            Manager::Android => "android",
            Manager::JetBrains => "jetbrains",
            Manager::Vscode => "vscode",
            Manager::System => "system",
            Manager::Files => "disk",
            Manager::Other => "misc",
            Manager::Venv => "venv",
            Manager::App => "app",
            Manager::Launchd => "startup",
            Manager::Systemd => "systemd",
            Manager::Cpu => "cpu",
            Manager::Gpu => "gpu",
            Manager::Strata => "strata",
            Manager::Apt => "apt",
            Manager::Dnf => "dnf",
            Manager::Pacman => "pacman",
            Manager::Winget => "winget",
            Manager::Scoop => "scoop",
            Manager::Choco => "choco",
        }
    }

    /// Colour slot so each manager reads at a glance. Indexed by the caller.
    pub fn slot(self) -> usize {
        match self {
            Manager::Uv => 0,
            Manager::Pip | Manager::Pipx => 1,
            Manager::Npm | Manager::Bun => 2,
            Manager::Pnpm | Manager::Yarn | Manager::Deno => 3,
            Manager::Cargo => 4,
            Manager::Brew => 5,
            Manager::Conda | Manager::Poetry => 6,
            Manager::Go => 7,
            Manager::Docker | Manager::Ollama | Manager::Hf | Manager::LmStudio => 8,
            Manager::LlamaCpp | Manager::Mlx | Manager::Comfy | Manager::Vllm => 8,
            Manager::Xcode | Manager::Android | Manager::JetBrains | Manager::Vscode => 9,
            Manager::Gradle | Manager::Maven | Manager::Gem | Manager::Composer => 10,
            Manager::Rustup | Manager::Sdkman | Manager::Asdf | Manager::Nix => 3,
            Manager::System | Manager::Files | Manager::Other => 11,
            Manager::Venv => 6,
            Manager::App => 12,
            Manager::Launchd => 13,
            Manager::Systemd => 13,
            Manager::Cpu => 14,
            Manager::Gpu => 15,
            Manager::Strata => 8,
            Manager::Apt | Manager::Dnf | Manager::Pacman => 5,
            Manager::Winget | Manager::Scoop | Manager::Choco => 5,
        }
    }
}

/// How an item is removed. Hybrid safety model (decision engine, p=0.95):
/// user files and app leftovers go to Trash; caches and tool-managed data are rm'd.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeleteKind {
    Trash,
    Rm,
    Docker,
    Ollama,
    AdminRm,
    AdminSnap,
    Pkg,
    /// Signal a running process, then check it actually went away.
    Kill,
    /// Manager-native purge: run the tool's own clean command, rm only if it fails.
    Pm,
    /// A live reading, not a file. Deleting it is refused on purpose.
    Info,
    /// Ask the kernel for its wired and purgeable memory back.
    Purge,
}

impl DeleteKind {
    pub fn label(self) -> &'static str {
        match self {
            DeleteKind::Trash => "trash",
            DeleteKind::Rm => "rm",
            DeleteKind::Docker => "docker",
            DeleteKind::Ollama => "ollama",
            DeleteKind::AdminRm => "admin rm",
            DeleteKind::AdminSnap => "snapshot",
            DeleteKind::Pkg => "uninstall",
            DeleteKind::Kill => "stop",
            DeleteKind::Pm => "pm clean",
            DeleteKind::Info => "read only",
            DeleteKind::Purge => "purge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Risk {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: String,
    pub category: Category,
    pub manager: Manager,
    pub name: String,
    pub path: Option<PathBuf>,
    pub size: u64,
    pub kind: DeleteKind,
    pub risk: Risk,
    pub note: String,
    /// Exact manager command for DeleteKind::Pm, e.g. "uv cache clean".
    pub cmd: Option<String>,
    /// Process id for DeleteKind::Kill rows.
    pub pid: Option<u32>,
}

pub fn home() -> PathBuf {
    crate::platform::home()
}

/// `du` walks with fts and skips the per-entry stat that walkdir pays for, which
/// on APFS is the whole cost: 0.3 s against 40 s on a 60k file venv.
pub fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    // `du` is the fast path on unix; Windows walks the tree.
    #[cfg(unix)]
    if let Ok(out) = std::process::Command::new("du")
        .arg("-sk")
        .arg(path)
        .output()
    {
        if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
            if let Some(kb) = line
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
            {
                return kb * 1024;
            }
        }
    }
    let mut sum = 0u64;
    for entry in walkdir::WalkDir::new(path).into_iter().flatten() {
        if entry.file_type().is_file() {
            if let Ok(md) = entry.metadata() {
                sum += md.len();
            }
        }
    }
    sum
}

pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Run a command with a timeout. Returns stdout on success, None otherwise.
pub fn run_cmd(prog: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let prog = prog.to_string();
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    std::thread::spawn(move || {
        let out = Command::new(&prog).args(&args).output();
        let _ = tx.send(out);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(o)) if o.status.success() => String::from_utf8(o.stdout).ok(),
        _ => None,
    }
}

pub fn run_cmd_ok(prog: &str, args: &[&str]) -> bool {
    Command::new(prog)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn sh_quote_s(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[allow(dead_code)]
fn sh_quote(p: &Path) -> String {
    sh_quote_s(&p.to_string_lossy())
}

/// Run a shell command as root through whatever elevation the OS offers.
fn admin_shell(cmd: &str) -> bool {
    crate::platform::admin_run(cmd)
}

/// Move a path to the platform's trash so the delete stays undoable.
pub fn trash_path(p: &Path) -> Result<()> {
    crate::platform::move_to_trash(p)
}

/// du -sk as the current user. du exits non-zero when it meets a folder it
/// cannot read, but still prints a usable total, so parse stdout regardless.
pub fn du_kb(path: &Path) -> u64 {
    let out = Command::new("du")
        .args(["-sk", &path.display().to_string()])
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .next()
            .and_then(|k| k.parse::<u64>().ok())
            .map(|k| k * 1024)
            .unwrap_or(0),
        Err(_) => 0,
    }
}

/// Delete one item according to its kind. Returns a human-readable result line.
pub fn delete_item(item: &Item) -> Result<String> {
    match item.kind {
        DeleteKind::Trash => {
            let p = item.path.as_ref().context("missing path")?;
            trash_path(p)?;
            Ok(format!("trashed {}", item.name))
        }
        DeleteKind::Rm => {
            let p = item.path.as_ref().context("missing path")?;
            if p.is_dir() {
                fs::remove_dir_all(p)?;
            } else {
                fs::remove_file(p)?;
            }
            Ok(format!("removed {}", item.name))
        }
        DeleteKind::AdminRm => {
            let p = item.path.as_ref().context("missing path")?;
            if crate::platform::admin_remove(p) {
                Ok(format!("removed as admin: {}", item.name))
            } else {
                anyhow::bail!("admin delete cancelled or failed for {}", item.name)
            }
        }
        DeleteKind::AdminSnap => {
            let stamp = item.note.split_whitespace().last().unwrap_or("");
            if !stamp.starts_with("com.apple.") {
                anyhow::bail!("snapshot stamp missing from note");
            }
            if admin_shell(&format!(
                "tmutil deletelocalsnapshots {}",
                sh_quote_s(stamp)
            )) {
                Ok(format!("deleted snapshot {}", item.name))
            } else {
                anyhow::bail!("snapshot delete cancelled or failed")
            }
        }
        DeleteKind::Info => {
            anyhow::bail!("{} is a live reading, not a file", item.name)
        }
        DeleteKind::Purge => match crate::platform::purge() {
            Some(freed) => Ok(format!("purged memory, {} released", fmt_bytes(freed))),
            None => anyhow::bail!("this system has no purge, so nothing ran"),
        },
        DeleteKind::Pkg => {
            // note carries the manager's own uninstall line, e.g. "$ brew uninstall --formula wget"
            let cmd = item
                .note
                .trim_start_matches("$ ")
                .split(" | ")
                .next()
                .unwrap_or("")
                .to_string();
            if cmd.trim().is_empty() {
                anyhow::bail!("no uninstall command for {}", item.name);
            }
            if crate::platform::shell(&cmd) {
                Ok(format!("ran {}", cmd))
            } else {
                anyhow::bail!("{} failed for {}", cmd, item.name)
            }
        }
        DeleteKind::Docker => {
            // note carries the docker command suffix, e.g. "rm <id>" or "rmi <id>"
            let cmd = item
                .note
                .split_once(' ')
                .map(|(_, c)| c)
                .unwrap_or(&item.note);
            let mut parts = cmd.split_whitespace();
            let sub = parts.next().unwrap_or("rm");
            let rest: Vec<&str> = parts.collect();
            if run_cmd_ok("docker", &{
                let mut v = vec![sub];
                v.extend(rest.iter());
                v
            }) {
                Ok(format!("docker {}: {}", sub, rest.join(" ")))
            } else {
                anyhow::bail!("docker {} failed", rest.join(" "))
            }
        }
        DeleteKind::Ollama => {
            let name = item
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or(&item.name);
            if run_cmd_ok("ollama", &["rm", name]) {
                Ok(format!("ollama rm {}", name))
            } else {
                anyhow::bail!("ollama rm {} failed", name)
            }
        }
        DeleteKind::Kill => {
            let pid = item.pid.context("no pid on this row")?;
            kill_process(pid)?;
            Ok(format!("stopped {} (pid {})", item.name, pid))
        }
        DeleteKind::Pm => {
            let Some(path) = item.path.as_ref() else {
                anyhow::bail!("no path for {}", item.name);
            };
            let cmd = item.cmd.clone().unwrap_or_default();
            let before = item.size;
            if cmd.trim().is_empty() {
                anyhow::bail!("no manager command for {}", item.name);
            }
            if !crate::platform::shell(&cmd) {
                anyhow::bail!("{} failed for {}", cmd, item.name);
            }
            // du walks the tree in native code and is several times faster than
            // our own walk; the check only needs the size, not every file.
            let after = du_kb(path);
            if before > 0 && after * 100 >= before * 99 {
                anyhow::bail!(
                    "{} ran but {} kept its size (manager changed its cache path?)",
                    cmd,
                    item.name
                );
            }
            // Managers leave skeleton dirs behind on purpose; do not touch them.
            Ok(format!(
                "{} · freed {}",
                cmd,
                human_size(before.saturating_sub(after))
            ))
        }
    }
}

/// Stop a process: terminate, wait, then force it. Never report success on
/// something that is still running.
pub fn kill_process(pid: u32) -> Result<()> {
    if pid == std::process::id() {
        anyhow::bail!("refusing to stop this tool");
    }
    let alive = || crate::platform::process_alive(pid);
    if !alive() {
        anyhow::bail!("pid {} is already gone", pid);
    }
    let _ = crate::platform::signal(pid, false);
    for _ in 0..30 {
        if !alive() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = crate::platform::signal(pid, true);
    std::thread::sleep(Duration::from_millis(300));
    if alive() {
        anyhow::bail!("pid {} survived the kill (owned by another user?)", pid);
    }
    Ok(())
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut b = bytes as f64;
    let mut i = 0;
    while b >= 1024.0 && i < UNITS.len() - 1 {
        b /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", bytes, UNITS[i])
    } else {
        format!("{:.1} {}", b, UNITS[i])
    }
}

pub fn fmt_bytes(bytes: u64) -> String {
    human_size(bytes)
}

pub fn days_since(mtime: std::time::SystemTime) -> i64 {
    match mtime.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => (chrono::Utc::now().timestamp() - d.as_secs() as i64) / 86400,
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_a_live_process() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(200));
        assert!(kill_process(pid).is_ok());
        assert!(child.try_wait().unwrap().is_some(), "sleep still running");
    }

    #[test]
    fn refuse_to_stop_self() {
        assert!(kill_process(std::process::id()).is_err());
    }

    fn temp_cache(tag: &str, bytes: usize) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cmm-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("blob"), vec![3u8; bytes]).unwrap();
        dir
    }

    fn pm_item(dir: &PathBuf, cmd: &str, size: u64) -> Item {
        Item {
            id: dir.display().to_string(),
            category: Category::Build,
            manager: Manager::Uv,
            name: "cache".into(),
            path: Some(dir.clone()),
            size,
            kind: DeleteKind::Pm,
            risk: Risk::Low,
            note: String::new(),
            cmd: Some(cmd.to_string()),
            pid: None,
        }
    }

    #[test]
    fn pm_command_must_actually_shrink_the_path() {
        let dir = temp_cache("pm-ok", 64 * 1024);
        let item = pm_item(&dir, &format!("rm -rf '{}'", dir.display()), 64 * 1024);
        let msg = delete_item(&item).unwrap();
        assert!(msg.contains("freed"), "reports what it freed: {}", msg);
        assert!(!dir.exists(), "command removed the tree");
    }

    #[test]
    fn a_command_that_does_nothing_is_reported_as_failure() {
        let dir = temp_cache("pm-noop", 64 * 1024);
        let item = pm_item(&dir, "true", 64 * 1024);
        let err = delete_item(&item).unwrap_err().to_string();
        assert!(err.contains("kept its size"), "got: {}", err);
        assert!(dir.exists(), "a no-op command must leave the tree alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skeleton_dir_left_by_a_manager_is_not_removed() {
        let dir = temp_cache("pm-skeleton", 32 * 1024);
        let item = pm_item(
            &dir,
            &format!("find '{}' -type f -delete", dir.display()),
            32 * 1024,
        );
        delete_item(&item).unwrap();
        assert!(dir.exists(), "empty cache dir stays for the manager");
    }
}
