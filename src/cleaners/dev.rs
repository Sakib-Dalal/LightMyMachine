use crate::cleaners::{dir_item, home_dir, item, pm};
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const SKIP_DIRS: [&str; 8] = ["Library", ".Trash", ".git", "node_modules", ".cache", ".cargo", ".rustup", "target"];

/// One walk answers both questions: where the node_modules trees are, and which
/// folders hold a venv. It also refuses to descend into a node_modules it found,
/// because sizing that tree happens in parallel further down.
fn projects_with_deps() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut node = Vec::new();
    let mut venv = Vec::new();
    let home = home_dir();
    let mut it = WalkDir::new(&home)
        .max_depth(5)
        .follow_links(false)
        .into_iter();
    while let Some(entry) = it.next() {
        let Ok(e) = entry else { continue };
        let name = e.file_name().to_string_lossy().to_string();
        if e.file_type().is_dir() {
            if name == "node_modules" {
                node.push(e.path().to_path_buf());
                it.skip_current_dir();
            } else if SKIP_DIRS.contains(&name.as_str()) {
                it.skip_current_dir();
            }
            continue;
        }
        if name == "pyvenv.cfg" {
            let Some(parent) = e.path().parent() else { continue };
            // A stray pyvenv.cfg in the home folder once made the tool size all of
            // /Users: require the interpreter that makes a folder an actual venv.
            let real = parent.join("bin/python3").exists()
                || parent.join("bin/python").exists()
                || parent.join("Scripts/python.exe").exists();
            if real && parent != home {
                venv.push(parent.to_path_buf());
            }
        }
    }
    (node, venv)
}

fn mtime_note(path: &PathBuf, label: &str) -> String {
    match std::fs::metadata(path).and_then(|m| m.modified()) {
        Ok(m) => format!("{}, last modified {} days ago", label, crate::engine::days_since(m)),
        Err(_) => format!("{}, mtime unknown", label),
    }
}

/// The lockfile next to a project tells us which JS manager owns its node_modules.
fn js_manager(project: &Path) -> Manager {
    if project.join("pnpm-lock.yaml").exists() {
        Manager::Pnpm
    } else if project.join("yarn.lock").exists() {
        Manager::Yarn
    } else if project.join("bun.lockb").exists() || project.join("bun.lock").exists() {
        Manager::Bun
    } else {
        Manager::Npm
    }
}

