use std::sync::OnceLock;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

pub mod capture;
pub mod input;
pub mod ocr;
pub mod window;

pub struct Atoms {
    pub net_client_list_stacking: Atom,
    pub net_client_list: Atom,
    pub net_active_window: Atom,
    pub net_wm_name: Atom,
    pub net_wm_pid: Atom,
    pub net_wm_state: Atom,
    pub net_wm_state_hidden: Atom,
    pub net_wm_user_time: Atom,
    pub net_wm_user_time_window: Atom,
    pub net_wm_desktop: Atom,
    pub net_current_desktop: Atom,
}

pub struct X11Conn {
    pub conn: RustConnection,
    pub root: Window,
    pub root_size: (i32, i32),
    pub atoms: Atoms,
}

pub struct X11 {
    inner: OnceLock<Option<X11Conn>>,
}

impl X11 {
    pub fn new() -> Self {
        Self { inner: OnceLock::new() }
    }

    pub fn get(&self) -> Option<&X11Conn> {
        self.inner
            .get_or_init(|| match connect() {
                Ok(conn) => Some(conn),
                Err(e) => {
                    tracing::warn!("X11 connection unavailable: {e}");
                    None
                }
            })
            .as_ref()
    }
}

impl Default for X11 {
    fn default() -> Self {
        Self::new()
    }
}

fn intern(conn: &RustConnection, name: &str) -> Result<Atom, String> {
    Ok(conn
        .intern_atom(false, name.as_bytes())
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?
        .atom)
}

fn connect() -> Result<X11Conn, String> {
    let (conn, screen_num) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let screen = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| "missing X11 screen".to_string())?;
    let root = screen.root;
    let root_size = (screen.width_in_pixels as i32, screen.height_in_pixels as i32);
    let atoms = Atoms {
        net_client_list_stacking: intern(&conn, "_NET_CLIENT_LIST_STACKING")?,
        net_client_list: intern(&conn, "_NET_CLIENT_LIST")?,
        net_active_window: intern(&conn, "_NET_ACTIVE_WINDOW")?,
        net_wm_name: intern(&conn, "_NET_WM_NAME")?,
        net_wm_pid: intern(&conn, "_NET_WM_PID")?,
        net_wm_state: intern(&conn, "_NET_WM_STATE")?,
        net_wm_state_hidden: intern(&conn, "_NET_WM_STATE_HIDDEN")?,
        net_wm_user_time: intern(&conn, "_NET_WM_USER_TIME")?,
        net_wm_user_time_window: intern(&conn, "_NET_WM_USER_TIME_WINDOW")?,
        net_wm_desktop: intern(&conn, "_NET_WM_DESKTOP")?,
        net_current_desktop: intern(&conn, "_NET_CURRENT_DESKTOP")?,
    };
    Ok(X11Conn { conn, root, root_size, atoms })
}
