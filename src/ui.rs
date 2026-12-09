use crate::engine::{Item, Manager, Risk};
use crate::{App, MenuCmd, Row};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};
use ratatui::Frame;

// Palette: ink ground with one hue per section. No single-colour theme here;
// each family of tooling owns a colour so a section is recognisable by shape.
pub const ACCENT: Color = Color::Rgb(94, 214, 255); // signal cyan: brand, keys
pub const INFO: Color = Color::Rgb(170, 145, 255); // violet: reclaimable, commits
pub const OK: Color = Color::Rgb(110, 231, 163); // green: safe, picked
pub const MUTED: Color = Color::Rgb(158, 167, 184);
pub const DIM: Color = Color::Rgb(112, 121, 138);
pub const WARN: Color = Color::Rgb(255, 179, 71);
pub const DANGER: Color = Color::Rgb(255, 92, 92);
const SEL_BG: Color = Color::Rgb(48, 57, 78);
const BASE_BG: Color = Color::Rgb(13, 15, 20);
/// Overlay surface: a touch lighter than the page so dialogs read as floating.
const PANEL: Color = Color::Rgb(22, 25, 32);
const FRAME: Color = Color::Rgb(54, 61, 76);
const TEXT: Color = Color::Rgb(231, 235, 242);

/// One colour per section. The sidebar and the list title both read from here.
pub fn cat_color(cat: crate::engine::Category) -> Color {
    use crate::engine::Category::*;
    match cat {
        Build => Color::Rgb(255, 179, 71),       // amber
        Toolchains => Color::Rgb(94, 214, 255),  // cyan
        Containers => Color::Rgb(170, 145, 255), // violet
        Ai => Color::Rgb(255, 122, 200),         // magenta
        Editors => Color::Rgb(110, 231, 163),    // green
        System => Color::Rgb(148, 163, 184),     // slate
        Files => Color::Rgb(255, 138, 101),      // coral
        Duplicates => Color::Rgb(114, 226, 214), // teal
        Versions => Color::Rgb(186, 166, 255),   // periwinkle
        Apps => Color::Rgb(255, 214, 92),        // gold
        Memory => Color::Rgb(255, 105, 140),     // rose
        Gpu => Color::Rgb(130, 170, 255),        // blue
        Speed => Color::Rgb(196, 255, 120),      // lime
    }
}

/// One colour per manager family, so a section is recognisable before you read it.
const MANAGER_COLORS: [Color; 16] = [
    Color::Rgb(94, 214, 255),  // uv
    Color::Rgb(126, 200, 255), // pip, pipx
    Color::Rgb(255, 138, 101), // npm, bun
    Color::Rgb(214, 186, 140), // yarn, pnpm, deno, rustup, sdkman, asdf, nix
    Color::Rgb(255, 179, 71),  // cargo
    Color::Rgb(246, 201, 96),  // brew
    Color::Rgb(110, 231, 163), // conda, poetry
    Color::Rgb(120, 190, 255), // go
    Color::Rgb(170, 145, 255), // docker, ollama, hf, lmstudio, llama.cpp, mlx, comfy, vllm
    Color::Rgb(176, 186, 206), // editors and sdk
    Color::Rgb(255, 122, 200), // gradle, maven, gem, composer
    Color::Rgb(148, 163, 184), // macos, disk, misc
    Color::Rgb(114, 226, 214), // spare: teal
    Color::Rgb(255, 105, 140), // spare: rose
    Color::Rgb(190, 214, 120), // spare: lime
    Color::Rgb(214, 170, 255), // spare: lavender
];

pub fn manager_color(m: Manager) -> Color {
    MANAGER_COLORS[m.slot() % MANAGER_COLORS.len()]
}

pub fn risk_color(risk: Risk) -> Color {
    match risk {
        Risk::Low => OK,
        Risk::Medium => WARN,
        Risk::High => DANGER,
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    match (a, b) {
        (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) => Color::Rgb(
            (ar as f32 + (br as f32 - ar as f32) * t) as u8,
            (ag as f32 + (bg as f32 - ag as f32) * t) as u8,
            (ab as f32 + (bb as f32 - ab as f32) * t) as u8,
        ),
        _ => b,
    }
}

fn fill(n: usize) -> String {
    "█".repeat(n)
}

fn rest(n: usize) -> String {
    "░".repeat(n)
}

/// One calm wheel, shared by every section. Earlier each page had its own
/// sparkles and comets; at 30 fps that reads as noise, so the motion is now a
/// single braille turn and the section colour does the differentiating.
fn frames(_cat: crate::engine::Category) -> &'static [&'static str] {
    &[
        "\u{280b}", "\u{2819}", "\u{2839}", "\u{2838}", "\u{283c}", "\u{2834}", "\u{2826}",
        "\u{2827}", "\u{2807}", "\u{280f}",
    ]
}

