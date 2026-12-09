pub mod ai;
pub mod apps;
pub mod dev;
pub mod docker;
pub mod editors;
pub mod files;
pub mod gpu;
pub mod memory;
pub mod packages;
pub mod speed;
pub mod system;
pub mod versions;

use crate::engine::home;
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};
use std::path::{Path, PathBuf};

/// Build an item with an auto id. The manager defaults to the category owner;
/// call `pm` to tag an item with the tool that actually put it there.
pub fn item(
    category: Category,
    idx: &mut usize,
    name: &str,
    path: Option<PathBuf>,
    size: u64,
    kind: DeleteKind,
    risk: Risk,
    note: String,
) -> Item {
    let id = format!("{}:{}", category.label(), *idx);
    *idx += 1;
    Item {
        id,
        category,
        manager: category.default_manager(),
        name: name.to_string(),
        path,
        size,
        kind,
        risk,
        note,
        cmd: None,
        pid: None,
    }
}

/// Tag an item with its package manager. `cmd` is the manager's own prune
/// command; when set, the delete path runs it instead of removing files.
pub fn pm(mut it: Item, manager: Manager, cmd: Option<&str>) -> Item {
    it.manager = manager;
    if let Some(c) = cmd {
        it.kind = DeleteKind::Pm;
        it.cmd = Some(c.to_string());
    }
    it
}

/// A directory candidate: exists? size it and emit one item.
pub fn dir_item(
    category: Category,
    idx: &mut usize,
    path: &Path,
    name: &str,
    kind: DeleteKind,
    risk: Risk,
    note: String,
) -> Option<Item> {
    if !path.exists() {
        return None;
    }
    let size = crate::engine::dir_size(path);
    Some(item(
        category,
        idx,
        name,
        Some(path.to_path_buf()),
        size,
        kind,
        risk,
        note,
    ))
}

pub fn children_of(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            out.push(entry.path());
        }
    }
    out
}

pub fn home_dir() -> PathBuf {
    home()
}
