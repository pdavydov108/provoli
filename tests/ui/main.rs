//! Headless UI tests: boot the real app with a fixture PDF and drive it
//! through iced's test simulator. Task 023 covers opening a file (the
//! pages render) and the panes' scroll sync; tasks 024 and 025 build on
//! this scaffold.

mod harness;

use iced_test::runtime;
use provoli::app::{self, Message};
use provoli::ui::Pane;

/// Open a file → the main view contains the page images: the boot task's
/// messages reach the app through the real `update`, and the main pane
/// lays out the document's pages.
#[test]
fn ui_open_renders_pages() {
    let mut harness = harness::Harness::boot("sample.pdf");

    // The boot task renders the fixture's two pages, page-major and in
    // document order (main image, then thumbnail, per page). Feed the
    // messages to the real `update`, as iced's event loop would.
    let rendered = harness::task_messages(harness.boot_task);
    assert_eq!(rendered.len(), 4, "two pages, image and thumbnail each");
    assert!(matches!(
        rendered[0],
        Message::PageRendered { index: 0, .. }
    ));
    assert!(matches!(
        rendered[1],
        Message::ThumbnailRendered { index: 0, .. }
    ));
    for message in rendered {
        let _task = app::update(&mut harness.app, message);
    }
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
