// independent now-playing display window state, monitor selection, bounds persistence and commands

use mochy_core::library::AppSettings;
use serde_json::{json, Value};

pub const DEFAULT_DISPLAY_WIDTH: u32 = 1200;
pub const DEFAULT_DISPLAY_HEIGHT: u32 = 760;
pub const MIN_DISPLAY_WIDTH: u32 = 640;
pub const MIN_DISPLAY_HEIGHT: u32 = 420;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DisplayMode {
    #[default]
    Windowed,
    Fullscreen,
}

impl DisplayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Windowed => "windowed",
            Self::Fullscreen => "fullscreen",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("fullscreen") {
            Self::Fullscreen
        } else {
            Self::Windowed
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayMonitor {
    pub id: String,
    pub name: String,
    pub position: (i32, i32),
    pub size: (u32, u32),
    pub scale: f64,
    pub is_primary: bool,
}

impl DisplayMonitor {
    pub fn label(&self) -> String {
        let (lw, lh) = (
            (self.size.0 as f64 / self.scale.max(0.5)).round() as u32,
            (self.size.1 as f64 / self.scale.max(0.5)).round() as u32,
        );
        if self.is_primary {
            format!("{} ({}×{}, Primary)", self.name, lw, lh)
        } else {
            format!("{} ({}×{})", self.name, lw, lh)
        }
    }

    pub fn contains_rect(&self, x: i32, y: i32, w: u32, h: u32) -> bool {
        let (mx, my) = self.position;
        let (mw, mh) = (self.size.0 as i32, self.size.1 as i32);
        let right = x.saturating_add(w as i32);
        let bottom = y.saturating_add(h as i32);
        // at least 80px overlap with this monitor so the window is always reachable
        let overlap_x = right.min(mx + mw) - x.max(mx);
        let overlap_y = bottom.min(my + mh) - y.max(my);
        overlap_x >= 80 && overlap_y >= 80
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayBounds {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
}

impl Default for DisplayBounds {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: DEFAULT_DISPLAY_WIDTH,
            height: DEFAULT_DISPLAY_HEIGHT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DisplayCommand {
    Open,
    Close,
    Toggle,
    SetMode(DisplayMode),
    ToggleFullscreen,
    SelectMonitor(Option<String>),
    ResetBounds,
}

#[derive(Clone, Debug)]
pub struct DisplayState {
    pub open: bool,
    pub fullscreen: bool,
    pub mode: DisplayMode,
    pub selected_monitor: Option<String>,
    pub active_monitor: Option<String>,
    pub monitors: Vec<DisplayMonitor>,
    pub bounds: DisplayBounds,
    pub pending: Option<DisplayCommand>,
    pub last_error: Option<String>,
    pub prefs_loaded: bool,
}

impl Default for DisplayState {
    fn default() -> Self {
        Self {
            open: false,
            fullscreen: false,
            mode: DisplayMode::Windowed,
            selected_monitor: None,
            active_monitor: None,
            monitors: Vec::new(),
            bounds: DisplayBounds::default(),
            pending: None,
            last_error: None,
            prefs_loaded: false,
        }
    }
}

impl DisplayState {
    pub fn request(&mut self, cmd: DisplayCommand) {
        self.pending = Some(cmd);
    }

    pub fn load_prefs(&mut self, settings: &AppSettings) {
        let Some(obj) = settings.prefs.get("display").and_then(Value::as_object) else {
            self.prefs_loaded = true;
            return;
        };
        if let Some(mode) = obj.get("mode").and_then(Value::as_str) {
            self.mode = DisplayMode::from_str(mode);
        }
        self.selected_monitor = obj
            .get("monitor")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self.bounds.x = obj.get("x").and_then(Value::as_i64).map(|v| v as i32);
        self.bounds.y = obj.get("y").and_then(Value::as_i64).map(|v| v as i32);
        if let Some(w) = obj.get("width").and_then(Value::as_u64) {
            self.bounds.width = (w as u32).max(MIN_DISPLAY_WIDTH);
        }
        if let Some(h) = obj.get("height").and_then(Value::as_u64) {
            self.bounds.height = (h as u32).max(MIN_DISPLAY_HEIGHT);
        }
        self.prefs_loaded = true;
    }

    pub fn save_prefs(&self, settings: &mut AppSettings) {
        let root = match settings.prefs.as_object_mut() {
            Some(map) => map,
            None => {
                settings.prefs = json!({});
                settings.prefs.as_object_mut().expect("object")
            }
        };
        let mut map = serde_json::Map::new();
        map.insert("mode".into(), json!(self.mode.as_str()));
        if let Some(m) = &self.selected_monitor {
            map.insert("monitor".into(), json!(m));
        }
        if let Some(x) = self.bounds.x {
            map.insert("x".into(), json!(x));
        }
        if let Some(y) = self.bounds.y {
            map.insert("y".into(), json!(y));
        }
        map.insert("width".into(), json!(self.bounds.width.max(MIN_DISPLAY_WIDTH)));
        map.insert("height".into(), json!(self.bounds.height.max(MIN_DISPLAY_HEIGHT)));
        root.insert("display".into(), Value::Object(map));
    }

    // finds the selected monitor if still connected, otherwise falls back to primary or first connected monitor
    pub fn resolve_target_monitor(&self) -> Option<&DisplayMonitor> {
        if let Some(id) = &self.selected_monitor {
            if let Some(found) = self.monitors.iter().find(|m| m.id == *id || m.name == *id) {
                return Some(found);
            }
        }
        self.monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| self.monitors.first())
    }

    // checks if a remembered window position is still safely visible on any connected monitor; otherwise centers on target monitor
    pub fn safe_window_position(&self, target: Option<&DisplayMonitor>) -> Option<(i32, i32)> {
        if let (Some(x), Some(y)) = (self.bounds.x, self.bounds.y) {
            let still_visible = self
                .monitors
                .iter()
                .any(|m| m.contains_rect(x, y, self.bounds.width, self.bounds.height));
            if still_visible {
                return Some((x, y));
            }
        }
        target.map(|m| {
            let cx = m.position.0 + ((m.size.0 as i32 - self.bounds.width as i32) / 2).max(0);
            let cy = m.position.1 + ((m.size.1 as i32 - self.bounds.height as i32) / 2).max(0);
            (cx, cy)
        })
    }

    pub fn is_monitor_connected(&self, id: &str) -> bool {
        self.monitors.iter().any(|m| m.id == id || m.name == id)
    }

    pub fn active_monitor_label(&self) -> Option<String> {
        let target = self
            .active_monitor
            .as_deref()
            .and_then(|id| self.monitors.iter().find(|m| m.id == id || m.name == id))
            .or_else(|| self.resolve_target_monitor());
        target.map(|m| m.name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_monitors() -> Vec<DisplayMonitor> {
        vec![
            DisplayMonitor {
                id: "DP-1@0,0".into(),
                name: "DP-1".into(),
                position: (0, 0),
                size: (1920, 1080),
                scale: 1.0,
                is_primary: true,
            },
            DisplayMonitor {
                id: "HDMI-1@1920,0".into(),
                name: "HDMI-1".into(),
                position: (1920, 0),
                size: (2560, 1440),
                scale: 1.0,
                is_primary: false,
            },
        ]
    }

    #[test]
    fn prefs_roundtrip_preserves_mode_monitor_and_bounds() {
        let mut settings = AppSettings::default();
        let mut state = DisplayState::default();
        state.mode = DisplayMode::Fullscreen;
        state.selected_monitor = Some("HDMI-1@1920,0".into());
        state.bounds = DisplayBounds { x: Some(2000), y: Some(120), width: 1280, height: 720 };
        state.save_prefs(&mut settings);

        let mut loaded = DisplayState::default();
        loaded.load_prefs(&settings);
        assert_eq!(loaded.mode, DisplayMode::Fullscreen);
        assert_eq!(loaded.selected_monitor.as_deref(), Some("HDMI-1@1920,0"));
        assert_eq!(loaded.bounds, state.bounds);
    }

    #[test]
    fn target_monitor_falls_back_to_primary_when_disconnected() {
        let mut state = DisplayState::default();
        state.monitors = sample_monitors();
        state.selected_monitor = Some("HDMI-1@1920,0".into());
        assert_eq!(state.resolve_target_monitor().unwrap().name, "HDMI-1");

        // simulate disconnecting HDMI-1
        state.monitors.retain(|m| m.name == "DP-1");
        assert_eq!(state.resolve_target_monitor().unwrap().name, "DP-1");
    }

    #[test]
    fn offscreen_saved_position_recovers_to_primary_monitor() {
        let mut state = DisplayState::default();
        state.monitors = vec![sample_monitors()[0].clone()];
        state.bounds = DisplayBounds { x: Some(2100), y: Some(100), width: 1200, height: 760 };
        let target = state.resolve_target_monitor().cloned();
        let pos = state.safe_window_position(target.as_ref()).unwrap();
        assert_eq!(pos, (360, 160));
    }
}
