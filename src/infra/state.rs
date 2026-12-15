use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppState {
    pub window_w: f32,
    pub window_h: f32,
    pub sort_col: u8,
    pub sort_desc: bool,
    pub filter: String,
    pub hide_kernel: bool,
    pub own_only: bool,
    pub tab: u8,
    pub paused: bool,
    pub col_widths: Vec<f32>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            window_w: 1150.0,
            window_h: 720.0,
            sort_col: 3,
            sort_desc: true,
            filter: String::new(),
            hide_kernel: true,
            own_only: false,
            tab: 0,
            paused: false,
            col_widths: vec![
                60.0, 190.0, 100.0, 76.0, 84.0, 84.0, 102.0, 102.0, 76.0, 54.0, 64.0,
            ],
        }
    }
}

pub fn state_path() -> Option<PathBuf> {
    let base = std::env::var("XDG_STATE_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local/state"))
        })?;
    Some(base.join("taskmgr/state.txt"))
}

pub fn load() -> AppState {
    let mut state = AppState::default();
    let Some(path) = state_path() else {
        return state;
    };
    let Ok(text) = fs::read_to_string(path) else {
        return state;
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "window_w" => state.window_w = value.trim().parse().unwrap_or(state.window_w),
            "window_h" => state.window_h = value.trim().parse().unwrap_or(state.window_h),
            "sort_col" => state.sort_col = value.trim().parse().unwrap_or(state.sort_col),
            "sort_desc" => state.sort_desc = value.trim() == "true",
            "filter" => state.filter = value.to_string(),
            "hide_kernel" => state.hide_kernel = value.trim() == "true",
            "own_only" => state.own_only = value.trim() == "true",
            "tab" => state.tab = value.trim().parse().unwrap_or(state.tab),
            "paused" => state.paused = value.trim() == "true",
            "col_widths" => {
                let widths: Vec<f32> = value
                    .split(',')
                    .filter_map(|v| v.trim().parse().ok())
                    .collect();
                if widths.len() == state.col_widths.len() {
                    state.col_widths = widths;
                }
            }
            _ => {}
        }
    }
    state.window_w = state.window_w.clamp(640.0, 4000.0);
    state.window_h = state.window_h.clamp(420.0, 3000.0);
    state.tab = state.tab.min(2);
    state
}

pub fn save(state: &AppState) {
    let Some(path) = state_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let widths = state
        .col_widths
        .iter()
        .map(|w| format!("{w:.0}"))
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(
        "window_w={:.0}\nwindow_h={:.0}\nsort_col={}\nsort_desc={}\nfilter={}\nhide_kernel={}\nown_only={}\ntab={}\npaused={}\ncol_widths={widths}\n",
        state.window_w,
        state.window_h,
        state.sort_col,
        state.sort_desc,
        state.filter.replace('\n', " "),
        state.hide_kernel,
        state.own_only,
        state.tab,
        state.paused,
    );
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}
