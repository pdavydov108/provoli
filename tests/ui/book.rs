//! Book-view tests (task 179): opening a fixture EPUB boots into the
//! book view — the left pane's Chapters mode lists the table of
//! contents, the main pane shows the selected chapter's text, and
//! clicking a chapter navigates to it. The Chapters tab rides only on
//! an open book: a PDF's left pane keeps its three tabs.

use crate::harness;
use provoli::app::{self, Message};
use provoli::ui::LeftMode;

/// The fixture book's first chapter, as the core's seam extracts it
/// (task 178): the heading and the paragraphs, one line per block.
const CHAPTER_1_TEXT: &str = "Chapter 1\nIt was a dark and stormy night.\n\
 The second paragraph of the book & then some — really.";

/// Task 179: opening the fixture EPUB boots into the book view — the
/// book is open with its first chapter, the left pane opens in the
/// Chapters mode listing the table of contents, and the main pane shows
/// the first chapter's text in place of the empty state's hint.
#[test]
fn opening_an_epub_lists_its_chapters_and_shows_the_first() {
    let harness = harness::Harness::boot("book.epub");
    let app = &harness.app;
    // The book view's state: the book is open, no document with it, its
    // first chapter shows, and the left pane opens in the Chapters mode.
    assert!(app.has_book());
    assert!(!app.has_document(), "a book loads no document");
    assert_eq!(app.book_chapter(), 0);
    assert_eq!(app.left_mode(), LeftMode::Chapters);

    // The left pane lists the table of contents, and the main pane shows
    // the first chapter.
    let mut sim = harness::view_simulator(app);
    assert!(
        sim.find(harness::text_match("Chapter 1")).is_ok(),
        "the table of contents lists chapter 1"
    );
    assert!(
        sim.find(harness::text_match("Chapter 2")).is_ok(),
        "the table of contents lists chapter 2"
    );
    assert!(
        sim.find(harness::text_match(CHAPTER_1_TEXT)).is_ok(),
        "the main pane shows the first chapter's text"
    );
    assert!(
        sim.find("No document open — open a file from the File menu")
            .is_err(),
        "the book's text stands in for the empty state's hint"
    );
}

/// Task 179: clicking a chapter row navigates — the row's press names
/// the chapter it points to, and the main pane then shows that chapter's
/// text, the previous chapter's gone.
#[test]
fn clicking_a_chapter_shows_its_text() {
    let mut harness = harness::Harness::boot("book.epub");
    let mut sim = harness::view_simulator(&harness.app);
    sim.click("Chapter 2").expect("the chapter row");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::ChapterClicked { chapter }] = messages.as_slice() else {
        panic!(
            "the click emits exactly the chapter message, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(*chapter, 1, "the row names the chapter it points to");
    let _task = app::update(&mut harness.app, Message::ChapterClicked { chapter: 1 });

    // The selection moved, and the main pane shows the clicked chapter.
    assert_eq!(harness.app.book_chapter(), 1);
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find(harness::text_match("Chapter 2\nThe story continues here."))
            .is_ok(),
        "the main pane shows the clicked chapter's text"
    );
    assert!(
        sim.find(harness::text_match(CHAPTER_1_TEXT)).is_err(),
        "the previous chapter's text is gone"
    );
}

/// Task 179: the Chapters tab rides only on an open book — a PDF's left
/// pane keeps its three tabs (the PDF view is untouched), and a book's
/// pane carries the fourth.
#[test]
fn the_chapters_tab_shows_only_with_a_book() {
    // A PDF: the three document tabs, and no Chapters tab. The guard is
    // scoped: one test boots one harness at a time (the home lock is
    // not reentrant).
    {
        let mut harness = harness::Harness::boot("sample.pdf");
        harness::feed_task(&mut harness.app, harness.boot_task);
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("▦").is_ok(), "the pages tab");
        assert!(sim.find("★").is_ok(), "the bookmarks tab");
        assert!(sim.find("☰").is_ok(), "the outline tab");
        assert!(sim.find("▤").is_err(), "a PDF's pane has no Chapters tab");
    }

    // The book: the Chapters tab joins them, and the pane opens in it.
    let harness = harness::Harness::boot("book.epub");
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find("▤").is_ok(),
        "a book's pane carries the Chapters tab"
    );
    assert_eq!(harness.app.left_mode(), LeftMode::Chapters);
}
