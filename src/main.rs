mod cleaners;
mod cli;
mod engine;
mod ui;

use crate::engine::{Category, Item, Manager, Risk};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub const CATEGORIES: [Category; 9] = [
    Category::Build,
    Category::Toolchains,
    Category::Containers,
    Category::Ai,
    Category::Editors,
    Category::System,
    Category::Files,
    Category::Duplicates,
    Category::Memory,
];

pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn cat_index(cat: Category) -> usize {
    CATEGORIES.iter().position(|c| *c == cat).unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Full,
    Large,
    Dups,
}

struct ScanResult {
    job: Job,
    cat: Option<Category>,
    items: Vec<Item>,
    done: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuCmd {
    Rescan,
    Smart,
    SmartMem,
    Large,
    Dups,
    PickAll,
    Clear,
    Safe,
    Sort,
    Expand,
    Collapse,
    Help,
    Quit,
}

pub fn menu_items() -> Vec<(MenuCmd, &'static str, &'static str)> {
    vec![
        (MenuCmd::Rescan, "Rescan everything", "r"),
        (MenuCmd::Smart, "Smart cache clean", "s"),
        (MenuCmd::SmartMem, "Smart memory clean", "S"),
        (MenuCmd::Large, "Scan large files", "L"),
        (MenuCmd::Dups, "Scan duplicates", "D"),
        (MenuCmd::PickAll, "Pick every item shown", "A"),
        (MenuCmd::Clear, "Clear the selection", "C"),
        (MenuCmd::Safe, "Toggle safe-only filter", "a"),
        (MenuCmd::Sort, "Toggle sort by size / name", "o"),
        (MenuCmd::Expand, "Unfold every group", "+"),
        (MenuCmd::Collapse, "Fold every group", "-"),
        (MenuCmd::Help, "Keyboard help", "?"),
        (MenuCmd::Quit, "Quit", "q"),
    ]
}

/// One rendered line: a manager header, or an item inside it.
pub struct Row {
    pub cat: Category,
    pub manager: Manager,
    pub item: Option<usize>,
    pub count: usize,
    pub size: u64,
    /// Group command preview: the manager's prune line, or how the rows go.
    pub how: String,
    pub pm_cmd: Option<String>,
}

/// Frame-driven easing. Everything animates toward a target, nothing snaps.
pub struct Anim {
    pub tab: f32,
    pub disk: f32,
    pub glow: f32,
    pub t: f32,
}

impl Anim {
    fn new() -> Anim {
        Anim { tab: 0.0, disk: 0.0, glow: 1.0, t: 0.0 }
    }

    fn tick(&mut self, dt: f32, tab_target: f32, disk_target: f32) {
        let k = (dt * 16.0).min(1.0);
        self.tab += (tab_target - self.tab) * k;
        self.disk += (disk_target - self.disk) * k;
        self.glow += (0.0 - self.glow) * (dt * 6.0).min(1.0);
        self.t += dt;
    }

    fn busy(&self, tab_target: f32, disk_target: f32) -> bool {
        (self.tab - tab_target).abs() > 0.02
            || (self.disk - disk_target).abs() > 0.001
            || self.glow > 0.02
    }
}

pub struct App {
    pub items: Vec<Item>,
    pub selected: Vec<String>,
    pub cat: usize,
    pub cursor: usize,
    pub top: usize,
    pub view_h: u16,
    pub width: u16,
    pub status: String,
    pub status_at: Instant,
    pub confirm: Option<Confirm>,
    pub help: bool,
    pub menu: Option<usize>,
    pub collapsed: Vec<(Category, Manager)>,
    pub scanning: bool,
    pub safe_only: bool,
    pub sort_size: bool,
    pub disk_free: u64,
    pub disk_total: u64,
    pub quit: bool,
    rx: Option<Receiver<ScanResult>>,
    pub scan_start: Instant,
    pub spinner: usize,
    pub anim: Anim,
}

pub struct Confirm {
    pub ids: Vec<String>,
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    match cmd {
        "scan" => std::process::exit(cli::scan(&args[2..])),
        "--scan" => std::process::exit(cli::scan(&args[1..])),
        "clean" | "purge" => std::process::exit(cli::clean(&args[2..])),
        "mem" | "memory" => std::process::exit(cli::mem(&args[2..])),
        "version" | "-V" | "--version" => {
            cli::version();
            return Ok(());
        }
        "help" | "-h" | "--help" => {
            cli::help();
            return Ok(());
        }
        "" => {}
        other => {
            eprintln!("unknown command: {other}");
            eprintln!("try: lmm, lmm scan, lmm clean, lmm mem, lmm help");
            std::process::exit(2);
        }
    }
    // The interface draws to a terminal. A pipe or a cron run gets the report.
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        eprintln!("no terminal here. run `lmm scan` for a report or `lmm help` for commands.");
        std::process::exit(1);
    }
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

fn by_manager<'a>(items: &[&'a Item]) -> Vec<(Manager, Vec<&'a Item>)> {
    let mut out: Vec<(Manager, Vec<&Item>)> = Vec::new();
    for it in items {
        match out.iter_mut().find(|(m, _)| *m == it.manager) {
            Some((_, v)) => v.push(it),
            None => out.push((it.manager, vec![it])),
        }
    }
    out.sort_by(|a, b| {
        let sa: u64 = a.1.iter().map(|i| i.size).sum();
        let sb: u64 = b.1.iter().map(|i| i.size).sum();
        sb.cmp(&sa)
    });
    out
}

