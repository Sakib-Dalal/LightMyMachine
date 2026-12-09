use crate::engine::{self, Item, Risk};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

// Same palette as the TUI, in 24-bit ANSI. One hue per section family.
const GOLD: (u8, u8, u8) = (255, 179, 71);
const CYAN: (u8, u8, u8) = (94, 214, 255);
const CREAM: (u8, u8, u8) = (231, 235, 242);
const SAND: (u8, u8, u8) = (158, 167, 184);
const CLAY: (u8, u8, u8) = (112, 121, 138);
const RUST: (u8, u8, u8) = (255, 179, 71);
const FLAME: (u8, u8, u8) = (255, 92, 92);
const VIOLET: (u8, u8, u8) = (170, 145, 255);
const PINK: (u8, u8, u8) = (255, 122, 200);
const MINT: (u8, u8, u8) = (110, 231, 163);
const CORAL: (u8, u8, u8) = (255, 138, 101);

fn colour(c: (u8, u8, u8), s: &str) -> String {
    format!("\x1b[38;2;{};{};{}m{}\x1b[0m", c.0, c.1, c.2, s)
}

fn bold(c: (u8, u8, u8), s: &str) -> String {
    format!("\x1b[1;38;2;{};{};{}m{}\x1b[0m", c.0, c.1, c.2, s)
}

fn paint_enabled() -> bool {
    if std::env::var("NO_COLOR").is_ok() {
        return false;
    }
    // Pipes and files get plain text; a terminal gets colour.
    unsafe { libc_is_tty() }
}

#[cfg(unix)]
unsafe fn libc_is_tty() -> bool {
    extern "C" {
        fn isatty(fd: i32) -> i32;
    }
    isatty(1) == 1
}

#[cfg(not(unix))]
unsafe fn libc_is_tty() -> bool {
    false
}

fn c(paint: bool, col: (u8, u8, u8), s: &str) -> String {
    if paint {
        colour(col, s)
    } else {
        s.to_string()
    }
}

fn b(paint: bool, col: (u8, u8, u8), s: &str) -> String {
    if paint {
        bold(col, s)
    } else {
        s.to_string()
    }
}

pub fn banner() {
    let paint = paint_enabled();
    println!();
    // A strip in the section palette, not a mascot: six blocks, six colours.
    println!(
        "  {}{}{}{}{}{}  {}",
        c(paint, GOLD, "▇"),
        c(paint, CYAN, "▇"),
        c(paint, VIOLET, "▇"),
        c(paint, PINK, "▇"),
        c(paint, MINT, "▇"),
        c(paint, CORAL, "▇"),
        b(paint, CREAM, "light my mac")
    );
    println!(
        "  {}   {}",
        c(paint, CLAY, "       "),
        c(
            paint,
            SAND,
            "free cleaner for people who build  ·  macos, linux, windows  ·  lmm",
        )
    );
    println!();
}

pub fn help() {
    banner();
    println!("  usage");
    println!("    lmm                 open the full screen interface");
    println!("    lmm scan            list what can be reclaimed, grouped by tool");
    println!("    lmm scan --json     the same data as JSON on stdout");
    println!("    lmm clean           purge caches that the tools own, ask first");
    println!("    lmm clean --safe    only low risk caches, no confirm per item");
    println!("    lmm clean --dry     print every command, run nothing");
    println!("    lmm mem             ram hogs, pid and cpu for each");
    println!("    lmm mem --clean     stop idle model runners, ask first");
    println!("    lmm version         build and version");
    println!();
    println!("  flags");
    println!("    --all               show every row, not the first eight per tool");
    println!("    --yes               skip the one confirmation prompt");
    println!("    --no-color          plain output for logs and pipes");
    println!();
    println!("  sections");
    println!("    storage   build caches, toolchains, apps and tools, large files, duplicates");
    println!("    memory    ram hogs, gpu and vram, speed up (startup items, cpu hogs)");
    println!();
    println!("  keys inside the interface: press ? for the card, q to leave");
    println!("  a free and open source answer to paid mac cleaners. mit licence, no account.");
    println!();
}

pub fn version() {
    println!(
        "lightmymachine {} ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    );
    println!("short name: lmm");
}

/// Runs the scan with a live spinner so the shell does not sit silent for ten seconds.
pub fn scan_items(quiet: bool) -> Vec<Item> {
    let paint = paint_enabled() && !quiet;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let items = crate::scan_all();
        let _ = tx.send(items);
    });
    if !paint {
        return rx.recv().unwrap_or_default();
    }
    let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let start = Instant::now();
    let mut i = 0usize;
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(items) => {
                print!("\r{:60}\r", " ");
                let _ = std::io::stdout().flush();
                return items;
            }
            Err(_) => {
                let line = format!(
                    "  {} {} reading the disk  {:.1}s",
                    c(true, GOLD, frames[i % frames.len()]),
                    c(true, SAND, "▸"),
                    start.elapsed().as_secs_f64()
                );
                print!("\r{}\x1b[K", line);
                let _ = std::io::stdout().flush();
                i += 1;
            }
        }
    }
}

