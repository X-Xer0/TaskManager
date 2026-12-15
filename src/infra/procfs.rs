use super::read_text;
use crate::domain::calc::{busy_pct, counter_rate, process_cpu_pct};
use crate::domain::parse::*;
use crate::domain::types::*;
use crate::infra::host;
use std::collections::HashMap;
use std::fs;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const PF_KTHREAD: u64 = 0x0020_0000;

#[derive(Clone, Copy)]
struct PrevProc {
    ticks: u64,
    read: Option<u64>,
    write: Option<u64>,
}

#[derive(Default)]
pub struct Sampler {
    prev_cpu: Option<CpuAgg>,
    prev_procs: HashMap<i32, PrevProc>,
    prev_conns: HashMap<i32, Option<usize>>,
    prev_net: Option<(u64, u64)>,
    prev_disk: Option<(u64, u64)>,
    prev_at: Option<Instant>,
    tick: u64,
    passwd: HashMap<u32, String>,
    page_size: u64,
}

fn sysconf(name: i32) -> u64 {
    let value = unsafe { libc::sysconf(name) };
    if value > 0 { value as u64 } else { 0 }
}

pub fn page_size() -> u64 {
    sysconf(libc::_SC_PAGESIZE).max(4096)
}

pub fn clock_ticks() -> u64 {
    sysconf(libc::_SC_CLK_TCK).max(100)
}

