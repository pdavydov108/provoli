//! Book-view tests (tasks 179, 185): opening a fixture EPUB boots into
//! the book view — the left pane's Chapters mode lists the table of
//! contents, the main pane renders the selected chapter's pages through
//! the page seam (task 185: rendered pages, not the text view), and
//! clicking a chapter renders that chapter's pages. The Chapters tab
//! rides only on an open book: a PDF's left pane keeps its three tabs.

use crate::harness;
use provoli::app::{self, Message};
use provoli::ui::{LeftMode, Pane};
use std::collections::BTreeSet;

/// The `(unit, index)` pairs of the book render messages in `messages`:
/// which chapter's which page rendered.
fn book_page_indices(messages: &[Message]) -> BTreeSet<(usize, usize)> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::BookPageRendered { unit, index, .. } => Some((*unit, *index)),
            _ => None,
        })
        .collect()
}

/// Task 179, 185: opening the fixture EPUB boots into the book view —
/// the book is open with its first chapter, the left pane opens in the
/// Chapters mode listing the table of contents, and the main pane
/// renders the first chapter's pages in place of the empty state's hint.
#[test]
fn opening_an_epub_lists_its_chapters_and_renders_the_first() {
    let mut harness = harness::Harness::boot("book.epub");
    // The book view's state: the book is open, no document with it, its
    // first chapter shows, and the left pane opens in the Chapters mode.
    {
        let app = &harness.app;
        assert!(app.has_book());
        assert!(!app.has_document(), "a book loads no document");
        assert_eq!(app.book_chapter(), 0);
        assert_eq!(app.left_mode(), LeftMode::Chapters);
    }

    // The left pane lists the table of contents, and the empty state's
    // hint gives way to the book's pages.
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(harness::text_match("Chapter 1")).is_ok(),
            "the table of contents lists chapter 1"
        );
        assert!(
            sim.find(harness::text_match("Chapter 2")).is_ok(),
            "the table of contents lists chapter 2"
        );
        assert!(
            sim.find("No document open — open a file from the File menu")
                .is_err(),
            "the book's pages stand in for the empty state's hint"
        );
    }

    // The boot renders the first chapter's top (task 185): the
    // fixture's chapter is a single page, so the render buffer clamps
    // at the chapter's end. The messages reach the real `update`, as
    // iced's event loop would deliver them.
    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(
        book_page_indices(&rendered),
        BTreeSet::from([(0, 0)]),
        "the chapter's single page renders"
    );
    assert_eq!(harness.app.pages_rendered(), 1, "the rendered page landed");

    // The main pane lays out the chapter's pages: the content is the
    // page column at the blitz page's geometry — the CSS page size at
    // the viewer's zoom (task 185: the slots are `page_size(zoom)`).
    let page_height = provoli::core::pages::page_size(harness.app.zoom()).1 as f32;
    let mut sim = harness::view_simulator(&harness.app);
    let (content, translation) = harness::pane_content(&mut sim, Pane::Main);
    assert_eq!(
        content.height, page_height,
        "the main pane's content is the chapter's page column"
    );
    assert_eq!(
        translation,
        cosmic::iced::Vector::new(0.0, 0.0),
        "settled at the top"
    );
}

/// Task 179, 185: clicking a chapter row navigates — the row's press
/// names the chapter it points to, and the main pane then renders that
/// chapter's pages: the slots re-prepare for the clicked chapter and
/// its top renders from there.
#[test]
fn clicking_a_chapter_renders_its_pages() {
    let mut harness = harness::Harness::boot("book.epub");
    harness::feed_task(&mut harness.app, harness.boot_task);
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
    // The selection moved: the new chapter's slots are prepared, its
    // top pages render, and the previous chapter's image is gone with
    // the re-prepared slots.
    let task = app::update(&mut harness.app, Message::ChapterClicked { chapter: 1 });
    let rendered = harness::feed_task(&mut harness.app, task);
    assert_eq!(
        book_page_indices(&rendered),
        BTreeSet::from([(1, 0)]),
        "the clicked chapter's page renders"
    );
    assert_eq!(harness.app.book_chapter(), 1);
    assert_eq!(
        harness.app.pages_rendered(),
        1,
        "the new chapter's page landed"
    );
}