/// The glyph for this frame. `tick` is the app's spinner counter.
fn frame(cat: crate::engine::Category, tick: usize) -> &'static str {
    let f = frames(cat);
    // A redraw happens every 33 ms while scanning; stepping the wheel that fast
    // looks frantic, so each glyph holds for about a fifth of a second.
    f[(tick / 2) % f.len()]
}

/// What the section is actually doing, so a wait is never a mystery.
fn verb(cat: crate::engine::Category) -> &'static str {
    use crate::engine::Category::*;
    match cat {
        Build => "walking build trees",
        Toolchains => "totalling toolchains",
        Containers => "reading container layers",
        Ai => "weighing model files",
        Editors => "checking editor caches",
        Apps => "listing installed apps",
        System => "measuring system caches",
        Files => "hunting large files",
        Duplicates => "hashing suspects",
        Versions => "comparing versions",
        Memory => "reading memory",
        Gpu => "querying the gpu",
        Speed => "watching processes",
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(BASE_BG)), area);

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(5),
        ])
        .split(area);

    draw_head(f, app, vertical[0]);

    let cols = if area.width >= 92 {
        [Constraint::Length(28), Constraint::Min(30)]
    } else if area.width >= 74 {
        [Constraint::Length(22), Constraint::Min(24)]
    } else {
        [Constraint::Length(0), Constraint::Min(20)]
    };
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(cols)
        .split(vertical[1]);

    if body[0].width > 0 {
        draw_sidebar(f, app, body[0]);
    }
    app.view_h = body[1].height.saturating_sub(1);
    draw_list(f, app, body[1]);
    draw_footer(f, app, vertical[2]);

    if let Some(menu) = app.menu {
        draw_menu(f, app, menu);
    }
    if let Some(confirm) = &app.confirm {
        let ids = confirm.ids.clone();
        draw_confirm(f, app, &ids);
    }
    if let Some(idx) = app.info {
        draw_info(f, app, idx);
    }
    if app.help {
        draw_help(f);
    }
}

/// The card behind `i`: everything known about one row, including where it
/// came from and what deleting it would run.
fn draw_info(f: &mut Frame, app: &App, idx: usize) {
    let Some(i) = app.items.get(idx) else { return };
    let hue = cat_color(i.category);
    let mut dot = String::from("?");
    if i.category == crate::engine::Category::Apps {
        if let Some(c) = i.name.chars().find(|c| c.is_alphanumeric()) {
            dot = c.to_uppercase().to_string();
        }
    }
    let mut lines: Vec<Line> = vec![Line::from(vec![
        Span::styled(
            format!("  {}  ", dot),
            Style::default()
                .fg(BASE_BG)
                .bg(hue)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            truncate(&short_home(&i.name), 56),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
    ])];
    lines.push(Line::from(Span::styled("", Style::default())));
    let mut row = |k: &str, v: String, col: Color| {
        lines.push(Line::from(vec![
            Span::styled(format!("  {:<10}", k), Style::default().fg(DIM)),
            Span::styled(v, Style::default().fg(col)),
        ]));
    };
    row("size", crate::engine::fmt_bytes(i.size), TEXT);
    row("section", i.category.label().to_string(), hue);
    row(
        "owner",
        i.manager.label().to_string(),
        manager_color(i.manager),
    );
    row("action", i.kind.label().to_string(), TEXT);
    let risk = match i.risk {
        Risk::Low => ("low", OK),
        Risk::Medium => ("check first", WARN),
        Risk::High => ("your data", DANGER),
    };
    row("risk", risk.0.to_string(), risk.1);
    if let Some(pid) = i.pid {
        row("pid", pid.to_string(), INFO);
    }
    if let Some(p) = &i.path {
        let full = p.display().to_string();
        row("path", tail_elide(&full, 60), MUTED);
        if let Ok(m) = std::fs::metadata(p) {
            let kind = if m.is_dir() { "folder" } else { "file" };
            row("type", kind.to_string(), MUTED);
            if let Ok(t) = m.modified() {
                let days = crate::engine::days_since(t);
                row("modified", format!("{} days ago", days), MUTED);
            }
        }
    }
    if let Some(cmd) = &i.cmd {
        row("runs", truncate(cmd, 60), ACCENT);
    }
    if !i.note.is_empty() {
        row("note", truncate(&i.note, 60), MUTED);
    }
    lines.push(Line::from(Span::styled("", Style::default())));
    lines.push(Line::from(Span::styled(
        "  any key closes",
        Style::default().fg(DIM),
    )));
    let h = (lines.len() + 2) as u16;
    let area = centered(
        f.area(),
        76.min(f.area().width.saturating_sub(4)),
        h.min(f.area().height.saturating_sub(2)),
    );
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(hue))
        .title(Span::styled(
            " info ",
            Style::default().fg(hue).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Line::from(Span::styled(" i ", Style::default().fg(DIM))).right_aligned());
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(PANEL))
            .block(block),
        area,
    );
}

