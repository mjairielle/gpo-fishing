use std::sync::Arc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::app::AppState;
use crate::config::{import_legacy, Settings};
use crate::core::types::{AndroidPermissions, PxPoint, PxRect, RelPoint, RelRect, WindowInfo};
use crate::core::vision;
use crate::events::{BotState, Stats};
#[cfg(desktop)]
use crate::hotkeys;
use crate::windows;

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub state: BotState,
    pub paused: bool,
    pub stats: Stats,
    pub roblox: Option<WindowInfo>,
    pub ocr_available: bool,
    pub settings: Settings,
    pub version: String,
    pub platform: &'static str,
    pub android_perms: Option<AndroidPermissions>,
}

#[tauri::command]
pub fn snapshot(app: AppHandle, st: State<'_, AppState>) -> Snapshot {
    #[cfg(target_os = "android")]
    let (platform, android_perms) = ("android", Some(crate::core::platform::android::permissions()));
    #[cfg(not(target_os = "android"))]
    let (platform, android_perms) = ("linux", None);

    Snapshot {
        state: st.bot.state(),
        paused: st.bot.is_paused(),
        stats: st.bot.ctx().session.lock().stats(),
        roblox: *st.roblox.read(),
        ocr_available: st.platform.ocr.available(),
        settings: st.settings.read().clone(),
        version: app.package_info().version.to_string(),
        platform,
        android_perms,
    }
}

#[tauri::command]
pub fn bot_start(st: State<'_, AppState>) {
    let bot = Arc::clone(&st.bot);
    std::thread::spawn(move || bot.start());
}

#[tauri::command]
pub fn bot_pause(st: State<'_, AppState>) {
    let bot = Arc::clone(&st.bot);
    std::thread::spawn(move || bot.pause());
}

#[tauri::command]
pub fn bot_stop(st: State<'_, AppState>) {
    let bot = Arc::clone(&st.bot);
    std::thread::spawn(move || bot.stop());
}

#[tauri::command]
pub fn bot_toggle(st: State<'_, AppState>) {
    let bot = Arc::clone(&st.bot);
    std::thread::spawn(move || bot.toggle());
}

#[tauri::command]
pub fn settings_get(st: State<'_, AppState>) -> Settings {
    st.settings.read().clone()
}

pub fn save_settings(app: &AppHandle, st: &AppState, mut settings: Settings) -> Result<(), String> {
    let (hotkeys_changed, hud_changed) = {
        let cur = st.settings.read();
        settings.ui.panel_offset = cur.ui.panel_offset;
        settings.ui.panel_size = cur.ui.panel_size;
        (cur.hotkeys != settings.hotkeys, cur.ui.hud_visible != settings.ui.hud_visible || cur.ui.hud_offset != settings.ui.hud_offset)
    };
    *st.settings.write() = settings.clone();
    st.store.save(&settings).map_err(|e| e.to_string())?;
    #[cfg(desktop)]
    if hotkeys_changed {
        hotkeys::register(app, &settings.hotkeys)?;
    }
    #[cfg(not(desktop))]
    let _ = hotkeys_changed;
    if hud_changed {
        windows::reposition(app);
    }
    let _ = app.emit("settings:changed", &settings);
    Ok(())
}

#[tauri::command]
pub fn settings_set(app: AppHandle, st: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    save_settings(&app, &st, settings)
}

#[tauri::command]
pub fn settings_reset(app: AppHandle, st: State<'_, AppState>) -> Result<Settings, String> {
    let s = Settings::default();
    settings_set(app, st, s.clone())?;
    Ok(s)
}

#[tauri::command]
pub fn preset_list(st: State<'_, AppState>) -> Vec<String> {
    st.store.list_presets()
}

