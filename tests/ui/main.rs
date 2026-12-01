//! Headless UI tests: boot the real app with a fixture PDF and drive it
//! through iced's test simulator. Task 023 covers opening a file (the
//! pages render) and the panes' scroll sync; task 024 covers the search
//! flow; task 025 covers bookmarks and recents.

mod harness;

use iced_test::{runtime, selector::Target};
use provoli::app::{self, Message};
use provoli::ui::{Pane, SearchStep, search_field_id};

/// Open a file → the main view contains the page images: the boot task's
/// messages reach the app through the real `update`, and the main pane
/// lays out the document's pages.
#[test]
fn ui_open_renders_pages() {
    let mut harness = harness::Harness::boot("sample.pdf");

    // The boot task renders the fixture's two pages, page-major and in
    // document order (main image, then thumbnail, per page). Feed the
    // messages to the real `update`, as iced's event loop would.
    let rendered = harness::feed_boot(&mut harness.app, harness.boot_task);
    assert_eq!(rendered.len(), 4, "two pages, image and thumbnail each");
    assert!(matches!(
        rendered[0],
        Message::PageRendered { index: 0, .. }
    ));
    assert!(matches!(
        rendered[1],
        Message::ThumbnailRendered { index: 0, .. }
    ));
    assert_eq!(harness.app.pages_rendered(), 2);
    assert_eq!(harness.app.thumbnails_rendered(), 2);
    assert_eq!(harness.app.page_tops(Pane::Main).len(), 2);

    // The main view lays out the document: the main pane's scrollable
    // content is the two 1584-px page column, 10 px apart, at the top
    // (nothing scrolled) — the images fill the pane's width, so only the
    // height is page geometry; the left pane's is the thumbnail column.
    let mut sim = harness::view_simulator(&harness.app);
    let (content, translation) = harness::pane_content(&mut sim, Pane::Main);
    assert_eq!(
        content.height,
        2.0 * 1584.0 + 10.0,
        "the main pane's content is the two-page column"
    );
    assert!(content.width > 0.0, "the pane has a width");
    assert_eq!(
        translation,
        iced::Vector::new(0.0, 0.0),
        "settled at the top"
    );
    let (content, _) = harness::pane_content(&mut sim, Pane::Left);
    assert_eq!(
        content.height,
        2.0 * 396.0 + 10.0,
        "the left pane's content is the thumbnail column"
    );
}

/// Scrolling the main view keeps the left view on the same page: the
/// scroll report turns into a command for the left pane, that command's
/// confirmation is deduped (no sync loop), and a left-pane user scroll
/// still syncs back.
#[test]
fn ui_scroll_sync() {
    // The bookmarks fixture has two pages (612x792 pt each): the panes
    // have a page to sync to.
    let mut harness = harness::Harness::boot("bookmarks.pdf");
    assert_eq!(harness.app.page_tops(Pane::Main).len(), 2);

    // Scroll the main view down, past page two's top (1584 + 10 = 1594):
    // the wheel event reaches the real view, which reports its new
    // offset as a single `Scrolled`.
    let messages = harness::wheel(harness::view_simulator(&harness.app), Pane::Main, 2500.0);
    let [
        Message::Scrolled {
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    ] = messages.as_slice()
    else {
        panic!(
            "the wheel produced exactly one main-pane scroll report, got {} message(s)",
            messages.len()
        );
    };
    assert!(*offset > 1594.0, "scrolled past page two's top: {offset}");

    // The real `update` turns the report into a sync command for the
    // left pane, on the same page (index 1).
    let sync = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Main,
            offset: *offset,
            viewport_height: *viewport_height,
        },
    );
    assert!(
        runtime::task::into_stream(sync).is_some(),
        "a page change commands the other pane"
    );
    assert_eq!(harness.app.current_page(), 1);

    // The command's confirmation — the left pane reporting at the offset
    // iced actually settles the command on (clamped to its own content),
    // with the panes' shared viewport height — is deduped: no new
    // command, so the panes cannot scroll each other in a loop.
    let commanded = harness.app.page_tops(Pane::Left)[1];
    let confirmation_offset = harness
        .app
        .settled_offset(Pane::Left, commanded, *viewport_height);
    let confirmation = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Left,
            offset: confirmation_offset,
            viewport_height: *viewport_height,
        },
    );
    assert!(
        runtime::task::into_stream(confirmation).is_none(),
        "the command's confirmation is deduped"
    );

    // A genuine left-pane user scroll still syncs back: scrolling the
    // left pane up to page one's top commands the main pane to page
    // one.
    let resync = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Left,
            offset: 0.0,
            viewport_height: *viewport_height,
        },
    );
    assert!(
        runtime::task::into_stream(resync).is_some(),
        "a left-pane user scroll commands the main pane"
    );
    assert_eq!(harness.app.current_page(), 0);
}

