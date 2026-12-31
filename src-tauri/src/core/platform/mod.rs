use std::sync::Arc;

use crate::core::types::{Frame, Key, MouseButton, PxPoint, PxRect, WindowInfo};

pub mod mock;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "android")]
pub mod android;

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("game window not found")]
    WindowNotFound,
    #[error("capture failed: {0}")]
    Capture(String),
    #[error("ocr unavailable")]
    OcrUnavailable,
    #[error("ocr failed: {0}")]
    Ocr(String),
    #[error("input failed: {0}")]
    Input(String),
}

pub type Result<T> = std::result::Result<T, PlatformError>;

pub trait GameWindow: Send + Sync {
    fn find(&self) -> Option<WindowInfo>;
    fn focus(&self) -> bool;
}

pub trait Capture: Send + Sync {
    fn grab(&self, rect: PxRect) -> Result<Frame>;
}

pub trait Input: Send + Sync {
    fn move_to(&self, p: PxPoint);
    fn button(&self, b: MouseButton, down: bool);
    fn key(&self, k: Key, down: bool);
    fn wheel(&self, delta: i32);
    fn cursor(&self) -> PxPoint;
}

pub trait Ocr: Send + Sync {
    fn available(&self) -> bool;
    fn read(&self, frame: &Frame) -> Result<String>;
}

#[derive(Clone)]
pub struct Platform {
    pub window: Arc<dyn GameWindow>,
    pub capture: Arc<dyn Capture>,
    pub input: Arc<dyn Input>,
    pub ocr: Arc<dyn Ocr>,
}

#[cfg(target_os = "linux")]
pub fn build() -> Platform {
    let x11 = Arc::new(linux::X11::new());
    Platform {
        window: Arc::new(linux::window::X11Window::new(Arc::clone(&x11))),
        capture: Arc::new(linux::capture::X11Capture::new(Arc::clone(&x11))),
        input: Arc::new(linux::input::X11Input::new(x11)),
        ocr: build_ocr(),
    }
}

#[cfg(target_os = "android")]
pub fn build() -> Platform {
    Platform {
        window: Arc::new(android::window::AndroidWindow),
        capture: Arc::new(android::capture::AndroidCapture),
        input: Arc::new(android::input::AndroidInput::default()),
        ocr: Arc::new(mock::NoOcr),
    }
}

#[cfg(all(target_os = "linux", not(feature = "ocr-none")))]
fn build_ocr() -> Arc<dyn Ocr> {
    Arc::new(linux::ocr::TesseractOcr::new())
}

#[cfg(all(target_os = "linux", feature = "ocr-none"))]
fn build_ocr() -> Arc<dyn Ocr> {
    Arc::new(mock::NoOcr)
}
