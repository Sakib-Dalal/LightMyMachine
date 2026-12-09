//! Everything the operating system decides for us. One module per platform,
//! picked at compile time, so the rest of the tool never asks what it runs on.
//!
//! The contract is deliberately small and plain: paths, numbers, and a couple
//! of commands. Anything richer belongs in the cleaners, not down here.

#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

/// A memory reading in bytes. `wired` and `purgeable` are the two pools a
/// purge can actually touch; they are zero where the OS has no such notion.
#[derive(Debug, Clone, Copy, Default)]
#[allow(dead_code)] // fields differ per OS; the UI reads what exists
pub struct Mem {
    pub total: u64,
    pub free: u64,
    pub used: u64,
    pub wired: u64,
    pub purgeable: u64,
    pub swap_used: u64,
    pub swap_total: u64,
}

impl Mem {
    /// Share of ram in use, 0.0 to 1.0. Guards the empty case so a failed read
    /// never draws a full bar.
    #[allow(dead_code)]
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.used as f64 / self.total as f64) as f32
        }
    }
}

/// One process, as the scanners see it.
#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub rss_kb: u64,
    pub cpu: f32,
    pub comm: String,
}

impl Proc {
    /// Last path component of the command, which is what a person recognises.
    pub fn leaf(&self) -> String {
        self.comm
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&self.comm)
            .to_string()
    }
}

/// A labelled reading for the gpu section, e.g. ("chip", "Apple M4 Pro").
#[derive(Debug, Clone)]
pub struct Reading {
    pub label: String,
    pub value: String,
}

/// A place apps live plus whether removing from it needs elevation.
#[derive(Debug, Clone)]
pub struct AppDir {
    pub dir: PathBuf,
    pub admin: bool,
}

/// A per-user cache root with the manager that owns it, where we know it.
#[derive(Debug, Clone)]
pub struct CacheRoot {
    pub path: PathBuf,
    pub label: String,
    pub manager: crate::engine::Manager,
    pub cmd: Option<String>,
}

/// Parse `ps -axo pid,rss,pcpu,comm` output. Shared by mac and linux, whose
/// `ps` accepts the same columns.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(dead_code)]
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

#[allow(dead_code)]
pub fn exists_any(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.is_dir()).cloned()
}

/// Read a file and keep the first line that carries a number, as a helper for
/// the /proc style interfaces.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(dead_code)]
pub fn reading_from(path: &Path, key: &str) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                return digits.parse().ok();
            }
        }
    }
    None
}
