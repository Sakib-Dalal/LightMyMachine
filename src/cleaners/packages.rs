use crate::cleaners::{item, pm};
use crate::engine::{dir_size, Category, DeleteKind, Item, Manager, Risk};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

/// Installed packages, one row per package, with the manager's own uninstall
/// command in the note. Nothing here deletes files behind the manager's back.
pub fn scan() -> Vec<Item> {
    let home = crate::engine::home();
    let mut idx = 0usize;
    let mut out = Vec::new();

    // Homebrew only exists on macOS, and its prefix differs by cpu.
    #[cfg(target_os = "macos")]
    {
        for prefix in ["/opt/homebrew", "/usr/local"] {
            let root = PathBuf::from(prefix);
            out.extend(kegs(
                &mut idx,
                &root.join("Cellar"),
                "brew formula",
                "brew uninstall --formula",
                Risk::Medium,
                Manager::Brew,
            ));
            out.extend(kegs(
                &mut idx,
                &root.join("Caskroom"),
                "brew cask",
                "brew uninstall --cask",
                Risk::High,
                Manager::Brew,
            ));
        }
        out.extend(cleanup_item(&mut idx));
    }

    // Linux distributions: only the packages a person installed on purpose.
    #[cfg(target_os = "linux")]
    out.extend(distro_packages(&mut idx));

    // Windows: winget and scoop, whichever answers.
    #[cfg(target_os = "windows")]
    out.extend(windows_packages(&mut idx));

    // npm globals: system prefixes plus nvm installs.
    let mut npm_roots = vec![
        PathBuf::from("/opt/homebrew/lib/node_modules"),
        PathBuf::from("/usr/local/lib/node_modules"),
        PathBuf::from("/usr/lib/node_modules"),
    ];
    for base in ["/.npm-global/lib/node_modules", "/.local/lib/node_modules"] {
        npm_roots.push(home.join(&base[1..]));
    }
    if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        for entry in rd.flatten() {
            npm_roots.push(entry.path().join("lib/node_modules"));
        }
    }
    for root in npm_roots {
        out.extend(flat(
            &mut idx,
            &root,
            "npm global",
            "npm uninstall -g",
            Risk::Medium,
            Manager::Npm,
        ));
    }

    out.extend(flat(
        &mut idx,
        &home.join(".local/pipx/venvs"),
        "pipx",
        "pipx uninstall",
        Risk::Medium,
        Manager::Pipx,
    ));
    out.extend(bins(
        &mut idx,
        &home.join(".cargo/bin"),
        "cargo install",
        "cargo uninstall",
        Manager::Cargo,
    ));

    // Ruby gems sit under the prefix on Intel and under the user home with rbenv.
    let mut gem_roots = Vec::new();
    for prefix in ["/opt/homebrew", "/usr/local"] {
        push_globs(
            &mut gem_roots,
            &PathBuf::from(prefix).join("lib/ruby/gems"),
            "gems",
        );
    }
    push_globs(&mut gem_roots, &home.join(".gem/ruby"), "gems");
    push_globs(
        &mut gem_roots,
        &home.join(".rbenv/versions"),
        "lib/ruby/gems",
    );
    for root in gem_roots {
        out.extend(gems(&mut idx, &root));
    }

    // uv tool installs: `uv tool uninstall` is the manager's own path.
    out.extend(flat(
        &mut idx,
        &home.join(".local/share/uv/tools"),
        "uv tool",
        "uv tool uninstall",
        Risk::Medium,
        Manager::Uv,
    ));

    // Conda environments live under whichever installer the user picked.
    for base in [
        "./miniconda3/envs",
        "./anaconda3/envs",
        "./opt/anaconda3/envs",
        "./mambaforge/envs",
        "./miniforge3/envs",
    ] {
        out.extend(flat(
            &mut idx,
            &home.join(&base[2..]),
            "conda env",
            "conda env remove -n",
            Risk::Medium,
            Manager::Conda,
        ));
    }

    // Go has no uninstall verb: the binary is the install.
    out.extend(bins(
        &mut idx,
        &home.join("go/bin"),
        "go binary",
        "rm -f",
        Manager::Go,
    ));

    // Composer globals, bun globals.
    for base in [".composer/vendor", ".config/composer/vendor"] {
        out.extend(flat(
            &mut idx,
            &home.join(base),
            "composer",
            "composer global remove",
            Risk::Medium,
            Manager::Composer,
        ));
    }
    out.extend(flat(
        &mut idx,
        &home.join(".bun/install/global/node_modules"),
        "bun global",
        "bun remove -g",
        Risk::Medium,
        Manager::Bun,
    ));

    // Version managers: each toolchain is one row.
    out.extend(flat(
        &mut idx,
        &home.join(".rustup/toolchains"),
        "toolchain",
        "rustup toolchain uninstall",
        Risk::Medium,
        Manager::Rustup,
    ));
    for cand in children(&home.join(".sdkman/candidates")) {
        out.extend(flat(
            &mut idx,
            &cand,
            "sdkman",
            "sdk uninstall",
            Risk::Medium,
            Manager::Sdkman,
        ));
    }
    for plugin in children(&home.join(".asdf/installs")) {
        out.extend(flat(
            &mut idx,
            &plugin,
            "asdf",
            "asdf uninstall",
            Risk::Medium,
            Manager::Asdf,
        ));
    }

    // Poetry keeps one venv per project; poetry rebuilds it on next run.
    for rel in [
        "Library/Caches/pypoetry/virtualenvs",
        ".cache/pypoetry/virtualenvs",
    ] {
        out.extend(flat(
            &mut idx,
            &home.join(rel),
            "poetry env",
            "rm -rf",
            Risk::Low,
            Manager::Poetry,
        ));
    }

    out
}