pub fn scan() -> Vec<Item> {
    let home = home_dir();
    let mut idx = 0usize;
    let mut out = Vec::new();

    // Package manager caches. Each row names the manager that owns it and,
    // where the tool ships one, its own purge command.
    let cache_paths: [(String, &str, Manager, Option<&str>); 17] = [
        (".npm/_cacache".into(), "npm cache", Manager::Npm, Some("npm cache clean --force")),
        (".npm/_logs".into(), "npm logs", Manager::Npm, None),
        ("Library/Caches/Yarn".into(), "yarn cache", Manager::Yarn, Some("yarn cache clean")),
        (".yarn/cache".into(), "yarn global cache", Manager::Yarn, Some("yarn cache clean")),
        ("Library/Caches/pip".into(), "pip cache", Manager::Pip, Some("python3 -m pip cache purge")),
        (".cache/pip".into(), "pip cache", Manager::Pip, Some("python3 -m pip cache purge")),
        (".cache/uv".into(), "uv cache", Manager::Uv, Some("uv cache clean")),
        ("Library/Caches/pypoetry".into(), "poetry cache", Manager::Poetry, None),
        (".cache/pre-commit".into(), "pre-commit cache", Manager::Other, None),
        (".cache/torch".into(), "torch hub cache", Manager::Other, None),
        (".cache/whisper".into(), "whisper models", Manager::Other, None),
        (".gradle/caches".into(), "gradle cache", Manager::Gradle, None),
        (".m2/repository".into(), "maven repository", Manager::Maven, None),
        ("go/pkg/mod".into(), "go module cache", Manager::Go, Some("go clean -modcache")),
        (".cargo/registry".into(), "cargo registry (re-downloads on next build)", Manager::Cargo, None),
        ("Library/Caches/Homebrew".into(), "homebrew download cache", Manager::Brew, Some("brew cleanup --prune=all")),
        (".cache/pipx".into(), "pipx cache", Manager::Pipx, None),
    ];
    let present: Vec<(&String, &str, Manager, Option<&str>, PathBuf)> = cache_paths
        .iter()
        .map(|(rel, note, mgr, cmd, )| (rel, *note, *mgr, *cmd, home.join(rel)))
        .filter(|(_, _, _, _, p)| p.exists())
        .collect();
    let sized: Vec<(&String, &str, Manager, Option<&str>, PathBuf, u64)> = present
        .par_iter()
        .map(|(rel, note, mgr, cmd, p)| (*rel, *note, *mgr, *cmd, p.clone(), crate::engine::dir_size(p)))
        .collect();
    for (rel, note, mgr, cmd, path, size) in sized {
        out.push(pm(
            item(Category::Build, &mut idx, rel, Some(path), size, DeleteKind::Rm, Risk::Low, note.into()),
            mgr,
            cmd,
        ));
    }

    // node_modules and virtualenvs are found by two independent walks.
    let t0 = std::time::Instant::now();
    let (node_mods, venvs) = projects_with_deps();
    if std::env::var("LMM_TIMES").is_ok() {
        eprintln!("  dev: walk {:.2}s  {} node_modules  {} venvs", t0.elapsed().as_secs_f64(), node_mods.len(), venvs.len());
    }

    let t1 = std::time::Instant::now();
    let node_sized: Vec<(PathBuf, u64)> = node_mods
        .par_iter()
        .map(|p| (p.clone(), crate::engine::dir_size(p)))
        .collect();
    if std::env::var("LMM_TIMES").is_ok() {
        eprintln!("  dev: node sizing {:.2}s", t1.elapsed().as_secs_f64());
    }
    let t2 = std::time::Instant::now();
    for (path, size) in node_sized {
        let project = path.parent().unwrap_or(&path).to_path_buf();
        let note = mtime_note(&project, "project");
        let mgr = js_manager(&project);
        out.push(pm(
            item(Category::Build, &mut idx, &path.display().to_string(), Some(path), size, DeleteKind::Rm, Risk::Medium, note),
            mgr,
            None,
        ));
    }

    // projects_with_deps already hands back the venv folder itself.
    let venv_dirs: Vec<PathBuf> = venvs;
    let t3 = std::time::Instant::now();
    let venv_sized: Vec<(PathBuf, u64)> = venv_dirs
        .par_iter()
        .map(|p| {
            (p.clone(), crate::engine::dir_size(p))
        })
        .collect();
    if std::env::var("LMM_TIMES").is_ok() {
        eprintln!("  dev: venv sizing {:.2}s (collect {:.2}s)", t3.elapsed().as_secs_f64(), t2.elapsed().as_secs_f64());
    }
    for (path, size) in venv_sized {
        let note = mtime_note(&path, "venv");
        out.push(pm(
            item(Category::Build, &mut idx, &path.display().to_string(), Some(path), size, DeleteKind::Rm, Risk::Medium, note),
            Manager::Venv,
            None,
        ));
    }

    // pyenv versions.
    let pyenv = home.join(".pyenv/versions");
    if pyenv.is_dir() {
        let paths: Vec<PathBuf> = std::fs::read_dir(&pyenv)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        let sized: Vec<(PathBuf, u64)> = paths.par_iter().map(|p| (p.clone(), crate::engine::dir_size(p))).collect();
        for (path, size) in sized {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            out.push(pm(
                item(Category::Build, &mut idx, &name, Some(path), size, DeleteKind::Rm, Risk::Medium, "pyenv python version".into()),
                Manager::Venv,
                None,
            ));
        }
    }

    // Conda: pkgs cache + envs.
    for base in ["opt/anaconda3", "anaconda3", "miniconda3", "miniforge3"] {
        let root = home.join(base);
        if let Some(it) = dir_item(Category::Build, &mut idx, &root.join("pkgs"), &format!("{}/pkgs", base), DeleteKind::Rm, Risk::Low, "conda package cache".into()) {
            out.push(pm(it, Manager::Conda, Some("conda clean --all -y")));
        }
        let envs = root.join("envs");
        if envs.is_dir() {
            let paths: Vec<PathBuf> = std::fs::read_dir(&envs)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            let sized: Vec<(PathBuf, u64)> = paths.par_iter().map(|p| (p.clone(), crate::engine::dir_size(p))).collect();
            for (path, size) in sized {
                let name = format!("{}:{}", base, path.file_name().unwrap_or_default().to_string_lossy());
                let note = mtime_note(&path, "conda env");
                out.push(pm(
                    item(Category::Build, &mut idx, &name, Some(path), size, DeleteKind::Rm, Risk::Medium, note),
                    Manager::Conda,
                    None,
                ));
            }
        }
    }

    // uv-managed pythons.
    if let Some(it) = dir_item(Category::Build, &mut idx, &home.join(".local/share/uv/python"), "uv pythons", DeleteKind::Rm, Risk::Medium, "uv-managed python installs".into()) {
        out.push(pm(it, Manager::Uv, None));
    }

    out
}
