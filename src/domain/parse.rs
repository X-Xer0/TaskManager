use super::types::*;
use std::collections::HashMap;

pub fn parse_proc_stat(line: &str, page_size: u64) -> Option<ProcStat> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    if close <= open {
        return None;
    }
    let pid: i32 = line[..open].trim().parse().ok()?;
    let comm = line[open + 1..close].to_string();
    let rest: Vec<&str> = line[close + 1..].split_whitespace().collect();
    if rest.len() < 22 {
        return None;
    }
    let state = rest[0].as_bytes().first().copied()?;
    Some(ProcStat {
        pid,
        comm,
        state,
        ppid: rest[1].parse().ok()?,
        flags: rest[6].parse().ok()?,
        utime_ticks: rest[11].parse().ok()?,
        stime_ticks: rest[12].parse().ok()?,
        nice: rest[16].parse().ok()?,
        num_threads: rest[17].parse().ok()?,
        start_ticks: rest[19].parse().ok()?,
        vsize_bytes: rest[20].parse().ok()?,
        rss_bytes: rest[21]
            .parse::<i64>()
            .ok()
            .map(|pages| (pages.max(0) as u64).saturating_mul(page_size))
            .unwrap_or(0),
    })
}

fn cpu_line_totals(fields: &[&str]) -> Option<CpuCore> {
    if fields.len() < 5 {
        return None;
    }
    let values: [u64; 10] =
        std::array::from_fn(|i| fields.get(i).and_then(|s| s.parse().ok()).unwrap_or(0));
    let total: u64 = values.iter().sum();
    Some(CpuCore {
        total,
        idle: values[3] + values[4],
    })
}

pub fn parse_cpu_stat(text: &str) -> Option<CpuAgg> {
    let mut aggregate = None;
    let mut per_core = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let fields: Vec<&str> = parts.collect();
        if name == "cpu" {
            aggregate = cpu_line_totals(&fields);
        } else if name.starts_with("cpu")
            && name[3..].chars().all(|c| c.is_ascii_digit())
            && let Some(core) = cpu_line_totals(&fields)
        {
            per_core.push(core);
        }
    }
    aggregate.map(|a| CpuAgg {
        total: a.total,
        idle: a.idle,
        per_core,
    })
}

pub fn parse_meminfo(text: &str) -> Option<MemInfo> {
    let mut total = 0u64;
    let mut available = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(key), Some(kb)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Ok(kb) = kb.parse::<u64>() else { continue };
        let bytes = kb.saturating_mul(1024);
        match key {
            "MemTotal:" => total = bytes,
            "MemAvailable:" => available = bytes,
            "SwapTotal:" => swap_total = bytes,
            "SwapFree:" => swap_free = bytes,
            _ => {}
        }
    }
    (total > 0).then_some(MemInfo {
        total_bytes: total,
        available_bytes: available,
        swap_total_bytes: swap_total,
        swap_free_bytes: swap_free,
    })
}

fn field<T: std::str::FromStr>(text: &str, prefix: &str) -> Option<T> {
    text.lines()
        .filter_map(|l| l.strip_prefix(prefix))
        .filter_map(|v| v.split_whitespace().next())
        .next_back()
        .and_then(|v| v.parse().ok())
}

pub fn parse_proc_status(text: &str) -> Option<ProcStatus> {
    field(text, "Uid:").map(|uid| ProcStatus {
        uid,
        threads: field(text, "Threads:").unwrap_or(0),
    })
}

pub fn parse_uptime_secs(text: &str) -> u64 {
    text.split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .map(|v| v.max(0.0) as u64)
        .unwrap_or(0)
}

pub fn parse_proc_io(text: &str) -> (Option<u64>, Option<u64>) {
    (field(text, "read_bytes:"), field(text, "write_bytes:"))
}