/// Every version dir under a Homebrew Cellar/Caskroom root, sized once per package.
#[cfg(target_os = "macos")]
fn kegs(
    idx: &mut usize,
    root: &Path,
    label: &str,
    uninstall: &str,
    risk: Risk,
    mgr: Manager,
) -> Vec<Item> {
    let names = children(root);
    let sized: Vec<(PathBuf, String, u64, usize)> = names
        .par_iter()
        .map(|p| {
            let versions = children(p).len();
            (
                p.clone(),
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                dir_size(p),
                versions,
            )
        })
        .collect();
    let mut out = Vec::new();
    for (path, name, size, versions) in sized {
        let note = if versions > 1 {
            format!(
                "$ {} {} | {} ({} versions)",
                uninstall, name, label, versions
            )
        } else {
            format!("$ {} {} | {}", uninstall, name, label)
        };
        out.push(pm(
            item(
                Category::Toolchains,
                idx,
                &name,
                Some(path),
                size,
                DeleteKind::Pkg,
                risk,
                note,
            ),
            mgr,
            None,
        ));
    }
    out
}

/// One row per child directory, uninstalled by name.
fn flat(
    idx: &mut usize,
    root: &Path,
    label: &str,
    uninstall: &str,
    risk: Risk,
    mgr: Manager,
) -> Vec<Item> {
    let names: Vec<PathBuf> = children(root)
        .into_iter()
        .filter(|p| {
            let n = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            !n.starts_with('.') && n != "corepack"
        })
        .collect();
    let sized: Vec<(PathBuf, String, u64)> = names
        .par_iter()
        .map(|p| {
            (
                p.clone(),
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                dir_size(p),
            )
        })
        .collect();
    let mut out = Vec::new();
    for (path, name, size) in sized {
        out.push(pm(
            item(
                Category::Toolchains,
                idx,
                &format!("{} ({})", name, label),
                Some(path),
                size,
                DeleteKind::Pkg,
                risk,
                format!("$ {} {}", uninstall, name),
            ),
            mgr,
            None,
        ));
    }
    out
}

/// Cargo installs: one row per binary in ~/.cargo/bin.
fn bins(idx: &mut usize, root: &Path, label: &str, uninstall: &str, mgr: Manager) -> Vec<Item> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    let sized: Vec<(PathBuf, String, u64)> = files
        .par_iter()
        .map(|p| {
            (
                p.clone(),
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                crate::engine::file_size(p),
            )
        })
        .collect();
    for (path, name, size) in sized {
        out.push(pm(
            item(
                Category::Toolchains,
                idx,
                &format!("{} ({})", name, label),
                Some(path),
                size,
                DeleteKind::Pkg,
                Risk::Medium,
                format!("$ {} {}", uninstall, name),
            ),
            mgr,
            None,
        ));
    }
    out
}

/// Gems: dir names are name-version, so split on the last hyphen before a digit run.
fn gems(idx: &mut usize, root: &Path) -> Vec<Item> {
    let names = children(root);
    let sized: Vec<(PathBuf, String, u64)> = names
        .par_iter()
        .map(|p| {
            (
                p.clone(),
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                dir_size(p),
            )
        })
        .collect();
    let mut out = Vec::new();
    for (path, dirname, size) in sized {
        let (name, version) = split_gem(&dirname);
        out.push(pm(
            item(
                Category::Toolchains,
                idx,
                &format!("{} {} (gem)", name, version),
                Some(path),
                size,
                DeleteKind::Pkg,
                Risk::Medium,
                format!("$ gem uninstall -x {} -v {} --no-document", name, version),
            ),
            Manager::Gem,
            None,
        ));
    }
    out
}

