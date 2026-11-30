//! Searching PDF document text.

use pdf_oxide::geometry::Rect;
use pdf_oxide::search::{SearchOptions, TextSearcher};

use super::open::Document;

/// A single search match: the page it was found on and its bounding box.
pub struct Match {
    /// 0-based index of the page the match was found on.
    #[allow(dead_code, reason = "task 012 scrolls the panes to this page")]
    pub page: usize,
    /// Bounding box of the match in PDF coordinates (points, page origin at bottom-left).
    #[allow(dead_code, reason = "task 013 highlights this rect in the main view")]
    pub rect: Rect,
}

/// Error searching document text.
#[derive(Debug)]
pub struct SearchError {
    inner: pdf_oxide::error::Error,
}

impl From<pdf_oxide::error::Error> for SearchError {
    fn from(inner: pdf_oxide::error::Error) -> Self {
        Self { inner }
    }
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "failed to search document: {}", self.inner)
    }
}

impl std::error::Error for SearchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.inner)
    }
}

/// Find all occurrences of `query` in `doc`'s text.
///
/// Matching is a plain case-sensitive substring match: `query` is treated
/// as literal text (not a regex), and "Provoli" does not match "PROVOLI".
/// Returns an empty list when nothing matches; an error is only returned
/// if extracting the document's text fails.
pub fn search(doc: &Document, query: &str) -> Result<Vec<Match>, SearchError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let options = SearchOptions::new().with_literal(true);
    let results = TextSearcher::search(doc.pdf(), query, &options)?;
    Ok(results
        .into_iter()
        .map(|result| Match {
            page: result.page,
            rect: result.bbox,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    use crate::core::open::open_document;

    /// The fixture: 2 pages of 612x792 pt, one 12pt span per page at
    /// point (72, 720): "Provoli fixture: page one" / "... page two".
    fn fixture() -> Document {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sample.pdf"
        ));
        open_document(path).expect("fixture opens")
    }

    /// Both fixture spans sit at PDF point (72, 720) in a 12pt font, so
    /// every match of full-line fixture text has that origin and height.
    fn assert_rect_at_fixture_position(rect: &Rect) {
        assert_eq!(rect.x, 72.0, "match at the span's x");
        assert_eq!(
            rect.y, 720.0,
            "match at the span's y (PDF origin bottom-left)"
        );
        assert_eq!(rect.height, 12.0, "match height is the font size");
        assert!(
            (120.0..140.0).contains(&rect.width),
            "match width fits the 15-char query, got {}",
            rect.width
        );
    }

    #[test]
    fn search_hit() {
        let matches = search(&fixture(), "Provoli fixture").expect("search works");

        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].page, 0);
        assert_eq!(matches[1].page, 1);
        for match_ in &matches {
            assert_rect_at_fixture_position(&match_.rect);
        }
    }

    #[test]
    fn search_miss() {
        let matches = search(&fixture(), "no such string").expect("search works");

        assert!(matches.is_empty());
    }

    #[test]
    fn search_is_case_sensitive() {
        let matches = search(&fixture(), "PROVOLI").expect("search works");

        assert!(matches.is_empty());
    }

    #[test]
    fn search_matches_substring() {
        let matches = search(&fixture(), "fixture").expect("search works");

        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].page, 0);
        assert_eq!(matches[1].page, 1);
    }

    #[test]
    fn search_empty_query_returns_empty_list() {
        let matches = search(&fixture(), "").expect("search works");

        assert!(matches.is_empty());
    }
}