fn is_whole_disk(name: &str) -> bool {
    if name.starts_with("loop") || name.starts_with("ram") {
        return false;
    }
    let whole_sd = name.starts_with("sd")
        && name[2..].chars().all(|c| c.is_ascii_lowercase())
        && !name[2..].is_empty();
    let whole_nvme = name.starts_with("nvme") && name.contains("n") && !name.contains('p');
    let whole_mmc = name.starts_with("mmcblk") && name[6..].chars().all(|c| c.is_ascii_digit());
    whole_sd || whole_nvme || whole_mmc
}

pub fn parse_diskstats(text: &str) -> (u64, u64) {
    let mut read_sectors = 0u64;
    let mut write_sectors = 0u64;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 || !is_whole_disk(f[2]) {
            continue;
        }
        read_sectors = read_sectors.saturating_add(f[5].parse().unwrap_or(0));
        write_sectors = write_sectors.saturating_add(f[9].parse().unwrap_or(0));
    }
    (
        read_sectors.saturating_mul(512),
        write_sectors.saturating_mul(512),
    )
}

pub fn parse_net_dev(text: &str) -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    for line in text.lines() {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim();
        if iface == "lo" || iface.is_empty() {
            continue;
        }
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        rx = rx.saturating_add(fields[0].parse().unwrap_or(0));
        tx = tx.saturating_add(fields[8].parse().unwrap_or(0));
    }
    (rx, tx)
}

pub fn parse_palette_colors(text: &str) -> Vec<[u8; 3]> {
    let Some(line) = text
        .lines()
        .find(|l| l.trim_start().starts_with("active_colors="))
    else {
        return Vec::new();
    };
    let Some(list) = line.split('=').nth(1) else {
        return Vec::new();
    };
    list.split(',')
        .filter_map(|token| {
            let token = token.trim().trim_start_matches('#');
            let hex = if token.len() == 8 { &token[2..] } else { token };
            if hex.len() != 6 || !hex.is_ascii() {
                return None;
            }
            let n = u32::from_str_radix(hex, 16).ok()?;
            Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
        })
        .collect()
}

pub fn parse_color_scheme_path(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let v = l
            .trim()
            .strip_prefix("color_scheme_path=")?
            .trim()
            .trim_matches('"');
        (!v.is_empty()).then_some(v.to_string())
    })
}

pub fn parse_desktop_entry(text: &str) -> DesktopEntry {
    let mut entry = DesktopEntry {
        autostart_enabled: true,
        ..Default::default()
    };
    let mut in_entry = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" if entry.name.is_empty() => entry.name = value.to_string(),
            "Exec" if entry.exec.is_empty() => entry.exec = value.to_string(),
            "Hidden" => entry.hidden = value.eq_ignore_ascii_case("true"),
            "X-GNOME-Autostart-enabled" => {
                entry.autostart_enabled = !value.eq_ignore_ascii_case("false")
            }
            "OnlyShowIn" => entry.only_show_in = value.to_string(),
            "NotShowIn" => entry.not_show_in = value.to_string(),
            _ => {}
        }
    }
    entry
}

pub fn parse_systemd_units(text: &str) -> Vec<SystemdUnit> {
    let mut units = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(5, char::is_whitespace);
        let Some(name) = parts.next().filter(|s| s.ends_with(".service")) else {
            continue;
        };
        let mut cols = parts.filter(|s| !s.is_empty());
        let (Some(load), Some(active), Some(sub)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let description = cols.next().unwrap_or("").trim().to_string();
        units.push(SystemdUnit {
            name: name.to_string(),
            load: load.to_string(),
            active: active.to_string(),
            sub: sub.to_string(),
            description,
        });
    }
    units
}

pub fn parse_passwd(text: &str) -> HashMap<u32, String> {
    let mut users = HashMap::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() >= 3
            && let Ok(uid) = fields[2].parse::<u32>()
        {
            users.insert(uid, fields[0].to_string());
        }
    }
    users
}

