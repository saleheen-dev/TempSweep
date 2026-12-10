#![cfg_attr(windows, windows_subsystem = "windows")]

mod cleaner;
mod config;
mod safety;
mod scanner;
mod schedule;
mod targets;

use cleaner::{clean_target, disk_usage, fmt_bytes, CleanResult};
use config::Settings;
use eframe::egui;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use targets::{build_targets, Target};

/// A request to clean one target (Some(id)) or everything enabled (None).
#[derive(Clone)]
struct Intent {
    id: Option<String>,
    gb: f64,
}

enum Msg {
    ScanDone(Vec<(String, u64)>, u128),
    CleanDone(Vec<CleanResult>, u128, Option<String>),
}

struct App {
    settings: Settings,
    targets: Vec<Target>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    scanning: bool,
    cleaning: bool,
    cleaning_id: Option<String>,
    last_clean: Option<Instant>,
    status: String,
    results: Vec<CleanResult>,
    confirm: Option<Intent>,
    new_root: String,
    total_freed: u64,
    task_registered: bool,
    started: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = config::load();
        let mut targets = build_targets(&settings.project_roots);
        for t in targets.iter_mut() {
            if let Some(v) = settings.enabled.get(&t.id) {
                t.enabled = *v;
            }
        }
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (tx, rx) = channel();
        let task_registered = schedule::is_registered();
        Self {
            settings,
            targets,
            tx,
            rx,
            scanning: false,
            cleaning: false,
            cleaning_id: None,
            last_clean: None,
            status: "Ready — hit Scan first, then Clean Now.".to_string(),
            results: Vec::new(),
            confirm: None,
            new_root: String::new(),
            total_freed: 0,
            task_registered,
            started: false,
        }
    }

    fn enabled_targets(&self) -> Vec<Target> {
        self.targets
            .iter()
            .filter(|t| t.enabled)
            .cloned()
            .collect::<Vec<Target>>()
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.scanning || self.cleaning {
            return;
        }
        self.scanning = true;
        self.status = "Scanning…".to_string();
        let snapshot: Vec<Target> = self.targets.clone();
        let roots = self.settings.project_roots.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let sizes = scanner::measure_all(&snapshot, &roots);
            let _ = tx.send(Msg::ScanDone(sizes, started.elapsed().as_millis()));
            ctx.request_repaint();
        });
    }

    /// Clean exactly the given targets (one row, or everything enabled).
    fn run_clean(&mut self, picked: Vec<Target>, ctx: &egui::Context) {
        if self.cleaning || self.scanning {
            return;
        }
        if picked.is_empty() {
            self.status = "No target selected.".to_string();
            return;
        }
        self.cleaning = true;
        self.cleaning_id = if picked.len() == 1 {
            Some(picked[0].id.clone())
        } else {
            None
        };
        self.status = if picked.len() == 1 {
            format!("Cleaning {}…", picked[0].label)
        } else {
            format!("Cleaning {} targets…", picked.len())
        };

        let roots = self.settings.project_roots.clone();
        let dry = self.settings.dry_run;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let single = self.cleaning_id.clone();

        std::thread::spawn(move || {
            let started = Instant::now();
            let out: Vec<CleanResult> =
                picked.iter().map(|t| clean_target(t, &roots, dry)).collect();
            let _ = tx.send(Msg::CleanDone(
                out,
                started.elapsed().as_millis(),
                single,
            ));
            ctx.request_repaint();
        });
    }

    fn start_clean_all(&mut self, ctx: &egui::Context) {
        let picked = self.enabled_targets();
        self.run_clean(picked, ctx);
    }

    fn start_clean_one(&mut self, id: &str, ctx: &egui::Context) {
        if let Some(t) = self.targets.iter().find(|t| t.id == id).cloned() {
            self.run_clean(vec![t], ctx);
        }
    }

    /// Ask for confirmation above 5 GB (unless dry run), otherwise run now.
    fn request_clean(&mut self, intent: Intent, ctx: &egui::Context) {
        if !self.settings.dry_run && intent.gb > 5.0 {
            self.confirm = Some(intent);
        } else {
            self.execute(intent, ctx);
        }
    }

    fn execute(&mut self, intent: Intent, ctx: &egui::Context) {
        match intent.id {
            Some(id) => self.start_clean_one(&id, ctx),
            None => self.start_clean_all(ctx),
        }
    }

    fn requested_clean_gb(&self) -> f64 {
        self.targets
            .iter()
            .filter(|t| t.enabled)
            .map(|t| t.size as f64)
            .sum::<f64>()
            / 1024f64.powi(3)
    }

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::ScanDone(sizes, ms) => {
                    for (id, size) in sizes {
                        if let Some(t) = self.targets.iter_mut().find(|t| t.id == id) {
                            t.size = size;
                        }
                    }
                    self.scanning = false;
                    self.status = format!("Scan complete in {ms} ms");
                }
                Msg::CleanDone(res, total_ms, single) => {
                    let bytes: u64 = res.iter().map(|r| r.bytes).sum();
                    if !self.settings.dry_run {
                        self.total_freed += bytes;
                    }
                    self.results = res;
                    self.cleaning = false;
                    self.cleaning_id = None;
                    self.last_clean = Some(Instant::now());
                    let what = single
                        .clone()
                        .unwrap_or_else(|| "all targets".to_string());
                    self.status = if self.settings.dry_run {
                        format!(
                            "Dry run ({what}) — {} would be freed in {} ms",
                            fmt_bytes(bytes),
                            total_ms
                        )
                    } else {
                        format!("Cleaned {what} — {} in {} ms", fmt_bytes(bytes), total_ms)
                    };
                    for t in self.targets.iter_mut() {
                        if single.is_none() || t.id == single.clone().unwrap_or_default() {
                            t.size = 0;
                        }
                    }
                }
            }
        }
    }

    fn disk_bar(ui: &mut egui::Ui, drive: &str) {
        if let Some((free, total)) = disk_usage(drive) {
            let used = total.saturating_sub(free);
            let frac = used as f32 / total as f32;
            ui.horizontal(|ui| {
                ui.monospace(format!("{drive} "));
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(360.0)
                        .text(format!("{} free / {}", fmt_bytes(free), fmt_bytes(total))),
                );
                if frac > 0.95 {
                    ui.colored_label(egui::Color32::from_rgb(240, 90, 90), "⚠ critical");
                }
            });
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading("TempSweep");
            ui.label(
                egui::RichText::new("Rust · egui · rayon")
                    .small()
                    .color(egui::Color32::GRAY),
            );
        });
        ui.add_space(4.0);
        Self::disk_bar(ui, "C:\\");
        Self::disk_bar(ui, "D:\\");
        ui.add_space(4.0);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, save: &mut bool) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let idle = !self.scanning && !self.cleaning;
            if ui.add_enabled(idle, egui::Button::new("🔍  Scan")).clicked() {
                self.start_scan(ctx);
            }
            if ui
                .add_enabled(idle, egui::Button::new("🧹  Clean Now"))
                .clicked()
            {
                let intent = Intent {
                    id: None,
                    gb: self.requested_clean_gb(),
                };
                self.request_clean(intent, ctx);
            }
            if self.scanning {
                ui.spinner();
            }
            if self.cleaning {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .checkbox(&mut self.settings.dry_run, "Dry run")
                    .changed()
                {
                    *save = true;
                }
            });
        });
        ui.add_space(2.0);
        ui.label(egui::RichText::new(&self.status).small());
        ui.add_space(4.0);
    }

    /// Returns Some(intent) when a row's clean button was pressed.
    fn target_list(&mut self, ui: &mut egui::Ui, save: &mut bool) -> Option<Intent> {
        let busy = self.cleaning || self.scanning;
        let cleaning_id = self.cleaning_id.clone();
        let mut intent: Option<Intent> = None;

        ui.label(
            egui::RichText::new(
                "Tick what TempSweep may delete — nothing is ticked on a fresh install.",
            )
            .small()
            .color(egui::Color32::GRAY),
        );
        egui::ScrollArea::vertical()
            .id_salt("target_list")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 14.0);
                for i in 0..self.targets.len() {
                    let mut toggled = false;
                    {
                        let t = &mut self.targets[i];
                        let row_busy = cleaning_id.as_deref() == Some(t.id.as_str());
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut t.enabled, "").changed() {
                                toggled = true;
                            }
                            let color = if t.dangerous {
                                egui::Color32::from_rgb(240, 170, 90)
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.colored_label(color, t.label.clone());
                            if !t.exists {
                                ui.label(
                                    egui::RichText::new("(not found)")
                                        .small()
                                        .color(egui::Color32::GRAY),
                                );
                            }

                            // keep the size + clean button pinned to the right edge
                            let remaining = (ui.available_width() - 190.0).max(4.0);
                            ui.add_space(remaining);
                            ui.allocate_ui_with_layout(
                                egui::vec2(190.0, 18.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    // right-most first
                                    if row_busy {
                                        ui.spinner();
                                    } else if ui
                                        .add_enabled(
                                            !busy && t.exists,
                                            egui::Button::new("🧹").small(),
                                        )
                                        .on_hover_text("Clean just this target")
                                        .clicked()
                                    {
                                        intent = Some(Intent {
                                            id: Some(t.id.clone()),
                                            gb: t.size as f64 / 1024f64.powi(3),
                                        });
                                    }
                                    if t.size > 0 {
                                        ui.monospace(fmt_bytes(t.size));
                                    } else {
                                        ui.label(
                                            egui::RichText::new("—")
                                                .color(egui::Color32::DARK_GRAY),
                                        );
                                    }
                                },
                            );
                        });
                        ui.label(
                            egui::RichText::new(t.note.clone())
                                .small()
                                .color(egui::Color32::from_gray(110)),
                        );
                        ui.add_space(2.0);
                    }
                    if toggled {
                        *save = true;
                    }
                }
            });

        intent
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui, save: &mut bool) {
        ui.add_space(4.0);
        let enabled_labels: Vec<String> = self
            .targets
            .iter()
            .filter(|t| t.enabled)
            .map(|t| t.label.clone())
            .collect();
        let any_targets = !enabled_labels.is_empty();

        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut self.settings.auto_enabled, "Auto-clean")
                .changed()
            {
                *save = true;
                if self.settings.auto_enabled {
                    self.last_clean = Some(Instant::now());
                } else if self.task_registered {
                    // Master switch off: a registered task must not keep deleting.
                    match schedule::unregister() {
                        Ok(()) => {
                            self.task_registered = schedule::is_registered();
                            self.status =
                                "Auto-clean off — background task unregistered.".to_string();
                        }
                        Err(e) => self.status = format!("Task error: {e}"),
                    }
                }
            }
            ui.label(
                egui::RichText::new(
                    "off by default — nothing is deleted automatically until you turn this on",
                )
                .small()
                .color(egui::Color32::GRAY),
            );
        });

        if self.settings.auto_enabled {
            ui.horizontal(|ui| {
                ui.label("Auto-delete every");
                let interval_changed = ui
                    .add(
                        egui::DragValue::new(&mut self.settings.auto_interval_minutes)
                            .range(1..=1440)
                            .suffix(" min"),
                    )
                    .changed();
                if interval_changed {
                    *save = true;
                    if self.task_registered {
                        // /F overwrites the task so the new interval applies.
                        let exe = std::env::current_exe().unwrap_or_default();
                        if let Err(e) =
                            schedule::register(&exe, self.settings.auto_interval_minutes)
                        {
                            self.status = format!("Task error: {e}");
                        }
                    }
                }
            });

            if any_targets {
                ui.label(
                    egui::RichText::new(format!(
                        "Auto-clean will permanently delete: {}",
                        enabled_labels.join(", ")
                    ))
                    .small()
                    .color(egui::Color32::from_rgb(220, 170, 90)),
                );
            } else {
                ui.colored_label(
                    egui::Color32::from_rgb(240, 90, 90),
                    "No targets ticked — auto-clean would delete nothing. Tick targets below first.",
                );
            }

            ui.horizontal(|ui| {
                let label = if self.task_registered {
                    "Stop running in the background"
                } else {
                    "Also run when the app is closed (Task Scheduler)"
                };
                if ui
                    .add_enabled(any_targets, egui::Button::new(label))
                    .clicked()
                {
                    let exe = std::env::current_exe().unwrap_or_default();
                    let res = if self.task_registered {
                        schedule::unregister()
                    } else {
                        schedule::register(&exe, self.settings.auto_interval_minutes)
                    };
                    match res {
                        Ok(()) => {
                            self.task_registered = schedule::is_registered();
                            self.status = if self.task_registered {
                                format!(
                                    "Background task registered — deletes {} every {} min, even when the app is closed.",
                                    enabled_labels.join(", "),
                                    self.settings.auto_interval_minutes
                                )
                            } else {
                                "Background task unregistered.".to_string()
                            };
                        }
                        Err(e) => self.status = format!("Task error: {e}"),
                    }
                }
            });
        } else if self.task_registered {
            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(220, 170, 90),
                    "A background task is still registered — it deletes nothing while auto-clean is off.",
                );
                if ui.button("Unregister task").clicked() {
                    match schedule::unregister() {
                        Ok(()) => {
                            self.task_registered = schedule::is_registered();
                            self.status = "Background task unregistered.".to_string();
                        }
                        Err(e) => self.status = format!("Task error: {e}"),
                    }
                }
            });
        }

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    any_targets,
                    egui::Checkbox::new(&mut self.settings.clean_on_start, "clean on app start"),
                )
                .on_disabled_hover_text("Tick at least one target first")
                .changed()
            {
                *save = true;
            }
        });

        ui.add_space(2.0);
        ui.label(egui::RichText::new("Project roots (.next / .turbo / node_modules)").small());
        let mut remove: Option<usize> = None;
        egui::ScrollArea::horizontal()
            .id_salt("roots")
            .max_height(28.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, r) in self.settings.project_roots.iter().enumerate() {
                        if ui.small_button(format!("{r}  ✖")).clicked() {
                            remove = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = remove {
            self.settings.project_roots.remove(i);
            *save = true;
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_root)
                    .hint_text("D:\\Projects")
                    .desired_width(240.0),
            );
            if ui.button("Add root").clicked() && !self.new_root.trim().is_empty() {
                self.settings
                    .project_roots
                    .push(self.new_root.trim().to_string());
                self.new_root.clear();
                *save = true;
            }
        });
        ui.add_space(4.0);
    }

    fn last_run_panel(&self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Last run").strong());
            ui.label(
                egui::RichText::new(format!("session freed: {}", fmt_bytes(self.total_freed)))
                    .small()
                    .color(egui::Color32::from_rgb(120, 200, 120)),
            );
        });
        egui::ScrollArea::vertical()
            .id_salt("last_run")
            .auto_shrink([false, false])
            .max_height(120.0)
            .show(ui, |ui| {
                for r in &self.results {
                    ui.horizontal(|ui| {
                        ui.monospace(format!("{:<26}", r.label));
                        ui.label(format!("{} files", r.files));
                        ui.monospace(fmt_bytes(r.bytes));
                        ui.label(format!("{} ms", r.elapsed_ms));
                        if r.skipped > 0 {
                            ui.colored_label(
                                egui::Color32::from_rgb(220, 170, 90),
                                format!("{} locked", r.skipped),
                            );
                        }
                        if r.dry_run {
                            ui.label(egui::RichText::new("(dry)").small());
                        }
                    });
                }
            });
        ui.add_space(4.0);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain();

        if !self.started {
            self.started = true;
            if self.settings.clean_on_start {
                let picked = self.enabled_targets();
                self.run_clean(picked, ctx);
            }
        }

        if self.settings.auto_enabled && !self.cleaning && !self.scanning {
            let interval = Duration::from_secs(self.settings.auto_interval_minutes.max(1) * 60);
            let due = match self.last_clean {
                Some(t) => t.elapsed() >= interval,
                None => true,
            };
            if due {
                let picked = self.enabled_targets();
                self.run_clean(picked, ctx);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut save_needed = false;

        egui::Panel::top("header").show(ui, |ui| self.header(ui));
        egui::Panel::top("toolbar").show(ui, |ui| {
            self.toolbar(ui, &ctx, &mut save_needed)
        });

        egui::Panel::bottom("footer").show(ui, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                if self.settings.auto_enabled {
                    if let Some(t) = self.last_clean {
                        let total = Duration::from_secs(self.settings.auto_interval_minutes * 60);
                        let left = total.saturating_sub(t.elapsed());
                        ui.label(
                            egui::RichText::new(format!(
                                "Next auto-clean in {} min",
                                left.as_secs() / 60
                            ))
                            .small(),
                        );
                    } else {
                        ui.label(egui::RichText::new("Auto-clean armed").small());
                    }
                }
            });
            ui.add_space(3.0);
        });

        if !self.results.is_empty() {
            egui::Panel::bottom("last_run").show(ui, |ui| self.last_run_panel(ui));
        }

        egui::Panel::bottom("settings")
            .resizable(true)
            .show(ui, |ui| {
                ui.collapsing("Settings", |ui| {
                    self.settings_panel(ui, &mut save_needed)
                });
            });

        let mut row_intent: Option<Intent> = None;
        egui::CentralPanel::default().show(ui, |ui| {
            row_intent = self.target_list(ui, &mut save_needed);
        });
        if let Some(intent) = row_intent {
            self.request_clean(intent, &ctx);
        }

        if let Some(intent) = self.confirm.clone() {
            let mut open = true;
            egui::Window::new("Confirm delete")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    let what = match &intent.id {
                        Some(_) => "this target",
                        None => "the selected targets",
                    };
                    ui.label(format!(
                        "Deleting {what}: {:.1} GB. This cannot be undone.",
                        intent.gb
                    ));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Yes, delete").clicked() {
                            self.confirm = None;
                            self.execute(intent.clone(), &ctx);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm = None;
                        }
                    });
                });
            if !open {
                self.confirm = None;
            }
        }

        if save_needed {
            for t in &self.targets {
                self.settings.enabled.insert(t.id.clone(), t.enabled);
            }
            config::save(&self.settings);
        }
    }
}