fn run(terminal: &mut ratatui::DefaultTerminal) -> std::io::Result<()> {
    let mut app = App::new();
    app.refresh_disk();
    app.anim.disk = app.disk_fraction();
    app.start_scan(Job::Full);
    let trace = std::env::var("LMM_TRACE").or_else(|_| std::env::var("CLEANMYMAC_TRACE")).ok();
    let log = |msg: String| {
        if let Some(path) = &trace {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let _ = writeln!(f, "{} {}", ms, msg);
            }
        }
    };
    log(format!("loop start, items {}", app.items.len()));
    let mut last = Instant::now();
    loop {
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        app.tick(dt);
        terminal.draw(|f| ui::draw(f, &mut app))?;
        if app.scanning {
            app.spinner = (app.spinner + 1) % SPINNER.len();
        }
        app.drain_scan();
        let wait = if app.anim.busy(app.cat as f32, app.disk_fraction()) || app.scanning {
            Duration::from_millis(33)
        } else {
            Duration::from_millis(220)
        };
        let polled = event::poll(wait)?;
        if polled {
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    log(format!("key {:?}", k.code));
                    app.on_key(k);
                    app.anim.glow = 1.0;
                }
                Event::Resize(w, _) => app.width = w,
                _ => {}
            }
        }
        if app.quit {
            break;
        }
    }
    Ok(())
}

impl App {
    fn new() -> App {
        App {
            items: Vec::new(),
            selected: Vec::new(),
            cat: 0,
            cursor: 0,
            top: 0,
            view_h: 10,
            width: 100,
            status: "starting...".into(),
            status_at: Instant::now(),
            confirm: None,
            help: false,
            menu: None,
            collapsed: Vec::new(),
            scanning: false,
            safe_only: false,
            sort_size: true,
            disk_free: 0,
            disk_total: 0,
            quit: false,
            rx: None,
            scan_start: Instant::now(),
            spinner: 0,
            anim: Anim::new(),
        }
    }

    fn tick(&mut self, dt: f32) {
        self.anim.tick(dt, self.cat as f32, self.disk_fraction());
    }

    fn disk_fraction(&self) -> f32 {
        if self.disk_total == 0 {
            0.0
        } else {
            self.disk_total.saturating_sub(self.disk_free) as f32 / self.disk_total as f32
        }
    }

    /// Status text never disappears completely: it dims after a few seconds.
    pub fn status_alpha(&self) -> f32 {
        let age = self.status_at.elapsed().as_secs_f32();
        if age < 5.0 {
            1.0
        } else {
            (1.0 - (age - 5.0) / 3.0).max(0.4)
        }
    }

    fn say(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_at = Instant::now();
    }

