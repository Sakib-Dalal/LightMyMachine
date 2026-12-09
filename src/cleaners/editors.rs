use crate::cleaners::{home_dir, item, pm};
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};
use rayon::prelude::*;
use std::path::PathBuf;

struct Candidate {
    path: PathBuf,
    name: String,
    kind: DeleteKind,
    risk: Risk,
    manager: Manager,
    note: &'static str,
}

/// Caches that exist because of an editor or an SDK. Kept out of System so a
/// directory is never counted twice, once as an app cache and once here.
pub fn scan() -> Vec<Item> {
    let home = home_dir();
    let mut idx = 0usize;
    let mut out = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();

    let dev = home.join("Library/Developer");
    for (rel, name, kind, risk, note) in [
        (
            "Xcode/DerivedData",
            "Xcode DerivedData",
            DeleteKind::Rm,
            Risk::Low,
            "build products, regenerated on build",
        ),
        (
            "Xcode/Archives",
            "Xcode archives",
            DeleteKind::Trash,
            Risk::Medium,
            "dSYMs for shipped builds, user data",
        ),
        (
            "Xcode/iOS DeviceSupport",
            "iOS DeviceSupport",
            DeleteKind::Rm,
            Risk::Low,
            "symbols re-copied when a device connects",
        ),
        (
            "CoreSimulator/Caches",
            "Simulator caches",
            DeleteKind::Rm,
            Risk::Low,
            "downloaded runtime caches",
        ),
        (
            "CoreSimulator/Devices",
            "Simulator devices",
            DeleteKind::Trash,
            Risk::High,
            "whole simulator devices and their app data",
        ),
    ] {
        candidates.push(Candidate {
            path: dev.join(rel),
            name: name.into(),
            kind,
            risk,
            manager: Manager::Xcode,
            note,
        });
    }

    for (rel, name, note) in [
        (
            "Library/Caches/JetBrains",
            "JetBrains caches",
            "indexes, rebuilt on project open",
        ),
        ("Library/Logs/JetBrains", "JetBrains logs", "IDE log files"),
    ] {
        candidates.push(Candidate {
            path: home.join(rel),
            name: name.into(),
            kind: DeleteKind::Rm,
            risk: Risk::Low,
            manager: Manager::JetBrains,
            note,
        });
    }

    // VS Code and its forks share the same user-data layout.
    for (base, label) in [
        ("Library/Application Support/Code", "VS Code"),
        ("Library/Application Support/Cursor", "Cursor"),
    ] {
        let root = home.join(base);
        for (sub, suffix, kind, risk, note) in [
            (
                "Cache",
                "cache",
                DeleteKind::Rm,
                Risk::Low,
                "compiled JS and image cache",
            ),
            (
                "Code Cache",
                "code cache",
                DeleteKind::Rm,
                Risk::Low,
                "V8 code cache",
            ),
            (
                "GPUCache",
                "gpu cache",
                DeleteKind::Rm,
                Risk::Low,
                "GPU shader cache",
            ),
            (
                "CachedExtensionVSIXs",
                "extension vsix",
                DeleteKind::Rm,
                Risk::Low,
                "already-installed extension packages",
            ),
            (
                "workspaceStorage",
                "workspace state",
                DeleteKind::Trash,
                Risk::Medium,
                "per-workspace UI state",
            ),
        ] {
            candidates.push(Candidate {
                path: root.join(sub),
                name: format!("{} {}", label, suffix),
                kind,
                risk,
                manager: Manager::Vscode,
                note,
            });
        }
    }

    for (rel, name, kind, risk, mgr, note) in [
        (
            "Library/Caches/Google",
            "Android Studio caches",
            DeleteKind::Rm,
            Risk::Low,
            Manager::Android,
            "IDE indexes and downloaded SDK parts",
        ),
        (
            ".android/cache",
            "Android SDK cache",
            DeleteKind::Rm,
            Risk::Low,
            Manager::Android,
            "SDK manager cache",
        ),
        (
            "Library/Android/sdk/system-images",
            "Android system images",
            DeleteKind::Rm,
            Risk::Medium,
            Manager::Android,
            "emulator images, re-downloadable",
        ),
    ] {
        candidates.push(Candidate {
            path: home.join(rel),
            name: name.into(),
            kind,
            risk,
            manager: mgr,
            note,
        });
    }

    let sized: Vec<(Candidate, u64)> = candidates
        .into_par_iter()
        .filter(|c| c.path.exists())
        .map(|c| {
            let size = crate::engine::dir_size(&c.path);
            (c, size)
        })
        .collect();

    for (c, size) in sized {
        if size == 0 {
            continue;
        }
        out.push(pm(
            item(
                Category::Editors,
                &mut idx,
                &c.name,
                Some(c.path),
                size,
                c.kind,
                c.risk,
                c.note.into(),
            ),
            c.manager,
            None,
        ));
    }

    out
}
