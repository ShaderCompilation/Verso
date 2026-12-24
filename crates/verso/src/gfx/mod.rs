//! Drawing: the canvas, text and icons. The canvas pixel buffer, highlights
//! and oriented copies come from `verso_core::gfx`; text and icons stay here.

mod icons;
mod text;

pub use icons::{Icon, IconRenderer};
#[cfg(test)]
pub use text::shown_start;
pub use text::styled::{SpanStyle, StyledBlock, StyledPagination, StyledParagraph, StyledSpan, StyledWordHit};
pub use text::{Family, HAlign, TextRenderer, TextStyle, Weight};
#[allow(unused_imports)]
pub use verso_core::gfx::{Canvas, Color, RotateScratch, Tint, highlight_gray};

/// Saves an 8-bit grayscale image as a PNG.
#[cfg(feature = "desktop")]
pub fn save_gray_png(path: &std::path::Path, width: u32, height: u32, gray: &[u8]) -> anyhow::Result<()> {
    image::save_buffer(path, gray, width, height, image::ColorType::L8)?;
    Ok(())
}

/// Saves an RGBA image (alpha ignored) as an RGB PNG.
#[cfg(feature = "desktop")]
pub fn save_rgba_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> anyhow::Result<()> {
    let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    image::save_buffer(path, &rgb, width, height, image::ColorType::Rgb8)?;
    Ok(())
}