fn risk_dot(paint: bool, risk: Risk) -> String {
    match risk {
        Risk::Low => c(paint, GOLD, "●"),
        Risk::Medium => c(paint, RUST, "●"),
        Risk::High => c(paint, FLAME, "●"),
    }
}

fn kind_tag(paint: bool, item: &Item) -> String {
    match &item.cmd {
        Some(cmd) => c(paint, CYAN, cmd),
        None => c(paint, CLAY, item.kind.label()),
    }
}

pub fn print_groups(items: &[Item], all: bool) {
    let paint = paint_enabled();
    let total: u64 = items.iter().map(|i| i.size).sum();
    println!(
        "  {} {} items, {} reclaimable\n",
        b(paint, CREAM, &items.len().to_string()),
        c(paint, SAND, "items"),
        b(paint, GOLD, &engine::fmt_bytes(total))
    );
    for cat in crate::CATEGORIES {
        let group: Vec<&Item> = items.iter().filter(|i| i.category == cat).collect();
        if group.is_empty() {
            continue;
        }
        let csize: u64 = group.iter().map(|i| i.size).sum();
        println!(
            "{}  {}",
            c(paint, CYAN, cat.icon()),
            b(paint, CREAM, cat.label())
        );
        println!(
            "   {} {} {}",
            c(paint, CLAY, "└"),
            c(paint, SAND, &format!("{} items", group.len())),
            c(paint, GOLD, &engine::fmt_bytes(csize))
        );
        for (mgr, mut rows) in crate::by_manager(&group) {
            rows.sort_by(|a, b| b.size.cmp(&a.size));
            let msize: u64 = rows.iter().map(|i| i.size).sum();
            println!(
                "   {} {:<10} {} {}",
                c(paint, CLAY, "▾"),
                c(paint, GOLD, mgr.label()),
                c(paint, SAND, &format!("{}", engine::fmt_bytes(msize))),
                c(
                    paint,
                    CLAY,
                    &format!(
                        "· {} {}",
                        rows.len(),
                        if rows.len() == 1 { "row" } else { "rows" }
                    )
                )
            );
            let limit = if all { rows.len() } else { 6 };
            for i in rows.iter().take(limit) {
                println!(
                    "      {} {:>9}  {:<26} {}",
                    risk_dot(paint, i.risk),
                    c(paint, CREAM, &engine::fmt_bytes(i.size)),
                    kind_tag(paint, i),
                    c(paint, SAND, &i.name)
                );
            }
            if rows.len() > limit {
                println!(
                    "      {}",
                    c(paint, CLAY, &format!("… {} more", rows.len() - limit))
                );
            }
        }
        println!();
    }
}

