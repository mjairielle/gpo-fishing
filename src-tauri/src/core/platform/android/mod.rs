use std::sync::OnceLock;

use jni::objects::{GlobalRef, JByteArray, JClass, JIntArray, JString, JValue};
use jni::sys::jfloat;
use jni::{JNIEnv, JavaVM};
use tauri::{AppHandle, Emitter, Manager};

use crate::app::AppState;
use crate::commands::{self, OverlayCommit, OverlayTarget, RegionsCommit};
use crate::core::platform::PlatformError;
use crate::core::types::{AndroidPermissions, RelPoint, RelRect};

pub mod capture;
pub mod input;
pub mod window;

static JVM: OnceLock<JavaVM> = OnceLock::new();
static BRIDGE_CLASS: OnceLock<GlobalRef> = OnceLock::new();
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

pub fn set_app_handle(app: AppHandle) {
    let _ = APP_HANDLE.set(app);
    emit_perms();
}

fn with_bridge<T>(f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<T>) -> Option<T> {
    let vm = JVM.get()?;
    let bridge = BRIDGE_CLASS.get()?;
    let mut env = vm.attach_current_thread().ok()?;
    let class = <&JClass>::from(bridge.as_obj());
    match f(&mut env, class) {
        Ok(val) => Some(val),
        Err(e) => {
            let _ = env.exception_clear();
            tracing::warn!("jni call failed: {e}");
            None
        }
    }
}

pub fn emit_perms() {
    if let Some(app) = APP_HANDLE.get() {
        let _ = app.emit("android:perms", permissions());
    }
}

pub fn screen_info() -> Option<(i32, i32, u32, bool, bool)> {
    with_bridge(|env, class| {
        let obj = env.call_static_method(class, "getScreenInfo", "()[I", &[])?.l()?;
        if obj.is_null() {
            return Ok(None);
        }
        let arr = JIntArray::from(obj);
        let mut buf = [0i32; 5];
        env.get_int_array_region(&arr, 0, &mut buf)?;
        Ok(Some((buf[0], buf[1], buf[2].max(0) as u32, buf[3] != 0, buf[4] != 0)))
    })
    .flatten()
}

