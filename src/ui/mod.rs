pub mod graphs;
pub mod theme;

use crate::domain::format::{format_bytes, format_duration, format_rate};
use crate::domain::types::*;
use crate::infra::control;
use crate::infra::host::{self, ServiceRow, StartupRow};
use crate::infra::state::{self, AppState};
use crate::infra::theme::{self as sys_theme, ThemeChoice};
use crate::infra::tray::{TrayHandle, TrayShared};
use egui::{Context, RichText, ViewportCommand};
use egui_extras::{Column, TableBuilder};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const HISTORY_CAP: usize = 120;
const COLUMNS: usize = 11;

#[derive(Clone)]
enum PendingAction {
    End { pid: i32, name: String, tree: bool },
}

pub struct AppDeps {
    pub state: AppState,
    pub snapshot_rx: std::sync::mpsc::Receiver<Arc<Snapshot>>,
    pub events_rx: std::sync::mpsc::Receiver<AppEvent>,
    pub visible: Arc<AtomicBool>,
    pub paused: Arc<AtomicBool>,
    pub tray_shared: Arc<TrayShared>,
    pub tray_handle: TrayHandle,
    pub theme: ThemeChoice,
}

pub struct TaskManagerApp {
    state: AppState,
    state_dirty_since: Option<Instant>,
    snapshot_rx: std::sync::mpsc::Receiver<Arc<Snapshot>>,
    events_rx: std::sync::mpsc::Receiver<AppEvent>,
    visible: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    tray_shared: Arc<TrayShared>,
    tray_handle: TrayHandle,
    tray_ok: bool,
    snapshot: Option<Arc<Snapshot>>,
    snapshot_seq: u64,
    selected: Option<i32>,
    pending: Option<PendingAction>,
    message: Option<(String, bool)>,
    details: Option<(i32, u64, ProcessDetails)>,
    priority_draft: i32,
    autostart: bool,
    own_uid: u32,
    cpu_hist: VecDeque<f32>,
    mem_hist: VecDeque<f32>,
    net_down_hist: VecDeque<f32>,
    net_up_hist: VecDeque<f32>,
    disk_read_hist: VecDeque<f32>,
    disk_write_hist: VecDeque<f32>,
    palette: theme::Palette,
    theme_choice: ThemeChoice,
    last_theme_check: Instant,
    services: Option<(Vec<ServiceRow>, Instant)>,
    startup: Option<Vec<StartupRow>>,
    quit_requested: bool,
    paint_hidden_sent: bool,
    last_saved_size: (f32, f32),
}

fn load_fonts(ctx: &Context) {
    let candidates = [
        "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/TTF/JetBrainsMonoNL-Regular.ttf",
        "/usr/share/fonts/TTF/FiraCode-Regular.ttf",
    ];
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "system-mono".to_string(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Name("system-mono".into()))
            .or_default()
            .insert(0, "system-mono".to_string());
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            list.insert(0, "system-mono".to_string());
        }
        ctx.set_fonts(fonts);
        return;
    }
}

impl TaskManagerApp {
    pub fn new(ctx: &Context, deps: AppDeps) -> Self {
        load_fonts(ctx);
        let palette = theme::palette_from(&deps.theme);
        ctx.set_visuals(theme::build_visuals(&palette));
        let tray_ok = deps.tray_handle.is_active();
        let last_saved_size = (deps.state.window_w, deps.state.window_h);
        let paused = deps.paused.clone();
        paused.store(deps.state.paused, Ordering::Relaxed);
        Self {
            state: deps.state,
            state_dirty_since: None,
            snapshot_rx: deps.snapshot_rx,
            events_rx: deps.events_rx,
            visible: deps.visible,
            paused,
            tray_shared: deps.tray_shared,
            tray_handle: deps.tray_handle,
            tray_ok,
            snapshot: None,
            snapshot_seq: 0,
            selected: None,
            pending: None,
            message: None,
            details: None,
            priority_draft: 0,
            autostart: host::autostart_enabled(),
            own_uid: unsafe { libc::getuid() },
            cpu_hist: VecDeque::new(),
            mem_hist: VecDeque::new(),
            net_down_hist: VecDeque::new(),
            net_up_hist: VecDeque::new(),
            disk_read_hist: VecDeque::new(),
            disk_write_hist: VecDeque::new(),
            palette,
            theme_choice: deps.theme,
            last_theme_check: Instant::now(),
            services: None,
            startup: None,
            quit_requested: false,
            paint_hidden_sent: false,
            last_saved_size,
        }
    }

