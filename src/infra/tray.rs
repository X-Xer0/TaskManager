use crate::domain::types::AppEvent;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{Disposition, StandardItem};
use ksni::{MenuItem, ToolTip, Tray};
use std::sync::{Arc, Mutex};

pub struct TrayShared {
    pub tooltip: Arc<Mutex<String>>,
    pub visible: Arc<std::sync::atomic::AtomicBool>,
    pub tx: std::sync::mpsc::Sender<AppEvent>,
}

struct TrayImpl {
    shared: Arc<TrayShared>,
}

impl Tray for TrayImpl {
    fn id(&self) -> String {
        "taskmgr".to_string()
    }

    fn title(&self) -> String {
        "Task Manager".to_string()
    }

    fn icon_name(&self) -> String {
        "utilities-system-monitor".to_string()
    }

    fn tool_tip(&self) -> ToolTip {
        let description = self
            .shared
            .tooltip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        ToolTip {
            icon_name: "utilities-system-monitor".to_string(),
            icon_pixmap: Vec::new(),
            title: "Task Manager".to_string(),
            description,
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.shared.tx.send(AppEvent::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let show_label = if self
            .shared
            .visible
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            "Hide window"
        } else {
            "Show window"
        };
        let item = |label: &str, event: AppEvent| {
            let tx = self.shared.tx.clone();
            MenuItem::Standard(StandardItem {
                label: label.to_string(),
                enabled: true,
                visible: true,
                icon_name: String::new(),
                icon_data: Vec::new(),
                shortcut: Vec::new(),
                disposition: Disposition::Normal,
                activate: Box::new(move |_| {
                    let _ = tx.send(event);
                }),
            })
        };
        vec![
            item(show_label, AppEvent::Toggle),
            item("Quit", AppEvent::Quit),
        ]
    }
}

pub struct TrayHandle {
    inner: Option<Handle<TrayImpl>>,
}

impl TrayHandle {
    pub fn is_active(&self) -> bool {
        self.inner.is_some()
    }

    pub fn refresh(&self) {
        if let Some(handle) = &self.inner {
            handle.update(|_| {});
        }
    }
}

pub fn spawn(shared: Arc<TrayShared>) -> TrayHandle {
    TrayHandle {
        inner: TrayImpl { shared }.spawn().ok(),
    }
}
