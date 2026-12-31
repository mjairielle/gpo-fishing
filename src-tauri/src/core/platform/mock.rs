#[cfg(any(test, feature = "ocr-none", target_os = "android"))]
pub struct NoOcr;

#[cfg(any(test, feature = "ocr-none", target_os = "android"))]
impl super::Ocr for NoOcr {
    fn available(&self) -> bool {
        false
    }
    fn read(&self, _frame: &crate::core::types::Frame) -> super::Result<String> {
        Err(super::PlatformError::OcrUnavailable)
    }
}

#[cfg(test)]
use std::collections::VecDeque;

#[cfg(test)]
use parking_lot::Mutex;

#[cfg(test)]
use super::{Capture, GameWindow, Input, Ocr, PlatformError, Result};

#[cfg(test)]
use crate::core::types::{Frame, Key, MouseButton, PxPoint, PxRect, WindowInfo};

#[cfg(test)]
#[derive(Default)]
pub struct MockWindow {
    pub info: Mutex<Option<WindowInfo>>,
}

#[cfg(test)]
impl GameWindow for MockWindow {
    fn find(&self) -> Option<WindowInfo> {
        *self.info.lock()
    }
    fn focus(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct ScriptedCapture {
    pub frames: Mutex<VecDeque<Frame>>,
    pub last: Mutex<Option<Frame>>,
}

#[cfg(test)]
impl ScriptedCapture {
    pub fn push(&self, f: Frame) {
        self.frames.lock().push_back(f);
    }
}

#[cfg(test)]
impl Capture for ScriptedCapture {
    fn grab(&self, _rect: PxRect) -> Result<Frame> {
        let mut q = self.frames.lock();
        if let Some(f) = q.pop_front() {
            *self.last.lock() = Some(f.clone());
            return Ok(f);
        }
        self.last
            .lock()
            .clone()
            .ok_or_else(|| PlatformError::Capture("no frames".into()))
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    Move(PxPoint),
    Button(MouseButton, bool),
    Key(Key, bool),
    Wheel(i32),
}

#[cfg(test)]
#[derive(Default)]
pub struct RecordingInput {
    pub events: Mutex<Vec<InputEvent>>,
    pub pos: Mutex<PxPoint>,
}

#[cfg(test)]
impl Input for RecordingInput {
    fn move_to(&self, p: PxPoint) {
        *self.pos.lock() = p;
        self.events.lock().push(InputEvent::Move(p));
    }
    fn button(&self, b: MouseButton, down: bool) {
        self.events.lock().push(InputEvent::Button(b, down));
    }
    fn key(&self, k: Key, down: bool) {
        self.events.lock().push(InputEvent::Key(k, down));
    }
    fn wheel(&self, delta: i32) {
        self.events.lock().push(InputEvent::Wheel(delta));
    }
    fn cursor(&self) -> PxPoint {
        *self.pos.lock()
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct ScriptedOcr {
    pub texts: Mutex<VecDeque<String>>,
}

#[cfg(test)]
impl Ocr for ScriptedOcr {
    fn available(&self) -> bool {
        true
    }
    fn read(&self, _frame: &Frame) -> Result<String> {
        Ok(self.texts.lock().pop_front().unwrap_or_default())
    }
}
