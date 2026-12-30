use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask,
    InputFocus, MapState, StackMode, Window,
};

use crate::core::platform::GameWindow;
use crate::core::types::{PxRect, WindowInfo};

use super::{X11, X11Conn};

pub struct X11Window {
    x11: Arc<X11>,
    cached: AtomicU32,
}

impl X11Window {
    pub fn new(x11: Arc<X11>) -> Self {
        Self { x11, cached: AtomicU32::new(0) }
    }

    fn find_handle(&self, x: &X11Conn) -> Option<Window> {
        let self_pid = std::process::id();
        let c = self.cached.load(Ordering::Relaxed);
        if c != 0 {
            let valid = window_pid(x, c) != Some(self_pid)
                && x.conn.get_window_attributes(c).ok().and_then(|r| r.reply().ok()).is_some()
                && is_game_window(&window_classes(x, c), &window_title(x, c));
            if valid {
                return Some(c);
            }
            self.cached.store(0, Ordering::Relaxed);
        }
        let mut wins = prop_u32s(x, x.root, x.atoms.net_client_list_stacking);
        if wins.is_empty() {
            wins = prop_u32s(x, x.root, x.atoms.net_client_list);
        }
        for win in wins.into_iter().rev() {
            if window_pid(x, win) == Some(self_pid) {
                continue;
            }
            if is_game_window(&window_classes(x, win), &window_title(x, win)) {
                self.cached.store(win, Ordering::Relaxed);
                return Some(win);
            }
        }
        None
    }
}

pub(crate) fn is_game_window(classes: &[String], title: &str) -> bool {
    let title_l = title.to_ascii_lowercase();
    if title_l.contains("gpo-autofish") || title_l.contains("gpo autofish") {
        return false;
    }
    for c in classes {
        let cl = c.to_ascii_lowercase();
        if cl.contains("gpo-autofish") || cl.contains("gpo autofish") {
            return false;
        }
    }
    if classes.iter().any(|c| {
        matches!(
            c.to_ascii_lowercase().as_str(),
            "sober" | "org.vinegarhq.sober" | "roblox" | "robloxplayerbeta.exe"
        )
    }) {
        return true;
    }
    matches!(title_l.trim(), "sober" | "roblox")
}

fn prop_u32s(x: &X11Conn, win: Window, prop: Atom) -> Vec<u32> {
    let Ok(cookie) = x.conn.get_property(false, win, prop, AtomEnum::ANY, 0, 1024) else {
        return Vec::new();
    };
    let Ok(reply) = cookie.reply() else {
        return Vec::new();
    };
    reply.value32().map(|it| it.collect()).unwrap_or_default()
}

fn prop_bytes(x: &X11Conn, win: Window, prop: Atom) -> Vec<u8> {
    let Ok(cookie) = x.conn.get_property(false, win, prop, AtomEnum::ANY, 0, 1024) else {
        return Vec::new();
    };
    let Ok(reply) = cookie.reply() else {
        return Vec::new();
    };
    if reply.type_ == u32::from(AtomEnum::NONE) {
        return Vec::new();
    }
    reply.value
}

fn window_pid(x: &X11Conn, win: Window) -> Option<u32> {
    prop_u32s(x, win, x.atoms.net_wm_pid).into_iter().next()
}

fn window_classes(x: &X11Conn, win: Window) -> Vec<String> {
    prop_bytes(x, win, AtomEnum::WM_CLASS.into())
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

fn window_title(x: &X11Conn, win: Window) -> String {
    let name = prop_bytes(x, win, x.atoms.net_wm_name);
    if !name.is_empty() {
        return String::from_utf8_lossy(&name).into_owned();
    }
    String::from_utf8_lossy(&prop_bytes(x, win, AtomEnum::WM_NAME.into())).into_owned()
}

fn active_window(x: &X11Conn) -> Option<Window> {
    prop_u32s(x, x.root, x.atoms.net_active_window)
        .into_iter()
        .next()
        .filter(|&id| id != 0)
}

fn user_time(x: &X11Conn, win: Window) -> u32 {
    if let Some(t) = prop_u32s(x, win, x.atoms.net_wm_user_time).into_iter().next() {
        return t;
    }
    if let Some(tw) = prop_u32s(x, win, x.atoms.net_wm_user_time_window).into_iter().next() {
        if let Some(t) = prop_u32s(x, tw, x.atoms.net_wm_user_time).into_iter().next() {
            return t;
        }
    }
    0
}

fn has_input_focus(x: &X11Conn, win: Window) -> bool {
    x.conn
        .get_input_focus()
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|r| r.focus == win)
}

