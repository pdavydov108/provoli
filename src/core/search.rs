//! Searching document text — a PDF's extracted text or a book's laid-out
//! chapter text.

use pdf_oxide::geometry::Rect;
use pdf_oxide::search::{SearchOptions, SearchResult, TextSearcher};

use super::open::Document;
use super::pages::{PAGE_HEIGHT_CSS, TextHit};

/// A single search match: the page it was found on and its bounding box.
pub struct Match {
    /// 0-based index of the page the match was found on.
    pub page: usize,
    /// Bounding box of the matched substring itself — the union of the
    /// boxes of the glyphs it covers, spanning multiple spans when the
    /// match straddles a span boundary (task 105) — in PDF coordinates
    /// (points, page origin at bottom-left).
    pub rect: Rect,
}

/// A book's search match (task 206): the spine chapter (`unit`) and page
/// slice it was found on, and the match's box — CSS px in the page
/// slice's frame, origin bottom-left: the frame [`Match::rect`] uses and
/// the highlight overlay maps, so a book's match rides the PDF's overlay
/// path unchanged.
#[derive(Debug, Clone)]
pub struct BookMatch {
    /// 0-based index of the spine chapter the match was found on.
    pub unit: usize,
    /// 0-based index of the chapter's page slice the match was found on.
    pub page: usize,
    /// Bounding box of the matched text itself — CSS px, origin
    /// bottom-left within the `PAGE_WIDTH_CSS x PAGE_HEIGHT_CSS` slice.
    pub rect: Rect,
}

impl BookMatch {
    /// Maps a chapter's worker hits into the book's overlay frame (task
    /// 206): the hits' boxes are CSS px within the page slice with the
    /// origin top-left — the slice frame's own — so the y flip is the
    /// one into the bottom-left frame the overlay maps.
    pub fn from_hits(unit: usize, hits: Vec<TextHit>) -> Vec<BookMatch> {
        hits.into_iter()
            .map(|hit| BookMatch {
                unit,
                page: hit.page,
                rect: Rect {
                    x: hit.rect.x,
                    y: PAGE_HEIGHT_CSS as f32 - (hit.rect.y + hit.rect.height),
                    width: hit.rect.width,
                    height: hit.rect.height,
                },
            })
            .collect()
    }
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
/// Matching is a plain substring match: `query` is treated as literal
/// text (not a regex). Case-sensitive when `case_sensitive` is `true` —
/// the default, "Provoli" does not match "PROVOLI"; when `false`, any
/// casing matches. Returns an empty list when nothing matches; an error
/// is only returned if extracting the document's text fails.
pub fn search(
    doc: &Document,
    query: &str,
    case_sensitive: bool,
) -> Result<Vec<Match>, SearchError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let options = SearchOptions::new()
        .with_literal(true)
        .with_case_insensitive(!case_sensitive);
    let results = TextSearcher::search(doc.pdf(), query, &options)?;
    Ok(results
        .into_iter()
        .map(|result| Match {
            page: result.page,
            rect: match_rect(doc, &result),
        })
        .collect())
}

/// The page's extracted text (task 159): the spans' text joined with
/// the searcher's separator rule — one space after a span, unless it
/// already ends with one, and none after the last — so the chat's page
/// context (the toggle's snapshot, sent to the model) matches the text
/// [`search`] searches. An error is only returned if extracting the
/// page's text fails.
pub fn page_text(doc: &Document, page: usize) -> Result<String, SearchError> {
    let spans = doc.pdf().extract_spans(page)?;
    let mut text = String::new();
    for (index, span) in spans.iter().enumerate() {
        text.push_str(&span.text);
        if index + 1 < spans.len() && !span.text.ends_with(' ') {
            text.push(' ');
        }
    }
    Ok(text)
}

