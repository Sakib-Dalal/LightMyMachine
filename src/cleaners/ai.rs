use crate::cleaners::{children_of, dir_item, home_dir, item, pm};
use crate::engine::{Category, DeleteKind, Item, Manager, Risk};

pub fn scan() -> Vec<Item> {
    let home = home_dir();
    let mut idx = 0usize;
    let mut out = Vec::new();

    // Hugging Face hub cache: one item per model/dataset repo.
    let hub = home.join(".cache/huggingface/hub");
    if hub.is_dir() {
        if let Ok(rd) = std::fs::read_dir(&hub) {
            for entry in rd.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let raw = entry.file_name().to_string_lossy().to_string();
                if !raw.starts_with("models--") && !raw.starts_with("datasets--") {
                    continue;
                }
                let (kind, name) = match raw.strip_prefix("models--") {
                    Some(m) => ("model", m.replacen("--", "/", 1)),
                    None => match raw.strip_prefix("datasets--") {
                        Some(d) => ("dataset", d.replacen("--", "/", 1)),
                        None => ("repo", raw.clone()),
                    },
                };
                let size = crate::engine::dir_size(&path);
                let note = match std::fs::metadata(&path).and_then(|m| m.modified()) {
                    Ok(m) => format!(
                        "{} | last pulled {} days ago | re-downloadable",
                        kind,
                        crate::engine::days_since(m)
                    ),
                    Err(_) => format!("{} | re-downloadable", kind),
                };
                out.push(pm(
                    item(
                        Category::Ai,
                        &mut idx,
                        &name,
                        Some(path),
                        size,
                        DeleteKind::Rm,
                        Risk::Medium,
                        note,
                    ),
                    Manager::Hf,
                    None,
                ));
            }
        }
    }

    // Ollama models: parse manifests, size from layer blobs.
    let manifests = home.join(".ollama/models/manifests");
    if manifests.is_dir() {
        for entry in walkdir::WalkDir::new(&manifests)
            .min_depth(1)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&manifests)
                .unwrap_or(entry.path());
            // rel looks like registry.ollama.ai/library/llama3/latest
            let parts: Vec<String> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect();
            let name = match parts.as_slice() {
                [_, ns, model, tag] if ns == "library" => format!("{}:{}", model, tag),
                [_, ns, model, tag] => format!("{}/{}:{}", ns, model, tag),
                _ => continue,
            };
            let size = manifest_size(&entry.path(), &home);
            out.push(pm(
                item(
                    Category::Ai,
                    &mut idx,
                    &name,
                    Some(entry.path().to_path_buf()),
                    size,
                    DeleteKind::Ollama,
                    Risk::Medium,
                    "model | re-pullable".into(),
                ),
                Manager::Ollama,
                None,
            ));
        }
    }

    // LM Studio: current home (~/.lmstudio/models) and the older cache path.
    // Layout is publisher/repo, so size each repo, not the whole tree.
    for root in [
        home.join(".lmstudio/models"),
        home.join(".cache/lm-studio/models"),
        home.join(".cache/lm-studio"),
    ] {
        let Ok(publishers) = std::fs::read_dir(&root) else {
            continue;
        };
        for publisher in publishers.flatten() {
            if !publisher.path().is_dir() {
                continue;
            }
            let pub_name = publisher.file_name().to_string_lossy().to_string();
            for repo in children_of(&publisher.path()) {
                if !repo.is_dir() {
                    continue;
                }
                let name = format!(
                    "{} / {}",
                    pub_name,
                    repo.file_name().unwrap_or_default().to_string_lossy()
                );
                let size = crate::engine::dir_size(&repo);
                if size == 0 {
                    continue;
                }
                let note = match std::fs::metadata(&repo).and_then(|m| m.modified()) {
                    Ok(m) => format!(
                        "LM Studio model | last used {} days ago | re-downloadable",
                        crate::engine::days_since(m)
                    ),
                    Err(_) => "LM Studio model | re-downloadable".to_string(),
                };
                out.push(pm(
                    item(
                        Category::Ai,
                        &mut idx,
                        &name,
                        Some(repo),
                        size,
                        DeleteKind::Rm,
                        Risk::Medium,
                        note,
                    ),
                    Manager::LmStudio,
                    None,
                ));
            }
        }
    }

    // llama.cpp / llamafile weights: single files, usually in ~/models.
    for root in [home.join("models"), home.join(".cache/llama.cpp")] {
        if !root.is_dir() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&root)
            .min_depth(1)
            .max_depth(3)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let ext = entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if !matches!(ext, "gguf" | "llamafile" | "bin") {
                continue;
            }
            let size = crate::engine::file_size(entry.path());
            if size < 200 * 1024 * 1024 {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let note = match std::fs::metadata(entry.path()).and_then(|m| m.modified()) {
                Ok(m) => format!(
                    "weight file | last touched {} days ago | re-downloadable",
                    crate::engine::days_since(m)
                ),
                Err(_) => "weight file | re-downloadable".into(),
            };
            out.push(pm(
                item(
                    Category::Ai,
                    &mut idx,
                    &name,
                    Some(entry.path().to_path_buf()),
                    size,
                    DeleteKind::Rm,
                    Risk::Medium,
                    note,
                ),
                Manager::LlamaCpp,
                None,
            ));
        }
    }

    // ComfyUI checkpoints sit inside the checkout, so look where checkouts live.
    for base in [
        home.clone(),
        home.join("Projects"),
        home.join("Documents"),
        home.join("Development"),
    ] {
        let root = base.join("ComfyUI/models");
        if !root.is_dir() {
            continue;
        }
        for child in children_of(&root) {
            for model in children_of(&child) {
                let size = crate::engine::dir_size(&model);
                if size < 50 * 1024 * 1024 {
                    continue;
                }
                let name = format!(
                    "{}/{}",
                    child.file_name().unwrap_or_default().to_string_lossy(),
                    model.file_name().unwrap_or_default().to_string_lossy()
                );
                out.push(pm(
                    item(
                        Category::Ai,
                        &mut idx,
                        &name,
                        Some(model),
                        size,
                        DeleteKind::Rm,
                        Risk::Medium,
                        "comfyui model | re-downloadable".into(),
                    ),
                    Manager::Comfy,
                    None,
                ));
            }
        }
    }

    // Strata keeps its pulled models in a store of its own, one folder per
    // model. Deleting is safe: the next pull rebuilds it.
    for root in [
        home.join(".strata/models"),
        home.join(".local/share/strata/models"),
        home.join("Library/Application Support/Strata/models"),
        home.join(".cache/strata/models"),
    ] {
        for model in children_of(&root) {
            if !model.is_dir() {
                continue;
            }
            let size = crate::engine::dir_size(&model);
            if size < 1024 * 1024 {
                continue;
            }
            let name = model
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let note = match std::fs::metadata(&model).and_then(|m| m.modified()) {
                Ok(m) => format!(
                    "strata model | last used {} days ago | re-pullable",
                    crate::engine::days_since(m)
                ),
                Err(_) => "strata model | re-pullable".into(),
            };
            out.push(pm(
                item(
                    Category::Ai,
                    &mut idx,
                    &name,
                    Some(model),
                    size,
                    DeleteKind::Rm,
                    Risk::Medium,
                    note,
                ),
                Manager::Strata,
                None,
            ));
        }
    }

    // Framework caches: rebuilt on next run, never needed between sessions.
    for (rel, label, mgr) in [
        (".cache/vllm", "vllm compile cache", Manager::Vllm),
        (".cache/mlx", "mlx cache", Manager::Mlx),
        (".cache/mlx-lm", "mlx-lm cache", Manager::Mlx),
        (".cache/whisper", "whisper models", Manager::Pip),
        (".cache/torch", "torch extensions", Manager::Pip),
        (".cache/ctranslate2", "ctranslate2 models", Manager::Pip),
        (
            ".cache/huggingface/datasets",
            "hf datasets cache",
            Manager::Hf,
        ),
    ] {
        let path = home.join(rel);
        if let Some(it) = dir_item(
            Category::Ai,
            &mut idx,
            &path,
            label,
            DeleteKind::Rm,
            Risk::Low,
            "cache | rebuilt on next run".into(),
        ) {
            out.push(pm(it, mgr, None));
        }
    }

    out
}

/// Sum layer blob sizes from an ollama manifest JSON.
fn manifest_size(manifest_path: &std::path::Path, home: &std::path::Path) -> u64 {
    let Ok(text) = std::fs::read_to_string(manifest_path) else {
        return 0;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return 0;
    };
    let mut total = 0u64;
    if let Some(layers) = v.get("layers").and_then(|l| l.as_array()) {
        for layer in layers {
            if let Some(digest) = layer.get("digest").and_then(|d| d.as_str()) {
                let blob = home
                    .join(".ollama/models/blobs")
                    .join(digest.replace(':', "-"));
                total += crate::engine::file_size(&blob);
            }
        }
    }
    total
}