pub fn grab_rgba(x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u8>, PlatformError> {
    let res = with_bridge(|env, class| {
        let obj = env
            .call_static_method(
                class,
                "grabRgba",
                "(IIII)[B",
                &[JValue::Int(x), JValue::Int(y), JValue::Int(w), JValue::Int(h)],
            )?
            .l()?;
        if obj.is_null() {
            return Ok(None);
        }
        let arr = JByteArray::from(obj);
        let bytes = env.convert_byte_array(&arr)?;
        Ok(Some(bytes))
    })
    .flatten();
    res.ok_or_else(|| PlatformError::Capture("screen capture unavailable".into()))
}

pub fn set_touch_hold(x: i32, y: i32, down: bool) {
    let _ = with_bridge(|env, class| {
        env.call_static_method(
            class,
            "setTouchHold",
            "(IIZ)V",
            &[JValue::Int(x), JValue::Int(y), JValue::Bool(u8::from(down))],
        )?;
        Ok(())
    });
}

pub fn permissions() -> AndroidPermissions {
    with_bridge(|env, class| {
        let obj = env.call_static_method(class, "getPermissions", "()[I", &[])?.l()?;
        if obj.is_null() {
            return Ok(AndroidPermissions::default());
        }
        let arr = JIntArray::from(obj);
        let mut buf = [0i32; 4];
        env.get_int_array_region(&arr, 0, &mut buf)?;
        Ok(AndroidPermissions {
            overlay: buf[0] != 0,
            accessibility: buf[1] != 0,
            capture: buf[2] != 0,
            hud_visible: buf[3] != 0,
        })
    })
    .unwrap_or_default()
}

pub fn request_overlay() {
    let _ = with_bridge(|env, class| {
        env.call_static_method(class, "requestOverlayPermission", "()V", &[])?;
        Ok(())
    });
}

pub fn open_accessibility() {
    let _ = with_bridge(|env, class| {
        env.call_static_method(class, "openAccessibilitySettings", "()V", &[])?;
        Ok(())
    });
}

pub fn open_app_info() {
    let _ = with_bridge(|env, class| {
        env.call_static_method(class, "openAppInfoSettings", "()V", &[])?;
        Ok(())
    });
}

pub fn request_capture() {
    let _ = with_bridge(|env, class| {
        env.call_static_method(class, "requestCapturePermission", "()V", &[])?;
        Ok(())
    });
}

pub fn launch_roblox() -> bool {
    with_bridge(|env, class| {
        Ok(env.call_static_method(class, "launchRoblox", "()Z", &[])?.z()?)
    })
    .unwrap_or(false)
}

pub fn set_hud_visible(visible: bool) {
    let _ = with_bridge(|env, class| {
        env.call_static_method(class, "setHudVisible", "(Z)V", &[JValue::Bool(u8::from(visible))])?;
        Ok(())
    });
}

pub fn update_hud(label: &str, active: bool, fish: u32) {
    let _ = with_bridge(|env, class| {
        let jlabel = env.new_string(label)?;
        env.call_static_method(
            class,
            "updateHud",
            "(Ljava/lang/String;ZI)V",
            &[JValue::Object(&jlabel), JValue::Bool(u8::from(active)), JValue::Int(fish as i32)],
        )?;
        Ok(())
    });
}

pub fn open_single_picker(target: &str, is_region: bool, x: f32, y: f32, w: f32, h: f32) -> bool {
    with_bridge(|env, class| {
        let jtarget = env.new_string(target)?;
        Ok(env
            .call_static_method(
                class,
                "openSinglePicker",
                "(Ljava/lang/String;ZFFFF)Z",
                &[
                    JValue::Object(&jtarget),
                    JValue::Bool(u8::from(is_region)),
                    JValue::Float(x),
                    JValue::Float(y),
                    JValue::Float(w),
                    JValue::Float(h),
                ],
            )?
            .z()?)
    })
    .unwrap_or(false)
}

pub fn open_regions_picker(bar: RelRect, drop: RelRect) -> bool {
    with_bridge(|env, class| {
        Ok(env
            .call_static_method(
                class,
                "openRegionsPicker",
                "(FFFFFFFF)Z",
                &[
                    JValue::Float(bar.x),
                    JValue::Float(bar.y),
                    JValue::Float(bar.w),
                    JValue::Float(bar.h),
                    JValue::Float(drop.x),
                    JValue::Float(drop.y),
                    JValue::Float(drop.w),
                    JValue::Float(drop.h),
                ],
            )?
            .z()?)
    })
    .unwrap_or(false)
}

pub fn close_picker() {
    let _ = with_bridge(|env, class| {
        env.call_static_method(class, "closePicker", "()V", &[])?;
        Ok(())
    });
}

fn parse_target(s: &str) -> Option<OverlayTarget> {
    serde_json::from_str(&format!("\"{s}\"")).ok()
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeInit(
    env: JNIEnv<'_>,
    class: JClass<'_>,
) {
    if let Ok(vm) = env.get_java_vm() {
        let _ = JVM.set(vm);
    }
    if let Ok(gref) = env.new_global_ref(class) {
        let _ = BRIDGE_CLASS.set(gref);
    }
    emit_perms();
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnHudToggle(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            app.state::<AppState>().bot.toggle();
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnHudStop(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            app.state::<AppState>().bot.stop();
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnHudEditRegions(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            if let Err(e) = commands::open_regions_editor(&app) {
                tracing::warn!("regions editor: {e}");
            }
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnOverlayCommitRegion(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    target: JString<'_>,
    x: jfloat,
    y: jfloat,
    w: jfloat,
    h: jfloat,
) {
    let Ok(name) = env.get_string(&target) else { return };
    let name: String = name.into();
    let Some(t) = parse_target(&name) else { return };
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            let commit = OverlayCommit { target: t, region: Some(RelRect { x, y, w, h }), point: None };
            if let Err(e) = commands::apply_overlay_commit(&app, commit) {
                tracing::warn!("overlay commit region: {e}");
            }
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnOverlayCommitPoint(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    target: JString<'_>,
    x: jfloat,
    y: jfloat,
) {
    let Ok(name) = env.get_string(&target) else { return };
    let name: String = name.into();
    let Some(t) = parse_target(&name) else { return };
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            let commit = OverlayCommit { target: t, region: None, point: Some(RelPoint { x, y }) };
            if let Err(e) = commands::apply_overlay_commit(&app, commit) {
                tracing::warn!("overlay commit point: {e}");
            }
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnOverlayCommitRegions(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    bx: jfloat,
    by: jfloat,
    bw: jfloat,
    bh: jfloat,
    dx: jfloat,
    dy: jfloat,
    dw: jfloat,
    dh: jfloat,
) {
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            let commit = RegionsCommit {
                bar: RelRect { x: bx, y: by, w: bw, h: bh },
                drop: RelRect { x: dx, y: dy, w: dw, h: dh },
            };
            if let Err(e) = commands::apply_regions_commit(&app, commit) {
                tracing::warn!("overlay commit regions: {e}");
            }
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnOverlayCancel(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(app) = APP_HANDLE.get().cloned() {
        std::thread::spawn(move || {
            crate::windows::hide_overlay(&app);
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_arielldev_gpo_1autofish_NativeBridge_nativeOnPermsChanged(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    emit_perms();
}
