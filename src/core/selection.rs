//! The page text the selection reads (task 169): the page's
//! extractable text with every glyph's box, in PDF points, plus the
//! hit test and the selection geometry the main pane's drag publishes.
//!
//! The hit test needs per-glyph boxes, and pdf_oxide stamps those only
//! while a span carries per-glyph x-offsets: rotated pages (and rotated
//! content) are skipped — their text still extracts, but no glyph has a
//! box, so the page's rotated text is invisible to the selection (the
//! same pdf_oxide gap task 108 works around for the search highlights).

use std::ops::Range;

use pdf_oxide::geometry::Point;
use pdf_oxide::geometry::Rect;

use super::open::Document;

/// A character's glyph box, in PDF points — the page's layout frame
/// (points, origin bottom-left), the frame [`super::search::Match`]
/// reports in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// The character.
    pub char: char,
    /// The character's glyph box, in PDF points.
    pub rect: Rect,
}

/// One page's slice of a dragged text selection (task 171): the page
/// the slice lives on, the selected byte range in its text, and the
/// selected glyphs' boxes. A selection that crosses pages carries one
/// slice per page it covers.
#[derive(Debug, PartialEq)]
pub struct PageSelection {
    /// The page the slice lives on (0-based).
    pub page: usize,
    /// The selected byte range in the page's text: the glyphs' own
    /// bytes, any separator spaces the range spans included (the copy
    /// slices the page's text with it).
    pub range: Range<usize>,
    /// The selected glyphs' boxes, in PDF points — the overlay's
    /// geometry, zoom-independent (the view maps it to pixels per
    /// frame, like the search highlights).
    pub rects: Vec<Rect>,
}

/// A dragged text selection (tasks 169 and 171): where it is, what it
/// covers, and what to copy. The selection may cross pages — a drag
/// that runs past a page's edge extends into the next one — as one
/// slice per page it covers, and the copy joins the pages' text with
/// the recorded rule (a single newline between them).
#[derive(Debug, PartialEq)]
pub struct Selection {
    /// The page slices, in page order.
    pub pages: Vec<PageSelection>,
    /// The selected text — the pages' slices joined with the rule
    /// (task 171: a single newline between the pages) — for the copy.
    pub text: String,
}

impl Selection {
    /// The slice on `page`, for that page's overlay (task 171): `None`
    /// when the selection does not reach the page.
    pub fn slice(&self, page: usize) -> Option<&PageSelection> {
        self.pages.iter().find(|slice| slice.page == page)
    }
}

/// A page's extractable text with its glyphs' boxes (task 169), in PDF
/// points. Built lazily on the page's first pointer event and cleared
/// with the document; a page that will not extract is the empty page
/// text — unselectable, never a failure the UI carries.
#[derive(Debug, Default, PartialEq)]
pub struct PageText {
    /// The spans' text joined with the searcher's separator rule — one
    /// space after a span, unless it already ends with one, and none
    /// after the last (the rule [`super::search::page_text`] uses, so a
    /// selection's copy matches the page text the chat snapshots).
    text: String,
    /// The page's spans, in extraction order.
    spans: Vec<Span>,
}

/// One extracted span: its text's byte range in the page's joined
/// text, and its glyphs (empty when pdf_oxide stamped no per-glyph
/// offsets — rotated content, task 108).
#[derive(Debug, PartialEq)]
struct Span {
    /// The span's text's byte range in the page's joined text; the
    /// separator space after it, when the rule adds one, is outside.
    bytes: Range<usize>,
    /// The span's glyphs, in order; empty for spans without
    /// per-glyph x-offsets.
    glyphs: Vec<Glyph>,
}