/// Task 186: the Chapters list separates its rows — the fixture's two
/// top-level entries sit at the theme's row gap on both sides of the
/// top-level break (the spacer), so a big book's TOC reads as groups
/// instead of one solid block. The expected gap reads the same theme
/// scale the view reads, so it holds at every density.
#[test]
fn chapter_rows_carry_the_break_and_the_row_gap() {
    let harness = harness::Harness::boot("book.epub");
    let mut sim = harness::view_simulator(&harness.app);
    let first = sim
        .find(harness::text_match("Chapter 1"))
        .expect("the chapter 1 row")
        .bounds();
    let second = sim
        .find(harness::text_match("Chapter 2"))
        .expect("the chapter 2 row")
        .bounds();
    let spacing = cosmic::theme::spacing();
    let expected = 2.0 * spacing.space_xxs as f32 + spacing.space_s as f32;
    assert_eq!(
        second.y - (first.y + first.height),
        expected,
        "the top-level break frames the row gap"
    );
}

/// Task 189: chapter rows are single lines — a long label ellipsizes at
/// the pane's width, so the row stands as tall as the list's short row,
/// and hovering the row brings up its tooltip. The tooltip body is not
/// findable in the sim (task 085: iced's tooltip overlay exposes no
/// operation), so the rendered frame is the observable: hovering adds
/// the tooltip — the pane's only place the full label can be read — and
/// leaving restores the baseline frame.
#[test]
fn chapter_rows_are_single_lines_with_the_full_label_in_a_tooltip() {
    // The long fixture label: far wider than the left pane, so a wrapped
    // row would stack lines while an ellipsized one keeps only its head.
    const HEAD: &str = "A chapter title lo";
    // A point in the main pane with no hover styling of its own, so
    // leaving changes nothing but the tooltip.
    const LEAVE_AT: cosmic::iced::Point = cosmic::iced::Point::new(800.0, 400.0);

    let harness = harness::Harness::boot("long-toc.epub");
    let mut sim = harness::view_simulator(&harness.app);

    // The long row: the ellipsized label still starts with the label's
    // head. Single line: as tall as the list's short row — no hardcoded
    // pixels, the two rows share the theme's line height. A wrapped row
    // would stack as many lines as the label needs.
    let row = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some(visible_bounds.unwrap_or(bounds)),
                _ => None,
            },
        )
        .expect("the single-line chapter row");
    let short = sim
        .find(harness::text_match("Chapter 2"))
        .expect("the short row")
        .bounds();
    assert!(
        row.height <= short.height * 1.2,
        "the long row is one line tall like the short row: {} vs {}",
        row.height,
        short.height
    );

    // The tooltip: the rendered frame is the observable (task 085). The
    // app runs on the always-dark cosmic theme (task 101), so the
    // snapshot's theme is the dark one; the per-process hash base keeps
    // a stale baseline from a previous run out of the comparison (task
    // 085's contract).
    let theme = cosmic::Theme::dark();
    let hash_base = format!("provoli-chapter-tooltip-{}-hash", std::process::id());
    let hash_file = std::env::temp_dir().join(&hash_base);
    let baseline = sim.snapshot(&theme).expect("snapshot");
    assert!(baseline.matches_hash(&hash_file).expect("hash"));

    // Hovering the row opens its tooltip (zero delay — the gesture
    // iced's tooltip opens on): the frame gains it.
    let center = row.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let hovered = sim.snapshot(&theme).expect("snapshot");
    assert!(
        !hovered.matches_hash(&hash_file).expect("hash"),
        "hovering the chapter row renders its tooltip"
    );

    // Leaving restores the baseline frame — the tooltip is not stuck open.
    sim.point_at(LEAVE_AT);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: LEAVE_AT },
    )]);
    let left = sim.snapshot(&theme).expect("snapshot");
    assert!(
        left.matches_hash(&hash_file).expect("hash"),
        "leaving the row restores the baseline frame"
    );
    harness::remove_temp_files_prefixed(&hash_base);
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
