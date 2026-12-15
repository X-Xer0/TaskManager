use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use crate::domain::types::AppEvent;

pub fn socket_path() -> Option<PathBuf> {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR")
        && !rt.is_empty()
    {
        return Some(PathBuf::from(rt).join("taskmgr.sock"));
    }
    let uid = unsafe { libc::getuid() };
    Some(PathBuf::from(format!("/tmp/taskmgr-{uid}.sock")))
}

pub fn try_send_to_existing() -> bool {
    let Some(path) = socket_path() else {
        return false;
    };
    let Ok(mut stream) = UnixStream::connect(&path) else {
        return false;
    };
    let _ = stream.write_all(b"toggle\n");
    let _ = stream.flush();
    true
}

pub fn listen(tx: Sender<AppEvent>) -> bool {
    let Some(path) = socket_path() else {
        return false;
    };
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return false;
    };
    let thread_tx = tx.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut buf = [0u8; 64];
            let mut s = stream;
            let Ok(n) = s.read(&mut buf) else {
                continue;
            };
            let text = String::from_utf8_lossy(&buf[..n]);
            let event = if text.contains("quit") {
                AppEvent::Quit
            } else if text.contains("hide") {
                AppEvent::Hide
            } else if text.contains("show") {
                AppEvent::Show
            } else {
                AppEvent::Toggle
            };
            let _ = thread_tx.send(event);
        }
    });
    true
}

pub fn remove_socket() {
    if let Some(path) = socket_path() {
        let _ = std::fs::remove_file(path);
    }
}