pub fn count_socket_fds(pid: i32) -> Option<usize> {
    let dir = fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    let mut count = 0usize;
    for entry in dir.flatten() {
        if let Ok(target) = entry.path().read_link()
            && target.to_string_lossy().starts_with("socket:")
        {
            count += 1;
        }
    }
    Some(count)
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            passwd: parse_passwd(&read_text("/etc/passwd").unwrap_or_default()),
            page_size: page_size(),
            ..Default::default()
        }
    }

    pub fn reset_baseline(&mut self) {
        self.prev_cpu = None;
        self.prev_procs.clear();
        self.prev_net = None;
        self.prev_disk = None;
        self.prev_at = None;
    }

    fn user_name(&self, uid: u32) -> String {
        self.passwd
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| uid.to_string())
    }

    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let elapsed = self
            .prev_at
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        self.tick = self.tick.wrapping_add(1);
        let take_conns = self.tick.is_multiple_of(4);

        let cpu = read_text("/proc/stat")
            .and_then(|t| parse_cpu_stat(&t))
            .unwrap_or(CpuAgg {
                total: 0,
                idle: 0,
                per_core: Vec::new(),
            });
        let mem = read_text("/proc/meminfo")
            .and_then(|t| parse_meminfo(&t))
            .unwrap_or(MemInfo {
                total_bytes: 0,
                available_bytes: 0,
                swap_total_bytes: 0,
                swap_free_bytes: 0,
            });
        let uptime = read_text("/proc/uptime")
            .map(|t| parse_uptime_secs(&t))
            .unwrap_or(0);
        let (net_rx, net_tx) = read_text("/proc/net/dev")
            .map(|t| parse_net_dev(&t))
            .unwrap_or((0, 0));
        let (disk_r, disk_w) = read_text("/proc/diskstats")
            .map(|t| parse_diskstats(&t))
            .unwrap_or((0, 0));

        let cpu_count = cpu.per_core.len().max(1);
        let (cpu_pct, per_core_pct, system_delta) = match &self.prev_cpu {
            Some(prev) => (
                busy_pct(
                    &CpuCore {
                        total: prev.total,
                        idle: prev.idle,
                    },
                    &CpuCore {
                        total: cpu.total,
                        idle: cpu.idle,
                    },
                ),
                cpu.per_core
                    .iter()
                    .zip(prev.per_core.iter())
                    .map(|(cur, old)| busy_pct(old, cur))
                    .collect(),
                cpu.total.saturating_sub(prev.total),
            ),
            None => (0.0, vec![0.0; cpu.per_core.len()], 0),
        };
        let rates = |prev: Option<(u64, u64)>, cur: (u64, u64)| {
            prev.map_or((0, 0), |(a, b)| {
                (
                    counter_rate(a, cur.0, elapsed),
                    counter_rate(b, cur.1, elapsed),
                )
            })
        };
        let (net_down, net_up) = rates(self.prev_net, (net_rx, net_tx));
        let (disk_read, disk_write) = rates(self.prev_disk, (disk_r, disk_w));

        let mut processes = Vec::new();
        let mut next_prev: HashMap<i32, PrevProc> = HashMap::new();
        if let Ok(entries) = fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(pid) = name.parse::<i32>() else {
                    continue;
                };
                let Some(stat_text) = read_text(format!("/proc/{pid}/stat")) else {
                    continue;
                };
                let Some(stat) = parse_proc_stat(&stat_text, self.page_size) else {
                    continue;
                };
                let status =
                    read_text(format!("/proc/{pid}/status")).and_then(|t| parse_proc_status(&t));
                let (uid, threads) = status.map_or_else(
                    || (unsafe { libc::getuid() }, stat.num_threads as u32),
                    |s| (s.uid, s.threads),
                );
                let (io_read, io_write) = read_text(format!("/proc/{pid}/io"))
                    .map(|t| parse_proc_io(&t))
                    .unwrap_or((None, None));
                let ticks = stat.utime_ticks.saturating_add(stat.stime_ticks);
                let prev = self.prev_procs.get(&pid).copied();
                let cpu_pct = match prev {
                    Some(p) if system_delta > 0 => {
                        process_cpu_pct(ticks.saturating_sub(p.ticks), system_delta, cpu_count)
                    }
                    _ => 0.0,
                };
                let (read_bps, write_bps) = match prev {
                    Some(p) => (
                        io_read.map(|cur| counter_rate(p.read.unwrap_or(cur), cur, elapsed)),
                        io_write.map(|cur| counter_rate(p.write.unwrap_or(cur), cur, elapsed)),
                    ),
                    None => (io_read.map(|_| 0), io_write.map(|_| 0)),
                };
                if take_conns {
                    let conns = count_socket_fds(pid);
                    self.prev_conns.insert(pid, conns);
                }
                let net_conns = self.prev_conns.get(&pid).copied().flatten();
                let mem_pct = if mem.total_bytes > 0 {
                    stat.rss_bytes as f32 / mem.total_bytes as f32 * 100.0
                } else {
                    0.0
                };
                next_prev.insert(
                    pid,
                    PrevProc {
                        ticks,
                        read: io_read,
                        write: io_write,
                    },
                );
                processes.push(ProcessSample {
                    pid,
                    ppid: stat.ppid,
                    name: stat.comm,
                    user: self.user_name(uid),
                    uid,
                    cpu_pct,
                    mem_pct,
                    rss_bytes: stat.rss_bytes,
                    disk_read_bps: read_bps,
                    disk_write_bps: write_bps,
                    net_conns,
                    nice: stat.nice,
                    state: stat.state,
                    kernel: stat.flags & PF_KTHREAD != 0,
                    threads,
                    start_ticks: stat.start_ticks,
                });
            }
        }
        self.prev_conns.retain(|pid, _| next_prev.contains_key(pid));

        self.prev_cpu = Some(cpu);
        self.prev_procs = next_prev;
        self.prev_net = Some((net_rx, net_tx));
        self.prev_disk = Some((disk_r, disk_w));
        self.prev_at = Some(now);

        let battery = host::read_battery();
        Snapshot {
            timestamp_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            cpu_pct,
            per_core_pct,
            mem,
            net_down_bps: net_down,
            net_up_bps: net_up,
            disk_read_bps: disk_read,
            disk_write_bps: disk_write,
            temp_c: host::read_cpu_temp_c(),
            battery_pct: battery.as_ref().map(|b| b.0),
            battery_status: battery.map(|b| b.1).unwrap_or_default(),
            uptime_secs: uptime,
            processes,
        }
    }
}