pub fn portal_dark_from_gdbus_output(text: &str) -> Option<bool> {
    match (text.contains("uint32 1"), text.contains("uint32 2")) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_with_spaces_in_comm() {
        let line = "4242 (my app (test)) S 100 4242 4242 0 -1 4194304 100 0 0 0 150 50 0 0 20 0 3 0 1000 5000000 250 18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        let stat = parse_proc_stat(line, 4096).expect("stat");
        assert_eq!(stat.pid, 4242);
        assert_eq!(stat.comm, "my app (test)");
        assert_eq!(stat.state, b'S');
        assert_eq!(stat.utime_ticks, 150);
        assert_eq!(stat.nice, 0);
        assert_eq!(stat.rss_bytes, 250 * 4096);
    }

    #[test]
    fn parses_diskstats_whole_disks_only() {
        let text = "   8       0 sda 10 0 100 0 20 0 200 0 0 0 0 0 0 0 0 0\n   8       1 sda1 5 0 50 0 5 0 50 0 0 0 0 0 0 0 0 0\n   7       0 loop0 5 0 50 0 5 0 50 0 0 0 0 0 0 0 0 0\n";
        let (read, write) = parse_diskstats(text);
        assert_eq!(read, 100 * 512);
        assert_eq!(write, 200 * 512);
    }

    #[test]
    fn parses_net_dev_skips_loopback() {
        let text = "Inter-|   Receive                                                |  Transmit\n    lo: 1000 0 0 0 0 0 0 0 2000 0 0 0 0 0 0 0\n  eth0: 3000 0 0 0 0 0 0 0 4000 0 0 0 0 0 0 0\n";
        assert_eq!(parse_net_dev(text), (3000, 4000));
    }

    #[test]
    fn parses_palette_and_desktop_and_units() {
        let palette = parse_palette_colors("active_colors=#ffcdd6f4, #ff1e1e2e\n");
        assert_eq!(palette, vec![[0xcd, 0xd6, 0xf4], [0x1e, 0x1e, 0x2e]]);
        let entry = parse_desktop_entry(
            "[Desktop Entry]\nName=Foo\nExec=foo --bar\nHidden=false\n\n[Other]\nName=Nope\n",
        );
        assert_eq!(entry.name, "Foo");
        assert!(!entry.hidden);
        let units = parse_systemd_units(
            "sshd.service loaded active running OpenBSD Secure Shell\nbad line\n",
        );
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].description, "OpenBSD Secure Shell");
        let users = parse_passwd("alice:x:1000:1000::/home/alice:/bin/bash\n");
        assert_eq!(users.get(&1000).map(|s| s.as_str()), Some("alice"));
    }

    #[test]
    fn parsers_never_panic_on_truncated_input() {
        let samples = [
            "",
            "garbage",
            "123 (unterminated",
            "cpu",
            "cpu0 1 2",
            "MemTotal:",
            "8 0 sda",
            "lo:",
            "active_colors=#zz",
            "[Desktop Entry",
            "x:x:x",
        ];
        for text in samples {
            let _ = parse_proc_stat(text, 4096);
            let _ = parse_cpu_stat(text);
            let _ = parse_meminfo(text);
            let _ = parse_proc_status(text);
            let _ = parse_uptime_secs(text);
            let _ = parse_proc_io(text);
            let _ = parse_diskstats(text);
            let _ = parse_net_dev(text);
            let _ = parse_palette_colors(text);
            let _ = parse_desktop_entry(text);
            let _ = parse_systemd_units(text);
            let _ = parse_passwd(text);
        }
    }

    #[test]
    fn parses_cpu_and_mem() {
        let text = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 50 0 25 400 25 0 0 0 0 0\ncpu1 50 0 25 400 25 0 0 0 0 0\n";
        let agg = parse_cpu_stat(text).expect("agg");
        assert_eq!(agg.per_core.len(), 2);
        assert_eq!(agg.idle, 850);
        let mem = parse_meminfo("MemTotal:       1000 kB\nMemAvailable:    400 kB\n").expect("mem");
        assert_eq!(mem.total_bytes, 1000 * 1024);
    }
}