fn run_silent(force_dry: bool) -> i32 {
    let settings = config::load();
    // The scheduled task calls this. If auto-clean is off, a stale task must
    // not delete anything.
    if !settings.auto_enabled {
        println!("Auto-clean is OFF — nothing was deleted. Turn it on in the app's settings.");
        return 0;
    }
    let targets = build_targets(&settings.project_roots);
    let picked: Vec<Target> = targets
        .into_iter()
        .filter(|t| settings.enabled.get(&t.id).copied().unwrap_or(t.enabled))
        .collect();

    let dry = force_dry || settings.dry_run;
    let started = Instant::now();
    let mut total = 0u64;
    for t in &picked {
        let r = clean_target(t, &settings.project_roots, dry);
        total += r.bytes;
        println!(
            "{:<34} {:>8} files  {:>12}  {} ms",
            r.label,
            r.files,
            fmt_bytes(r.bytes),
            r.elapsed_ms
        );
    }
    println!(
        "TOTAL {} {} in {} ms",
        fmt_bytes(total),
        if dry { "would be freed" } else { "freed" },
        started.elapsed().as_millis()
    );
    0
}

fn run_list() -> i32 {
    let settings = config::load();
    let targets = build_targets(&settings.project_roots);
    println!("{:<16} {:<40} {:<8} {}", "ID", "TARGET", "EXISTS", "ENABLED");
    println!("{}", "-".repeat(78));
    for t in &targets {
        let on = settings.enabled.get(&t.id).copied().unwrap_or(t.enabled);
        println!(
            "{:<16} {:<40} {:<8} {}",
            t.id,
            t.label,
            if t.exists { "yes" } else { "no" },
            if on { "yes" } else { "no" }
        );
    }
    0
}

