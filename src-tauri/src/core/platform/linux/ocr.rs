use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};

use crate::core::platform::{Ocr, PlatformError, Result};
use crate::core::types::Frame;

#[derive(Default)]
pub struct TesseractOcr {
    available: OnceLock<bool>,
}

impl TesseractOcr {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Ocr for TesseractOcr {
    fn available(&self) -> bool {
        *self.available.get_or_init(|| {
            let ok = Command::new("tesseract")
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                tracing::warn!("tesseract-ocr not found; fruit detection disabled");
            }
            ok
        })
    }

    fn read(&self, frame: &Frame) -> Result<String> {
        if !self.available() {
            return Err(PlatformError::OcrUnavailable);
        }
        if frame.w < 8 || frame.h < 8 {
            return Ok(String::new());
        }
        let mut png = Vec::new();
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::NoFilter)
            .write_image(&frame.rgba, frame.w as u32, frame.h as u32, ExtendedColorType::Rgba8)
            .map_err(|e| PlatformError::Ocr(e.to_string()))?;
        let mut child = Command::new("tesseract")
            .args(["stdin", "stdout", "-l", "eng", "--psm", "6"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| PlatformError::Ocr(e.to_string()))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&png)
                .map_err(|e| PlatformError::Ocr(e.to_string()))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| PlatformError::Ocr(e.to_string()))?;
        if !out.status.success() {
            return Err(PlatformError::Ocr(format!("tesseract exited with {}", out.status)));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}
