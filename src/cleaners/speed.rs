//! Speed up: the things that start on their own and the processes eating the
//! cpu right now. Startup entries are files, so they can be undone from the
//! trash. Processes are signalled, never remembered, so nothing changes on
//! reboot.

use crate::engine::{Category, DeleteKind, Item, Manager, Risk};
use std::path::PathBuf;

// A process is worth offering when it is either burning cpu or holding a lot
// of ram. `ps` reports average cpu since launch, so long-lived apps sit low on
// that column even when they eat memory, which is the usual laptop complaint.
const HOG_CPU: f32 = 25.0;
const HOG_RSS_KB: u64 = 700 * 1024;

/// Never offered for stopping the things the OS needs to draw the screen or
/// keep the session alive, even when they spike.
const HANDS_OFF: [&str; 10] = [
    "WindowServer",
    "loginwindow",
    "launchd",
    "kernel_task",
    "Dock",
    "Finder",
    "SystemUIServer",
    "Spotlight",
    "mds",
    "mdworker",
];

/// Files that mean "this starts without me asking" on the three platforms.
const STARTUP_EXT: [&str; 5] = ["plist", "service", "desktop", "lnk", "url"];

fn agent_rows(dir: PathBuf, admin: bool, idx: &mut usize, out: &mut Vec<Item>) {
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !STARTUP_EXT.contains(&ext) {
            continue;
        }
        let Some(name) = path
            .file_stem()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
        else {
            continue;
        };
        if name.starts_with("com.apple.") {
            continue;
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let mut it = crate::cleaners::item(
            Category::Speed,
            idx,
            &name,
            Some(path),
            size,
            if admin {
                DeleteKind::AdminRm
            } else {
                DeleteKind::Trash
            },
            if admin { Risk::High } else { Risk::Medium },
            if admin {
                "startup item · needs admin to remove".to_string()
            } else {
                "startup item · stops launching at next login".to_string()
            },
        );
        it.manager = if cfg!(target_os = "linux") {
            Manager::Systemd
        } else {
            Manager::Launchd
        };
        out.push(it);
    }
}

fn startup_items(idx: &mut usize, out: &mut Vec<Item>) {
    for (dir, admin) in crate::platform::startup_dirs() {
        agent_rows(dir, admin, idx, out);
    }
}

fn hogs(idx: &mut usize, out: &mut Vec<Item>) {
    let mut found: Vec<Item> = Vec::new();
    for p in crate::platform::procs() {
        if p.pid == std::process::id() {
            continue;
        }
        let leaf = p.leaf();
        if hands_off(&leaf) {
            continue;
        }
        if p.cpu < HOG_CPU && p.rss_kb < HOG_RSS_KB {
            continue;
        }
        let mut it = crate::cleaners::item(
            Category::Speed,
            idx,
            &leaf,
            None,
            p.rss_kb * 1024,
            DeleteKind::Kill,
            Risk::Medium,
            format!(
                "{:.1} gb ram · cpu {:.0}%",
                p.rss_kb as f64 / 1024.0 / 1024.0,
                p.cpu
            ),
        );
        it.manager = Manager::Cpu;
        it.pid = Some(p.pid);
        found.push(it);
    }
    found.sort_by(|a, b| b.size.cmp(&a.size));
    found.truncate(12);
    out.extend(found);
}

/// WindowServer and friends spike all the time; offering to kill them would be
/// a trap, and killing WindowServer logs the session out.
fn hands_off(leaf: &str) -> bool {
    HANDS_OFF.iter().any(|h| leaf.starts_with(h))
}

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();
    startup_items(&mut idx, &mut out);
    hogs(&mut idx, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_server_is_never_a_candidate() {
        assert!(hands_off("WindowServer"));
        assert!(hands_off("kernel_task"));
        assert!(!hands_off("python3"));
    }
}
