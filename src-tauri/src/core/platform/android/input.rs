use std::sync::atomic::{AtomicI32, Ordering};

use crate::core::platform::Input;
use crate::core::types::{Key, MouseButton, PxPoint};

#[derive(Default)]
pub struct AndroidInput {
    pos_x: AtomicI32,
    pos_y: AtomicI32,
}

impl Input for AndroidInput {
    fn move_to(&self, p: PxPoint) {
        self.pos_x.store(p.x, Ordering::Relaxed);
        self.pos_y.store(p.y, Ordering::Relaxed);
    }

    fn button(&self, b: MouseButton, down: bool) {
        if b != MouseButton::Left {
            return;
        }
        let x = self.pos_x.load(Ordering::Relaxed);
        let y = self.pos_y.load(Ordering::Relaxed);
        super::set_touch_hold(x, y, down);
    }

    fn key(&self, _k: Key, _down: bool) {}

    fn wheel(&self, _delta: i32) {}

    fn cursor(&self) -> PxPoint {
        PxPoint {
            x: self.pos_x.load(Ordering::Relaxed),
            y: self.pos_y.load(Ordering::Relaxed),
        }
    }
}
