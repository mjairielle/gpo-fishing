use crate::core::platform::GameWindow;
use crate::core::types::{PxRect, WindowInfo};

pub struct AndroidWindow;

impl GameWindow for AndroidWindow {
    fn find(&self) -> Option<WindowInfo> {
        let (w, h, dpi, roblox_fg, _capture_ready) = super::screen_info()?;
        if w <= 0 || h <= 0 {
            return None;
        }
        Some(WindowInfo {
            client: PxRect { x: 0, y: 0, w, h },
            is_foreground: roblox_fg,
            visible: roblox_fg,
            dpi,
        })
    }

    fn focus(&self) -> bool {
        super::screen_info().map(|(_, _, _, fg, _)| fg).unwrap_or(false)
    }
}
