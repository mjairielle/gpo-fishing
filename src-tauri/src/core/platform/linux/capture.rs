use std::sync::Arc;

use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};

use crate::core::platform::{Capture, PlatformError, Result};
use crate::core::types::{Frame, PxRect};

use super::{X11, X11Conn};

pub struct X11Capture {
    x11: Arc<X11>,
}

impl X11Capture {
    pub fn new(x11: Arc<X11>) -> Self {
        Self { x11 }
    }
}

pub(crate) fn bgra_to_rgba_in_place(buf: &mut [u8]) {
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
}

pub(crate) fn blit_clamped_bgra(
    src: &[u8],
    cw: usize,
    ch: usize,
    dst_w: usize,
    dst_h: usize,
    ox: usize,
    oy: usize,
) -> Vec<u8> {
    let mut dst = vec![0u8; dst_w * dst_h * 4];
    for row in 0..ch {
        let s = row * cw * 4;
        let d = ((oy + row) * dst_w + ox) * 4;
        for (dp, sp) in dst[d..d + cw * 4]
            .chunks_exact_mut(4)
            .zip(src[s..s + cw * 4].chunks_exact(4))
        {
            dp[0] = sp[2];
            dp[1] = sp[1];
            dp[2] = sp[0];
            dp[3] = 255;
        }
    }
    dst
}

fn grab_with_bounds(x: &X11Conn, rect: PxRect, rw: i32, rh: i32) -> Result<Frame> {
    let cx0 = rect.x.clamp(0, rw);
    let cy0 = rect.y.clamp(0, rh);
    let cx1 = rect.right().clamp(0, rw);
    let cy1 = rect.bottom().clamp(0, rh);
    let cw = cx1 - cx0;
    let ch = cy1 - cy0;
    if cw <= 0 || ch <= 0 {
        return Err(PlatformError::Capture("rect outside screen".into()));
    }
    let reply = x
        .conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            x.root,
            cx0 as i16,
            cy0 as i16,
            cw as u16,
            ch as u16,
            u32::MAX,
        )
        .map_err(|e| PlatformError::Capture(e.to_string()))?
        .reply()
        .map_err(|e| PlatformError::Capture(e.to_string()))?;
    let expected = (cw as usize) * (ch as usize) * 4;
    if reply.data.len() != expected {
        return Err(PlatformError::Capture(format!(
            "unexpected image size: {} != {}",
            reply.data.len(),
            expected
        )));
    }
    let buf = if cw == rect.w && ch == rect.h {
        let mut b = reply.data;
        bgra_to_rgba_in_place(&mut b);
        b
    } else {
        blit_clamped_bgra(
            &reply.data,
            cw as usize,
            ch as usize,
            rect.w as usize,
            rect.h as usize,
            (cx0 - rect.x) as usize,
            (cy0 - rect.y) as usize,
        )
    };
    Ok(Frame::new(rect.w as usize, rect.h as usize, buf))
}

impl Capture for X11Capture {
    fn grab(&self, rect: PxRect) -> Result<Frame> {
        if rect.is_empty() {
            return Err(PlatformError::Capture("empty rect".into()));
        }
        let x = self
            .x11
            .get()
            .ok_or_else(|| PlatformError::Capture("X11 unavailable".into()))?;
        if let Ok(frame) = grab_with_bounds(x, rect, x.root_size.0, x.root_size.1) {
            return Ok(frame);
        }
        let geom = x
            .conn
            .get_geometry(x.root)
            .map_err(|e| PlatformError::Capture(e.to_string()))?
            .reply()
            .map_err(|e| PlatformError::Capture(e.to_string()))?;
        grab_with_bounds(x, rect, geom.width as i32, geom.height as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::{bgra_to_rgba_in_place, blit_clamped_bgra};

    #[test]
    fn swaps_bgra_to_rgba_and_sets_opaque_alpha() {
        let mut buf = vec![10, 20, 30, 0, 1, 2, 3, 128];
        bgra_to_rgba_in_place(&mut buf);
        assert_eq!(buf, vec![30, 20, 10, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn blits_clamped_subrect_at_offset() {
        let src = vec![10, 20, 30, 0, 40, 50, 60, 0];
        let out = blit_clamped_bgra(&src, 2, 1, 3, 2, 1, 1);
        assert_eq!(out.len(), 3 * 2 * 4);
        assert_eq!(&out[0..12], &[0u8; 12]);
        assert_eq!(&out[12..16], &[0, 0, 0, 0]);
        assert_eq!(&out[16..24], &[30, 20, 10, 255, 60, 50, 40, 255]);
    }
}