fn run_one(id: &str, force_dry: bool) -> i32 {
    let settings = config::load();
    let roots = settings.project_roots.clone();
    let targets = build_targets(&roots);
    let Some(t) = targets.into_iter().find(|t| t.id == id) else {
        eprintln!("unknown target id: {id}");
        eprintln!("run with --list to see valid ids");
        return 2;
    };

    let dry = force_dry || settings.dry_run;
    let started = Instant::now();
    let r = clean_target(&t, &roots, dry);

    println!(
        "{}: {} files, {} {}, {} locked, {} ms{}",
        r.label,
        r.files,
        fmt_bytes(r.bytes),
        if dry { "would be freed" } else { "freed" },
        r.skipped,
        r.elapsed_ms,
        if dry { "  [dry run]" } else { "" }
    );
    let _ = started;
    0
}

fn main() -> eframe::Result<()> {
    // This is a GUI-subsystem binary, so Windows gives it no console. When the
    // user passes a CLI flag we attach to the calling terminal so println!
    // output is visible instead of vanishing.
    #[cfg(windows)]
    {
        if std::env::args().skip(1).any(|a| a.starts_with("--")) {
            unsafe {
                windows_sys::Win32::System::Console::AttachConsole(
                    windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
                );
            }
        }
    }

    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let force_dry = has("--dry-run");

    if has("--print-config") {
        println!("config path : {:?}", config::config_path());
        println!("exists      : {:?}", config::config_path().map(|p| p.exists()));
        let s = config::load();
        println!("dry_run     : {}", s.dry_run);
        println!("clean_on_start: {}", s.clean_on_start);
        println!("auto_enabled: {}", s.auto_enabled);
        println!("roots       : {:?}", s.project_roots);
        println!("enabled     : {} targets", s.enabled.len());
        return Ok(());
    }

    if has("--list") {
        std::process::exit(run_list());
    }

    if let Some(pos) = args.iter().position(|a| a == "--clean") {
        match args.get(pos + 1) {
            Some(id) => std::process::exit(run_one(id, force_dry)),
            None => {
                eprintln!("--clean needs a target id — run --list to see them");
                std::process::exit(2);
            }
        }
    }

    if has("--silent") {
        std::process::exit(run_silent(force_dry));
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 760.0])
            .with_min_inner_size([820.0, 600.0])
            .with_title("TempSweep"),
        ..Default::default()
    };

    eframe::run_native(
        "TempSweep",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
