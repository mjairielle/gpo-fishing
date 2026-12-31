use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct PxPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct PxRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PxRect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn to_rel(&self, base: &PxRect) -> RelRect {
        RelRect {
            x: (self.x - base.x) as f32 / base.w.max(1) as f32,
            y: (self.y - base.y) as f32 / base.h.max(1) as f32,
            w: self.w as f32 / base.w.max(1) as f32,
            h: self.h as f32 / base.h.max(1) as f32,
        }
    }
}

impl PxPoint {
    pub fn to_rel(&self, base: &PxRect) -> RelPoint {
        RelPoint {
            x: (self.x - base.x) as f32 / base.w.max(1) as f32,
            y: (self.y - base.y) as f32 / base.h.max(1) as f32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct RelPoint {
    pub x: f32,
    pub y: f32,
}

impl RelPoint {
    pub fn to_px(&self, base: &PxRect) -> PxPoint {
        PxPoint {
            x: base.x + (self.x * base.w as f32).round() as i32,
            y: base.y + (self.y * base.h as f32).round() as i32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct RelRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RelRect {
    pub fn to_px(&self, base: &PxRect) -> PxRect {
        PxRect {
            x: base.x + (self.x * base.w as f32).round() as i32,
            y: base.y + (self.y * base.h as f32).round() as i32,
            w: (self.w * base.w as f32).round().max(1.0) as i32,
            h: (self.h * base.h as f32).round().max(1.0) as i32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    #[inline]
    pub fn within(&self, r: u8, g: u8, b: u8, tol: u8) -> bool {
        self.r.abs_diff(r) <= tol && self.g.abs_diff(g) <= tol && self.b.abs_diff(b) <= tol
    }
}

#[derive(Debug, Clone, Default)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Frame {
    pub fn new(w: usize, h: usize, rgba: Vec<u8>) -> Self {
        debug_assert_eq!(rgba.len(), w * h * 4);
        Self { w, h, rgba }
    }

    #[inline]
    pub fn px(&self, x: usize, y: usize) -> (u8, u8, u8) {
        let i = (y * self.w + x) * 4;
        (self.rgba[i], self.rgba[i + 1], self.rgba[i + 2])
    }

    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Frame {
        let x1 = (x + w).min(self.w);
        let y1 = (y + h).min(self.h);
        let cw = x1.saturating_sub(x);
        let ch = y1.saturating_sub(y);
        let mut out = Vec::with_capacity(cw * ch * 4);
        for row in y..y1 {
            let s = (row * self.w + x) * 4;
            out.extend_from_slice(&self.rgba[s..s + cw * 4]);
        }
        Frame { w: cw, h: ch, rgba: out }
    }

    pub fn downscale(&self, max_dim: usize) -> Frame {
        let longest = self.w.max(self.h);
        if longest <= max_dim || longest == 0 {
            return self.clone();
        }
        let factor = longest.div_ceil(max_dim);
        let nw = (self.w / factor).max(1);
        let nh = (self.h / factor).max(1);
        let mut out = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            let sy = y * factor;
            for x in 0..nw {
                let i = (sy * self.w + x * factor) * 4;
                out.extend_from_slice(&self.rgba[i..i + 4]);
            }
        }
        Frame { w: nw, h: nh, rgba: out }
    }

    pub fn average_hash(&self) -> u64 {
        if self.w == 0 || self.h == 0 {
            return 0;
        }
        let mut cells = [0u32; 64];
        let mut counts = [0u32; 64];
        for y in 0..self.h {
            let cy = y * 8 / self.h;
            for x in 0..self.w {
                let cx = x * 8 / self.w;
                let (r, g, b) = self.px(x, y);
                let i = cy * 8 + cx;
                cells[i] += (r as u32 + g as u32 + b as u32) / 3;
                counts[i] += 1;
            }
        }
        let mut avg = 0u64;
        let mut vals = [0u32; 64];
        for i in 0..64 {
            vals[i] = cells[i].checked_div(counts[i]).unwrap_or(0);
            avg += vals[i] as u64;
        }
        let mean = (avg / 64) as u32;
        let mut hash = 0u64;
        for (i, v) in vals.iter().enumerate() {
            if *v > mean {
                hash |= 1 << i;
            }
        }
        hash
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub client: PxRect,
    pub is_foreground: bool,
    pub visible: bool,
    pub dpi: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Delete,
    Enter,
    Escape,
    Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AndroidPermissions {
    pub overlay: bool,
    pub accessibility: bool,
    pub capture: bool,
    pub hud_visible: bool,
}

#[cfg(any(test, target_os = "android"))]
pub fn crop_rgba_strided(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    row_stride: usize,
    pixel_stride: usize,
    rect: PxRect,
) -> Option<Vec<u8>> {
    if rect.is_empty() || src_w == 0 || src_h == 0 || pixel_stride < 3 {
        return None;
    }
    let dst_w = rect.w as usize;
    let dst_h = rect.h as usize;
    let mut out = vec![0u8; dst_w * dst_h * 4];
    let x0 = rect.x.max(0) as usize;
    let y0 = rect.y.max(0) as usize;
    let x1 = rect.right().clamp(0, src_w as i32) as usize;
    let y1 = rect.bottom().clamp(0, src_h as i32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return Some(out);
    }
    let ox = (x0 as i32 - rect.x) as usize;
    let oy = (y0 as i32 - rect.y) as usize;
    for y in y0..y1 {
        let row_base = y.checked_mul(row_stride)?;
        let dst_row = (oy + (y - y0)) * dst_w * 4;
        for x in x0..x1 {
            let s = row_base.checked_add(x.checked_mul(pixel_stride)?)?;
            if s + 3 > src.len() {
                return None;
            }
            let d = dst_row + (ox + (x - x0)) * 4;
            out[d] = src[s];
            out[d + 1] = src[s + 1];
            out[d + 2] = src[s + 2];
            out[d + 3] = 255;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{crop_rgba_strided, PxRect};

    #[test]
    fn crop_rgba_handles_row_stride_and_clamping() {
        let src_w = 2;
        let src_h = 2;
        let row_stride = 12;
        let mut src = vec![99u8; row_stride * src_h];
        src[0..4].copy_from_slice(&[10, 20, 30, 0]);
        src[4..8].copy_from_slice(&[40, 50, 60, 0]);
        src[12..16].copy_from_slice(&[70, 80, 90, 0]);
        src[16..20].copy_from_slice(&[100, 110, 120, 0]);

        let rect = PxRect { x: -1, y: 1, w: 3, h: 2 };
        let out = crop_rgba_strided(&src, src_w, src_h, row_stride, 4, rect).expect("cropped");
        assert_eq!(out.len(), 3 * 2 * 4);
        assert_eq!(&out[0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[4..8], &[70, 80, 90, 255]);
        assert_eq!(&out[8..12], &[100, 110, 120, 255]);
        assert_eq!(&out[12..24], &[0u8; 12]);
    }

    #[test]
    fn crop_rgba_rejects_empty_and_short_buffers() {
        assert!(crop_rgba_strided(&[], 0, 0, 0, 4, PxRect { x: 0, y: 0, w: 2, h: 2 }).is_none());
        assert!(crop_rgba_strided(&[0u8; 4], 2, 1, 8, 4, PxRect { x: 0, y: 0, w: 2, h: 1 }).is_none());
        assert!(crop_rgba_strided(&[0u8; 16], 2, 2, 8, 4, PxRect { x: 0, y: 0, w: 0, h: 2 }).is_none());
    }
}