fn is_focused(x: &X11Conn, win: Window) -> bool {
    active_window(x) == Some(win) || has_input_focus(x, win)
}

fn send_root_client_message(x: &X11Conn, win: Window, msg_type: Atom, data: [u32; 5]) {
    let ev = ClientMessageEvent::new(32, win, msg_type, data);
    let _ = x.conn.send_event(
        false,
        x.root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        ev,
    );
}

impl GameWindow for X11Window {
    fn find(&self) -> Option<WindowInfo> {
        let x = self.x11.get()?;
        let win = self.find_handle(x)?;
        let attrs = x.conn.get_window_attributes(win).ok()?.reply().ok()?;
        let states = prop_u32s(x, win, x.atoms.net_wm_state);
        let visible = attrs.map_state == MapState::VIEWABLE
            && !states.contains(&x.atoms.net_wm_state_hidden);
        let geom = x.conn.get_geometry(win).ok()?.reply().ok()?;
        let tr = x.conn.translate_coordinates(win, x.root, 0, 0).ok()?.reply().ok()?;
        let client = PxRect {
            x: tr.dst_x as i32,
            y: tr.dst_y as i32,
            w: geom.width as i32,
            h: geom.height as i32,
        };
        if client.is_empty() && visible {
            return None;
        }
        let active = active_window(x);
        let ours = active.and_then(|a| window_pid(x, a)) == Some(std::process::id());
        Some(WindowInfo {
            client,
            is_foreground: active == Some(win) || ours,
            visible,
            dpi: 96,
        })
    }

    fn focus(&self) -> bool {
        let Some(x) = self.x11.get() else { return false };
        let Some(win) = self.find_handle(x) else { return false };
        if active_window(x) == Some(win) && has_input_focus(x, win) {
            return true;
        }
        let cur = active_window(x);
        let ts = cur.map(|c| user_time(x, c)).unwrap_or(0);
        let cur_desk = prop_u32s(x, x.root, x.atoms.net_current_desktop).into_iter().next();
        let win_desk = prop_u32s(x, win, x.atoms.net_wm_desktop).into_iter().next();
        if let (Some(cd), Some(wd)) = (cur_desk, win_desk) {
            if wd != cd && wd != 0xffff_ffff {
                send_root_client_message(x, x.root, x.atoms.net_current_desktop, [wd, ts, 0, 0, 0]);
            }
        }
        send_root_client_message(x, win, x.atoms.net_active_window, [2u32, ts, cur.unwrap_or(0), 0, 0]);
        let _ = x.conn.set_input_focus(InputFocus::POINTER_ROOT, win, x11rb::CURRENT_TIME);
        let _ = x.conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        let _ = x.conn.flush();
        for i in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            if active_window(x) == Some(win) {
                return true;
            }
            if i == 4 {
                let _ = x.conn.set_input_focus(InputFocus::POINTER_ROOT, win, x11rb::CURRENT_TIME);
                send_root_client_message(x, win, x.atoms.net_active_window, [1u32, ts, cur.unwrap_or(0), 0, 0]);
                let _ = x.conn.flush();
            }
        }
        is_focused(x, win)
    }
}

#[cfg(test)]
mod tests {
    use super::is_game_window;

    #[test]
    fn matches_sober_and_roblox() {
        assert!(is_game_window(&["sober".into(), "org.vinegarhq.Sober".into()], "Sober"));
        assert!(is_game_window(&["org.vinegarhq.Sober".into()], "Grand Piece Online"));
        assert!(is_game_window(&["Roblox".into()], "Something"));
        assert!(is_game_window(&["RobloxPlayerBeta.exe".into()], "Anything"));
        assert!(is_game_window(&["other".into()], "  Roblox  "));
        assert!(is_game_window(&[], "Sober"));
    }

    #[test]
    fn rejects_self_and_unrelated() {
        assert!(!is_game_window(&["gpo-autofish".into(), "sober".into()], "Sober"));
        assert!(!is_game_window(&["sober".into()], "GPO Autofish"));
        assert!(!is_game_window(&["firefox".into()], "Roblox - YouTube"));
        assert!(!is_game_window(&["code".into()], "gpo-fishing"));
    }
}