fn draw_head(f: &mut Frame, app: &App, area: Rect) {
    let used = app.disk_total.saturating_sub(app.disk_free);
    let frac = if app.disk_total > 0 {
        used as f64 / app.disk_total as f64
    } else {
        0.0
    };
    // Reserve room for brand, percentage, free space and the reclaimable figure.
    let fixed = 70usize;
    let width = (area.width as usize).saturating_sub(fixed).clamp(6, 56);
    // Eased fill: the bar slides toward the measured figure instead of snapping.
    let shown = app.anim.disk as f64;
    let filled = (shown * width as f64).round() as usize;
    let bar_color = if frac > 0.9 {
        DANGER
    } else if frac > 0.75 {
        WARN
    } else {
        ACCENT
    };

    let total: u64 = app.items.iter().map(|i| i.size).sum();
    let line = Line::from(vec![
        Span::styled(
            " lightmymachine ",
            Style::default()
                .fg(BASE_BG)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" lmm ", Style::default().fg(INFO)),
        Span::styled(fill(filled), Style::default().fg(bar_color)),
        Span::styled(
            rest(width.saturating_sub(filled)),
            Style::default().fg(mix(BASE_BG, FRAME, 0.55)),
        ),
        Span::styled(
            format!(
                "  {:.0}%  {} free  ",
                shown * 100.0,
                crate::engine::fmt_bytes(app.disk_free)
            ),
            Style::default().fg(MUTED),
        ),
        Span::styled(
            format!("{} reclaimable", crate::engine::fmt_bytes(total)),
            Style::default().fg(INFO).add_modifier(Modifier::BOLD),
        ),
    ]);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(FRAME))
        .title(Span::styled(
            format!(
                " {} {} ",
                crate::platform::OS_LABEL,
                crate::platform::os_version()
            ),
            Style::default().fg(MUTED),
        ));
    f.render_widget(Paragraph::new(line).block(block), area);
}

fn draw_sidebar(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(FRAME))
        .title(Span::styled(" sections ", Style::default().fg(DIM)));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // Two zones, storage and memory. They answer different questions, so a
    // heading between them keeps the list from reading as one flat ladder.
    let tall = inner.height as usize >= 30;
    let bottom = inner.y + inner.height;
    let mut y = inner.y;
    let mut last_zone: Option<crate::engine::Zone> = None;
    for (i, cat) in crate::CATEGORIES.iter().enumerate() {
        if y >= bottom {
            break;
        }
        if last_zone != Some(cat.zone()) {
            last_zone = Some(cat.zone());
            let head = format!(" {} ", cat.zone().label().to_uppercase());
            let rule = (inner.width as usize)
                .saturating_sub(head.chars().count() + 2)
                .min(40);
            let line = Line::from(vec![
                Span::styled(
                    head,
                    Style::default()
                        .fg(mix(DIM, TEXT, 0.35))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("─".repeat(rule), Style::default().fg(FRAME)),
            ]);
            f.render_widget(
                Paragraph::new(line).style(Style::default().bg(BASE_BG)),
                Rect {
                    x: inner.x,
                    y,
                    width: inner.width,
                    height: 1,
                },
            );
            y += 1;
            if y >= bottom {
                break;
            }
        }
        let count = app.items.iter().filter(|it| it.category == *cat).count();
        let size: u64 = app
            .items
            .iter()
            .filter(|it| it.category == *cat)
            .map(|it| it.size)
            .sum();
        let active = i == app.cat;
        let hue = cat_color(*cat);
        let bg = if active { SEL_BG } else { BASE_BG };
        let marker = if active { "▌" } else { " " };
        let name = if inner.width < 24 {
            cat.short()
        } else {
            cat.label()
        };
        // A section that is still measuring shows the wait, not a zero. "0 B"
        // reads as "nothing here" and sends people past a page they wanted.
        let size_txt = if app.scanning && count == 0 {
            frame(*cat, app.spinner).to_string()
        } else {
            crate::engine::fmt_bytes(size)
        };
        let label_style = if active {
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD)
        } else if count == 0 {
            Style::default().fg(DIM)
        } else {
            Style::default().fg(MUTED)
        };
        let pad = (inner.width as usize)
            .saturating_sub(3 + name.chars().count() + 4 + size_txt.chars().count())
            .max(1);
        let line = Line::from(vec![
            Span::styled(marker.to_string(), Style::default().fg(hue)),
            Span::styled(
                format!(" {} ", cat.icon()),
                Style::default().fg(if active { hue } else { mix(hue, DIM, 0.45) }),
            ),
            Span::styled(name.to_string(), label_style),
            Span::styled(" ".repeat(pad), Style::default()),
            Span::styled(
                size_txt,
                Style::default().fg(if active { hue } else { DIM }),
            ),
        ]);
        f.render_widget(
            Paragraph::new(line).style(Style::default().bg(bg)),
            Rect {
                x: inner.x,
                y,
                width: inner.width,
                height: 1,
            },
        );
        y += 1;

        if tall && y < bottom {
            let hint = if count == 0 { "empty" } else { cat.hint() };
            let hint_style = if active {
                Style::default().fg(mix(MUTED, hue, 0.35))
            } else {
                Style::default().fg(DIM)
            };
            let line = Line::from(vec![
                Span::styled("   ", Style::default()),
                Span::styled(
                    truncate(hint, inner.width.saturating_sub(5) as usize),
                    hint_style,
                ),
            ]);
            f.render_widget(
                Paragraph::new(line).style(Style::default().bg(bg)),
                Rect {
                    x: inner.x,
                    y,
                    width: inner.width,
                    height: 1,
                },
            );
            y += 1;
        }
    }
}

