use crate::domain::calc::descendants_first;
use std::thread;
use std::time::Duration;

pub fn exists(pid: i32) -> bool {
    if pid <= 1 {
        return false;
    }
    (unsafe { libc::kill(pid, 0) }) == 0
        || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn signal(pid: i32, sig: i32) -> bool {
    if pid <= 1 || !exists(pid) {
        return false;
    }
    (unsafe { libc::kill(pid, sig) }) == 0
}

pub fn terminate(pid: i32, tree: bool, edges: &[(i32, i32)]) -> Result<Vec<i32>, String> {
    if pid <= 1 {
        return Err("refusing to signal init".to_string());
    }
    let mut targets = vec![pid];
    if tree {
        for child in descendants_first(pid, edges) {
            if child > 1 {
                targets.push(child);
            }
        }
    }
    let mut sent = Vec::new();
    for &target in &targets {
        if signal(target, libc::SIGTERM) {
            sent.push(target);
        }
    }
    if sent.is_empty() {
        return Err(format!(
            "no process signalled (pid {pid} gone or not permitted)"
        ));
    }
    let kill_list = sent.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(3));
        for target in kill_list {
            signal(target, libc::SIGKILL);
        }
    });
    Ok(sent)
}

pub fn set_priority(pid: i32, nice: i32) -> Result<(), String> {
    if pid <= 1 {
        return Err("refusing init".to_string());
    }
    let nice = nice.clamp(-20, 19);
    let rc = unsafe { libc::setpriority(libc::PRIO_PROCESS, pid as u32, nice) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "setpriority failed for pid {pid}: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_init() {
        assert!(terminate(1, false, &[]).is_err());
        assert!(set_priority(1, 0).is_err());
        assert!(!exists(1));
    }
}
