//! Pixel storage modes and brightness.

/// How a canvas stores its pixels, chosen once at startup from the device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    /// One gray byte per pixel.
    #[default]
    Gray8,
    /// Four bytes per pixel, R, G, B and an alpha that is always 255.
    Color32,
}

/// Perceptual brightness of an (opaque) RGB pixel. Grays map to themselves.
#[inline]
pub fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8) as u8
}