    fn mark_dirty(&mut self) {
        if self.state_dirty_since.is_none() {
            self.state_dirty_since = Some(Instant::now());
        }
    }

    fn save_now(&mut self) {
        self.state.window_w = self.last_saved_size.0;
        self.state.window_h = self.last_saved_size.1;
        state::save(&self.state);
        self.state_dirty_since = None;
    }

    fn set_visible(&self, ctx: &Context, visible: bool) {
        self.visible.store(visible, Ordering::Relaxed);
        ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
        if visible {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }

    fn handle_events(&mut self, ctx: &Context) {
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                AppEvent::Toggle => self.set_visible(ctx, !self.visible.load(Ordering::Relaxed)),
                AppEvent::Show => self.set_visible(ctx, true),
                AppEvent::Hide => self.set_visible(ctx, false),
                AppEvent::Quit => {
                    self.quit_requested = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn drain_snapshots(&mut self) {
        let mut latest: Option<Arc<Snapshot>> = None;
        while let Ok(snap) = self.snapshot_rx.try_recv() {
            latest = Some(snap);
        }
        let Some(snap) = latest else { return };
        self.snapshot_seq = self.snapshot_seq.wrapping_add(1);
        push_hist(&mut self.cpu_hist, snap.cpu_pct);
        push_hist(&mut self.mem_hist, mem_pct(&snap.mem));
        push_hist(&mut self.net_down_hist, snap.net_down_bps as f32);
        push_hist(&mut self.net_up_hist, snap.net_up_bps as f32);
        push_hist(&mut self.disk_read_hist, snap.disk_read_bps as f32);
        push_hist(&mut self.disk_write_hist, snap.disk_write_bps as f32);
        self.snapshot = Some(snap);
        if self.tray_ok {
            self.update_tooltip();
        }
    }

    fn update_tooltip(&self) {
        let Some(snap) = &self.snapshot else { return };
        let temp = snap
            .temp_c
            .map(|t| format!(" · {t:.0}°C"))
            .unwrap_or_default();
        let text = format!(
            "CPU {:.0}% · MEM {:.0}%{temp}\nClick to show or hide",
            snap.cpu_pct,
            mem_pct(&snap.mem)
        );
        if let Ok(mut guard) = self.tray_shared.tooltip.lock() {
            *guard = text;
        }
        if self.snapshot_seq.is_multiple_of(4) {
            self.tray_handle.refresh();
        }
    }

    fn check_theme(&mut self, ctx: &Context) {
        if self.last_theme_check.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_theme_check = Instant::now();
        let modified = self
            .theme_choice
            .palette_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if modified == self.theme_choice.palette_modified && modified.is_some() {
            return;
        }
        let fresh = sys_theme::detect();
        if fresh.dark != self.theme_choice.dark || fresh.palette != self.theme_choice.palette {
            self.palette = theme::palette_from(&fresh);
            ctx.set_visuals(theme::build_visuals(&self.palette));
        }
        self.theme_choice = fresh;
    }
}

fn mem_pct(mem: &MemInfo) -> f32 {
    if mem.total_bytes > 0 {
        mem.total_bytes.saturating_sub(mem.available_bytes) as f32 / mem.total_bytes as f32 * 100.0
    } else {
        0.0
    }
}

fn push_hist(hist: &mut VecDeque<f32>, value: f32) {
    hist.push_back(value);
    while hist.len() > HISTORY_CAP {
        hist.pop_front();
    }
}

fn collect(hist: &VecDeque<f32>) -> Vec<f32> {
    hist.iter().copied().collect()
}

fn state_label(state: u8) -> &'static str {
    match state {
        b'R' => "Running",
        b'S' => "Sleeping",
        b'D' => "Disk wait",
        b'Z' => "Zombie",
        b'T' | b't' => "Stopped",
        b'I' => "Idle",
        b'X' | b'x' => "Dead",
        b'W' => "Paging",
        b'P' => "Parked",
        _ => "Unknown",
    }
}

impl eframe::App for TaskManagerApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if !self.paint_hidden_sent {
            self.paint_hidden_sent = true;
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
        self.handle_events(ctx);
        let ctrl_q =
            ctx.input(|i| i.key_pressed(egui::Key::Q) && (i.modifiers.ctrl || i.modifiers.command));
        if ctrl_q && !self.quit_requested {
            self.quit_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            if self.pending.is_some() {
                self.pending = None;
            } else if !self.state.filter.is_empty() {
                self.state.filter.clear();
                self.mark_dirty();
            }
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        egui::CentralPanel::default().show(root, |ui| {
            let ctx = ctx.clone();
            self.main_view(ui, &ctx);
        });
    }
}

impl TaskManagerApp {
    fn main_view(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        self.handle_events(ctx);
        self.drain_snapshots();
        self.check_theme(ctx);
        self.paused.store(self.state.paused, Ordering::Relaxed);

        if ctx.input(|i| i.viewport().close_requested()) {
            if self.quit_requested || !self.tray_ok {
                self.save_now();
            } else {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.set_visible(ctx, false);
                self.save_now();
            }
        }
        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
            let size = rect.size();
            if (size.x - self.last_saved_size.0).abs() > 1.0
                || (size.y - self.last_saved_size.1).abs() > 1.0
            {
                self.last_saved_size = (size.x, size.y);
                self.mark_dirty();
            }
        }
        if self
            .state_dirty_since
            .map(|t| t.elapsed() > Duration::from_secs(1))
            .unwrap_or(false)
        {
            self.save_now();
        }
        let interval = if self.visible.load(Ordering::Relaxed) {
            500
        } else {
            1000
        };
        ctx.request_repaint_after(Duration::from_millis(interval));

        self.header(ui);
        ui.separator();
        match self.state.tab {
            1 => self.services_view(ui),
            2 => self.startup_view(ui),
            _ => self.processes_view(ui),
        }
        self.confirm_dialog(ui);
        if let Some((text, is_error)) = &self.message {
            let color = if *is_error {
                self.palette.red
            } else {
                self.palette.green
            };
            ui.label(RichText::new(text).color(color));
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Task Manager").strong().size(16.0));
            if self.state.tab == 0 {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.state.filter)
                        .hint_text("Filter by name, pid, or user…")
                        .desired_width(220.0),
                );
                if resp.changed() {
                    self.mark_dirty();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Quit").clicked() {
                    self.quit_requested = true;
                    let ctx = ui.ctx().clone();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let pause_label = if self.state.paused { "Resume" } else { "Pause" };
                if ui.button(pause_label).clicked() {
                    self.state.paused = !self.state.paused;
                    self.paused.store(self.state.paused, Ordering::Relaxed);
                    if self.state.paused {
                        self.message = None;
                    }
                    self.mark_dirty();
                }
            });
        });
        ui.horizontal(|ui| {
            let tabs = ["Processes", "Services", "Startup"];
            for (i, label) in tabs.iter().enumerate() {
                if ui
                    .selectable_label(self.state.tab as usize == i, *label)
                    .clicked()
                {
                    self.state.tab = i as u8;
                    self.mark_dirty();
                }
            }
            ui.separator();
            let mut toggles_changed = false;
            for (field, label) in [
                (&mut self.state.hide_kernel, "Hide kernel threads"),
                (&mut self.state.own_only, "Own processes only"),
            ] {
                toggles_changed |= ui.checkbox(field, label).changed();
            }
            if toggles_changed {
                self.mark_dirty();
            }
            let mut autostart = self.autostart;
            if ui
                .checkbox(&mut autostart, "Start in tray at login")
                .changed()
            {
                match host::set_autostart(autostart) {
                    Ok(()) => {
                        self.autostart = autostart;
                        self.message = Some((
                            format!(
                                "Autostart {}",
                                if autostart { "enabled" } else { "disabled" }
                            ),
                            false,
                        ));
                    }
                    Err(e) => {
                        self.message = Some((format!("Autostart failed: {e}"), true));
                    }
                }
            }
        });
    }

    fn graphs_row(&mut self, ui: &mut egui::Ui) {
        let Some(snap) = self.snapshot.clone() else {
            ui.label("Collecting first sample…");
            return;
        };
        let mem_used = snap
            .mem
            .total_bytes
            .saturating_sub(snap.mem.available_bytes);
        let temp_label = snap
            .temp_c
            .map(|t| format!("{t:.0}°C"))
            .unwrap_or_else(|| format!("{} cores", snap.per_core_pct.len()));
        let cpu_right = snap
            .battery_pct
            .map(|p| format!("{temp_label} · BAT {p}%"))
            .unwrap_or(temp_label);
        let cpu_data = collect(&self.cpu_hist);
        let mem_data = collect(&self.mem_hist);
        let down_data = collect(&self.net_down_hist);
        let up_data = collect(&self.net_up_hist);
        let read_data = collect(&self.disk_read_hist);
        let write_data = collect(&self.disk_write_hist);
        let pair_max =
            |a: &[f32], b: &[f32]| a.iter().chain(b.iter()).copied().fold(1024.0f32, f32::max);
        let net_max = pair_max(&down_data, &up_data);
        let disk_max = pair_max(&read_data, &write_data);
        let palette = self.palette;
        ui.columns(4, |cols| {
            graphs::graph_panel(
                &mut cols[0],
                &palette,
                &format!("CPU {:.0}%", snap.cpu_pct),
                &cpu_right,
                &[graphs::Series {
                    data: &cpu_data,
                    color: palette.blue,
                }],
                100.0,
            );
            graphs::graph_panel(
                &mut cols[1],
                &palette,
                &format!("MEM {:.0}%", mem_pct(&snap.mem)),
                &format_bytes(mem_used),
                &[graphs::Series {
                    data: &mem_data,
                    color: palette.green,
                }],
                100.0,
            );
            graphs::graph_panel(
                &mut cols[2],
                &palette,
                &format!("NET ↓{}", format_bytes(snap.net_down_bps)),
                &format!("↑{}", format_bytes(snap.net_up_bps)),
                &[
                    graphs::Series {
                        data: &down_data,
                        color: palette.blue,
                    },
                    graphs::Series {
                        data: &up_data,
                        color: palette.peach,
                    },
                ],
                net_max,
            );
            graphs::graph_panel(
                &mut cols[3],
                &palette,
                "DISK",
                &format!(
                    "R {} W {}",
                    format_bytes(snap.disk_read_bps),
                    format_bytes(snap.disk_write_bps)
                ),
                &[
                    graphs::Series {
                        data: &read_data,
                        color: palette.green,
                    },
                    graphs::Series {
                        data: &write_data,
                        color: palette.yellow,
                    },
                ],
                disk_max,
            );
        });
    }

    fn visible_rows(&self) -> Vec<ProcessSample> {
        let Some(snap) = &self.snapshot else {
            return Vec::new();
        };
        let needle = self.state.filter.trim().to_lowercase();
        let mut rows: Vec<ProcessSample> = snap
            .processes
            .iter()
            .filter(|p| {
                if self.state.hide_kernel && p.kernel {
                    return false;
                }
                if self.state.own_only && p.uid != self.own_uid {
                    return false;
                }
                if !needle.is_empty() {
                    let pid_text = p.pid.to_string();
                    let haystacks = [p.name.to_lowercase(), p.user.to_lowercase(), pid_text];
                    if !haystacks.iter().any(|h| h.contains(&needle)) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();
        let col = self.state.sort_col as usize;
        let desc = self.state.sort_desc;
        rows.sort_by(|a, b| {
            let ord = match col {
                0 => a.pid.cmp(&b.pid),
                1 => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                2 => a.user.cmp(&b.user),
                4 => a.mem_pct.total_cmp(&b.mem_pct),
                5 => a.rss_bytes.cmp(&b.rss_bytes),
                6 => a
                    .disk_read_bps
                    .unwrap_or(0)
                    .cmp(&b.disk_read_bps.unwrap_or(0)),
                7 => a
                    .disk_write_bps
                    .unwrap_or(0)
                    .cmp(&b.disk_write_bps.unwrap_or(0)),
                8 => a.net_conns.unwrap_or(0).cmp(&b.net_conns.unwrap_or(0)),
                9 => a.nice.cmp(&b.nice),
                10 => a.state.cmp(&b.state),
                _ => a.cpu_pct.total_cmp(&b.cpu_pct),
            };
            if desc { ord.reverse() } else { ord }
        });
        rows
    }

    fn processes_view(&mut self, ui: &mut egui::Ui) {
        self.graphs_row(ui);
        ui.separator();
        let has_selection = self.selected.is_some();
        let details_h = if has_selection { 172.0 } else { 0.0 };
        let table_h = (ui.available_height() - details_h).max(120.0);
        let rows = self.visible_rows();
        let selected_pid = self.selected;
        let mut clicked_pid: Option<(i32, i32)> = None;

        let names = [
            "PID", "Process", "User", "CPU %", "Mem %", "RSS", "Disk R/s", "Disk W/s", "Net",
            "Nice", "State",
        ];
        let mut builder = TableBuilder::new(ui)
            .id_salt("processes")
            .striped(true)
            .resizable(true)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .min_scrolled_height(table_h);
        for &width in self.state.col_widths.iter().take(COLUMNS) {
            builder = builder.column(
                Column::initial(width)
                    .at_least(36.0)
                    .at_most(480.0)
                    .clip(true),
            );
        }
        builder
            .header(20.0, |mut header| {
                for (i, name) in names.iter().enumerate() {
                    let arrow = if self.state.sort_col as usize == i {
                        if self.state.sort_desc { " ▼" } else { " ▲" }
                    } else {
                        ""
                    };
                    header.col(|ui| {
                        if ui
                            .button(RichText::new(format!("{name}{arrow}")).strong())
                            .on_hover_text("Click to sort")
                            .clicked()
                        {
                            if self.state.sort_col as usize == i {
                                self.state.sort_desc = !self.state.sort_desc;
                            } else {
                                self.state.sort_col = i as u8;
                                self.state.sort_desc = i != 0;
                            }
                            self.mark_dirty();
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(18.0, rows.len(), |mut row| {
                    let index = row.index();
                    let Some(proc) = rows.get(index) else {
                        row.col(|_| {});
                        return;
                    };
                    let is_selected = Some(proc.pid) == selected_pid;
                    let cells: [String; 11] = [
                        proc.pid.to_string(),
                        proc.name.clone(),
                        proc.user.clone(),
                        format!("{:.1}", proc.cpu_pct),
                        format!("{:.1}", proc.mem_pct),
                        format_bytes(proc.rss_bytes),
                        proc.disk_read_bps
                            .map(format_rate)
                            .unwrap_or_else(|| "-".into()),
                        proc.disk_write_bps
                            .map(format_rate)
                            .unwrap_or_else(|| "-".into()),
                        proc.net_conns
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "-".into()),
                        proc.nice.to_string(),
                        (proc.state as char).to_string(),
                    ];
                    let mut row_clicked = false;
                    for (col, cell) in cells.iter().enumerate() {
                        row.col(|ui| {
                            let mut label = egui::Label::new(cell.clone());
                            if col == 1 {
                                label = label.selectable(false);
                            }
                            let resp = ui.add(label);
                            if resp.clicked() {
                                row_clicked = true;
                            }
                            if col == 1 {
                                resp.clone().on_hover_text(format!(
                                    "{} · {}",
                                    proc.name,
                                    state_label(proc.state)
                                ));
                            }
                        });
                    }
                    if is_selected {
                        row.set_selected(true);
                    }
                    if row_clicked || row.response().clicked() {
                        clicked_pid = Some((proc.pid, proc.nice));
                    }
                });
            });
        if let Some((pid, nice)) = clicked_pid {
            self.selected = Some(pid);
            self.priority_draft = nice;
            self.details = None;
        }
        if has_selection {
            ui.separator();
            self.details_drawer(ui);
        }
    }

    fn details_drawer(&mut self, ui: &mut egui::Ui) {
        let Some(pid) = self.selected else {
            return;
        };
        let stale = match &self.details {
            Some((cached_pid, cached_seq, _)) => {
                *cached_pid != pid || *cached_seq != self.snapshot_seq
            }
            None => true,
        };
        if stale {
            if let Some(details) = host::process_details(pid) {
                self.details = Some((pid, self.snapshot_seq, details));
            } else {
                self.details = None;
                ui.label(format!("Process {pid} exited"));
                return;
            }
        }
        let Some((_, _, d)) = self.details.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{} ({})", d.name, d.pid)).strong());
                ui.label(format!(
                    "User {} · {} · threads {} · nice {}",
                    d.user,
                    state_label(d.state),
                    d.threads,
                    d.nice
                ));
                ui.label(format!(
                    "Memory {} (virtual {}) · started {} ago",
                    format_bytes(d.vm_rss_bytes),
                    format_bytes(d.vm_size_bytes),
                    format_duration(d.started_secs_ago)
                ));
                ui.label(format!(
                    "Total disk read {} · write {} · open sockets {}",
                    d.disk_read_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "-".into()),
                    d.disk_write_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "-".into()),
                    d.open_sockets
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "-".into())
                ));
                ui.add(
                    egui::Label::new(
                        RichText::new(if d.cmdline.is_empty() {
                            "(kernel thread)".to_string()
                        } else {
                            d.cmdline.clone()
                        })
                        .monospace()
                        .small(),
                    )
                    .wrap(),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                ui.vertical(|ui| {
                    if ui
                        .button(RichText::new("End process").color(self.palette.red))
                        .clicked()
                    {
                        self.pending = Some(PendingAction::End {
                            pid: d.pid,
                            name: d.name.clone(),
                            tree: false,
                        });
                    }
                    if ui.button("End process tree").clicked() {
                        self.pending = Some(PendingAction::End {
                            pid: d.pid,
                            name: d.name.clone(),
                            tree: true,
                        });
                    }
                    ui.add(
                        egui::Slider::new(&mut self.priority_draft, -20..=19)
                            .text("Nice")
                            .clamping(egui::SliderClamping::Always),
                    );
                    if ui.button("Set priority").clicked() {
                        match control::set_priority(d.pid, self.priority_draft) {
                            Ok(()) => {
                                self.message = Some((
                                    format!("Priority set for {} ({})", d.name, d.pid),
                                    false,
                                ));
                            }
                            Err(e) => {
                                self.message = Some((e, true));
                            }
                        }
                    }
                });
            });
        });
    }

    fn services_view(&mut self, ui: &mut egui::Ui) {
        if self.services.is_none() {
            self.services = Some((host::list_services(), Instant::now()));
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("System services (view only)").strong());
            if ui.button("Refresh").clicked() {
                self.services = Some((host::list_services(), Instant::now()));
            }
            if let Some((_, at)) = &self.services {
                ui.label(format!("updated {}s ago", at.elapsed().as_secs()));
            }
        });
        let rows = self
            .services
            .as_ref()
            .map(|(rows, _)| rows.clone())
            .unwrap_or_default();
        egui::ScrollArea::vertical()
            .id_salt("services")
            .show(ui, |ui| {
                egui::Grid::new("services-grid")
                    .num_columns(4)
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for label in ["Service", "State", "Memory", "Description"] {
                            ui.label(RichText::new(label).strong());
                        }
                        ui.end_row();
                        for row in &rows {
                            ui.label(&row.name);
                            let color = if row.active == "active" {
                                self.palette.green
                            } else if row.active == "failed" {
                                self.palette.red
                            } else {
                                self.palette.muted
                            };
                            ui.label(
                                RichText::new(format!("{} · {}", row.active, row.sub)).color(color),
                            );
                            ui.label(
                                row.memory_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "-".into()),
                            );
                            ui.label(&row.description);
                            ui.end_row();
                        }
                    });
            });
    }

    fn startup_view(&mut self, ui: &mut egui::Ui) {
        if self.startup.is_none() {
            self.startup = Some(host::list_startup());
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Autostart entries (view only)").strong());
            if ui.button("Refresh").clicked() {
                self.startup = Some(host::list_startup());
            }
        });
        let rows = self.startup.clone().unwrap_or_default();
        egui::ScrollArea::vertical()
            .id_salt("startup")
            .show(ui, |ui| {
                egui::Grid::new("startup-grid")
                    .num_columns(3)
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for label in ["Name", "File", "Command"] {
                            ui.label(RichText::new(label).strong());
                        }
                        ui.end_row();
                        for row in &rows {
                            ui.label(&row.name);
                            ui.label(&row.file_name);
                            ui.label(&row.exec);
                            ui.end_row();
                        }
                    });
            });
    }

    fn confirm_dialog(&mut self, ui: &mut egui::Ui) {
        let Some(pending) = self.pending.clone() else {
            return;
        };
        let PendingAction::End { pid, name, tree } = &pending;
        let title = if *tree {
            "End process tree?"
        } else {
            "End process?"
        };
        let mut confirmed = false;
        let mut cancelled = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "End {name} (pid {pid}){}?",
                    if *tree { " and all its children" } else { "" }
                ));
                ui.label(
                    "It receives SIGTERM first. If it is still alive after 3 seconds it receives SIGKILL.",
                );
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        cancelled = true;
                    }
                    if ui
                        .button(RichText::new("End now").color(self.palette.red))
                        .clicked()
                    {
                        confirmed = true;
                    }
                });
            });
        if cancelled {
            self.pending = None;
        } else if confirmed {
            let edges: Vec<(i32, i32)> = self
                .snapshot
                .as_ref()
                .map(|s| s.processes.iter().map(|p| (p.pid, p.ppid)).collect())
                .unwrap_or_default();
            match control::terminate(*pid, *tree, &edges) {
                Ok(sent) => {
                    self.message =
                        Some((format!("Sent SIGTERM to {} process(es)", sent.len()), false));
                    self.selected = None;
                    self.details = None;
                }
                Err(e) => {
                    self.message = Some((e, true));
                }
            }
            self.pending = None;
        }
    }
}
