//! Rendering PDF pages into RGBA buffers.

use pdf_oxide::geometry::Rect;
use pdf_oxide::rendering::RenderOptions;

use super::open::Document;

/// A rendered page: raw premultiplied RGBA8888 pixels, row-major, top-left origin.
pub struct PageImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Premultiplied RGBA8888 pixels; `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// Error rendering a page.
#[derive(Debug)]
pub struct RenderError {
    inner: pdf_oxide::error::Error,
}

impl From<pdf_oxide::error::Error> for RenderError {
    fn from(inner: pdf_oxide::error::Error) -> Self {
        Self { inner }
    }
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "failed to render page: {}", self.inner)
    }
}

impl std::error::Error for RenderError {}

/// Render `page_index` of `doc` at `scale` (1.0 = 72 dpi) into an RGBA buffer.
///
/// Scale is quantized to the nearest integer dpi (`scale * 72`, rounded).
/// Scales that round to 0 dpi or less (e.g. values ≤ 0) clamp to 1 dpi,
/// as does `f32::NAN` (`f32::max` returns the non-NaN operand).
pub fn render_page(
    doc: &Document,
    page_index: usize,
    scale: f32,
) -> Result<PageImage, RenderError> {
    let options = RenderOptions::with_dpi(dpi_for_scale(scale)).as_raw();
    let image = pdf_oxide::rendering::render_page(doc.pdf(), page_index, &options)?;
    Ok(PageImage {
        width: image.width,
        height: image.height,
        rgba: image.data,
    })
}

/// The (width, height) in pixels that `render_page` produces for
/// `page_index` at `scale`, without rendering the pixels. Owns the render's
/// size pipeline: the /CropBox∩/MediaBox box (falling back to the media
/// box), the /Rotate turn, the `dpi_for_scale` quantization, and `ceil`.
/// A page that cannot be inspected (bad index) reports `(0, 0)`: the
/// render would fail too, so no placeholder image ever lands for it.
pub fn rendered_size(doc: &Document, page_index: usize, scale: f32) -> (u32, u32) {
    let Some(page) = doc.pdf().get_page_info(page_index).ok() else {
        return (0, 0);
    };
    let rect = render_box(&page.media_box, page.crop_box.as_ref());
    let (width, height) = rotated_extent(&rect, page.rotation);
    let factor = dpi_for_scale(scale) as f32 / 72.0;
    (
        (width * factor).ceil() as u32,
        (height * factor).ceil() as u32,
    )
}

/// Convert a render scale to the nearest integer dpi pdf_oxide accepts.
fn dpi_for_scale(scale: f32) -> u32 {
    (scale * 72.0).round().max(1.0) as u32
}

/// The /CropBox∩/MediaBox box pdf_oxide renders: the crop box clamped to the
/// media box, falling back to the media box when there is no crop box or the
/// two do not overlap. Mirrors pdf_oxide's `page_render_box`.
pub(crate) fn render_box(media: &Rect, crop: Option<&Rect>) -> Rect {
    let Some(crop) = crop else {
        return *media;
    };
    let x0 = crop.x.max(media.x);
    let y0 = crop.y.max(media.y);
    let x1 = (crop.x + crop.width).min(media.x + media.width);
    let y1 = (crop.y + crop.height).min(media.y + media.height);
    if x1 <= x0 || y1 <= y0 {
        return *media;
    }
    Rect::from_points(x0, y0, x1, y1)
}

/// The (width, height) of `rect` in points after its /Rotate turn: a 90° or
/// 270° turn swaps the axes. Mirrors pdf_oxide's `rotated_page_extent`.
pub(crate) fn rotated_extent(rect: &Rect, rotation: i32) -> (f32, f32) {
    match rotation.rem_euclid(360) {
        90 | 270 => (rect.height, rect.width),
        _ => (rect.width, rect.height),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::core::open::open_document;

    fn fixture_path() -> PathBuf {
        crate::core::fixtures_dir().join("sample.pdf")
    }

    #[test]
    fn render_page_size() {
        let doc = open_document(&fixture_path()).expect("fixture opens");
        // The fixture page is 612x792 pt; at scale 1.0 (72 dpi) that is 612x792 px.
        let image = render_page(&doc, 0, 1.0).expect("page renders");
        assert_eq!(image.width, 612);
        assert_eq!(image.height, 792);
        assert_eq!(image.rgba.len(), 612 * 792 * 4);
    }

    #[test]
    fn render_page_size_at_page_scale() {
        let doc = open_document(&fixture_path()).expect("fixture opens");
        // The main pane renders at the user's zoom (default 2.0, task
        // 059), which quantizes to 144 dpi: 612x792 pt becomes
        // 1224x1584 px. app.rs's `page_sizes_fixture` pins the same
        // size for the placeholders, so the layout does not jump when a
        // render lands.
        let image = render_page(&doc, 0, 2.0).expect("page renders");
        assert_eq!(image.width, 1224);
        assert_eq!(image.height, 1584);
        assert_eq!(image.rgba.len(), 1224 * 1584 * 4);
    }

    #[test]
    fn render_bad_index() {
        let doc = open_document(&fixture_path()).expect("fixture opens");
        assert!(render_page(&doc, 99, 1.0).is_err());
    }

    #[test]
    fn render_box_without_crop_is_media() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        assert_eq!(render_box(&media, None), media);
    }

    #[test]
    fn render_box_clamps_crop_to_media() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        // A crop box that extends past the media box is clamped to it.
        let crop = Rect::from_points(-10.0, -10.0, 700.0, 900.0);
        let rect = render_box(&media, Some(&crop));
        assert_eq!((rect.width, rect.height), (612.0, 792.0));
    }

    #[test]
    fn render_box_overlapping_crop() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        let crop = Rect::from_points(100.0, 100.0, 400.0, 500.0);
        let rect = render_box(&media, Some(&crop));
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (100.0, 100.0, 300.0, 400.0)
        );
    }

    #[test]
    fn render_box_disjoint_crop_falls_back_to_media() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        // A crop box that does not overlap the media box renders nothing, so
        // fall back to the media box.
        let crop = Rect::from_points(1000.0, 1000.0, 1100.0, 1100.0);
        assert_eq!(render_box(&media, Some(&crop)), media);
    }

    #[test]
    fn rotated_extent_swaps_axes_on_quarter_turns() {
        let rect = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        assert_eq!(rotated_extent(&rect, 0), (612.0, 792.0));
        assert_eq!(rotated_extent(&rect, 90), (792.0, 612.0));
        assert_eq!(rotated_extent(&rect, 180), (612.0, 792.0));
        assert_eq!(rotated_extent(&rect, 270), (792.0, 612.0));
        // /Rotate -90 is legal and means 270.
        assert_eq!(rotated_extent(&rect, -90), (792.0, 612.0));
    }
}
