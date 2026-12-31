use crate::core::platform::{Capture, PlatformError, Result};
use crate::core::types::{Frame, PxRect};

pub struct AndroidCapture;

impl Capture for AndroidCapture {
    fn grab(&self, rect: PxRect) -> Result<Frame> {
        if rect.is_empty() {
            return Err(PlatformError::Capture("empty rect".into()));
        }
        let expected = (rect.w as usize) * (rect.h as usize) * 4;
        let buf = super::grab_rgba(rect.x, rect.y, rect.w, rect.h)?;
        if buf.len() != expected {
            return Err(PlatformError::Capture(format!(
                "unexpected image size: {} != {}",
                buf.len(),
                expected
            )));
        }
        Ok(Frame::new(rect.w as usize, rect.h as usize, buf))
    }
}
