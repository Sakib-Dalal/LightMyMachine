use crate::cleaners::item;
use crate::engine::{run_cmd, Category, DeleteKind, Item, Risk};
use std::time::Duration;

/// Parse docker size strings like "12.3MB", "1.2GB", "102kB" into bytes.
fn parse_size(s: &str) -> u64 {
    let s = s.trim();
    let (num, mult) = if let Some(n) = s.strip_suffix("GB") {
        (n, 1_000_000_000u64)
    } else if let Some(n) = s.strip_suffix("MB") {
        (n, 1_000_000u64)
    } else if let Some(n) = s.strip_suffix("kB") {
        (n, 1_000u64)
    } else if let Some(n) = s.strip_suffix("B") {
        (n, 1u64)
    } else {
        (s, 1u64)
    };
    num.trim().parse::<f64>().unwrap_or(0.0) as u64 * mult
}

pub fn available() -> bool {
    run_cmd(
        "docker",
        &["info", "--format", "{{.ServerVersion}}"],
        Duration::from_secs(4),
    )
    .is_some()
}

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();
    if !available() {
        return out;
    }

    // Stopped containers.
    if let Some(ps) = run_cmd(
        "docker",
        &[
            "ps",
            "-a",
            "--format",
            "{{.ID}}\t{{.Names}}\t{{.Status}}\t{{.Size}}",
        ],
        Duration::from_secs(10),
    ) {
        for line in ps.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 4 {
                continue;
            }
            let (id, name, status, size) = (cols[0], cols[1], cols[2], cols[3]);
            if status.starts_with("Up") {
                continue;
            }
            out.push(item(
                Category::Containers,
                &mut idx,
                name,
                None,
                parse_size(size),
                DeleteKind::Docker,
                Risk::Low,
                format!("rm {} | stopped: {}", id, status),
            ));
        }
    }

    // Images: dangling first, then everything else by age.
    if let Some(imgs) = run_cmd(
        "docker",
        &[
            "images",
            "--format",
            "{{.ID}}\t{{.Repository}}:{{.Tag}}\t{{.Size}}\t{{.CreatedSince}}",
        ],
        Duration::from_secs(10),
    ) {
        for line in imgs.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 4 {
                continue;
            }
            let (id, repo, size, age) = (cols[0], cols[1], cols[2], cols[3]);
            if repo == "<none>:<none>" {
                out.push(item(
                    Category::Containers,
                    &mut idx,
                    &format!("dangling {}", id),
                    None,
                    parse_size(size),
                    DeleteKind::Docker,
                    Risk::Low,
                    format!("rmi {} | dangling image", id),
                ));
            } else {
                out.push(item(
                    Category::Containers,
                    &mut idx,
                    repo,
                    None,
                    parse_size(size),
                    DeleteKind::Docker,
                    Risk::Medium,
                    format!("rmi {} | created {}", id, age),
                ));
            }
        }
    }

    // Dangling volumes.
    if let Some(vols) = run_cmd(
        "docker",
        &[
            "volume",
            "ls",
            "-f",
            "dangling=true",
            "--format",
            "{{.Name}}",
        ],
        Duration::from_secs(10),
    ) {
        for name in vols.lines().filter(|l| !l.is_empty()) {
            out.push(item(
                Category::Containers,
                &mut idx,
                &format!("volume {}", name),
                None,
                0,
                DeleteKind::Docker,
                Risk::Medium,
                format!("volume rm {} | unused volume", name),
            ));
        }
    }

    // Build cache, sized from docker system df.
    if let Some(df) = run_cmd(
        "docker",
        &[
            "system",
            "df",
            "--format",
            "{{.Type}}\t{{.Size}}\t{{.Reclaimable}}",
        ],
        Duration::from_secs(10),
    ) {
        for line in df.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 3 && cols[0] == "Build Cache" {
                out.push(item(
                    Category::Containers,
                    &mut idx,
                    "build cache",
                    None,
                    parse_size(cols[1]),
                    DeleteKind::Docker,
                    Risk::Low,
                    format!("builder prune -af | reclaimable {}", cols[2]),
                ));
            }
        }
    }

    out
}
