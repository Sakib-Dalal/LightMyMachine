//! Versions: the same tool installed more than once. Version managers keep
//! every copy they were ever asked for, and a laptop ends up with four node
//! versions and three pythons. The newest stays; the rest are offered with the
//! manager's own uninstall command.

use crate::cleaners::item;
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

struct Root {
    dir: PathBuf,
    /// One level below `dir` is the tool, then the version. Some managers stop
    /// at the version, so `flat` says which shape to expect.
    flat: bool,
    manager: Manager,
    uninstall: &'static str,
    note: &'static str,
}

fn roots() -> Vec<Root> {
    let home = crate::engine::home();
    let mut out = vec![
        Root {
            dir: home.join(".nvm/versions/node"),
            flat: true,
            manager: Manager::Npm,
            uninstall: "nvm uninstall",
            note: "node version",
        },
        Root {
            dir: home.join(".pyenv/versions"),
            flat: true,
            manager: Manager::Venv,
            uninstall: "pyenv uninstall",
            note: "python version",
        },
        Root {
            dir: home.join(".rustup/toolchains"),
            flat: true,
            manager: Manager::Rustup,
            uninstall: "rustup toolchain uninstall",
            note: "rust toolchain",
        },
        Root {
            dir: home.join(".go/versions"),
            flat: true,
            manager: Manager::Go,
            uninstall: "rm -rf",
            note: "go version",
        },
        Root {
            dir: home.join(".local/share/uv/python"),
            flat: true,
            manager: Manager::Uv,
            uninstall: "uv python uninstall",
            note: "uv python",
        },
        Root {
            dir: home.join(".sdkman/candidates"),
            flat: false,
            manager: Manager::Sdkman,
            uninstall: "sdk uninstall",
            note: "sdkman candidate",
        },
        Root {
            dir: home.join(".asdf/installs"),
            flat: false,
            manager: Manager::Asdf,
            uninstall: "asdf uninstall",
            note: "asdf plugin",
        },
        Root {
            dir: home.join(".local/share/mise/installs"),
            flat: false,
            manager: Manager::Asdf,
            uninstall: "mise uninstall",
            note: "mise tool",
        },
        Root {
            dir: home.join(".rbenv/versions"),
            flat: true,
            manager: Manager::Gem,
            uninstall: "rbenv uninstall",
            note: "ruby version",
        },
        Root {
            dir: home.join(".jenv/versions"),
            flat: true,
            manager: Manager::Other,
            uninstall: "jenv remove",
            note: "java version",
        },
    ];
    out.retain(|r| r.dir.is_dir());
    out
}

fn children(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        // uv keeps .temp while it unpacks and symlinks aliases to real folders;
        // neither is a version anyone can remove.
        .filter(|p| {
            let hidden = p
                .file_name()
                .map(|n| n.to_string_lossy().starts_with('.'))
                .unwrap_or(true);
            let link = std::fs::symlink_metadata(p)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            !hidden && !link
        })
        .collect();
    v.sort();
    v
}

/// Sorting "3.9.18" next to "3.10.1" as text puts 3.9 last, so compare the
/// numbers when both names are numeric.
fn version_key(p: &Path) -> (Vec<u64>, String) {
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let nums: Vec<u64> = name
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    (nums, name)
}

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();

    for root in roots() {
        let tools: Vec<PathBuf> = if root.flat {
            vec![root.dir.clone()]
        } else {
            children(&root.dir)
        };
        for tool in tools {
            let mut versions = children(&tool);
            if versions.len() < 2 {
                continue;
            }
            versions.sort_by_key(|p| version_key(p));
            let newest = versions.pop();
            let sized: Vec<(PathBuf, u64)> = versions
                .par_iter()
                .map(|p| (p.clone(), crate::engine::dir_size(p)))
                .collect();
            for (path, size) in sized {
                let version = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let tool_name = if root.flat {
                    version.clone()
                } else {
                    format!(
                        "{} {}",
                        tool.file_name().unwrap_or_default().to_string_lossy(),
                        version
                    )
                };
                let current = newest
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let cmd = if root.uninstall == "rm -rf" {
                    format!("rm -rf '{}'", path.display())
                } else if root.flat {
                    format!("{} {}", root.uninstall, version)
                } else {
                    format!(
                        "{} {} {}",
                        root.uninstall,
                        tool.file_name().unwrap_or_default().to_string_lossy(),
                        version
                    )
                };
                let mut it = item(
                    Category::Versions,
                    &mut idx,
                    &tool_name,
                    Some(path),
                    size,
                    DeleteKind::Pkg,
                    Risk::Medium,
                    format!("$ {} | {} | newest is {}", cmd, root.note, current),
                );
                it.manager = root.manager;
                out.push(it);
            }
        }
    }

    out.extend(duplicate_binaries(&mut idx));
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}

/// The same command name in two bin folders. Usually a stale copy from a
/// manual install or a package manager that moved prefix.
fn duplicate_binaries(idx: &mut usize) -> Vec<Item> {
    use std::collections::HashMap;
    let mut seen: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for dir in crate::platform::bin_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            // Only real files: symlinks here are the package manager's own
            // aliases and deleting one breaks the copy that still works.
            if !meta.file_type().is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            seen.entry(name.to_string()).or_default().push(path);
        }
    }
    let mut out = Vec::new();
    let mut names: Vec<String> = seen.keys().cloned().collect();
    names.sort();
    for name in names {
        let paths = &seen[&name];
        if paths.len() < 2 {
            continue;
        }
        // Keep the first hit on PATH; the later ones are the stale copies.
        for path in paths.iter().skip(1) {
            let size = crate::engine::file_size(path);
            if size == 0 {
                continue;
            }
            let mut it = item(
                Category::Versions,
                idx,
                &format!("{} (shadowed)", name),
                Some(path.clone()),
                size,
                DeleteKind::Trash,
                Risk::Medium,
                format!(
                    "same name as {} | deleting this one leaves that copy working",
                    paths[0].display()
                ),
            );
            it.manager = Manager::Files;
            out.push(it);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_sort_numerically_not_alphabetically() {
        let a = version_key(Path::new("/x/3.9.18"));
        let b = version_key(Path::new("/x/3.10.1"));
        assert!(a.0 < b.0, "3.9 must sort before 3.10");
    }

    #[test]
    fn names_without_numbers_still_sort() {
        let a = version_key(Path::new("/x/stable-aarch64-apple-darwin"));
        assert_eq!(a.1, "stable-aarch64-apple-darwin");
    }
}
