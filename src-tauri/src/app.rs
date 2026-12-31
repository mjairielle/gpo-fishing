use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{unbounded, Receiver, Sender};
use parking_lot::{Mutex, RwLock};
use tauri::{AppHandle, Emitter};
#[cfg(desktop)]
use tauri::Manager;

use crate::bot::Bot;
use crate::config::{Settings, Store};
use crate::core::platform::{self, Platform};
use crate::core::types::WindowInfo;
use crate::events::BotEvent;
use crate::webhook::WebhookQueue;
use crate::windows;
#[cfg(desktop)]
use crate::{hotkeys, tray};

pub struct AppState {
    pub platform: Platform,
    pub settings: Arc<RwLock<Settings>>,
    pub roblox: Arc<RwLock<Option<WindowInfo>>>,
    pub store: Arc<Store>,
    pub bot: Arc<Bot>,
    pub webhook: Arc<WebhookQueue>,
    pub overlay_session: Mutex<Option<serde_json::Value>>,
    pub resume_after_overlay: AtomicBool,
    pub panel_requested: AtomicBool,
    events_tx: Sender<BotEvent>,
    events_rx: Mutex<Option<Receiver<BotEvent>>>,
}

#[cfg(not(target_os = "android"))]
pub fn data_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("gpo-autofish")
}

pub fn build_state(dir: PathBuf) -> AppState {
    let _ = std::fs::create_dir_all(&dir);
    init_logging(&dir);

    let store = Arc::new(Store::new(dir));
    let settings = Arc::new(RwLock::new(store.load()));
    let platform = platform::build();
    let roblox = Arc::new(RwLock::new(platform.window.find()));
    let webhook = WebhookQueue::start(Arc::clone(&settings));
    let (tx, rx) = unbounded::<BotEvent>();
    let bot = Bot::new(platform.clone(), Arc::clone(&settings), Arc::clone(&roblox), tx.clone(), Arc::clone(&webhook), Arc::clone(&store));

    AppState {
        platform,
        settings,
        roblox,
        store,
        bot,
        webhook,
        overlay_session: Mutex::new(None),
        resume_after_overlay: AtomicBool::new(false),
        panel_requested: AtomicBool::new(false),
        events_tx: tx,
        events_rx: Mutex::new(Some(rx)),
    }
}

pub fn setup(app: &AppHandle, st: &AppState) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "android")]
    crate::core::platform::android::set_app_handle(app.clone());

    if let Some(rx) = st.events_rx.lock().take() {
        spawn_event_forwarder(app.clone(), rx);
    }
    spawn_roblox_watcher(st.platform.clone(), Arc::clone(&st.roblox), st.events_tx.clone());

    #[cfg(desktop)]
    {
        spawn_panel_fallback(app.clone());
        tray::build(app)?;
        if let Err(e) = hotkeys::register(app, &st.settings.read().hotkeys) {
            tracing::warn!("hotkeys: {e}");
        }
    }

    windows::init(app);
    let freed = st.store.purge_trace_frames();
    if freed > 0 {
        tracing::info!("Removed {} MB of old reel frames", freed / 1_000_000);
    }
    tracing::info!("GPO Autofish started");
    Ok(())
}

fn init_logging(dir: &std::path::Path) {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};
    let file = tracing_appender::rolling::daily(dir.join("logs"), "gpo-autofish.log");
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(file).with_ansi(false))
        .with(fmt::layer().with_writer(std::io::stderr))
        .try_init();
}

#[cfg(target_os = "android")]
fn hud_state_label(s: crate::events::BotState) -> &'static str {
    use crate::events::BotState;
    match s {
        BotState::Stopped => "Idle",
        BotState::WaitingForRoblox => "Waiting",
        BotState::InitialSetup => "Setting up",
        BotState::Casting => "Casting",
        BotState::WaitingForBite => "Waiting bite",
        BotState::Tracking => "Reeling",
        BotState::PostCatch => "Checking",
        BotState::Purchasing => "Buying",
        BotState::StoringFruit => "Storing",
        BotState::Recovering => "Recovering",
        BotState::Paused => "Paused",
    }
}

fn spawn_event_forwarder(app: AppHandle, rx: Receiver<BotEvent>) {
    std::thread::Builder::new()
        .name("event-forwarder".into())
        .spawn(move || {
            #[cfg(target_os = "android")]
            let (mut hud_label, mut hud_active, mut hud_fish) = ("Idle", false, 0u32);
            for ev in rx.iter() {
                let _ = app.emit(ev.channel(), &ev);
                match &ev {
                    BotEvent::State { state, .. } => {
                        #[cfg(desktop)]
                        tray::update(&app, *state);
                        #[cfg(target_os = "android")]
                        {
                            hud_label = hud_state_label(*state);
                            hud_active = state.is_active();
                            crate::core::platform::android::update_hud(hud_label, hud_active, hud_fish);
                        }
                    }
                    #[cfg(target_os = "android")]
                    BotEvent::Stats(stats) => {
                        hud_fish = stats.fish;
                        crate::core::platform::android::update_hud(hud_label, hud_active, hud_fish);
                    }
                    BotEvent::Roblox(info) => windows::on_roblox_changed(&app, *info),
                    _ => {}
                }
            }
        })
        .expect("spawn event forwarder");
}

#[cfg(desktop)]
fn spawn_panel_fallback(app: AppHandle) {
    std::thread::Builder::new()
        .name("panel-fallback".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(8));
            let st = app.state::<AppState>();
            if !st.panel_requested.load(std::sync::atomic::Ordering::SeqCst) {
                tracing::warn!("frontend did not report ready; showing panel anyway");
                windows::show_panel(&app);
            }
        })
        .expect("spawn panel fallback");
}

fn spawn_roblox_watcher(platform: Platform, roblox: Arc<RwLock<Option<WindowInfo>>>, tx: Sender<BotEvent>) {
    std::thread::Builder::new()
        .name("roblox-watcher".into())
        .spawn(move || {
            let mut last: Option<WindowInfo> = None;
            let mut first = true;
            let mut unfocused_ticks = 0u32;
            loop {
                let mut now = platform.window.find();
                let lost_focus = matches!((last, now), (Some(l), Some(n)) if l.is_foreground && !n.is_foreground && l.client == n.client && l.visible == n.visible);
                if lost_focus {
                    unfocused_ticks += 1;
                    if unfocused_ticks < 4 {
                        now = last;
                    }
                } else {
                    unfocused_ticks = 0;
                }
                if first || now != last {
                    first = false;
                    *roblox.write() = now;
                    let _ = tx.send(BotEvent::Roblox(now));
                    last = now;
                }
                std::thread::sleep(Duration::from_millis(if now.is_some() { 50 } else { 500 }));
            }
        })
        .expect("spawn roblox watcher");
}