/// Query → results exist, and the next/previous buttons navigate between
/// them (wrapping at the ends), commanding both panes to the result's page.
#[test]
fn ui_search_navigate() {
    let mut harness = harness::Harness::boot("sample.pdf");
    let rendered = harness::feed_boot(&mut harness.app, harness.boot_task);
    assert_eq!(rendered.len(), 4, "both fixture pages render");
    assert_eq!(harness.app.page_tops(Pane::Main).len(), 2);

    // Open the field: it appears in the menu bar with no results yet, and
    // the "Search" button that opened it is replaced by the controls.
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    assert_eq!(harness.app.search().current_position(), None);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(search_field_id()).is_ok(),
            "the search field is present"
        );
        assert!(
            sim.find("no results").is_ok(),
            "an open field shows no results"
        );
        assert!(sim.find("Search").is_err(), "the open button is gone");
    }

    // Type the query: the fixture has two matches, one per page, in
    // document order; the field lands on the first.
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            query: "Provoli fixture".to_string(),
        },
    );
    let matches = harness.app.search().matches();
    assert_eq!(matches.len(), 2, "one match per fixture page");
    assert_eq!(matches[0].page, 0);
    assert_eq!(matches[1].page, 1);
    assert_eq!(harness.app.search().current_position(), Some((1, 2)));

    // Next: the field moves to the second match, and both panes are
    // commanded to it (they land on the second page, index 1).
    let step = app::update(
        &mut harness.app,
        Message::SearchStep {
            step: SearchStep::Next,
        },
    );
    assert_eq!(harness.app.search().current_position(), Some((2, 2)));
    assert_eq!(harness.app.current_page(), 1);
    assert!(
        runtime::task::into_stream(step).is_some(),
        "a result commands both panes"
    );

    // Next wraps to the first match; Previous from the first wraps to the
    // last.
    let _step = app::update(
        &mut harness.app,
        Message::SearchStep {
            step: SearchStep::Next,
        },
    );
    assert_eq!(harness.app.search().current_position(), Some((1, 2)));
    assert_eq!(harness.app.current_page(), 0);
    let _step = app::update(
        &mut harness.app,
        Message::SearchStep {
            step: SearchStep::Previous,
        },
    );
    assert_eq!(harness.app.search().current_position(), Some((2, 2)));
    assert_eq!(harness.app.current_page(), 1);

    // The menu bar tracks the result the field is on.
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find("2 of 2 results").is_ok(),
            "the indicator shows the current result"
        );
    }
}

/// An active search shows its highlights (the matches the main view draws);
/// closing the search removes them all and returns the menu bar to its
/// closed layout.
#[test]
fn ui_search_highlights_clear() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_boot(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 2);

    // An active search: the field is open, the query has two matches, and
    // those matches are the rectangles the main view highlights on pages 0
    // and 1.
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            query: "Provoli fixture".to_string(),
        },
    );
    let matches = harness.app.search().matches();
    assert_eq!(
        matches.len(),
        2,
        "the active search has results to highlight"
    );
    assert_eq!(matches[0].page, 0);
    assert_eq!(matches[1].page, 1);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find(search_field_id()).is_ok(), "the field is open");
        assert!(
            sim.find("1 of 2 results").is_ok(),
            "the active search is shown in the menu bar"
        );
    }

    // Closing the search removes every match (the main view draws no
    // highlights) and the field — the menu bar is back to its closed
    // layout.
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    assert!(!harness.app.search().is_open(), "the search is closed");
    assert!(
        harness.app.search().matches().is_empty(),
        "closing removes every highlight"
    );
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find(search_field_id()).is_err(), "the field is gone");
        assert!(sim.find("Search").is_ok(), "the open button is back");
    }
}

/// A zero-match query does not break the UI: it holds no results, the field
/// and the "no results" indicator stay usable, and stepping is a no-op.
#[test]
fn ui_search_empty() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_boot(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 2);

    // Open the field and type a query the fixture has no match for.
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            query: "no such string".to_string(),
        },
    );
    assert!(
        harness.app.search().matches().is_empty(),
        "a zero-match query holds no results"
    );
    assert_eq!(harness.app.search().current_position(), None);

    // Stepping is a no-op: no command, and the position is unchanged.
    let step = app::update(
        &mut harness.app,
        Message::SearchStep {
            step: SearchStep::Next,
        },
    );
    assert!(
        runtime::task::into_stream(step).is_none(),
        "there is nothing to step to"
    );
    assert_eq!(harness.app.search().current_position(), None);

    // The UI is intact: the field holds the query, and the menu bar reports
    // no results.
    {
        let mut sim = harness::view_simulator(&harness.app);
        let field = sim.find(search_field_id()).expect("the field is present");
        let Target::TextInput { content, .. } = field else {
            panic!("the field is not a text input: {field:?}")
        };
        assert_eq!(content, "no such string", "the field holds the query");
        assert!(
            sim.find("no results").is_ok(),
            "the menu bar reports no results"
        );
    }
}