#[cfg(target_os = "macos")]
fn cleanup_item(idx: &mut usize) -> Option<Item> {
    let cache = [PathBuf::from("/opt/homebrew"), PathBuf::from("/usr/local")]
        .into_iter()
        .find(|p| p.join("Cellar").is_dir())?;
    // Sizes to zero, so this row is always listed last inside the brew group.
    Some(pm(
        item(
            Category::Toolchains,
            idx,
            "brew cleanup (stale downloads, old versions)",
            Some(cache),
            0,
            DeleteKind::Pkg,
            Risk::Low,
            "$ brew cleanup --prune=all".into(),
        ),
        Manager::Brew,
        None,
    ))
}

fn split_gem(dirname: &str) -> (String, String) {
    match dirname.rfind('-') {
        Some(i)
            if dirname[i + 1..]
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false) =>
        {
            (dirname[..i].to_string(), dirname[i + 1..].to_string())
        }
        _ => (dirname.to_string(), String::new()),
    }
}

fn children(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    v.sort();
    v
}

/// Collect <base>/*/<leaf> for versioned gem trees.
fn push_globs(out: &mut Vec<PathBuf>, base: &Path, leaf: &str) {
    for child in children(base) {
        let dir = child.join(leaf);
        if dir.is_dir() {
            out.push(dir);
        }
    }
}

/// `apt-mark showmanual` names the packages a person asked for, which keeps the
/// list to things they recognise instead of the whole base system.
#[cfg(target_os = "linux")]
fn distro_packages(idx: &mut usize) -> Vec<Item> {
    use std::time::Duration;
    let mut out = Vec::new();
    let (list, uninstall, mgr, label) = if crate::engine::run_cmd_ok("apt-mark", &["showmanual"]) {
        (
            crate::engine::run_cmd("apt-mark", &["showmanual"], Duration::from_secs(8)),
            "sudo apt-get remove -y",
            Manager::Apt,
            "apt package",
        )
    } else if crate::engine::run_cmd_ok("dnf", &["--version"]) {
        (
            crate::engine::run_cmd(
                "dnf",
                &["repoquery", "--userinstalled", "--qf", "%{name}"],
                Duration::from_secs(20),
            ),
            "sudo dnf remove -y",
            Manager::Dnf,
            "dnf package",
        )
    } else {
        (
            crate::engine::run_cmd("pacman", &["-Qqet"], Duration::from_secs(8)),
            "sudo pacman -Rns",
            Manager::Pacman,
            "pacman package",
        )
    };
    let Some(text) = list else { return out };
    let names: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.contains(' '))
        .take(400)
        .collect();
    let sized: Vec<(String, u64)> = names
        .par_iter()
        .map(|n| (n.clone(), installed_size(n)))
        .collect();
    for (name, size) in sized {
        out.push(pm(
            item(
                Category::Toolchains,
                idx,
                &format!("{} ({})", name, label),
                None,
                size,
                DeleteKind::Pkg,
                Risk::Medium,
                format!("$ {} {}", uninstall, name),
            ),
            mgr,
            None,
        ));
    }
    out
}

/// dpkg knows the installed size without walking the filesystem.
#[cfg(target_os = "linux")]
fn installed_size(name: &str) -> u64 {
    crate::engine::run_cmd(
        "dpkg-query",
        &["-W", "-f", "${Installed-Size}", name],
        std::time::Duration::from_secs(2),
    )
    .and_then(|s| s.trim().parse::<u64>().ok())
    .map(|kb| kb * 1024)
    .unwrap_or(0)
}

#[cfg(target_os = "windows")]
fn windows_packages(idx: &mut usize) -> Vec<Item> {
    use std::time::Duration;
    let mut out = Vec::new();
    if let Some(text) = crate::engine::run_cmd(
        "winget",
        &["list", "--accept-source-agreements"],
        Duration::from_secs(20),
    ) {
        for line in text.lines().skip(2) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 3 || line.starts_with('-') {
                continue;
            }
            let name = cols[0].to_string();
            if name.eq_ignore_ascii_case("name") {
                continue;
            }
            out.push(pm(
                item(
                    Category::Toolchains,
                    idx,
                    &format!("{} (winget)", name),
                    None,
                    0,
                    DeleteKind::Pkg,
                    Risk::Medium,
                    format!("$ winget uninstall {}", name),
                ),
                Manager::Winget,
                None,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::split_gem;

    #[test]
    fn gem_names_split_on_version() {
        assert_eq!(split_gem("rails-7.1.3"), ("rails".into(), "7.1.3".into()));
        assert_eq!(
            split_gem("net-http-persistent-4.0.1"),
            ("net-http-persistent".into(), "4.0.1".into())
        );
        assert_eq!(split_gem("weird"), ("weird".into(), String::new()));
    }
}
