use crate::cleaners::{item, pm};
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};

/// A process worth stopping. Anything under this stays out of the list.
const FLOOR_KB: u64 = 150 * 1024;

/// Model servers and dev runtimes. Named here so one key can stop the lot
/// without touching a browser or a login session.
const RUNNERS: [&str; 12] = [
    "ollama",
    "llama-server",
    "llama.cpp",
    "llamafile",
    "lmstudio",
    "LM Studio",
    "mlx_lm",
    "vllm",
    "python",
    "ComfyUI",
    "comfy",
    "node",
];

/// Never offered for stopping: the OS needs these, and so does this session.
const PROTECTED: [&str; 18] = [
    "kernel_task",
    "launchd",
    "WindowServer",
    "loginwindow",
    "Finder",
    "Dock",
    "SystemUIServer",
    "mds",
    "mds_stores",
    "coreaudiod",
    "hermes",
    "lightmymac",
    "terminal",
    "iterm",
    "warp",
    "sublime",
    "code helper",
    "zed",
];

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();
    let Some(text) = crate::engine::run_cmd(
        "ps",
        &["-axo", "pid=,rss=,pcpu=,comm="],
        std::time::Duration::from_secs(4),
    ) else {
        return out;
    };
    let me = std::process::id();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(rss), Some(cpu)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(pid), Ok(rss)) = (pid.parse::<u32>(), rss.parse::<u64>()) else {
            continue;
        };
        if pid == me || rss < FLOOR_KB {
            continue;
        }
        let cmd = parts.collect::<Vec<_>>().join(" ");
        let base = cmd.rsplit('/').next().unwrap_or(&cmd).to_string();
        let bytes = rss * 1024;
        let (manager, risk) = owner(&base);
        let note = format!("pid {} | cpu {}% | {}", pid, cpu, if risk == Risk::High { "system" } else { "stoppable" });
        let mut it = item(
            Category::Memory,
            &mut idx,
            &truncate(&base, 42),
            None,
            bytes,
            DeleteKind::Kill,
            risk,
            note,
        );
        it = pm(it, manager, None);
        it.pid = Some(pid);
        out.push(it);
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}

fn owner(base: &str) -> (Manager, Risk) {
    let low = base.to_lowercase();
    if PROTECTED.iter().any(|p| low.contains(&p.to_lowercase())) {
        return (Manager::System, Risk::High);
    }
    let m = if low.contains("ollama") {
        Manager::Ollama
    } else if low.contains("lmstudio") || low.contains("lm studio") {
        Manager::LmStudio
    } else if low.contains("llama") || low.contains("llamafile") {
        Manager::LlamaCpp
    } else if low.contains("mlx") {
        Manager::Mlx
    } else if low.contains("vllm") {
        Manager::Vllm
    } else if low.contains("comfy") {
        Manager::Comfy
    } else if low.contains("docker") || low.contains("qemu") || low.contains("colima") {
        Manager::Docker
    } else if low.contains("node") || low.contains("bun") || low.contains("deno") {
        Manager::Npm
    } else if low.contains("python") || low.contains("jupyter") {
        Manager::Pip
    } else {
        Manager::Other
    };
    // Runners restart on demand; killing one costs a reload, not data.
    // Editors, browsers and the terminal are never picked automatically.
    let risk = if is_runner(&low) && !PROTECTED.iter().any(|p| low.contains(p)) {
        Risk::Low
    } else {
        Risk::Medium
    };
    (m, risk)
}

pub fn is_runner(name: &str) -> bool {
    let low = name.to_lowercase();
    RUNNERS.iter().any(|r| low.contains(&r.to_lowercase()))
}

/// Newest process start times are irrelevant here; the memory figure is the
/// only thing the picker needs.
fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "…"
    }
}