fn draw_list(f: &mut Frame, app: &mut App, area: Rect) {
    let rows = app.rows();
    let cat = crate::CATEGORIES[app.cat];
    let total: u64 = app
        .items
        .iter()
        .filter(|i| i.category == cat)
        .map(|i| i.size)
        .sum();
    let count = rows.iter().filter(|r| r.item.is_some()).count();
    let title = if rows.is_empty() && app.scanning {
        format!(
            " {} {} · {} {} ",
            cat.icon(),
            cat.label(),
            verb(cat),
            frame(cat, app.spinner)
        )
    } else if count == 0 && app.scanning {
        format!(
            " {} {} · {} {} ",
            cat.icon(),
            cat.label(),
            verb(cat),
            frame(cat, app.spinner)
        )
    } else {
        format!(
            " {} {} · {} items · {} ",
            cat.icon(),
            cat.label(),
            count,
            crate::engine::fmt_bytes(total)
        )
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(mix(FRAME, cat_color(cat), 0.35)))
        .title(Span::styled(
            title,
            Style::default()
                .fg(cat_color(cat))
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    f.render_widget(block, area);

    if rows.is_empty() {
        if app.scanning {
            skeleton(f, app, inner, cat.hint(), cat);
        } else {
            f.render_widget(
                Paragraph::new(vec![
                    Line::from(""),
                    Line::from(Span::styled(
                        "  nothing here on this machine",
                        Style::default().fg(DIM),
                    )),
                ]),
                inner,
            );
        }
        return;
    }

    // A column header costs one row and makes 500 sizes scannable.
    let head_h: u16 = if inner.height > 5 {
        2
    } else if inner.height > 3 {
        1
    } else {
        0
    };
    if head_h >= 1 {
        let label = format!("    {:>9} {:<9} ITEM / PATH", "SIZE", "HOW");
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                label,
                Style::default().fg(DIM).add_modifier(Modifier::BOLD),
            ))),
            Rect {
                x: inner.x,
                y: inner.y,
                width: inner.width,
                height: 1,
            },
        );
    }
    let list = Rect {
        x: inner.x,
        y: inner.y + head_h,
        width: inner.width,
        height: inner.height.saturating_sub(head_h),
    };
    let inner = list;
    let h = inner.height as usize;
    let cursor = app.cursor.min(rows.len().saturating_sub(1));
    if cursor < app.top {
        app.top = cursor;
    }
    if h > 0 && cursor >= app.top + h {
        app.top = cursor + 1 - h;
    }
    let max_top = rows.len().saturating_sub(h);
    if app.top > max_top {
        app.top = max_top;
    }

    let sb_on = false;
    let width = (inner.width as usize).saturating_sub(if sb_on { 2 } else { 0 });
    let wide = width >= 72;
    for (n, row) in rows.iter().enumerate().skip(app.top).take(h) {
        let y = inner.y + (n - app.top) as u16;
        let rect = Rect {
            x: inner.x,
            y,
            width: inner.width,
            height: 1,
        };
        let hovered = n == cursor;
        // The cursor row keeps a solid bar. It used to fade with the glow timer,
        // which left the selection invisible a second after every keypress.
        let bg = if hovered { SEL_BG } else { BASE_BG };
        let line = match row.item {
            None => group_line(app, row, width, hovered),
            Some(idx) => item_line(app, idx, width, wide, hovered),
        };
        f.render_widget(Paragraph::new(line).style(Style::default().bg(bg)), rect);
    }

    if sb_on {
        let mut sb = ScrollbarState::new(rows.len()).position(cursor);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_symbol("█")
                .track_symbol(Some("│"))
                .style(Style::default().fg(DIM))
                .thumb_style(Style::default().fg(if app.scanning {
                    mix(DIM, ACCENT, 0.3)
                } else {
                    MUTED
                })),
            Rect {
                x: inner.right().saturating_sub(1),
                y: inner.y,
                width: 1,
                height: inner.height,
            },
            &mut sb,
        );
    }
}