/// The matched substring's own box (task 105). pdf_oxide reports the
/// *containing span's* box (`SearchResult.bbox` — its
/// `compute_match_bbox` uses the whole span, and its own comment marks
/// character-level boxes a TODO), and many PDFs extract a whole line
/// as one span, so a short query would light up the line. Rebuild the
/// same span-concatenated text the searcher searched, map the match's
/// range onto the spans it touches, and union the boxes of only the
/// glyphs it covers (`TextSpan::to_chars` — exact while the span
/// carries per-glyph offsets, else its char-width prefix sums, else a
/// uniform division). Separator spaces between spans carry no box.
/// Falls back to the searcher's own span box while the page's spans
/// are unavailable, no glyph resolves (a match on a separator alone),
/// or any touched span lacks per-glyph offsets — pdf_oxide skips
/// stamping them on rotated pages and rotated content, where
/// `to_chars()`'s horizontal fallback lays the glyphs out mirrored
/// within the span's box (task 108).
fn match_rect(doc: &Document, result: &SearchResult) -> Rect {
    let Ok(spans) = doc.pdf().extract_spans(result.page) else {
        return result.bbox;
    };
    let mut rect: Option<Rect> = None;
    // (byte start, byte end) of each span's text in the concatenated
    // text, in the same order and with the same separator rule
    // `TextSearcher` uses: one space after a span, unless the span
    // already ends with one, and none after the last.
    let mut position = 0usize;
    for (index, span) in spans.iter().enumerate() {
        let span_start = position;
        let span_end = span_start + span.text.len();
        if index + 1 < spans.len() {
            position = span_end + usize::from(!span.text.ends_with(' '));
        }
        // The match's range inside this span's text (bytes). The
        // overlap check keeps out spans the match only touches a
        // separator next to.
        if span_start < result.end_index && span_end > result.start_index {
            // The per-glyph boxes are only trustworthy while the span
            // carries per-glyph x-offsets. pdf_oxide skips stamping
            // them on rotated pages and rotated content, and
            // `to_chars()` then lays the glyphs out left-to-right from
            // the display-frame `bbox.x` — a mid-span match would light
            // up a mirrored sliver of the span's box (task 108). Fall
            // back to the searcher's span box, correctly placed there.
            if span.char_x_offsets.len() != span.text.chars().count() {
                return result.bbox;
            }
            let start = result.start_index.max(span_start) - span_start;
            let end = result.end_index.min(span_end) - span_start;
            let start_char = span.text[..start].chars().count();
            let end_char = span.text[..end].chars().count();
            for glyph in &span.to_chars()[start_char..end_char] {
                rect = Some(rect.map_or(glyph.bbox, |current| current.union(&glyph.bbox)));
            }
        }
    }
    rect.unwrap_or(result.bbox)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::core::open::open_document;

    /// The fixture: 2 pages of 612x792 pt, one 12pt span per page at
    /// point (72, 720): "Provoli fixture: page one" / "... page two".
    fn fixture() -> Document {
        let path = crate::core::fixtures_dir().join("sample.pdf");
        open_document(&path).expect("fixture opens")
    }

    /// Both fixture spans sit at PDF point (72, 720) in a 12pt font, so
    /// every match within them has that origin and height. The box is
    /// the matched substring's own (task 105), so its width depends on
    /// which substring matched: the 25-char spans are 129.396 pt wide
    /// (page 0) and 128.052 pt (page 1).
    fn assert_fixture_origin(rect: &Rect) {
        assert_eq!(
            rect.y, 720.0,
            "match at the span's y (PDF origin bottom-left)"
        );
        assert_eq!(rect.height, 12.0, "match height is the font size");
    }

    #[test]
    fn search_hit() {
        let matches = search(&fixture(), "Provoli fixture", true).expect("search works");

        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].page, 0);
        assert_eq!(matches[1].page, 1);
        for match_ in &matches {
            assert_fixture_origin(&match_.rect);
            assert_eq!(
                match_.rect.x, 72.0,
                "the prefix match starts at the span's x"
            );
            // 15 of the span's 25 chars: strictly narrower than the
            // containing span's ~129 pt box.
            assert!(
                match_.rect.width < 110.0,
                "the box is the matched substring's, not the containing span's: {}",
                match_.rect.width
            );
        }
    }

    #[test]
    fn search_miss() {
        let matches = search(&fixture(), "no such string", true).expect("search works");

        assert!(matches.is_empty());
    }

    /// The page text the chat's context toggle snapshots (task 159):
    /// the fixture's one span per page, verbatim — the join rule adds
    /// nothing to a single-span page.
    #[test]
    fn page_text_returns_the_pages_spans() {
        assert_eq!(
            page_text(&fixture(), 0).expect("page extracts"),
            "Provoli fixture: page one"
        );
        assert_eq!(
            page_text(&fixture(), 1).expect("page extracts"),
            "Provoli fixture: page two"
        );
    }

    #[test]
    fn search_is_case_sensitive() {
        let matches = search(&fixture(), "PROVOLI", true).expect("search works");

        assert!(matches.is_empty());
    }

    /// With the flag off, the fixture line's uppercase prefix matches both
    /// pages (task 071).
    #[test]
    fn search_case_insensitive_hits() {
        let matches = search(&fixture(), "PROVOLI", false).expect("search works");

        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].page, 0);
        assert_eq!(matches[1].page, 1);
    }

    /// The task-108 fixture: one 612x792 pt page with `/Rotate 180`, one
    /// 12pt span at content point (72, 720): "Provoli fixture: rotated".
    /// The page rotation makes pdf_oxide skip the per-glyph position
    /// stamps, so `to_chars()` cannot resolve real glyph boxes there.
    fn rotated_fixture() -> Document {
        let path = crate::core::fixtures_dir().join("rotated.pdf");
        open_document(&path).expect("fixture opens")
    }

    /// The regression task 108 fixes: on a 180°-rotated page,
    /// `to_chars()` lays glyphs out left-to-right from the display-frame
    /// `bbox.x`, so a mid-span match used to light up a mirrored sliver
    /// of the span's box (the wrong side, a wrong width). The span
    /// carries no per-glyph offsets, so the match falls back to the
    /// containing span's own box — correctly placed on rotated pages.
    #[test]
    fn rotated_page_mid_span_match_uses_the_span_box() {
        let doc = rotated_fixture();
        let spans = doc.pdf().extract_spans(0).expect("spans extract");
        assert_eq!(spans.len(), 1, "the fixture page has one span");

        let matches = search(&doc, "fixture", true).expect("search works");
        assert_eq!(matches.len(), 1);

        // The match covers 7 of the span's 24 chars: while the glyph
        // boxes were (mis)trusted, the box was a sliver strictly inside
        // the span's — starting past its left edge and narrower than it.
        // Instead the highlight is the span's own box, on the page's
        // display frame (the /Rotate 180 puts it in the right half).
        let rect = &matches[0].rect;
        assert_eq!(*rect, spans[0].bbox, "the mid-span match is the span's box");
        assert!(
            rect.x > 300.0,
            "the display-frame box sits in the page's right half: {}",
            rect.x
        );
        assert!(
            rect.width > 90.0,
            "the span box is the full line, not a 7-char sliver: {}",
            rect.width
        );
    }

    #[test]
    fn search_matches_substring() {
        let matches = search(&fixture(), "fixture", true).expect("search works");

        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].page, 0);
        assert_eq!(matches[1].page, 1);
        for match_ in &matches {
            assert_fixture_origin(&match_.rect);
            // "fixture" starts after the span's "Provoli ": the box's
            // origin is past the span's x, not at it.
            assert!(
                match_.rect.x > 72.0,
                "the mid-span match starts after the span's x: {}",
                match_.rect.x
            );
            assert!(
                match_.rect.width < 60.0,
                "7 of the span's 25 chars: {}",
                match_.rect.width
            );
        }
    }

    /// The regression the task fixes: searching a word used to light
    /// up the whole containing span (the fixture's whole line). The
    /// box is the matched substring's — matching the span's entire
    /// text yields the span's own box, and a prefix of it is strictly
    /// narrower.
    #[test]
    fn search_prefix_is_strictly_narrower_than_the_span() {
        let whole = search(&fixture(), "Provoli fixture: page one", true).expect("search works");
        let prefix = search(&fixture(), "Provoli fixture", true).expect("search works");

        assert_eq!(whole.len(), 1);
        assert_eq!(whole[0].page, 0);
        assert!(
            whole[0].rect.width > 120.0,
            "the whole-span match is the span's own box (~129.396 pt): {}",
            whole[0].rect.width
        );
        assert!(
            prefix[0].rect.width < whole[0].rect.width,
            "a prefix of the span is strictly narrower than the span's box: prefix {} vs whole {}",
            prefix[0].rect.width,
            whole[0].rect.width
        );
    }

    #[test]
    fn search_empty_query_returns_empty_list() {
        let matches = search(&fixture(), "", true).expect("search works");

        assert!(matches.is_empty());
    }

    #[test]
    fn search_error_exposes_source() {
        use std::error::Error;

        // The error is constructed directly: pdf_oxide::error::Error is a
        // pub enum, so no failing-extraction fixture is needed.
        let error = SearchError::from(pdf_oxide::error::Error::UnexpectedEof);
        // The source must be the wrapped pdf_oxide error, not just any error.
        let source = error.source().expect("source is set");
        assert!(
            source.downcast_ref::<pdf_oxide::error::Error>().is_some(),
            "source is the wrapped pdf_oxide error"
        );
    }

    /// Task 206: the converter flips the worker's slice-local top-left
    /// box into the bottom-left page frame the overlay maps — the y
    /// becomes the slice height less the box's bottom edge, and the
    /// chapter and page ride through unchanged.
    #[test]
    fn from_hits_flips_into_the_bottom_left_frame() {
        let hits = BookMatch::from_hits(
            2,
            vec![TextHit {
                page: 1,
                rect: crate::core::pages::TextRect {
                    x: 10.0,
                    y: 100.0,
                    width: 40.0,
                    height: 20.0,
                },
            }],
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].unit, 2);
        assert_eq!(hits[0].page, 1);
        assert_eq!(hits[0].rect.x, 10.0);
        assert_eq!(hits[0].rect.width, 40.0);
        assert_eq!(hits[0].rect.height, 20.0);
        assert_eq!(hits[0].rect.y, PAGE_HEIGHT_CSS as f32 - 120.0);
    }
}
