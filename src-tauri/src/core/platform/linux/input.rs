use std::sync::{Arc, OnceLock};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConnectionExt as _, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use crate::core::platform::Input;
use crate::core::types::{Key, MouseButton, PxPoint};

use super::{X11, X11Conn};

const KEYSYM_SHIFT_L: u32 = 0xffe1;
const KEYSYM_SHIFT_R: u32 = 0xffe2;

pub struct X11Input {
    x11: Arc<X11>,
    keymap: OnceLock<KeyMap>,
}

impl X11Input {
    pub fn new(x11: Arc<X11>) -> Self {
        Self { x11, keymap: OnceLock::new() }
    }

    fn keymap(&self, x: &X11Conn) -> &KeyMap {
        self.keymap.get_or_init(|| load_keymap(x))
    }
}

pub(crate) struct KeyMap {
    min_keycode: u8,
    per_code: usize,
    keysyms: Vec<u32>,
    shift_code: Option<u8>,
}

impl KeyMap {
    pub(crate) fn from_raw(min_keycode: u8, per_code: usize, keysyms: Vec<u32>) -> Self {
        let mut map = Self { min_keycode, per_code, keysyms, shift_code: None };
        map.shift_code = map
            .lookup(KEYSYM_SHIFT_L)
            .or_else(|| map.lookup(KEYSYM_SHIFT_R))
            .map(|(kc, _)| kc);
        map
    }

    pub(crate) fn lookup(&self, keysym: u32) -> Option<(u8, bool)> {
        if self.per_code == 0 {
            return None;
        }
        let count = self.keysyms.len() / self.per_code;
        for i in 0..count {
            if self.keysyms[i * self.per_code] == keysym {
                return Some((self.min_keycode.saturating_add(i as u8), false));
            }
        }
        if self.per_code >= 2 {
            for i in 0..count {
                if self.keysyms[i * self.per_code + 1] == keysym {
                    return Some((self.min_keycode.saturating_add(i as u8), true));
                }
            }
        }
        if (b'A' as u32..=b'Z' as u32).contains(&keysym) {
            let lower = keysym + 32;
            for i in 0..count {
                if self.keysyms[i * self.per_code] == lower {
                    return Some((self.min_keycode.saturating_add(i as u8), true));
                }
            }
        }
        None
    }
}

fn load_keymap(x: &X11Conn) -> KeyMap {
    let min_kc = x.conn.setup().min_keycode;
    let max_kc = x.conn.setup().max_keycode;
    let count = max_kc.saturating_sub(min_kc).saturating_add(1);
    let Ok(cookie) = x.conn.get_keyboard_mapping(min_kc, count) else {
        return KeyMap::from_raw(min_kc, 0, Vec::new());
    };
    let Ok(reply) = cookie.reply() else {
        return KeyMap::from_raw(min_kc, 0, Vec::new());
    };
    KeyMap::from_raw(min_kc, reply.keysyms_per_keycode as usize, reply.keysyms)
}

pub(crate) fn key_to_keysym(k: Key) -> u32 {
    match k {
        Key::Backspace => 0xff08,
        Key::Delete => 0xffff,
        Key::Enter => 0xff0d,
        Key::Escape => 0xff1b,
        Key::Control => 0xffe3,
        Key::Char('\n' | '\r') => 0xff0d,
        Key::Char('\t') => 0xff09,
        Key::Char(c) if (0x20..=0x7e).contains(&(c as u32)) => c as u32,
        Key::Char(c) => 0x0100_0000 | (c as u32),
    }
}