/// Loading placeholders that sweep while a section is still being measured.
/// Direction, glyph ramp and speed come from the section, so two tabs never
/// look like the same wait.
fn skeleton(f: &mut Frame, app: &App, area: Rect, hint: &str, cat: crate::engine::Category) {
    let hue = cat_color(cat);
    let glyph = frame(cat, app.spinner);
    let head = Line::from(vec![
        Span::styled(
            format!("  {} ", glyph),
            Style::default().fg(hue).add_modifier(Modifier::BOLD),
        ),
        Span::styled(verb(cat), Style::default().fg(TEXT)),
        Span::styled(format!(" \u{00b7} {}", hint), Style::default().fg(MUTED)),
    ]);
    f.render_widget(
        Paragraph::new(head),
        Rect {
            x: area.x,
            y: area.y + 1,
            width: area.width,
            height: 1,
        },
    );
    let sub = Line::from(vec![Span::styled(
        "     still reading, nothing to show yet",
        Style::default().fg(DIM),
    )]);
    f.render_widget(
        Paragraph::new(sub),
        Rect {
            x: area.x,
            y: area.y + 2,
            width: area.width,
            height: 1,
        },
    );

    // Static dim rules instead of a sweeping comet: the spinner above already
    // says the page is alive, and a second moving thing is one too many.
    let track = (area.width as usize).saturating_sub(6).min(30).max(8);
    let rows = (area.height as usize).saturating_sub(4).min(3);
    let lines: Vec<Line> = (0..rows)
        .map(|i| {
            let len = track.saturating_sub((i * 7) % 18);
            Line::from(vec![
                Span::styled("     ", Style::default()),
                Span::styled("\u{00b7}".repeat(len), Style::default().fg(DIM)),
            ])
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines),
        Rect {
            x: area.x,
            y: area.y + 4,
            width: area.width,
            height: rows as u16,
        },
    );
}

fn group_line(app: &App, row: &Row, width: usize, hovered: bool) -> Line<'static> {
    let collapsed = app.collapsed.contains(&(row.cat, row.manager));
    let arrow = if collapsed { "▸" } else { "▾" };
    let color = manager_color(row.manager);
    let count = row.count;
    let size = row.size;
    let cmd = row.pm_cmd.clone().unwrap_or_else(|| row.how.clone());
    let rail = Span::styled(
        if hovered { "▌" } else { " " },
        Style::default().fg(cat_color(row.cat)),
    );
    let head = format!(" {} {:<11}", arrow, row.manager.label());
    let used_head = head.clone();
    let noun = if count == 1 { "item" } else { "items" };
    let tail = format!(" {} · {} {} ", crate::engine::fmt_bytes(size), count, noun);
    let mut spans = vec![
        rail,
        Span::styled(
            head.clone(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            tail.clone(),
            Style::default().fg(if hovered { TEXT } else { MUTED }),
        ),
    ];
    let used = 1 + used_head.chars().count() + tail.chars().count();
    if width > used + 8 && !cmd.is_empty() {
        let room = width - used - 4;
        spans.push(Span::styled(
            format!("  {}", truncate(&cmd, room)),
            Style::default().fg(mix(DIM, color, 0.45)),
        ));
    }
    Line::from(spans)
}

// Paths under the home folder read better as ~/... and a deep path is judged by
// its tail, so a long one loses characters from the front, not the end.
fn short_home(s: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s.to_string(),
    }
}

fn tail_elide(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n <= w || w < 3 {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n + 2 - w).collect();
    match s.strip_prefix("~/") {
        Some(_) => format!(
            "~/…{}",
            &tail[tail.char_indices().nth(2).map(|(i, _)| i).unwrap_or(0)..]
        ),
        None => format!("…{}", tail),
    }
}

