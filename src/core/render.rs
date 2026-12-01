//! Rendering PDF pages into RGBA buffers.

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

/// Convert a render scale to the nearest integer dpi pdf_oxide accepts.
fn dpi_for_scale(scale: f32) -> u32 {
    (scale * 72.0).round().max(1.0) as u32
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
        // The main pane renders at PAGE_SCALE (2.0, src/ui/mod.rs), which
        // quantizes to 144 dpi: 612x792 pt becomes 1224x1584 px. main.rs's
        // `page_sizes_fixture` pins the same size for the placeholders, so
        // the layout does not jump when a render lands.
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
}