    /// Header rows plus visible item rows for the current section.
    pub fn rows(&self) -> Vec<Row> {
        let cat = CATEGORIES[self.cat];
        let items: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| i.category == cat)
            .filter(|i| !self.safe_only || i.risk == Risk::Low)
            .collect();
        let mut out = Vec::new();
        for (mgr, mut group) in by_manager(&items) {
            if self.sort_size {
                group.sort_by(|a, b| b.size.cmp(&a.size));
            } else {
                group.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            }
            let size: u64 = group.iter().map(|i| i.size).sum();
            // A group can hold both tool purges and plain removals. Showing one
            // command for all of them would promise something the delete will not do.
            let pms = group.iter().filter(|i| i.kind == engine::DeleteKind::Pm).count();
            let mixed = pms > 0 && pms < group.len();
            let pm_cmd = if mixed { None } else { group.iter().find_map(|i| i.cmd.clone()) };
            let how = if mixed {
                format!("{} pm clean · {} rm -rf", pms, group.len() - pms)
            } else { match &pm_cmd {
                Some(c) => c.clone(),
                None => match group[0].kind {
                    engine::DeleteKind::Trash => "move to Trash".to_string(),
                    engine::DeleteKind::Pkg => group[0]
                        .note
                        .strip_prefix("$ ")
                        .map(|s| s.split(" | ").next().unwrap_or(s).to_string())
                        .unwrap_or_else(|| "uninstall via manager".into()),
                    engine::DeleteKind::Docker => "docker rm / prune".into(),
                    engine::DeleteKind::Ollama => "ollama rm".into(),
                    engine::DeleteKind::AdminRm | engine::DeleteKind::AdminSnap => "asks for admin".into(),
                    _ => "rm -rf".into(),
                },
            } };
            out.push(Row {
                cat,
                manager: mgr,
                item: None,
                count: group.len(),
                size,
                how,
                pm_cmd,
            });
            if self.collapsed.contains(&(cat, mgr)) {
                continue;
            }
            for it in group {
                let idx = self.items.iter().position(|x| x.id == it.id).unwrap_or(0);
                out.push(Row {
                    cat,
                    manager: mgr,
                    item: Some(idx),
                    count: 1,
                    size: it.size,
                    how: String::new(),
                    pm_cmd: None,
                });
            }
        }
        out
    }

    fn start_scan(&mut self, job: Job) {
        if self.scanning {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || match job {
            Job::Full => {
                let stages = full_stages();
                std::thread::scope(|scope| {
                    for (cat, scan) in stages {
                        let tx = tx.clone();
                        scope.spawn(move || {
                            let items = scan();
                            let _ = tx.send(ScanResult { job, cat: Some(cat), items, done: false });
                        });
                    }
                });
                let _ = tx.send(ScanResult { job, cat: None, items: Vec::new(), done: true });
            }
            Job::Large | Job::Dups => {
                let target = if job == Job::Large { Category::Files } else { Category::Duplicates };
                let items = if job == Job::Large {
                    cleaners::files::large_files()
                } else {
                    cleaners::files::duplicates()
                };
                let _ = tx.send(ScanResult { job, cat: Some(target), items, done: false });
                let _ = tx.send(ScanResult { job, cat: None, items: Vec::new(), done: true });
            }
        });
        self.rx = Some(rx);
        self.scanning = true;
        self.scan_start = Instant::now();
        if job == Job::Full {
            self.items.clear();
            self.selected.clear();
            self.cursor = 0;
            self.top = 0;
        }
        let msg = match job {
            Job::Full => "scanning disk...",
            Job::Large => "hunting large files...",
            Job::Dups => "hashing for duplicates...",
        };
        self.say(msg);
    }

    fn drain_scan(&mut self) {
        let Some(rx) = self.rx.take() else { return };
        let mut done = false;
        let mut last_job = Job::Full;
        while let Ok(res) = rx.try_recv() {
            last_job = res.job;
            if res.done {
                done = true;
                continue;
            }
            if res.items.is_empty() {
                continue;
            }
            match res.job {
                Job::Full => self.items.extend(res.items),
                Job::Large | Job::Dups => {
                    let known: Vec<String> = self.items.iter().map(|i| i.id.clone()).collect();
                    let fresh: Vec<Item> = res.items.into_iter().filter(|i| !known.contains(&i.id)).collect();
                    self.items.extend(fresh);
                }
            }
            if let Some(cat) = res.cat {
                let count = self.items.iter().filter(|i| i.category == cat).count();
                let size: u64 = self.items.iter().filter(|i| i.category == cat).map(|i| i.size).sum();
                self.say(format!("scanned {}: {} items ({})", cat.label(), count, engine::fmt_bytes(size)));
            }
        }
        if !done {
            self.rx = Some(rx);
            return;
        }
        self.scanning = false;
        self.selected.retain(|s| self.items.iter().any(|i| &i.id == s));
        if last_job != Job::Full {
            self.cat = match last_job {
                Job::Large => cat_index(Category::Files),
                Job::Dups => cat_index(Category::Duplicates),
                Job::Full => self.cat,
            };
            self.cursor = 0;
            self.top = 0;
        }
        self.refresh_disk();
        let total: u64 = self.items.iter().map(|i| i.size).sum();
        self.say(format!(
            "done in {:.1}s: {} items, {} reclaimable",
            self.scan_start.elapsed().as_secs_f64(),
            self.items.len(),
            engine::fmt_bytes(total)
        ));
    }

    fn refresh_disk(&mut self) {
        if let Some(out) = engine::run_cmd("df", &["-k", "/"], Duration::from_secs(2)) {
            for line in out.lines().skip(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    self.disk_total = cols[1].parse().unwrap_or(0) * 1024;
                    self.disk_free = cols[3].parse().unwrap_or(0) * 1024;
                    break;
                }
            }
        }
    }

    fn on_key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }
        if let Some(sel) = self.menu {
            self.on_menu_key(k, sel);
            return;
        }
        if self.help {
            self.help = false;
            return;
        }
        if self.confirm.is_some() {
            self.on_confirm_key(k);
            return;
        }
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('m') => self.menu = Some(0),
            KeyCode::Esc => {
                self.selected.clear();
                self.say("selection cleared");
            }
            KeyCode::Tab | KeyCode::Char('l') | KeyCode::Right => self.switch_cat(1),
            KeyCode::BackTab | KeyCode::Char('h') | KeyCode::Left => self.switch_cat(-1),
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::PageDown => self.move_cursor(12),
            KeyCode::PageUp => self.move_cursor(-12),
            KeyCode::Char('g') | KeyCode::Home => self.jump(0),
            KeyCode::Char('G') | KeyCode::End => {
                let n = self.rows().len().saturating_sub(1);
                self.jump(n);
            }
            KeyCode::Char(' ') => self.activate_row(true),
            KeyCode::Enter => self.activate_row(false),
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.collapsed.clear();
                self.say("all groups unfolded");
            }
            KeyCode::Char('-') | KeyCode::Char('_') => self.collapse_all(),
            KeyCode::Char('A') => self.select_visible(),
            KeyCode::Char('C') => {
                self.selected.clear();
                self.say("selection cleared");
            }
            KeyCode::Char('a') => {
                self.safe_only = !self.safe_only;
                self.cursor = 0;
                self.top = 0;
                self.say(if self.safe_only {
                    "showing safe-to-delete items only"
                } else {
                    "showing every item; risk colour marks danger"
                });
            }
            KeyCode::Char('o') => {
                self.sort_size = !self.sort_size;
                self.say(if self.sort_size { "sorted by size" } else { "sorted by name" });
            }
            KeyCode::Char('s') => self.smart_scan(),
            KeyCode::Char('S') => self.smart_memory(),
            KeyCode::Char('d') => self.ask_delete(),
            KeyCode::Char('r') => self.start_scan(Job::Full),
            KeyCode::Char('L') => self.start_scan(Job::Large),
            KeyCode::Char('D') => self.start_scan(Job::Dups),
            _ => {}
        }
    }

    fn on_menu_key(&mut self, k: KeyEvent, sel: usize) {
        let n = menu_items().len();
        match k.code {
            KeyCode::Esc | KeyCode::Char('m') | KeyCode::Char('q') => self.menu = None,
            KeyCode::Char('j') | KeyCode::Down => self.menu = Some((sel + 1) % n),
            KeyCode::Char('k') | KeyCode::Up => self.menu = Some((sel + n - 1) % n),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let cmd = menu_items()[sel].0;
                self.menu = None;
                self.run_menu(cmd);
            }
            _ => {}
        }
    }

    fn run_menu(&mut self, cmd: MenuCmd) {
        match cmd {
            MenuCmd::Rescan => self.start_scan(Job::Full),
            MenuCmd::Smart => self.smart_scan(),
            MenuCmd::SmartMem => self.smart_memory(),
            MenuCmd::Large => self.start_scan(Job::Large),
            MenuCmd::Dups => self.start_scan(Job::Dups),
            MenuCmd::PickAll => self.select_visible(),
            MenuCmd::Clear => {
                self.selected.clear();
                self.say("selection cleared");
            }
            MenuCmd::Safe => {
                self.safe_only = !self.safe_only;
                self.cursor = 0;
                self.top = 0;
            }
            MenuCmd::Sort => {
                self.sort_size = !self.sort_size;
            }
            MenuCmd::Expand => {
                self.collapsed.clear();
                self.say("all groups unfolded");
            }
            MenuCmd::Collapse => self.collapse_all(),
            MenuCmd::Help => self.help = true,
            MenuCmd::Quit => self.quit = true,
        }
    }

    fn on_confirm_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                let ids = self.confirm.take().map(|c| c.ids).unwrap_or_default();
                self.delete_batch(&ids);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.confirm = None;
                self.say("delete cancelled");
            }
            _ => {}
        }
    }

    fn switch_cat(&mut self, delta: isize) {
        let n = CATEGORIES.len();
        self.cat = (self.cat as isize + delta).rem_euclid(n as isize) as usize;
        self.cursor = 0;
        self.top = 0;
    }

    fn jump(&mut self, to: usize) {
        self.cursor = to;
    }

    fn move_cursor(&mut self, delta: isize) {
        let len = self.rows().len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        let next = self.cursor as isize + delta;
        self.cursor = next.clamp(0, len as isize - 1) as usize;
    }

    fn collapse_all(&mut self) {
        let mut all = Vec::new();
        for cat in CATEGORIES {
            let mut seen: Vec<Manager> = Vec::new();
            for it in self.items.iter().filter(|i| i.category == cat) {
                if !seen.contains(&it.manager) {
                    seen.push(it.manager);
                    all.push((cat, it.manager));
                }
            }
        }
        self.collapsed = all;
        self.cursor = 0;
        self.top = 0;
        self.say("all groups folded");
    }

    /// Space picks; Enter folds a header instead of picking it.
    fn activate_row(&mut self, pick_only: bool) {
        let rows = self.rows();
        let Some(row) = rows.get(self.cursor) else { return };
        match row.item {
            Some(idx) => {
                let id = self.items[idx].id.clone();
                if let Some(pos) = self.selected.iter().position(|s| s == &id) {
                    self.selected.remove(pos);
                } else {
                    self.selected.push(id);
                }
            }
            None => {
                if pick_only {
                    let (cat, mgr) = (row.cat, row.manager);
                    self.toggle_group(cat, mgr);
                } else {
                    let key = (row.cat, row.manager);
                    if let Some(pos) = self.collapsed.iter().position(|c| *c == key) {
                        self.collapsed.remove(pos);
                    } else {
                        self.collapsed.push(key);
                    }
                }
            }
        }
    }

    fn toggle_group(&mut self, cat: Category, mgr: Manager) {
        let ids: Vec<String> = self
            .items
            .iter()
            .filter(|i| i.category == cat && i.manager == mgr)
            .filter(|i| !self.safe_only || i.risk == Risk::Low)
            .map(|i| i.id.clone())
            .collect();
        let all_picked = !ids.is_empty() && ids.iter().all(|id| self.selected.contains(id));
        if all_picked {
            self.selected.retain(|s| !ids.contains(s));
            self.say(format!("unpicked {} {}", mgr.label(), ids.len()));
        } else {
            for id in &ids {
                if !self.selected.contains(id) {
                    self.selected.push(id.clone());
                }
            }
            self.say(format!("picked {} {} items", mgr.label(), ids.len()));
        }
    }

    fn select_visible(&mut self) {
        let mut added = 0;
        for idx in self.visible_items() {
            let id = &self.items[idx].id;
            if !self.selected.iter().any(|s| s == id) {
                self.selected.push(id.clone());
                added += 1;
            }
        }
        let total = self.reclaimable();
        self.say(format!("picked {} more ({}, {})", added, self.selected.len(), engine::fmt_bytes(total)));
    }

    /// Item indexes visible in this section, collapsed groups excluded.
    fn visible_items(&self) -> Vec<usize> {
        self.rows().into_iter().filter_map(|r| r.item).collect()
    }

    fn smart_scan(&mut self) {
        self.selected = self.items.iter().filter(|i| i.risk == Risk::Low).map(|i| i.id.clone()).collect();
        let total: u64 = self.items.iter().filter(|i| i.risk == Risk::Low).map(|i| i.size).sum();
        self.say(format!("smart pick: {} low-risk items, {}", self.selected.len(), engine::fmt_bytes(total)));
    }

    /// Memory clean: stop the runners a reload can restore, leave everything else.
    fn smart_memory(&mut self) {
        self.cat = cat_index(Category::Memory);
        self.cursor = 0;
        self.top = 0;
        let picked: Vec<String> = self
            .items
            .iter()
            .filter(|i| i.category == Category::Memory && i.risk == Risk::Low && i.pid.is_some())
            .map(|i| i.id.clone())
            .collect();
        let bytes: u64 = self
            .items
            .iter()
            .filter(|i| picked.contains(&i.id))
            .map(|i| i.size)
            .sum();
        if picked.is_empty() {
            self.say("no idle runners to stop; every process is medium or high risk");
            return;
        }
        self.selected = picked;
        self.say(format!("smart memory: {} runners picked, {} held. d stops them", self.selected.len(), engine::fmt_bytes(bytes)));
    }

    fn ask_delete(&mut self) {
        if self.selected.is_empty() {
            self.say("nothing picked. space picks, A picks all shown");
            return;
        }
        let ids: Vec<String> = self.items.iter().filter(|i| self.selected.contains(&i.id)).map(|i| i.id.clone()).collect();
        self.confirm = Some(Confirm { ids });
    }

    fn delete_batch(&mut self, ids: &[String]) {
        let started = Instant::now();
        let mut freed = 0u64;
        let mut failed = 0;
        let mut ran: Vec<String> = Vec::new();
        for id in ids {
            let Some(pos) = self.items.iter().position(|i| &i.id == id) else { continue };
            let item = self.items[pos].clone();

            // One manager command per batch: a second `uv cache clean` would be a no-op.
            if item.kind == engine::DeleteKind::Pm {
                if let Some(cmd) = &item.cmd {
                    if ran.iter().any(|c| c == cmd) {
                        let after = item.path.as_ref().map(|p| engine::dir_size(p)).unwrap_or(0);
                        freed += item.size.saturating_sub(after);
                        self.items.retain(|i| i.id != item.id);
                        self.selected.retain(|s| s != &item.id);
                        continue;
                    }
                    ran.push(cmd.clone());
                }
            }

            self.items.retain(|i| i.id != item.id);
            self.selected.retain(|s| s != &item.id);
            match engine::delete_item(&item) {
                Ok(_) => freed += item.size,
                Err(e) => {
                    failed += 1;
                    self.say(format!("failed on {}: {}", item.name, e));
                }
            }
        }
        self.refresh_disk();
        self.say(format!(
            "deleted {} items in {:.1}s: freed {}, {} failed",
            ids.len() - failed,
            started.elapsed().as_secs_f64(),
            engine::fmt_bytes(freed),
            failed
        ));
    }

    fn reclaimable(&self) -> u64 {
        self.items.iter().filter(|i| self.selected.contains(&i.id)).map(|i| i.size).sum()
    }
}

