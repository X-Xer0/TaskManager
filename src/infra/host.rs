use super::{config_dir, read_text};
use crate::domain::parse::*;
use crate::domain::types::*;
use crate::infra::procfs::{clock_ticks, count_socket_fds, page_size};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

pub fn read_cpu_temp_c() -> Option<f32> {
    let preferred = ["coretemp", "k10temp", "zenpower", "cpu_thermal", "acpitz"];
    let mut fallback: Option<f32> = None;
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let base = entry.path();
            let Some(name) = read_text(base.join("name")).map(|s| s.trim().to_string()) else {
                continue;
            };
            let Some(raw) = read_text(base.join("temp1_input")) else {
                continue;
            };
            let Ok(milli) = raw.trim().parse::<i64>() else {
                continue;
            };
            let temp = milli as f32 / 1000.0;
            if preferred.first().map(|p| *p == name).unwrap_or(false) {
                return Some(temp);
            }
            if preferred.contains(&name.as_str()) && fallback.is_none() {
                fallback = Some(temp);
            }
        }
    }
    fallback
}

pub fn read_battery() -> Option<(u8, String)> {
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let base = entry.path();
            let is_battery = read_text(base.join("type"))
                .map(|t| t.trim() == "Battery")
                .unwrap_or(false);
            if !is_battery {
                continue;
            }
            let pct: u8 = read_text(base.join("capacity"))?.trim().parse().ok()?;
            let status = read_text(base.join("status"))
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            return Some((pct, status));
        }
    }
    None
}

pub fn process_details(pid: i32) -> Option<ProcessDetails> {
    let stat_text = read_text(format!("/proc/{pid}/stat"))?;
    let stat = parse_proc_stat(&stat_text, page_size())?;
    let status_text = read_text(format!("/proc/{pid}/status")).unwrap_or_default();
    let status = parse_proc_status(&status_text);
    let uid = status
        .as_ref()
        .map(|s| s.uid)
        .unwrap_or_else(|| unsafe { libc::getuid() });
    let passwd = parse_passwd(&read_text("/etc/passwd").unwrap_or_default());
    let user = passwd.get(&uid).cloned().unwrap_or_else(|| uid.to_string());
    let vm_rss = status_text
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u64>().ok())
        .map(|kb| kb.saturating_mul(1024))
        .unwrap_or(stat.rss_bytes);
    let cmdline = read_text(format!("/proc/{pid}/cmdline"))
        .map(|s| s.replace('\0', " ").trim().to_string())
        .unwrap_or_default();
    let (disk_read, disk_write) = read_text(format!("/proc/{pid}/io"))
        .map(|t| parse_proc_io(&t))
        .unwrap_or((None, None));
    let uptime = read_text("/proc/uptime")
        .map(|t| parse_uptime_secs(&t))
        .unwrap_or(0);
    let started_ticks_secs = stat.start_ticks / clock_ticks().max(1);
    let cmdline = if cmdline.is_empty() {
        stat.comm.clone()
    } else {
        cmdline
    };
    Some(ProcessDetails {
        pid,
        ppid: stat.ppid,
        name: stat.comm,
        state: stat.state,
        user,
        threads: status
            .map(|s| s.threads)
            .unwrap_or_else(|| stat.num_threads as u32),
        nice: stat.nice,
        vm_size_bytes: stat.vsize_bytes,
        vm_rss_bytes: vm_rss,
        disk_read_bytes: disk_read,
        disk_write_bytes: disk_write,
        open_sockets: count_socket_fds(pid),
        started_secs_ago: uptime.saturating_sub(started_ticks_secs),
        cmdline,
    })
}

#[derive(Debug, Clone)]
pub struct ServiceRow {
    pub name: String,
    pub active: String,
    pub sub: String,
    pub memory_bytes: Option<u64>,
    pub description: String,
}

pub fn list_services() -> Vec<ServiceRow> {
    let output = Command::new("systemctl")
        .args([
            "list-units",
            "--type=service",
            "--all",
            "--no-legend",
            "--no-pager",
            "--plain",
        ])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    parse_systemd_units(&text)
        .into_iter()
        .map(|unit| {
            let memory = read_text(format!(
                "/sys/fs/cgroup/system.slice/{}/memory.current",
                unit.name
            ))
            .and_then(|t| t.trim().parse::<u64>().ok());
            ServiceRow {
                name: unit.name,
                active: unit.active,
                sub: unit.sub,
                memory_bytes: memory,
                description: unit.description,
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct StartupRow {
    pub name: String,
    pub exec: String,
    pub file_name: String,
}

fn autostart_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        dirs.push(PathBuf::from(xdg).join("autostart"));
    }
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".config/autostart"));
    }
    dirs.push(PathBuf::from("/etc/xdg/autostart"));
    dirs
}

pub fn list_startup() -> Vec<StartupRow> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut rows = Vec::new();
    for dir in autostart_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x == "desktop").unwrap_or(false))
            .collect();
        paths.sort();
        for path in paths {
            let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !seen.insert(file_name.clone()) {
                continue;
            }
            let Some(text) = read_text(&path) else {
                continue;
            };
            let entry = parse_desktop_entry(&text);
            if entry.hidden || !entry.autostart_enabled {
                continue;
            }
            rows.push(StartupRow {
                name: if entry.name.is_empty() {
                    file_name.clone()
                } else {
                    entry.name
                },
                exec: entry.exec,
                file_name,
            });
        }
    }
    rows
}

pub fn autostart_path() -> Option<PathBuf> {
    Some(config_dir()?.join("autostart/taskmgr.desktop"))
}

pub fn autostart_enabled() -> bool {
    autostart_path().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let Some(path) = autostart_path() else {
        return Err("no config dir".to_string());
    };
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=Task Manager\nExec={exe} --tray-only\nIcon=utilities-system-monitor\nComment=System task manager (tray)\nCategories=System;Monitor;\n"
        );
        fs::write(&path, body).map_err(|e| e.to_string())?;
    } else {
        let _ = fs::remove_file(&path);
    }
    Ok(())
}