#[tauri::command]
pub fn preset_save(st: State<'_, AppState>, name: String) -> Result<(), String> {
    st.store.save_preset(&name, &st.settings.read()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preset_load(app: AppHandle, st: State<'_, AppState>, name: String) -> Result<Settings, String> {
    let s = st.store.load_preset(&name).map_err(|e| e.to_string())?;
    settings_set(app, st, s.clone())?;
    Ok(s)
}

#[tauri::command]
pub fn preset_delete(st: State<'_, AppState>, name: String) -> Result<(), String> {
    st.store.delete_preset(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn legacy_import(app: AppHandle, st: State<'_, AppState>, json: String) -> Result<Settings, String> {
    let rect = st.roblox.read().map(|w| w.client).ok_or("Open Roblox first so coordinates can be converted")?;
    let s = import_legacy(&json, rect).map_err(|e| e.to_string())?;
    settings_set(app, st, s.clone())?;
    Ok(s)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OverlayTarget {
    BarRegion,
    DropRegion,
    FishingPoint,
    Purchase1,
    Purchase2,
    Purchase3,
    Fruit1,
    Fruit2,
    Bait1,
    Bait2,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverlaySession {
    pub target: OverlayTarget,
    pub roblox: PxRect,
    pub overlay_origin: PxPoint,
    pub region: Option<RelRect>,
    pub point: Option<RelPoint>,
}

#[tauri::command]
pub fn overlay_open(app: AppHandle, st: State<'_, AppState>, target: OverlayTarget) -> Result<OverlaySession, String> {
    #[cfg(target_os = "android")]
    {
        if !crate::core::platform::android::permissions().overlay {
            return Err("Enable 'Display over other apps' permission first".into());
        }
        let s = st.settings.read();
        let (region, point) = match target {
            OverlayTarget::BarRegion => (Some(s.regions.bar), None),
            OverlayTarget::DropRegion => (Some(s.regions.drop), None),
            OverlayTarget::FishingPoint => (None, Some(s.points.fishing)),
            OverlayTarget::Purchase1 => (None, s.points.purchase[0]),
            OverlayTarget::Purchase2 => (None, s.points.purchase[1]),
            OverlayTarget::Purchase3 => (None, s.points.purchase[2]),
            OverlayTarget::Fruit1 => (None, s.points.fruit[0]),
            OverlayTarget::Fruit2 => (None, s.points.fruit[1]),
            OverlayTarget::Bait1 => (None, s.points.bait[0]),
            OverlayTarget::Bait2 => (None, s.points.bait[1]),
        };
        drop(s);
        let is_region = matches!(target, OverlayTarget::BarRegion | OverlayTarget::DropRegion);
        let target_str = serde_json::to_string(&target).map_err(|e| e.to_string())?.trim_matches('"').to_string();
        let (x, y, w, h) = if is_region {
            let r = region.unwrap_or(RelRect { x: 0.35, y: 0.3, w: 0.25, h: 0.3 });
            (r.x, r.y, r.w, r.h)
        } else {
            let p = point.unwrap_or(RelPoint { x: 0.5, y: 0.5 });
            (p.x, p.y, 0.0, 0.0)
        };
        windows::pause_for_overlay(&app);
        crate::core::platform::android::launch_roblox();
        if !crate::core::platform::android::open_single_picker(&target_str, is_region, x, y, w, h) {
            windows::hide_overlay(&app);
            return Err("Failed to open overlay picker".into());
        }
        let roblox = st.roblox.read().map(|w| w.client).unwrap_or(PxRect { x: 0, y: 0, w: 1920, h: 1080 });
        let session = OverlaySession { target, roblox, overlay_origin: PxPoint { x: 0, y: 0 }, region, point };
        *st.overlay_session.lock() = Some(serde_json::json!({ "kind": "single", "session": session }));
        return Ok(session);
    }

    #[cfg(not(target_os = "android"))]
    {
        let roblox = st.roblox.read().map(|w| w.client).ok_or("Roblox window not found")?;
        let origin = windows::show_overlay(&app, roblox, true)?;
        let s = st.settings.read();
        let (region, point) = match target {
            OverlayTarget::BarRegion => (Some(s.regions.bar), None),
            OverlayTarget::DropRegion => (Some(s.regions.drop), None),
            OverlayTarget::FishingPoint => (None, Some(s.points.fishing)),
            OverlayTarget::Purchase1 => (None, s.points.purchase[0]),
            OverlayTarget::Purchase2 => (None, s.points.purchase[1]),
            OverlayTarget::Purchase3 => (None, s.points.purchase[2]),
            OverlayTarget::Fruit1 => (None, s.points.fruit[0]),
            OverlayTarget::Fruit2 => (None, s.points.fruit[1]),
            OverlayTarget::Bait1 => (None, s.points.bait[0]),
            OverlayTarget::Bait2 => (None, s.points.bait[1]),
        };
        let session = OverlaySession { target, roblox, overlay_origin: origin, region, point };
        *st.overlay_session.lock() = Some(serde_json::json!({ "kind": "single", "session": session }));
        if let Some(o) = app.get_webview_window("overlay") {
            let _ = o.emit("overlay:session", &session);
        }
        Ok(session)
    }
}

#[derive(Debug, Deserialize)]
pub struct OverlayCommit {
    pub target: OverlayTarget,
    pub region: Option<RelRect>,
    pub point: Option<RelPoint>,
}

pub fn apply_overlay_commit(app: &AppHandle, commit: OverlayCommit) -> Result<Settings, String> {
    let st = app.state::<AppState>();
    let mut s = st.settings.read().clone();
    match commit.target {
        OverlayTarget::BarRegion => s.regions.bar = commit.region.ok_or("region required")?,
        OverlayTarget::DropRegion => s.regions.drop = commit.region.ok_or("region required")?,
        OverlayTarget::FishingPoint => s.points.fishing = commit.point.ok_or("point required")?,
        OverlayTarget::Purchase1 => s.points.purchase[0] = commit.point,
        OverlayTarget::Purchase2 => s.points.purchase[1] = commit.point,
        OverlayTarget::Purchase3 => s.points.purchase[2] = commit.point,
        OverlayTarget::Fruit1 => s.points.fruit[0] = commit.point,
        OverlayTarget::Fruit2 => s.points.fruit[1] = commit.point,
        OverlayTarget::Bait1 => s.points.bait[0] = commit.point,
        OverlayTarget::Bait2 => s.points.bait[1] = commit.point,
    }
    windows::hide_overlay(app);
    save_settings(app, &st, s.clone())?;
    Ok(s)
}

#[tauri::command]
pub fn overlay_commit(app: AppHandle, commit: OverlayCommit) -> Result<Settings, String> {
    apply_overlay_commit(&app, commit)
}

#[tauri::command]
pub fn overlay_cancel(app: AppHandle) {
    windows::hide_overlay(&app);
}

#[derive(Debug, Clone, Serialize)]
pub struct RegionsSession {
    pub roblox: PxRect,
    pub bar: RelRect,
    pub drop: RelRect,
}

pub fn open_regions_editor(app: &AppHandle) -> Result<RegionsSession, String> {
    let st = app.state::<AppState>();
    #[cfg(target_os = "android")]
    {
        if !crate::core::platform::android::permissions().overlay {
            return Err("Enable 'Display over other apps' permission first".into());
        }
        let s = st.settings.read();
        let (bar, drop_r) = (s.regions.bar, s.regions.drop);
        drop(s);
        windows::pause_for_overlay(app);
        crate::core::platform::android::launch_roblox();
        if !crate::core::platform::android::open_regions_picker(bar, drop_r) {
            windows::hide_overlay(app);
            return Err("Failed to open regions editor".into());
        }
        let roblox = st.roblox.read().map(|w| w.client).unwrap_or(PxRect { x: 0, y: 0, w: 1920, h: 1080 });
        let session = RegionsSession { roblox, bar, drop: drop_r };
        *st.overlay_session.lock() = Some(serde_json::json!({ "kind": "regions", "session": session }));
        return Ok(session);
    }

    #[cfg(not(target_os = "android"))]
    {
        let roblox = st.roblox.read().map(|w| w.client).ok_or("Roblox window not found")?;
        windows::show_overlay(app, roblox, true)?;
        let s = st.settings.read();
        let session = RegionsSession { roblox, bar: s.regions.bar, drop: s.regions.drop };
        drop(s);
        *st.overlay_session.lock() = Some(serde_json::json!({ "kind": "regions", "session": session }));
        if let Some(o) = app.get_webview_window("overlay") {
            let _ = o.emit("overlay:regions", &session);
        }
        Ok(session)
    }
}

#[tauri::command]
pub fn overlay_pending(st: State<'_, AppState>) -> Option<serde_json::Value> {
    st.overlay_session.lock().clone()
}

#[tauri::command]
pub fn overlay_open_regions(app: AppHandle) -> Result<RegionsSession, String> {
    open_regions_editor(&app)
}

#[derive(Debug, Deserialize)]
pub struct RegionsCommit {
    pub bar: RelRect,
    pub drop: RelRect,
}

pub fn apply_regions_commit(app: &AppHandle, commit: RegionsCommit) -> Result<Settings, String> {
    let st = app.state::<AppState>();
    let mut s = st.settings.read().clone();
    s.regions.bar = commit.bar;
    s.regions.drop = commit.drop;
    windows::hide_overlay(app);
    save_settings(app, &st, s.clone())?;
    Ok(s)
}

#[tauri::command]
pub fn overlay_commit_regions(app: AppHandle, commit: RegionsCommit) -> Result<Settings, String> {
    apply_regions_commit(&app, commit)
}

#[tauri::command]
pub fn panel_placement_changed(app: AppHandle) {
    windows::save_panel_placement(&app);
}

#[derive(Debug, Serialize)]
pub struct RegionPreview {
    pub width: usize,
    pub height: usize,
    pub png_base64: String,
    pub confidence: vision::Confidence,
    pub reading: Option<vision::Reading>,
}

#[tauri::command]
pub async fn region_preview(st: State<'_, AppState>, region: RelRect, max_dim: Option<u32>) -> Result<RegionPreview, String> {
    let roblox = st.roblox.read().map(|w| w.client).ok_or("Roblox window not found")?;
    let capture = st.platform.capture.clone();
    let palette = st.settings.read().fishing.palette;
    let max_dim = max_dim.unwrap_or(320) as usize;
    blocking(move || {
        let frame = capture.grab(region.to_px(&roblox)).map_err(|e| e.to_string())?;
        let confidence = vision::confidence(&frame, &palette);
        let reading = vision::read(&frame, &palette);
        let small = frame.downscale(max_dim);
        let png = encode_png(&small)?;
        Ok(RegionPreview { width: frame.w, height: frame.h, png_base64: png, confidence, reading })
    })
    .await
}

#[derive(Debug, Serialize)]
pub struct OcrTest {
    pub text: String,
    pub drop: Option<crate::core::fruit::DropInfo>,
    pub spawn: Option<crate::core::fruit::SpawnInfo>,
}

#[tauri::command]
pub async fn ocr_test(st: State<'_, AppState>) -> Result<OcrTest, String> {
    let roblox = st.roblox.read().map(|w| w.client).ok_or("Roblox window not found")?;
    let region = st.settings.read().regions.drop;
    let lex = st.settings.read().lexicon.clone();
    let platform = st.platform.clone();
    blocking(move || {
        if !platform.ocr.available() {
            #[cfg(target_os = "android")]
            return Err("OCR is not supported on Android yet".into());
            #[cfg(not(target_os = "android"))]
            return Err("Tesseract OCR is not installed (run: sudo apt install tesseract-ocr)".into());
        }
        let frame = platform.capture.grab(region.to_px(&roblox)).map_err(|e| e.to_string())?;
        let text = platform.ocr.read(&frame).map_err(|e| e.to_string())?;
        Ok(OcrTest {
            drop: crate::core::fruit::detect_drop(&lex, &text),
            spawn: crate::core::fruit::detect_spawn(&lex, &text),
            text,
        })
    })
    .await
}

#[tauri::command]
pub async fn webhook_test(st: State<'_, AppState>) -> Result<(), String> {
    let wh = st.webhook.clone();
    blocking(move || wh.test()).await
}

#[tauri::command]
pub async fn detect_bar_region(st: State<'_, AppState>) -> Result<RelRect, String> {
    let roblox = st.roblox.read().map(|w| w.client).ok_or("Roblox window not found")?;
    let capture = st.platform.capture.clone();
    let palette = st.settings.read().fishing.palette;
    blocking(move || {
        let frame = capture.grab(roblox).map_err(|e| e.to_string())?;
        let bbox = vision::find_bar(&frame, &palette)
            .ok_or("No fishing bar visible. Cast your line, wait for the bar, then try again.")?;
        let pad_x = (bbox.w() as f32 * 0.35).ceil() as i32;
        let pad_y = (bbox.h() as f32 * 0.15).ceil() as i32;
        let px = PxRect {
            x: roblox.x + bbox.x0 as i32 - pad_x,
            y: roblox.y + bbox.y0 as i32 - pad_y,
            w: bbox.w() as i32 + pad_x * 2,
            h: bbox.h() as i32 + pad_y * 2,
        };
        Ok(px.to_rel(&roblox))
    })
    .await
}

#[tauri::command]
pub fn hud_set_offset(app: AppHandle, st: State<'_, AppState>, offset: RelPoint) -> Result<(), String> {
    let mut s = st.settings.read().clone();
    s.ui.hud_offset = offset;
    settings_set(app, st, s)
}

#[tauri::command]
pub fn hud_toggle(app: AppHandle, st: State<'_, AppState>) -> Result<bool, String> {
    let mut s = st.settings.read().clone();
    s.ui.hud_visible = !s.ui.hud_visible;
    let v = s.ui.hud_visible;
    settings_set(app.clone(), st, s)?;
    windows::set_hud_visible(&app, v);
    Ok(v)
}

#[tauri::command]
pub fn panel_show(app: AppHandle, st: State<'_, AppState>) {
    st.panel_requested.store(true, std::sync::atomic::Ordering::SeqCst);
    windows::show_panel(&app);
}

#[tauri::command]
pub fn panel_toggle(app: AppHandle) {
    windows::toggle_panel(&app);
}

#[tauri::command]
pub fn panel_hide(app: AppHandle) {
    windows::hide_panel(&app);
}

#[tauri::command]
pub fn panel_visible(app: AppHandle) -> bool {
    windows::panel_visible(&app)
}

#[tauri::command]
pub fn guide_open(app: AppHandle) -> Result<(), String> {
    windows::show_guide(&app)
}

#[tauri::command]
pub fn guide_hide(app: AppHandle) {
    windows::hide_guide(&app);
}

#[tauri::command]
pub fn app_quit(app: AppHandle, st: State<'_, AppState>) {
    st.bot.stop();
    app.exit(0);
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if url.starts_with('/') {
        app.opener().open_path(url, None::<&str>).map_err(|e| e.to_string())
    } else {
        app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn data_dir(st: State<'_, AppState>) -> String {
    st.store.dir().display().to_string()
}

#[tauri::command]
pub fn android_permissions() -> AndroidPermissions {
    #[cfg(target_os = "android")]
    {
        crate::core::platform::android::permissions()
    }
    #[cfg(not(target_os = "android"))]
    {
        AndroidPermissions::default()
    }
}

#[tauri::command]
pub fn android_request_overlay() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        crate::core::platform::android::request_overlay();
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Android only".into())
    }
}

#[tauri::command]
pub fn android_open_accessibility() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        crate::core::platform::android::open_accessibility();
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Android only".into())
    }
}

#[tauri::command]
pub fn android_open_app_info() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        crate::core::platform::android::open_app_info();
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Android only".into())
    }
}

#[tauri::command]
pub fn android_request_capture() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        crate::core::platform::android::request_capture();
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Android only".into())
    }
}

#[tauri::command]
pub fn android_launch_roblox() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        if crate::core::platform::android::launch_roblox() {
            Ok(())
        } else {
            Err("Roblox app not found (com.roblox.client)".into())
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Android only".into())
    }
}

#[tauri::command]
pub fn android_hud_show(app: AppHandle, st: State<'_, AppState>, visible: bool) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        if visible && !crate::core::platform::android::permissions().overlay {
            return Err("Enable 'Display over other apps' permission first".into());
        }
        let mut s = st.settings.read().clone();
        s.ui.hud_visible = visible;
        save_settings(&app, &st, s)?;
        crate::core::platform::android::set_hud_visible(visible);
        crate::core::platform::android::emit_perms();
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, st, visible);
        Err("Android only".into())
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn encode_png(frame: &crate::core::types::Frame) -> Result<String, String> {
    use base64::Engine;
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::NoFilter,
    )
    .write_image(&frame.rgba, frame.w as u32, frame.h as u32, image::ExtendedColorType::Rgba8)
    .map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(out))
}