fn item_line(app: &App, idx: usize, width: usize, wide: bool, hovered: bool) -> Line<'static> {
    let i = &app.items[idx];
    let sel = app.selected.contains(&i.id);
    let rail = Span::styled(
        if hovered { "▌" } else { " " },
        Style::default().fg(cat_color(i.category)),
    );
    let mark = if sel { "●" } else { "○" };
    let mark_style = Style::default().fg(if sel {
        OK
    } else if hovered {
        MUTED
    } else {
        DIM
    });
    // A reading has no size to reclaim; a zero would read as a broken number.
    let size = if i.kind == crate::engine::DeleteKind::Info {
        format!("{:>9} ", "—")
    } else {
        format!("{:>9} ", crate::engine::fmt_bytes(i.size))
    };
    let kind = format!("{:<9} ", i.kind.label());
    let fixed = 4
        + 10
        + 10
        + if i.category == crate::engine::Category::Apps {
            2
        } else {
            0
        };
    let name_width = if wide {
        (width.saturating_sub(fixed + 28)).clamp(16, 44)
    } else {
        width.saturating_sub(fixed + 2)
    };
    let name = tail_elide(&short_home(&i.name), name_width);
    let mut name_style = Style::default().fg(if hovered {
        TEXT
    } else {
        mix(TEXT, MUTED, 0.35)
    });
    if sel {
        name_style = name_style.fg(TEXT).add_modifier(Modifier::BOLD);
    }
    if hovered {
        name_style = name_style.add_modifier(Modifier::BOLD);
    }
    let size_style = Style::default().fg(if sel {
        INFO
    } else if hovered {
        TEXT
    } else {
        MUTED
    });

    // Apps get a letter badge in the section colour, so a wall of .app names is
    // scannable by initial instead of only by reading.
    let badge = if i.category == crate::engine::Category::Apps {
        let c = i.name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?');
        Some(c.to_uppercase().to_string())
    } else {
        None
    };
    let mut spans = vec![
        rail,
        Span::styled(format!(" {} ", mark), mark_style),
        Span::styled(size, size_style),
        Span::styled(kind, Style::default().fg(risk_color(i.risk))),
    ];
    if let Some(b) = badge {
        spans.push(Span::styled(
            format!("{} ", b),
            Style::default()
                .fg(BASE_BG)
                .bg(cat_color(i.category))
                .add_modifier(Modifier::BOLD),
        ));
    }
    spans.push(Span::styled(name.clone(), name_style));
    let badge_w = if i.category == crate::engine::Category::Apps {
        2
    } else {
        0
    };
    let used = 1 + 3 + 10 + 10 + badge_w + name.chars().count();
    if wide && width > used + 4 {
        let room = width - used - 4;
        if !i.note.is_empty() {
            // One character over is not worth an ellipsis; only shorten when it
            // actually buys a few characters back.
            let note = i.note.strip_prefix("last ").unwrap_or(i.note.as_str());
            // Notes read left to right; a tail cut keeps the meaning. Only
            // paths are worth eliding from the front.
            let text = truncate(note, room);
            spans.push(Span::styled(
                format!("  {}", text),
                Style::default().fg(mix(DIM, MUTED, 0.5)),
            ));
        }
    }
    Line::from(spans)
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(FRAME));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let alpha = app.status_alpha();
    let mut status: Vec<Span> = vec![Span::raw(" ")];
    if app.scanning {
        status.push(Span::styled(
            format!("{} ", frame(crate::CATEGORIES[app.cat], app.spinner)),
            Style::default().fg(INFO),
        ));
        status.push(Span::styled("\u{00b7} ", Style::default().fg(DIM)));
    }
    status.push(Span::styled(
        app.status.clone(),
        Style::default().fg(mix(DIM, if app.scanning { INFO } else { MUTED }, alpha)),
    ));

    let hovered = app.rows().get(app.cursor).and_then(|r| match r.item {
        Some(idx) => app.items.get(idx).map(|i| {
            i.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| i.id.clone())
        }),
        None => Some(format!("{} group · {}", r.manager.label(), r.how)),
    });

    let sel_total: u64 = app
        .items
        .iter()
        .filter(|i| app.selected.contains(&i.id))
        .map(|i| i.size)
        .sum();
    let keys = if app.width >= 110 {
        "m menu · tab section · space pick · i info · d delete · s smart · R stop runtimes · ? keys · q quit"
    } else {
        "m menu · space · i info · d delete · ? keys · q quit"
    };

    let lines = vec![
        Line::from(status),
        Line::from(Span::styled(
            format!(
                " {}",
                truncate(
                    hovered.as_deref().unwrap_or(""),
                    inner.width.saturating_sub(2) as usize
                )
            ),
            Style::default().fg(DIM),
        )),
        Line::from(vec![
            Span::styled(
                format!(
                    " picked {} · {} ",
                    app.selected.len(),
                    crate::engine::fmt_bytes(sel_total)
                ),
                Style::default().fg(ACCENT),
            ),
            Span::styled("│ ", Style::default().fg(DIM)),
            Span::styled(keys, Style::default().fg(DIM)),
        ]),
    ];
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BASE_BG)),
        inner,
    );
}

fn menu_icon(cmd: MenuCmd) -> &'static str {
    match cmd {
        MenuCmd::Rescan => "⟳",
        MenuCmd::Smart => "✦",
        MenuCmd::SmartMem => "◈",
        MenuCmd::Apps => "▦",
        MenuCmd::Speed => "⚡",
        MenuCmd::Gpu => "◭",
        MenuCmd::Large => "▤",
        MenuCmd::Dups => "⧉",
        MenuCmd::Versions => "≡",
        MenuCmd::Runtimes => "⏻",
        MenuCmd::Info => "ℹ",
        MenuCmd::PickAll => "●",
        MenuCmd::Clear => "○",
        MenuCmd::Safe => "⚑",
        MenuCmd::Sort => "⇅",
        MenuCmd::Expand => "▾",
        MenuCmd::Collapse => "▸",
        MenuCmd::Help => "?",
        MenuCmd::Quit => "⏻",
    }
}

