use crate::cleaners::{item, pm};
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};

/// A process worth stopping. Anything under this stays out of the list.
const FLOOR_KB: u64 = 150 * 1024;

/// Model servers and dev runtimes. Named here so one key can stop the lot
/// without touching a browser or a login session.
const RUNNERS: [&str; 14] = [
    "ollama",
    "llama-server",
    "llama.cpp",
    "llamafile",
    "lmstudio",
    "lm studio",
    "mlx_lm",
    "mlx-lm",
    "vllm",
    "text-generation",
    "comfyui",
    "comfy",
    "stable-diffusion",
    "strata",
];

/// Never offered for stopping: the OS needs these, and so does this session.
const PROTECTED: [&str; 20] = [
    "kernel_task",
    "launchd",
    "systemd",
    "WindowServer",
    "loginwindow",
    "Finder",
    "explorer.exe",
    "Dock",
    "SystemUIServer",
    "mds",
    "mds_stores",
    "coreaudiod",
    "hermes",
    "lightmymachine",
    "lightmymac",
    "terminal",
    "iterm",
    "warp",
    "sublime",
    "code helper",
];

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();
    let me = std::process::id();
    for p in crate::platform::procs() {
        if p.pid == me || p.rss_kb < FLOOR_KB {
            continue;
        }
        let base = p.leaf();
        let low = base.to_lowercase();
        if PROTECTED.iter().any(|x| low.contains(x)) {
            continue;
        }
        let bytes = p.rss_kb * 1024;
        let (manager, risk) = owner(&base);
        let tag = if is_runner(&low) {
            "llm runtime"
        } else {
            "app"
        };
        let note = format!("pid {} · cpu {:.0}% · {}", p.pid, p.cpu, tag);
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
        it.pid = Some(p.pid);
        out.push(it);
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}

fn owner(base: &str) -> (Manager, Risk) {
    let low = base.to_lowercase();
    if PROTECTED.iter().any(|p| low.contains(p)) {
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
    } else if low.contains("comfy") || low.contains("stable-diffusion") {
        Manager::Comfy
    } else if low.contains("strata") {
        Manager::Strata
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
    let risk = if is_runner(&low) {
        Risk::Low
    } else {
        Risk::Medium
    };
    (m, risk)
}

pub fn is_runner(name: &str) -> bool {
    let low = name.to_lowercase();
    RUNNERS.iter().any(|r| low.contains(r))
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
