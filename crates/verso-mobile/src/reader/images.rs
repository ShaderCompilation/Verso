//! Image inspection: hit-testing a page pixel against the displayed page's
//! image rectangles and decoding the picture for the phone's viewer. Replies
//! from an old request, page or layout are dropped.

use verso_core::document::thread::ImageRequest;
use verso_core::document::{MAX_IMAGE_PIXELS, ViewerImage, ViewerPixels};
use verso_core::geom::Point;

use super::types::{ReaderEvent, ReaderImage};
use super::{Phase, Session};

#[derive(Default)]
pub(super) struct ImageState {
    pending: Option<ImageRequest>,
    next_id: u64,
}

impl Session {
    /// Asks the book thread for the image under page pixel `(x, y)` on the
    /// displayed page. Only pictures at least 8 mm across or down count;
    /// smaller ones are inline icons and letters. False when there is none.
    pub(super) fn inspect_image_at(&mut self, x: i32, y: i32) -> bool {
        if self.phase != Phase::Open || self.laying_out {
            return false;
        }
        let Some(page) = self.shown.as_ref().filter(|page| page.generation == self.cache.generation) else {
            return false;
        };
        let min = (self.screen.dpi as f32 * 8.0 / 25.4).round() as i32;
        let p = Point::new(x, y);
        let Some(image) = (page.image_rects.iter().enumerate())
            .filter(|(_, r)| (r.w >= min || r.h >= min) && r.contains(p))
            .min_by_key(|(_, r)| i64::from(r.w) * i64::from(r.h))
            .map(|(i, _)| i)
        else {
            return false;
        };
        let (generation, number) = (page.generation, page.number);
        self.images.next_id += 1;
        let request = ImageRequest { generation, page: number, image, id: self.images.next_id };
        self.images.pending = Some(request);
        self.send(verso_core::document::thread::Command::Image(request));
        true
    }

    /// The book thread's decoded image, dropped when its request, page or
    /// generation is stale.
    pub(super) fn receive_image(&mut self, request: ImageRequest, result: Result<ViewerImage, String>) {
        if self.images.pending.take_if(|pending| *pending == request).is_none() {
            return;
        }
        if self.phase != Phase::Open || self.laying_out {
            return;
        }
        let shown = self.shown.as_ref().is_some_and(|page| {
            page.generation == request.generation
                && page.number == request.page
                && page.generation == self.cache.generation
        });
        if !shown || self.selection.active() {
            return;
        }
        match result.and_then(to_reader_image) {
            Ok(image) => self.events.push(ReaderEvent::Image { image }),
            Err(detail) => {
                log::warn!("image: {detail}");
                self.events.push(ReaderEvent::ImageFailed { detail });
            }
        }
    }

    /// Drops an image request in flight when the page or layout changes.
    pub(super) fn cancel_pending_image(&mut self) {
        self.images.pending = None;
    }
}

fn to_reader_image(image: ViewerImage) -> Result<ReaderImage, String> {
    let ViewerImage { width, height, pixels } = image;
    if width == 0 || height == 0 {
        return Err(format!("empty image {width}x{height}"));
    }
    let count =
        (width as usize).checked_mul(height as usize).ok_or_else(|| format!("image size overflow {width}x{height}"))?;
    if count > MAX_IMAGE_PIXELS as usize {
        return Err(format!("image {width}x{height} is larger than the viewer allows"));
    }
    let rgba_len = count.checked_mul(4).ok_or_else(|| format!("image RGBA overflow {width}x{height}"))?;
    let rgba = match pixels {
        ViewerPixels::Gray8(gray) => {
            if gray.len() != count {
                return Err(format!("gray image {width}x{height} has {} bytes", gray.len()));
            }
            let mut rgba = Vec::with_capacity(rgba_len);
            for gray in gray {
                rgba.extend_from_slice(&[gray, gray, gray, 255]);
            }
            rgba
        }
        ViewerPixels::Rgb8(rgb) => {
            let rgb_len = count.checked_mul(3).ok_or_else(|| format!("image RGB overflow {width}x{height}"))?;
            if rgb.len() != rgb_len {
                return Err(format!("RGB image {width}x{height} has {} bytes", rgb.len()));
            }
            let mut rgba = Vec::with_capacity(rgba_len);
            for &pixel in rgb.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
            rgba
        }
    };
    Ok(ReaderImage { width, height, rgba })
}