fn menu_hint(cmd: MenuCmd) -> &'static str {
    match cmd {
        MenuCmd::Rescan => "measure every section again",
        MenuCmd::Smart => "safe caches only, nothing personal",
        MenuCmd::SmartMem => "stop idle model runners, free ram",
        MenuCmd::Apps => "apps, cli binaries, brew and cargo",
        MenuCmd::Speed => "login agents and live cpu hogs",
        MenuCmd::Gpu => "gpu load, unified vram, purge",
        MenuCmd::Large => "files over 500 MB anywhere",
        MenuCmd::Dups => "same bytes, two places",
        MenuCmd::Versions => "old versions, shadowed binaries",
        MenuCmd::Runtimes => "stop every running model engine",
        MenuCmd::Info => "what this row is, and what runs",
        MenuCmd::PickAll => "tick every row shown",
        MenuCmd::Clear => "drop the selection",
        MenuCmd::Safe => "hide medium and high risk",
        MenuCmd::Sort => "size first, then name",
        MenuCmd::Expand => "open every group",
        MenuCmd::Collapse => "close every group",
        MenuCmd::Help => "full key map",
        MenuCmd::Quit => "leave, nothing deleted",
    }
}

fn draw_menu(f: &mut Frame, app: &App, sel: usize) {
    let items = crate::menu_items();
    let w = 88.min(f.area().width.saturating_sub(4));
    let h = (items.len() as u16 + 7).min(f.area().height);
    let area = centered(f.area(), w, h);
    f.render_widget(Clear, area);
    let inner = w.saturating_sub(2) as usize;
    let label_w = 38;
    let hint_w = inner.saturating_sub(4 + label_w + 3);
    let mut lines: Vec<Line> = vec![Line::from(Span::styled("", Style::default().bg(PANEL)))];
    for (i, (cmd, label, key)) in items.iter().enumerate() {
        let active = i == sel;
        let bg = if active { ACCENT } else { PANEL };
        let dim_bg = Style::default().bg(bg);
        let body = if active {
            Style::default()
                .fg(BASE_BG)
                .bg(bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(TEXT).bg(bg)
        };
        lines.push(Line::from(vec![
            Span::styled(
                if active { " ▌" } else { "  " },
                Style::default().fg(ACCENT).bg(bg),
            ),
            Span::styled(
                menu_icon(*cmd),
                if active {
                    Style::default()
                        .fg(BASE_BG)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(ACCENT).bg(bg)
                },
            ),
            Span::styled(" ", dim_bg),
            Span::styled(format!("{:<label_w$}", label), body),
            Span::styled(
                format!("{:<hint_w$}", menu_hint(*cmd)),
                if active {
                    Style::default().fg(BASE_BG).bg(bg)
                } else {
                    Style::default().fg(DIM).bg(bg)
                },
            ),
            Span::styled(
                format!("{} ", key),
                if active { body } else { dim_bg.fg(DIM) },
            ),
        ]));
    }
    lines.push(Line::from(Span::styled("", Style::default().bg(PANEL))));
    lines.push(Line::from(Span::styled(
        "  j k move · enter run · esc close",
        Style::default().fg(DIM).bg(PANEL),
    )));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(Span::styled(
            " menu ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(
            Line::from(Span::styled(" 12 actions ", Style::default().fg(DIM))).right_aligned(),
        );
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(PANEL))
            .block(block),
        area,
    );
    let _ = app;
}