pub fn scan(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let all = args.iter().any(|a| a == "--all");
    let items = scan_items(json);
    if json {
        let rows: Vec<serde_json::Value> = items
            .iter()
            .map(|i| {
                serde_json::json!({
                    "id": i.id,
                    "category": i.category.label(),
                    "manager": i.manager.label(),
                    "name": i.name,
                    "path": i.path.as_ref().map(|p| p.display().to_string()),
                    "size": i.size,
                    "how": i.kind.label(),
                    "command": i.cmd,
                    "risk": match i.risk { Risk::Low => "low", Risk::Medium => "medium", Risk::High => "high" },
                    "note": i.note,
                })
            })
            .collect();
        let total: u64 = items.iter().map(|i| i.size).sum();
        let doc = serde_json::json!({
            "tool": "lightmymachine",
            "version": env!("CARGO_PKG_VERSION"),
            "reclaimable": total,
            "count": rows.len(),
            "items": rows,
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
        return 0;
    }
    banner();
    print_groups(&items, all);
    let paint = paint_enabled();
    println!(
        "  {} {}",
        c(paint, CLAY, "next:"),
        c(
            paint,
            SAND,
            "lmm clean --safe   or   lmm   for the full interface"
        )
    );
    println!();
    0
}

pub fn clean(args: &[String]) -> i32 {
    let dry = args.iter().any(|a| a == "--dry" || a == "--dry-run");
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let safe = args.iter().any(|a| a == "--safe");
    let paint = paint_enabled();
    banner();
    let items = scan_items(false);

    // A cache the tool itself owns can always go; user files need --safe lifted by hand.
    let mut picks: Vec<Item> = items
        .iter()
        .filter(|i| {
            if safe {
                i.risk == Risk::Low
            } else {
                i.kind == engine::DeleteKind::Rm || i.kind == engine::DeleteKind::Pm
            }
        })
        .cloned()
        .collect();
    picks.sort_by(|a, b| b.size.cmp(&a.size));
    if picks.is_empty() {
        println!("  nothing to clean, this machine is already tidy");
        return 0;
    }
    let total: u64 = picks.iter().map(|i| i.size).sum();
    println!(
        "  {} will remove {} items, {}",
        c(paint, SAND, "plan:"),
        b(paint, CREAM, &picks.len().to_string()),
        b(paint, GOLD, &engine::fmt_bytes(total))
    );
    let refs: Vec<&Item> = picks.iter().collect();
    for (mgr, rows) in crate::by_manager(&refs) {
        let s: u64 = rows.iter().map(|i| i.size).sum();
        let pms = rows
            .iter()
            .filter(|i| i.kind == engine::DeleteKind::Pm)
            .count();
        let cmd = if pms == 0 {
            "rm".to_string()
        } else if pms == rows.len() {
            rows.iter()
                .find_map(|i| i.cmd.clone())
                .unwrap_or_else(|| "pm".into())
        } else {
            format!("{} pm clean · {} rm", pms, rows.len() - pms)
        };
        println!(
            "   {} {:<10} {:>9}  {}",
            c(paint, CLAY, "▾"),
            c(paint, GOLD, mgr.label()),
            c(paint, CREAM, &engine::fmt_bytes(s)),
            c(paint, CLAY, &cmd)
        );
    }
    if dry {
        println!("\n  {} nothing was touched", c(paint, CYAN, "dry run:"));
        return 0;
    }
    if !yes {
        print!("\n  {} ", b(paint, CREAM, "run it? [y/N]"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            return 1;
        }
        if !matches!(line.trim(), "y" | "Y" | "yes") {
            println!("  {}", c(paint, SAND, "cancelled"));
            return 0;
        }
    }
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let spin = stop.clone();
    let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let handle = std::thread::spawn(move || {
        let mut i = 0usize;
        while !spin.load(Ordering::Relaxed) {
            print!(
                "\r  {} compacting…",
                c(true, GOLD, frames[i % frames.len()])
            );
            let _ = std::io::stdout().flush();
            i += 1;
            std::thread::sleep(Duration::from_millis(90));
        }
    });
    std::thread::spawn(move || {
        let mut freed = 0u64;
        let mut failed = 0usize;
        for item in picks {
            if engine::delete_item(&item).is_ok() {
                freed += item.size;
            } else {
                failed += 1;
            }
        }
        let _ = tx.send((freed, failed));
    });
    let (freed, failed) = rx.recv().unwrap_or((0, 0));
    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
    print!("\r{:40}\r", " ");
    println!(
        "  {} freed {}, {} failed",
        b(paint, GOLD, "done:"),
        b(paint, CREAM, &engine::fmt_bytes(freed)),
        c(
            paint,
            if failed > 0 { FLAME } else { SAND },
            &failed.to_string()
        )
    );
    0
}

/// `lmm mem` lists RAM hogs; `lmm mem --clean --yes` stops the safe ones.
pub fn mem(args: &[String]) -> i32 {
    let paint = paint_enabled();
    let clean = args.iter().any(|a| a == "--clean");
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let all = args.iter().any(|a| a == "--all");
    banner();
    let items = crate::cleaners::memory::scan();
    if items.is_empty() {
        println!("  no process above 150 MB, memory is quiet");
        return 0;
    }
    let total: u64 = items.iter().map(|i| i.size).sum();
    println!(
        "  {} processes over 150 MB hold {} of ram\n",
        b(paint, CREAM, &items.len().to_string()),
        b(paint, GOLD, &engine::fmt_bytes(total))
    );
    let limit = if all { items.len() } else { 20 };
    for i in items.iter().take(limit) {
        println!(
            "   {} {:>9}  {:<32} {}",
            risk_dot(paint, i.risk),
            c(paint, CREAM, &engine::fmt_bytes(i.size)),
            c(paint, GOLD, &i.name),
            c(paint, SAND, &i.note)
        );
    }
    if items.len() > limit {
        println!(
            "   {}",
            c(
                paint,
                CLAY,
                &format!("… {} more, use --all", items.len() - limit)
            )
        );
    }

    let idle: Vec<&Item> = items
        .iter()
        .filter(|i| i.risk == Risk::Low && i.pid.is_some())
        .collect();
    if idle.is_empty() {
        println!("\n  nothing safe to stop; every runner is busy or system owned");
        return 0;
    }
    let hold: u64 = idle.iter().map(|i| i.size).sum();
    println!(
        "\n  {} {} idle runners hold {}",
        c(paint, CYAN, "safe:"),
        b(paint, CREAM, &idle.len().to_string()),
        b(paint, GOLD, &engine::fmt_bytes(hold))
    );
    if !clean {
        println!(
            "  run {} to stop them",
            c(paint, CYAN, "lmm mem --clean --yes")
        );
        return 0;
    }
    if !yes {
        print!("\n  stop them? [y/N] ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            return 1;
        }
        if !matches!(line.trim(), "y" | "Y" | "yes") {
            println!("  cancelled");
            return 0;
        }
    }
    let mut freed = 0u64;
    let mut failed = 0;
    for i in idle {
        match engine::delete_item(i) {
            Ok(_) => freed += i.size,
            Err(e) => {
                failed += 1;
                println!("  {} {}", c(paint, CLAY, "skip:"), e);
            }
        }
    }
    println!(
        "\n  {} {} returned to the system, {} could not be stopped",
        c(paint, CYAN, "done:"),
        b(paint, GOLD, &engine::fmt_bytes(freed)),
        failed
    );
    0
}