impl Input for X11Input {
    fn move_to(&self, p: PxPoint) {
        let Some(x) = self.x11.get() else { return };
        let _ = x.conn.xtest_fake_input(
            MOTION_NOTIFY_EVENT,
            0,
            CURRENT_TIME,
            x.root,
            p.x as i16,
            p.y as i16,
            0,
        );
        let _ = x.conn.warp_pointer(NONE, x.root, 0, 0, 0, 0, p.x as i16, p.y as i16);
        let _ = x.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 1, CURRENT_TIME, NONE, 0, 1, 0);
        let _ = x.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 1, CURRENT_TIME, NONE, 0, -1, 0);
        let _ = x.conn.flush();
    }

    fn button(&self, b: MouseButton, down: bool) {
        let Some(x) = self.x11.get() else { return };
        let btn = match b {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
        };
        let ev = if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT };
        let _ = x.conn.xtest_fake_input(ev, btn, CURRENT_TIME, NONE, 0, 0, 0);
        let _ = x.conn.flush();
    }

    fn key(&self, k: Key, down: bool) {
        let Some(x) = self.x11.get() else { return };
        let km = self.keymap(x);
        let Some((kc, shift)) = km.lookup(key_to_keysym(k)) else { return };
        if down {
            if shift {
                if let Some(sc) = km.shift_code {
                    let _ = x.conn.xtest_fake_input(KEY_PRESS_EVENT, sc, CURRENT_TIME, NONE, 0, 0, 0);
                }
            }
            let _ = x.conn.xtest_fake_input(KEY_PRESS_EVENT, kc, CURRENT_TIME, NONE, 0, 0, 0);
        } else {
            let _ = x.conn.xtest_fake_input(KEY_RELEASE_EVENT, kc, CURRENT_TIME, NONE, 0, 0, 0);
            if shift {
                if let Some(sc) = km.shift_code {
                    let _ = x.conn.xtest_fake_input(KEY_RELEASE_EVENT, sc, CURRENT_TIME, NONE, 0, 0, 0);
                }
            }
        }
        let _ = x.conn.flush();
    }

    fn wheel(&self, delta: i32) {
        if delta == 0 {
            return;
        }
        let Some(x) = self.x11.get() else { return };
        let btn = if delta > 0 { 4 } else { 5 };
        let steps = (delta.abs() / 120).max(1);
        for _ in 0..steps {
            let _ = x.conn.xtest_fake_input(BUTTON_PRESS_EVENT, btn, CURRENT_TIME, NONE, 0, 0, 0);
            let _ = x.conn.xtest_fake_input(BUTTON_RELEASE_EVENT, btn, CURRENT_TIME, NONE, 0, 0, 0);
        }
        let _ = x.conn.flush();
    }

    fn cursor(&self) -> PxPoint {
        let Some(x) = self.x11.get() else {
            return PxPoint { x: 0, y: 0 };
        };
        x.conn
            .query_pointer(x.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| PxPoint { x: r.root_x as i32, y: r.root_y as i32 })
            .unwrap_or(PxPoint { x: 0, y: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::{key_to_keysym, KeyMap, KEYSYM_SHIFT_L};
    use crate::core::types::Key;

    #[test]
    fn maps_keys_to_keysyms() {
        assert_eq!(key_to_keysym(Key::Backspace), 0xff08);
        assert_eq!(key_to_keysym(Key::Delete), 0xffff);
        assert_eq!(key_to_keysym(Key::Enter), 0xff0d);
        assert_eq!(key_to_keysym(Key::Escape), 0xff1b);
        assert_eq!(key_to_keysym(Key::Control), 0xffe3);
        assert_eq!(key_to_keysym(Key::Char('\n')), 0xff0d);
        assert_eq!(key_to_keysym(Key::Char('\t')), 0xff09);
        assert_eq!(key_to_keysym(Key::Char('a')), b'a' as u32);
        assert_eq!(key_to_keysym(Key::Char('1')), b'1' as u32);
        assert_eq!(key_to_keysym(Key::Char('é')), 0x0100_00e9);
    }

    #[test]
    fn keymap_resolves_unshifted_shifted_and_uppercase() {
        let syms = vec![
            b'a' as u32, b'A' as u32,
            b'1' as u32, b'!' as u32,
            b'z' as u32, 0,
            KEYSYM_SHIFT_L, 0,
        ];
        let km = KeyMap::from_raw(38, 2, syms);
        assert_eq!(km.shift_code, Some(41));
        assert_eq!(km.lookup(b'a' as u32), Some((38, false)));
        assert_eq!(km.lookup(b'!' as u32), Some((39, true)));
        assert_eq!(km.lookup(b'Z' as u32), Some((40, true)));
        assert_eq!(km.lookup(b'?' as u32), None);
    }
}
