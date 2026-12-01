//! Extracting bookmarks (outlines) from a PDF document.

use pdf_oxide::outline::{Destination, OutlineItem};

use super::open::Document;

/// A bookmark: its title and the page it points to.
pub struct Bookmark {
    /// The bookmark's title.
    pub title: String,
    /// 0-based index of the page the bookmark points to.
    pub page: usize,
}

/// Error extracting document bookmarks.
#[derive(Debug)]
pub struct BookmarksError {
    inner: pdf_oxide::error::Error,
}

impl From<pdf_oxide::error::Error> for BookmarksError {
    fn from(inner: pdf_oxide::error::Error) -> Self {
        Self { inner }
    }
}

impl std::fmt::Display for BookmarksError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "failed to extract bookmarks: {}", self.inner)
    }
}

impl std::error::Error for BookmarksError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.inner)
    }
}

/// All bookmarks in `doc` as a flat list of (title, page index), sorted
/// by page index (outline order among bookmarks on the same page).
/// Bookmarks whose destination cannot be resolved to a page are skipped;
/// a document without bookmarks returns an empty list, not an error.
pub fn bookmarks(doc: &Document) -> Result<Vec<Bookmark>, BookmarksError> {
    let Some(outline) = doc.pdf().get_outline()? else {
        return Ok(Vec::new());
    };
    let mut bookmarks = Vec::new();
    collect(doc, &outline, &mut bookmarks);
    bookmarks.sort_by_key(|bookmark| bookmark.page);
    Ok(bookmarks)
}

/// Append the bookmarks of `items` (and their children) to `out`. Items
/// whose destination cannot be resolved to a page are skipped, logged at
/// debug level.
fn collect(doc: &Document, items: &[OutlineItem], out: &mut Vec<Bookmark>) {
    for item in items {
        match page_of(doc, item.dest.as_ref()) {
            Some(page) => out.push(Bookmark {
                title: item.title.clone(),
                page,
            }),
            None => tracing::debug!(
                title = %item.title,
                "skipping bookmark with unresolvable destination"
            ),
        }
        collect(doc, &item.children, out);
    }
}

/// The page index `dest` points to, or `None` when it cannot be
/// resolved: no destination, or a named destination the document does
/// not define.
fn page_of(doc: &Document, dest: Option<&Destination>) -> Option<usize> {
    match dest {
        Some(Destination::PageIndex(page)) => Some(*page),
        Some(Destination::Named(name)) => doc.pdf().resolve_named_destination(name).ok()?,
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    use crate::core::open::open_document;

    fn fixture(name: &str) -> Document {
        let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/")).join(name);
        open_document(&path).expect("fixture opens")
    }

    #[test]
    fn bookmark_list() {
        // The outline holds 4 items: "two" (page 2, first in the
        // outline), "one" (page 1) with a nested "intro" (page 1), and
        // an unresolvable "ghost" item that is skipped.
        let bookmarks = bookmarks(&fixture("bookmarks.pdf")).expect("bookmarks extract");

        let pairs: Vec<(&str, usize)> = bookmarks
            .iter()
            .map(|bookmark| (bookmark.title.as_str(), bookmark.page))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("Provoli bookmark: one", 0),
                ("Provoli bookmark: intro", 0),
                ("Provoli bookmark: two", 1),
            ]
        );
    }

    #[test]
    fn bookmark_none() {
        // sample.pdf has no outlines: an empty list, not an error.
        let bookmarks = bookmarks(&fixture("sample.pdf")).expect("no bookmarks is not an error");

        assert!(bookmarks.is_empty());
    }

    #[test]
    fn bookmark_unresolvable_destination_is_skipped() {
        // The "ghost" item's named destination is not defined anywhere in
        // the document: the item is skipped (logged, not an error) and the
        // result holds the resolvable items only.
        let bookmarks = bookmarks(&fixture("bookmarks.pdf")).expect("bookmarks extract");

        let titles: Vec<&str> = bookmarks
            .iter()
            .map(|bookmark| bookmark.title.as_str())
            .collect();
        assert_eq!(
            titles,
            vec![
                "Provoli bookmark: one",
                "Provoli bookmark: intro",
                "Provoli bookmark: two"
            ]
        );
    }

    #[test]
    fn bookmark_sorted() {
        // The outline lists the page-2 bookmark first; the result must
        // still be sorted by page index.
        let bookmarks = bookmarks(&fixture("bookmarks.pdf")).expect("bookmarks extract");
        let pages: Vec<usize> = bookmarks.iter().map(|bookmark| bookmark.page).collect();

        assert!(
            pages.windows(2).all(|window| window[0] <= window[1]),
            "pages sorted by index: {pages:?}"
        );
    }
}
