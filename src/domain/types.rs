#[derive(Debug, Clone, PartialEq)]
pub struct CpuAgg {
    pub total: u64,
    pub idle: u64,
    pub per_core: Vec<CpuCore>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuCore {
    pub total: u64,
    pub idle: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemInfo {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_free_bytes: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcStat {
    pub pid: i32,
    pub comm: String,
    pub state: u8,
    pub ppid: i32,
    pub flags: u64,
    pub utime_ticks: u64,
    pub stime_ticks: u64,
    pub nice: i32,
    pub num_threads: u64,
    pub start_ticks: u64,
    pub vsize_bytes: u64,
    pub rss_bytes: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcStatus {
    pub uid: u32,
    pub threads: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessSample {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub user: String,
    pub uid: u32,
    pub cpu_pct: f32,
    pub mem_pct: f32,
    pub rss_bytes: u64,
    pub disk_read_bps: Option<u64>,
    pub disk_write_bps: Option<u64>,
    pub net_conns: Option<usize>,
    pub nice: i32,
    pub state: u8,
    pub kernel: bool,
    pub threads: u32,
    pub start_ticks: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub timestamp_ms: u64,
    pub cpu_pct: f32,
    pub per_core_pct: Vec<f32>,
    pub mem: MemInfo,
    pub net_down_bps: u64,
    pub net_up_bps: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub temp_c: Option<f32>,
    pub battery_pct: Option<u8>,
    pub battery_status: String,
    pub uptime_secs: u64,
    pub processes: Vec<ProcessSample>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    pub name: String,
    pub exec: String,
    pub hidden: bool,
    pub autostart_enabled: bool,
    pub only_show_in: String,
    pub not_show_in: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemdUnit {
    pub name: String,
    pub load: String,
    pub active: String,
    pub sub: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    Toggle,
    Show,
    Hide,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessDetails {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub state: u8,
    pub user: String,
    pub threads: u32,
    pub nice: i32,
    pub vm_size_bytes: u64,
    pub vm_rss_bytes: u64,
    pub disk_read_bytes: Option<u64>,
    pub disk_write_bytes: Option<u64>,
    pub open_sockets: Option<usize>,
    pub started_secs_ago: u64,
    pub cmdline: String,
}