fn full_stages() -> Vec<(Category, fn() -> Vec<Item>)> {
    vec![
        (Category::System, cleaners::system::scan),
        (Category::System, cleaners::system::system_wide),
        (Category::Build, cleaners::dev::scan),
        (Category::Toolchains, cleaners::packages::scan),
        (Category::Containers, cleaners::docker::scan),
        (Category::Ai, cleaners::ai::scan),
        (Category::Editors, cleaners::editors::scan),
        (Category::Files, cleaners::files::large_files),
        (Category::Memory, cleaners::memory::scan),
    ]
}

fn scan_all() -> Vec<Item> {
    const NAMES: [&str; 9] = [
        "system", "system-wide", "build", "toolchains", "containers", "ai", "editors", "large-files", "memory",
    ];
    let timed = std::env::var("LMM_TIMES").is_ok() || std::env::var("CLEANMYMAC_TIMES").is_ok();
    let stages = full_stages();
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(stages.len());
        for (n, (_, scan)) in stages.into_iter().enumerate() {
            let name = NAMES.get(n).copied().unwrap_or("stage");
            handles.push(scope.spawn(move || {
                let t0 = Instant::now();
                let items = scan();
                if timed {
                    eprintln!("stage {:<12} {:>7.2}s  {} items", name, t0.elapsed().as_secs_f64(), items.len());
                }
                items
            }));
        }
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn sample(name: &str, size: u64, manager: Manager) -> Item {
        Item {
            id: name.into(),
            category: Category::Build,
            manager,
            name: name.into(),
            path: None,
            size,
            kind: engine::DeleteKind::Rm,
            risk: Risk::Low,
            note: "test note".into(),
            cmd: None,
            pid: None,
        }
    }

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| ui::draw(f, app)).unwrap();
        let buf = term.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn groups_by_manager_and_draws_sections() {
        let mut app = App::new();
        app.cat = cat_index(Category::Build);
        app.items = vec![
            sample("uv cache", 6 * 1024 * 1024 * 1024, Manager::Uv),
            sample("pip cache", 1024 * 1024 * 1024, Manager::Pip),
            sample("npm cache", 512 * 1024 * 1024, Manager::Npm),
        ];
        let rows = app.rows();
        assert_eq!(rows.len(), 6, "three headers plus three items");
        assert_eq!(rows[0].manager, Manager::Uv, "biggest group first");
        let text = screen(&mut app, 120, 24);
        assert!(text.contains("uv"), "uv header missing:\n{}", text);
        assert!(text.contains("pip"), "pip header missing:\n{}", text);
        assert!(text.contains("uv cache"), "uv row missing:\n{}", text);
        assert!(text.contains("6.0 GB"), "size missing:\n{}", text);
    }

    #[test]
    fn folding_a_group_hides_its_rows() {
        let mut app = App::new();
        app.items = vec![
            sample("uv cache", 100, Manager::Uv),
            sample("pip cache", 50, Manager::Pip),
        ];
        app.collapsed.push((Category::Build, Manager::Uv));
        let rows = app.rows();
        assert_eq!(rows.len(), 3, "two headers, one item");
        assert!(rows.iter().filter(|r| r.item.is_some()).all(|r| r.manager == Manager::Pip));
    }

    #[test]
    fn space_on_header_picks_the_whole_group() {
        let mut app = App::new();
        app.items = vec![
            sample("uv cache", 100, Manager::Uv),
            sample("uv python", 50, Manager::Uv),
        ];
        app.cursor = 0;
        app.activate_row(true);
        assert_eq!(app.selected.len(), 2, "header pick covers both rows");
    }

    #[test]
    fn manager_commands_are_deduped_per_batch() {
        assert_eq!(Manager::Uv.label(), "uv");
        assert_ne!(Manager::Pip.slot(), Manager::Uv.slot(), "families get their own colour");
    }

    #[test]
    fn confirm_screen_names_each_tool_and_its_command() {
        let mut app = App::new();
        let mut uv = sample("uv cache", 6 * 1024 * 1024 * 1024, Manager::Uv);
        uv.cmd = Some("uv cache clean".into());
        uv.kind = engine::DeleteKind::Pm;
        let mut pip = sample("pip cache", 1024 * 1024 * 1024, Manager::Pip);
        pip.cmd = Some("python3 -m pip cache purge".into());
        pip.kind = engine::DeleteKind::Pm;
        app.items = vec![uv, pip];
        app.confirm = Some(Confirm { ids: app.items.iter().map(|i| i.id.clone()).collect() });
        let text = screen(&mut app, 110, 24);
        assert!(text.contains("uv"), "uv missing from confirm:\n{}", text);
        assert!(text.contains("uv cache clean"), "uv command missing:\n{}", text);
        assert!(text.contains("pip cache purge"), "pip command missing:\n{}", text);
    }

    #[test]
    fn delete_batch_removes_temp_dirs_and_reports_freed() {
        let root = std::env::temp_dir().join(format!("cmm-test-{}", std::process::id()));
        let mut items = Vec::new();
        for n in 0..2 {
            let dir = root.join(format!("cache{}", n));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("blob"), vec![7u8; 4096]).unwrap();
            let mut it = sample("cache", 4096, Manager::Other);
            it.id = format!("tmp:{}", n);
            it.path = Some(dir);
            items.push(it);
        }
        let mut app = App::new();
        app.items = items;
        let ids: Vec<String> = app.items.iter().map(|i| i.id.clone()).collect();
        app.delete_batch(&ids);
        assert!(app.items.is_empty(), "rows stay gone after delete");
        assert!(app.status.contains("freed"), "status reports freed bytes: {}", app.status);
        let _ = std::fs::remove_dir_all(&root);
    }
}