fn draw_confirm(f: &mut Frame, app: &App, ids: &[String]) {
    // Group by manager so the user sees exactly which tool runs which cleanup.
    let mut groups: Vec<(Manager, Vec<&Item>)> = Vec::new();
    for id in ids {
        if let Some(i) = app.items.iter().find(|i| &i.id == id) {
            match groups.iter_mut().find(|(m, _)| *m == i.manager) {
                Some((_, v)) => v.push(i),
                None => groups.push((i.manager, vec![i])),
            }
        }
    }
    groups.sort_by(|a, b| {
        let sa: u64 = a.1.iter().map(|i| i.size).sum();
        let sb: u64 = b.1.iter().map(|i| i.size).sum();
        sb.cmp(&sa)
    });

    let total: u64 = groups
        .iter()
        .flat_map(|(_, v)| v.iter())
        .map(|i| i.size)
        .sum();
    let shown = groups.len().min(9);
    let area = centered(
        f.area(),
        84.min(f.area().width.saturating_sub(4)),
        (shown + 7) as u16,
    );
    f.render_widget(Clear, area);
    let mut lines: Vec<Line> = vec![Line::from(vec![
        Span::styled("  ", Style::default().bg(PANEL)),
        Span::styled(
            format!("{:<10}", "TOOL"),
            Style::default()
                .fg(DIM)
                .bg(PANEL)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{:>9}", "SIZE"),
            Style::default()
                .fg(DIM)
                .bg(PANEL)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {:>2}  ", "N"),
            Style::default()
                .fg(DIM)
                .bg(PANEL)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "COMMAND THAT RUNS",
            Style::default()
                .fg(DIM)
                .bg(PANEL)
                .add_modifier(Modifier::BOLD),
        ),
    ])];
    for (mgr, items) in groups.iter().take(shown) {
        let size: u64 = items.iter().map(|i| i.size).sum();
        let cmd = items
            .iter()
            .find_map(|i| i.cmd.clone())
            .or_else(|| {
                items.iter().find_map(|i| {
                    i.note
                        .strip_prefix("$ ")
                        .map(|s| s.split(" | ").next().unwrap_or(s).to_string())
                })
            })
            .unwrap_or_else(|| match items.first().map(|i| i.kind) {
                Some(crate::engine::DeleteKind::Trash) => "move to Trash".to_string(),
                Some(crate::engine::DeleteKind::Pm) => "manager clean".to_string(),
                _ => "rm".to_string(),
            });
        lines.push(Line::from(vec![
            Span::styled("  ", Style::default().bg(PANEL)),
            Span::styled(
                format!("{:<10}", mgr.label()),
                Style::default()
                    .fg(manager_color(*mgr))
                    .bg(PANEL)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:>9}", crate::engine::fmt_bytes(size)),
                Style::default().fg(WARN).bg(PANEL),
            ),
            Span::styled(
                format!("  {:>2}  ", items.len()),
                Style::default().fg(MUTED).bg(PANEL),
            ),
            Span::styled(truncate(&cmd, 40), Style::default().fg(TEXT).bg(PANEL)),
        ]));
    }
    if groups.len() > shown {
        lines.push(Line::from(Span::styled(
            format!(" +{} more managers", groups.len() - shown),
            Style::default().fg(MUTED),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            format!(" free {}   ", crate::engine::fmt_bytes(total)),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "[y] delete",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled("    ", Style::default()),
        Span::styled("[n] cancel", Style::default().fg(DANGER)),
    ]));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(DANGER))
        .title(Span::styled(
            format!(" delete {} items across {} tools ", ids.len(), groups.len()),
            Style::default().fg(DANGER).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(PANEL))
            .block(block),
        area,
    );
}

fn draw_help(f: &mut Frame) {
    let groups: [(&str, &[(&str, &str)]); 5] = [
        (
            "move",
            &[
                ("m", "command menu"),
                ("tab / shift-tab", "next / previous section"),
                ("j k / arrows", "up / down one row"),
                ("g / G", "jump to top / bottom"),
                ("enter", "fold or unfold a group"),
                ("E / +", "unfold every group"),
                ("W / -", "fold every group"),
            ],
        ),
        (
            "pick",
            &[
                ("space", "pick row, or the whole group on a header"),
                ("s", "smart pick: every low risk item"),
                ("A / C", "pick all shown / clear the picks"),
                ("a", "hide medium and high risk rows"),
                ("o", "sort by size or by name"),
                ("i", "info on the row under the cursor"),
            ],
        ),
        (
            "scan",
            &[
                ("r", "rescan every section"),
                ("u / f / v", "apps, speed up, gpu"),
                ("L", "large files over 500 MB"),
                ("D", "duplicate files by hash"),
                ("e", "old versions and shadowed binaries"),
                ("R", "pick every running llm runtime"),
            ],
        ),
        (
            "delete",
            &[
                ("d", "delete picked, grouped by installer"),
                ("y / n", "confirm or cancel the dialog"),
            ],
        ),
        (
            "leave",
            &[
                ("? / esc", "close this card"),
                ("q", "quit, nothing deleted"),
                ("ctrl-c", "quit now, mid scan"),
            ],
        ),
    ];
    let rows: usize = groups.iter().map(|(_, g)| g.len()).sum();
    let h = (rows + groups.len() + 6) as u16;
    let area = centered(
        f.area(),
        76.min(f.area().width.saturating_sub(4)),
        h.min(f.area().height),
    );
    f.render_widget(Clear, area);
    let mut lines: Vec<Line> = Vec::new();
    for (gi, (title, keys)) in groups.iter().enumerate() {
        if gi > 0 {
            lines.push(Line::from(Span::styled("", Style::default().bg(PANEL))));
        }
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {}", title.to_uppercase()),
                Style::default()
                    .fg(DIM)
                    .bg(PANEL)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {}", "─".repeat(68)),
                Style::default().fg(FRAME).bg(PANEL),
            ),
        ]));
        for (k, v) in keys.iter() {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {:<16}", k),
                    Style::default().fg(ACCENT).bg(PANEL),
                ),
                Span::styled(*v, Style::default().fg(TEXT).bg(PANEL)),
            ]));
        }
    }
    lines.push(Line::from(Span::styled("", Style::default().bg(PANEL))));
    lines.push(Line::from(""));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(Span::styled(
            " keys ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(
            Line::from(Span::styled(
                " risk: green safe · yellow check it · red your data ",
                Style::default().fg(MUTED),
            ))
            .right_aligned(),
        );
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(PANEL))
            .block(block),
        area,
    );
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect {
        x,
        y,
        width: w.min(area.width),
        height: h.min(area.height),
    }
}

pub fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else if n == 0 {
        String::new()
    } else {
        let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
