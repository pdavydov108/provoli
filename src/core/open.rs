//! Opening PDF documents.

use std::path::Path;

use pdf_oxide::document::PdfDocument;

/// A PDF document opened from disk.
pub struct Document {
    pdf: PdfDocument,
}

impl Document {
    /// Number of pages in the document.
    pub fn page_count(&self) -> Result<usize, OpenError> {
        Ok(self.pdf.page_count()?)
    }

    /// The underlying pdf_oxide document, for use by other core modules.
    pub(crate) fn pdf(&self) -> &PdfDocument {
        &self.pdf
    }
}

/// Error opening a PDF document.
#[derive(Debug)]
pub struct OpenError {
    inner: pdf_oxide::error::Error,
}

impl From<pdf_oxide::error::Error> for OpenError {
    fn from(inner: pdf_oxide::error::Error) -> Self {
        Self { inner }
    }
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "failed to open document: {}", self.inner)
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.inner)
    }
}

/// Open the PDF at `path`.
pub fn open_document(path: &Path) -> Result<Document, OpenError> {
    Ok(Document {
        pdf: PdfDocument::open(path)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> &'static Path {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sample.pdf"
        ))
    }

    #[test]
    fn open_fixture() {
        let doc = open_document(fixture_path()).expect("fixture opens");
        assert_eq!(doc.page_count().expect("page count"), 2);
    }

    #[test]
    fn open_error_exposes_source() {
        use std::error::Error;

        let error = open_document(Path::new("/nonexistent/provoli-source.pdf"))
            .err()
            .expect("missing file errors");
        // The source must be the wrapped pdf_oxide error, not just any error.
        let source = error.source().expect("source is set");
        assert!(
            source.downcast_ref::<pdf_oxide::error::Error>().is_some(),
            "source is the wrapped pdf_oxide error"
        );
    }

    #[test]
    fn open_bad_path() {
        let missing = open_document(Path::new("/nonexistent/provoli-missing.pdf"));
        assert!(missing.is_err());

        let name = format!("provoli-corrupt-{}.pdf", std::process::id());
        let corrupt = std::env::temp_dir().join(name);
        std::fs::write(&corrupt, b"not a pdf at all").unwrap();
        let result = open_document(&corrupt);
        let _ = std::fs::remove_file(&corrupt);
        assert!(result.is_err());
    }
}
