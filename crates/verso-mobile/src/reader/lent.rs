//! A picture lent to Kotlin: `LentPixels` owns a drawn page's or area's buffer
//! and gives its address, so the only copy made is the one into the bitmap.
//!
//! - **Owned.** The object holds the buffer itself or a share of it, so evicting
//!   the page, closing the reader and ending the book thread all leave it alone.
//!   Nothing can write to it either: the pool a buffer is drawn from gets it back
//!   only when the last share is dropped.
//! - **Checked.** `new` refuses a buffer too short for the size it is given, so an
//!   address is never handed out for more bytes than there are.
//! - **Off the bridge thread.** Kotlin reads and frees it on the thread that
//!   copies. It has no way back to the session, so that needs no lock of it.

use std::sync::Arc;

use verso_core::document::thread::{Page, PixelBuf};

/// Who keeps the pixels in memory.
pub(super) enum Owner {
    /// A page the cache may hold too.
    Page(Arc<Page>),
    /// A drawn area, a zoomed page's view, or a page drawn over for this one use.
    Buffer(Arc<PixelBuf>),
}

/// A picture's opaque RGBA rows, without padding, for Kotlin to copy into a
/// bitmap. Close it right after: a page is about 10 MB, and the next one is
/// drawn into the same memory.
#[derive(uniffi::Object)]
pub struct LentPixels {
    width: u32,
    height: u32,
    owner: Owner,
}

impl LentPixels {
    /// `None` when `owner` has fewer bytes than `width` by `height` pixels take.
    pub(super) fn new(width: u32, height: u32, owner: Owner) -> Option<Arc<Self>> {
        let lent = Self { width, height, owner };
        let needed = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4));
        let len = lent.bytes().len();
        if needed.is_none_or(|needed| needed == 0 || needed > len) {
            log::error!("a picture of {width}x{height} has only {len} bytes");
            return None;
        }
        Some(Arc::new(lent))
    }

    fn bytes(&self) -> &[u8] {
        match &self.owner {
            Owner::Page(page) => &page.pixels,
            Owner::Buffer(pixels) => pixels,
        }
    }

    /// The picture's own bytes; an area's buffer may be longer.
    #[cfg(test)]
    pub(super) fn rgba(&self) -> &[u8] {
        &self.bytes()[..self.width as usize * self.height as usize * 4]
    }
}

#[uniffi::export]
impl LentPixels {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Where the pixels lie in this process, `width * height * 4` bytes of them,
    /// valid and unchanged while this object lives.
    pub fn address(&self) -> u64 {
        self.bytes().as_ptr() as u64
    }
}
