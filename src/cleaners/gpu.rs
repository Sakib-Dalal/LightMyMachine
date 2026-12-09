//! GPU and VRAM. The readings come from the platform layer: system_profiler on
//! macOS, nvidia-smi or lspci on Linux, CIM on Windows. Where a machine has no
//! purge, the action row says so instead of pretending.

use crate::engine::{self, Category, DeleteKind, Item, Manager, Risk};

pub fn scan() -> Vec<Item> {
    let mut idx = 0usize;
    let mut out = Vec::new();

    for reading in crate::platform::gpu() {
        let mut it = crate::cleaners::item(
            Category::Gpu,
            &mut idx,
            &reading.label,
            None,
            0,
            DeleteKind::Info,
            Risk::Low,
            reading.value,
        );
        it.manager = Manager::Gpu;
        out.push(it);
    }

    let m = crate::platform::mem();
    if m.total > 0 {
        let mut it = crate::cleaners::item(
            Category::Gpu,
            &mut idx,
            "memory pool",
            None,
            0,
            DeleteKind::Info,
            Risk::Low,
            format!(
                "{} in use of {} · {} wired · {} reclaimable",
                engine::fmt_bytes(m.used),
                engine::fmt_bytes(m.total),
                engine::fmt_bytes(m.wired),
                engine::fmt_bytes(m.purgeable)
            ),
        );
        it.manager = Manager::Gpu;
        out.push(it);
    }

    let purgeable = m.purgeable;
    let mut purge = crate::cleaners::item(
        Category::Gpu,
        &mut idx,
        "purge reclaimable memory",
        None,
        purgeable,
        DeleteKind::Purge,
        Risk::Medium,
        if cfg!(target_os = "macos") {
            "asks for your password · apps keep running".to_string()
        } else {
            "no purge on this system · row is a reading".to_string()
        },
    );
    purge.manager = Manager::Gpu;
    out.push(purge);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_reports_at_least_one_reading() {
        let items = scan();
        assert!(!items.is_empty());
        assert!(items.iter().all(|i| i.category == Category::Gpu));
    }
}