impl PageText {
    /// Build the page's text and glyph boxes (task 169). An extraction
    /// failure yields the empty page text, logged: the page is simply
    /// unselectable.
    pub fn build(doc: &Document, page: usize) -> Self {
        let spans = match doc.pdf().extract_spans(page) {
            Ok(spans) => spans,
            Err(e) => {
                tracing::warn!(%e, page, "selection: page text extraction failed");
                return Self::default();
            }
        };
        let mut text = String::new();
        let mut built = Vec::with_capacity(spans.len());
        for (index, span) in spans.iter().enumerate() {
            let start = text.len();
            text.push_str(&span.text);
            // The searcher's separator rule (task 159): one space after
            // a span, unless it already ends with one, and none after
            // the last.
            if index + 1 < spans.len() && !span.text.ends_with(' ') {
                text.push(' ');
            }
            // The per-glyph boxes are only trustworthy while the span
            // carries per-glyph x-offsets — the guard
            // `search::match_rect` uses: without them `to_chars()` lays
            // the glyphs out mirrored within the span's box (rotated
            // content — task 108), so the span keeps its text and no
            // glyphs.
            let glyphs = if span.char_x_offsets.len() == span.text.chars().count() {
                span.to_chars()
                    .iter()
                    .map(|char| Glyph {
                        char: char.char,
                        rect: char.bbox,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            built.push(Span {
                bytes: start..start + span.text.len(),
                glyphs,
            });
        }
        Self { text, spans: built }
    }

    /// The page's joined text (the copy slices it).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The byte offset of the glyph whose box contains the point, in
    /// PDF points, or `None` when no glyph does — the gaps between
    /// glyphs, the separator spaces, the spans without per-glyph
    /// offsets (rotated content — task 108), and points off the page.
    /// The hit is the glyph's box itself: strict containment, no slop.
    pub fn char_at(&self, x: f32, y: f32) -> Option<usize> {
        let point = Point::new(x, y);
        for span in &self.spans {
            let mut byte = span.bytes.start;
            for glyph in &span.glyphs {
                if glyph.rect.contains_point(&point) {
                    return Some(byte);
                }
                byte += glyph.char.len_utf8();
            }
        }
        None
    }

    /// The byte range covering the glyphs at `anchor` and `focus`
    /// (task 169): both endpoint glyphs included — the range starts at
    /// the lower glyph's first byte and ends past the higher glyph's
    /// last — so a drag selects exactly what it crossed, in either
    /// direction.
    pub fn range_between(&self, anchor: usize, focus: usize) -> Range<usize> {
        let (low, high) = (anchor.min(focus), anchor.max(focus));
        let end = self
            .text
            .get(high..)
            .and_then(|rest| rest.chars().next())
            .map_or(high, |c| high + c.len_utf8());
        low..end
    }

    /// The text of a byte range (task 169's copy). An out-of-bounds or
    /// misaligned range reads empty rather than panicking — the ranges
    /// [`Self::range_between`] names are always sound.
    pub fn slice(&self, range: Range<usize>) -> &str {
        self.text.get(range).unwrap_or("")
    }

    /// The selected glyphs' boxes (PDF points) for a byte range (task
    /// 169's overlay): every glyph whose bytes fall within the range,
    /// in reading order. The separator spaces carry no box and
    /// contribute nothing.
    pub fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        let mut rects = Vec::new();
        for span in &self.spans {
            let mut byte = span.bytes.start;
            for glyph in &span.glyphs {
                let end = byte + glyph.char.len_utf8();
                if byte >= range.start && end <= range.end {
                    rects.push(glyph.rect);
                }
                byte = end;
            }
        }
        rects
    }

    /// The byte of the page's edge char nearest a point no glyph
    /// covers (task 171): a drag into a page's margin extends the
    /// selection to the page's first char above or left of its text and
    /// to its last char below or right of it — the cross-page drag's
    /// entry into a page whose text sits elsewhere. A point level with
    /// the text within its span — a gap between two glyph boxes — has
    /// no edge: the focus stays, and the drag's next movement lands on
    /// the glyph beside it. `None` while the page carries no glyph
    /// boxes (the empty page text, the rotated page's boxes), which
    /// stay unselectable.
    pub fn edge_byte(&self, x: f32, y: f32) -> Option<usize> {
        // The text's bounding band, in PDF points: every glyph box's
        // extent.
        let mut band: Option<(f32, f32, f32, f32)> = None;
        for span in &self.spans {
            for glyph in &span.glyphs {
                band = Some(match band {
                    Some((min_x, min_y, max_x, max_y)) => (
                        min_x.min(glyph.rect.x),
                        min_y.min(glyph.rect.y),
                        max_x.max(glyph.rect.x + glyph.rect.width),
                        max_y.max(glyph.rect.y + glyph.rect.height),
                    ),
                    // The first glyph's box seeds the band.
                    None => (
                        glyph.rect.x,
                        glyph.rect.y,
                        glyph.rect.x + glyph.rect.width,
                        glyph.rect.y + glyph.rect.height,
                    ),
                });
            }
        }
        let (min_x, min_y, max_x, max_y) = band?;
        let last = self.text.chars().next_back()?;
        let last_byte = self.text.len() - last.len_utf8();
        if y > max_y {
            // Above the text: the page's first char.
            Some(0)
        } else if y < min_y {
            // Below it: the page's last char.
            Some(last_byte)
        } else if x < min_x {
            // Level with the text but left of it: the first char.
            Some(0)
        } else if x > max_x {
            // Level with the text but right of it: the last char.
            Some(last_byte)
        } else {
            // Level with the text within its span — a gap between two
            // glyph boxes: no edge, the focus stays.
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::core::open::open_document;

    /// The fixture: 2 pages of 612x792 pt, one 12pt span per page at
    /// point (72, 720): "Provoli fixture: page one" / "... page two".
    fn fixture(page: usize) -> PageText {
        let path = crate::core::fixtures_dir().join("sample.pdf");
        let doc = open_document(&path).expect("fixture opens");
        PageText::build(&doc, page)
    }

    /// The task-108 fixture: one 612x792 pt page with `/Rotate 180`,
    /// one 12pt span at content point (72, 720). The page rotation
    /// makes pdf_oxide skip the per-glyph position stamps.
    fn rotated_fixture() -> PageText {
        let path = crate::core::fixtures_dir().join("rotated.pdf");
        let doc = open_document(&path).expect("fixture opens");
        PageText::build(&doc, 0)
    }

    #[test]
    fn build_joins_the_spans_text() {
        // The fixture's one span per page, verbatim — the join rule
        // adds nothing to a single-span page (the rule `page_text`
        // uses, so a copy matches the chat's page context).
        assert_eq!(fixture(0).text(), "Provoli fixture: page one");
        assert_eq!(fixture(1).text(), "Provoli fixture: page two");
    }

    #[test]
    fn char_at_hits_the_glyph_under_the_point() {
        let page = fixture(0);
        // The span's first glyph 'P' starts at the span's point
        // (72, 720), 12 pt tall: a point just inside its box hits it,
        // at byte 0.
        assert_eq!(page.char_at(72.5, 726.0), Some(0));
        // A point further along the line hits a later glyph: the byte
        // offset advances with the characters before it, and lands on a
        // character boundary (the ranges and the copy slice on it).
        let mid = page.char_at(100.0, 726.0).expect("mid-line hits a glyph");
        assert!(mid > 0, "the mid-line hit is past the first glyph: {mid}");
        assert!(page.text().is_char_boundary(mid));
    }

    #[test]
    fn char_at_misses_the_gaps_and_the_page_edges() {
        let page = fixture(0);
        // Off the span entirely: above the line, left of it, and below
        // the page.
        assert_eq!(page.char_at(72.5, 400.0), None);
        assert_eq!(page.char_at(10.0, 726.0), None);
        assert_eq!(page.char_at(72.5, 790.0), None);
        // Past the span's end (the span is ~129.4 pt wide from x = 72).
        assert_eq!(page.char_at(400.0, 726.0), None);
    }

    #[test]
    fn edge_byte_maps_a_margin_point_to_the_nearest_page_edge() {
        let page = fixture(0);
        // The text's band: the span at PDF (72, 720), 12 pt tall,
        // ~129.4 pt wide — x from 72 to ~201.4, y from 720 to 732 (the
        // char_at tests pin the line's hits and misses around it). The
        // page's last char is the text's final byte.
        let last = page.text().len() - 1;
        // Above the text: the page's first char.
        assert_eq!(page.edge_byte(100.0, 750.0), Some(0));
        // Below it: the page's last char.
        assert_eq!(page.edge_byte(100.0, 400.0), Some(last));
        // Level with the text, left of it: the first char.
        assert_eq!(page.edge_byte(10.0, 726.0), Some(0));
        // Right of it: the last char.
        assert_eq!(page.edge_byte(400.0, 726.0), Some(last));
        // A page with no glyph boxes — the rotated fixture's — has no
        // edge either: it stays unselectable.
        assert_eq!(rotated_fixture().edge_byte(100.0, 726.0), None);
    }

    #[test]
    fn a_gap_between_glyph_boxes_keeps_the_focus() {
        // Two spans side by side: the searcher's separator rule joins
        // them with a space, and the space carries no glyph box — a
        // point level with the text in that gap is inside the band but
        // covered by no glyph. The fixture's single spans have
        // contiguous boxes, so this hand-built page pins the gap branch.
        let page = PageText {
            text: "ab cd".to_string(),
            spans: vec![
                Span {
                    bytes: 0..2,
                    glyphs: vec![
                        Glyph {
                            char: 'a',
                            rect: Rect::new(72.0, 720.0, 6.0, 12.0),
                        },
                        Glyph {
                            char: 'b',
                            rect: Rect::new(78.0, 720.0, 6.0, 12.0),
                        },
                    ],
                },
                Span {
                    bytes: 3..5,
                    glyphs: vec![
                        Glyph {
                            char: 'c',
                            rect: Rect::new(90.0, 720.0, 6.0, 12.0),
                        },
                        Glyph {
                            char: 'd',
                            rect: Rect::new(96.0, 720.0, 6.0, 12.0),
                        },
                    ],
                },
            ],
        };
        // In the separator's gap: level with the text, inside the
        // band's span — no edge, the focus stays.
        assert_eq!(page.edge_byte(87.0, 726.0), None);
        // The margins still resolve around the gap: above the text, the
        // first char; below it, the last (the text's final byte).
        assert_eq!(page.edge_byte(87.0, 740.0), Some(0));
        assert_eq!(page.edge_byte(87.0, 400.0), Some(4));
    }

    #[test]
    fn rotated_pages_have_text_but_no_glyphs() {
        // The task-108 gap, inherited: the rotated fixture's span
        // extracts, but pdf_oxide stamps no per-glyph offsets, so no
        // glyph has a box and the page is invisible to the hit test.
        let page = rotated_fixture();
        assert_eq!(page.text(), "Provoli fixture: rotated");
        assert_eq!(page.char_at(72.5, 726.0), None);
        assert!(page.rects(0..page.text().len()).is_empty());
    }

    #[test]
    fn range_between_covers_both_endpoint_glyphs() {
        let page = fixture(0);
        // The whole span: anchor at the first glyph, focus at the
        // last — the range covers all 25 bytes.
        let last = page.text().len() - 1;
        assert_eq!(page.range_between(0, last), 0..last + 1);
        // Backwards drags name the same range: the lower glyph opens
        // it, the higher glyph (and its character's bytes) close it.
        assert_eq!(page.range_between(last, 0), 0..last + 1);
        // A click selects the single glyph under it.
        assert_eq!(page.range_between(0, 0), 0..1);
    }

    #[test]
    fn slice_and_rects_follow_the_range() {
        let page = fixture(0);
        // The first seven glyphs: "Provoli".
        let range = 0..7;
        assert_eq!(page.slice(range.clone()), "Provoli");
        let rects = page.rects(range.clone());
        assert_eq!(rects.len(), 7, "one box per glyph");
        // The first glyph's box starts at the span's point, the font
        // height tall (the fixture's 12 pt span).
        assert_eq!(rects[0].x, 72.0);
        assert_eq!(rects[0].height, 12.0);
        // The boxes advance with the line: each is at or past the
        // previous one's left edge.
        for pair in rects.windows(2) {
            assert!(pair[1].x >= pair[0].x, "the glyphs advance left-to-right");
        }
        // A range of separator bytes alone (none exist on the fixture's
        // single-span page, but a multi-span page's separators carry no
        // box): a range between two glyphs' bytes yields no extra box.
        assert_eq!(page.rects(7..8).len(), 1, "the eighth glyph alone");
    }

    #[test]
    fn an_out_of_bounds_range_reads_empty() {
        let page = fixture(0);
        assert_eq!(page.slice(1000..2000), "");
        assert!(page.rects(1000..2000).is_empty());
    }
}
