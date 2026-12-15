mod domain;
mod infra;
mod ui;

use domain::format::json_escape;
use domain::types::Snapshot;
use infra::procfs::Sampler;
use infra::{single, state, theme, tray};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const USAGE: &str = "taskmgr — system task manager

Usage:
  taskmgr              Open the window (or toggle it if already running)
  taskmgr --tray-only  Start hidden in the system tray
  taskmgr --toggle     Show or hide the running instance
  taskmgr --snapshot   Print one JSON system snapshot and exit
  taskmgr --version    Print version
  taskmgr --help       Print this help
";

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "null".into())
}

fn snapshot_json(snap: &Snapshot) -> String {
    let mut procs: Vec<_> = snap.processes.iter().collect();
    procs.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
    let proc_json: Vec<String> = procs
        .iter()
        .map(|p| {
            format!(
                "{{\"pid\":{},\"ppid\":{},\"name\":\"{}\",\"user\":\"{}\",\"cpu_pct\":{:.2},\"mem_pct\":{:.3},\"rss_bytes\":{},\"disk_read_bps\":{},\"disk_write_bps\":{},\"net_conns\":{},\"nice\":{},\"state\":\"{}\",\"kernel\":{}}}",
                p.pid,
                p.ppid,
                json_escape(&p.name),
                json_escape(&p.user),
                p.cpu_pct,
                p.mem_pct,
                p.rss_bytes,
                opt(p.disk_read_bps),
                opt(p.disk_write_bps),
                opt(p.net_conns),
                p.nice,
                json_escape(&(p.state as char).to_string()),
                p.kernel,
            )
        })
        .collect();
    let cores: Vec<String> = snap
        .per_core_pct
        .iter()
        .map(|v| format!("{v:.2}"))
        .collect();
    format!(
        "{{\"timestamp_ms\":{},\"cpu_pct\":{:.2},\"per_core_pct\":[{}],\"mem_total_bytes\":{},\"mem_available_bytes\":{},\"swap_total_bytes\":{},\"swap_free_bytes\":{},\"net_down_bps\":{},\"net_up_bps\":{},\"disk_read_bps\":{},\"disk_write_bps\":{},\"temp_c\":{},\"battery_pct\":{},\"battery_status\":\"{}\",\"uptime_secs\":{},\"process_count\":{},\"processes\":[{}]}}\n",
        snap.timestamp_ms,
        snap.cpu_pct,
        cores.join(","),
        snap.mem.total_bytes,
        snap.mem.available_bytes,
        snap.mem.swap_total_bytes,
        snap.mem.swap_free_bytes,
        snap.net_down_bps,
        snap.net_up_bps,
        snap.disk_read_bps,
        snap.disk_write_bps,
        opt(snap.temp_c.map(|t| format!("{t:.1}"))),
        opt(snap.battery_pct),
        json_escape(&snap.battery_status),
        snap.uptime_secs,
        snap.processes.len(),
        proc_json.join(","),
    )
}

fn run_snapshot() -> i32 {
    let mut sampler = Sampler::new();
    // Four samples: rates need a delta, and socket counts refresh every 4th tick.
    for _ in 0..3 {
        let _ = sampler.sample();
        std::thread::sleep(Duration::from_millis(100));
    }
    let snap = sampler.sample();
    print!("{}", snapshot_json(&snap));
    0
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return std::process::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version") {
        println!("taskmgr {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--snapshot") {
        return std::process::ExitCode::from(run_snapshot() as u8);
    }
    if args.iter().any(|a| a == "--toggle") {
        if single::try_send_to_existing() {
            return std::process::ExitCode::SUCCESS;
        }
        eprintln!("taskmgr: no running instance");
        return std::process::ExitCode::from(2);
    }
    if single::try_send_to_existing() {
        return std::process::ExitCode::SUCCESS;
    }

    let tray_only = args.iter().any(|a| a == "--tray-only");
    let app_state = state::load();
    let visible = Arc::new(AtomicBool::new(!tray_only));
    let paused = Arc::new(AtomicBool::new(app_state.paused));
    let (snap_tx, snap_rx) = mpsc::sync_channel::<Arc<Snapshot>>(8);
    let (event_tx, event_rx) = mpsc::channel();

    let sampler_visible = visible.clone();
    let sampler_paused = paused.clone();
    std::thread::spawn(move || {
        let mut sampler = Sampler::new();
        let mut was_paused = false;
        loop {
            if sampler_paused.load(Ordering::Relaxed) {
                if !was_paused {
                    sampler.reset_baseline();
                    was_paused = true;
                }
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            was_paused = false;
            let snap = sampler.sample();
            if snap_tx.send(Arc::new(snap)).is_err() {
                break;
            }
            let delay = if sampler_visible.load(Ordering::Relaxed) {
                500
            } else {
                2000
            };
            std::thread::sleep(Duration::from_millis(delay));
        }
    });

    let _ = single::listen(event_tx.clone());

    let tray_shared = Arc::new(tray::TrayShared {
        tooltip: Arc::new(Mutex::new("Task Manager".to_string())),
        visible: visible.clone(),
        tx: event_tx.clone(),
    });
    let tray_handle = tray::spawn(tray_shared.clone());
    let detected_theme = theme::detect();

    let viewport = egui::ViewportBuilder::default()
        .with_app_id("taskmgr")
        .with_title("Task Manager")
        .with_inner_size([app_state.window_w, app_state.window_h])
        .with_min_inner_size([640.0, 420.0])
        .with_visible(!tray_only);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Task Manager",
        options,
        Box::new(move |cc| {
            let app = ui::TaskManagerApp::new(
                &cc.egui_ctx,
                ui::AppDeps {
                    state: app_state,
                    snapshot_rx: snap_rx,
                    events_rx: event_rx,
                    visible,
                    paused,
                    tray_shared,
                    tray_handle,
                    theme: detected_theme,
                },
            );
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    );
    single::remove_socket();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("taskmgr: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
