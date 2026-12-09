//! Zoom tests: the reset, the Ctrl+wheel zoom, the current-page keep, and the left view's immunity.

use crate::harness;
use crate::harness::{page_indices, thumbnail_indices};
use provoli::app::{self, Message};
use provoli::ui::{Pane, Zoom};
use std::collections::BTreeSet;

/// Task 059: the "100%" button resets the main pane to scale 1.0 (72
/// dpi), whatever the zoom was.
#[test]
fn zoom_reset() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // Two zoom-ins, then the reset.
    let _task = app::update(&mut harness.app, Message::Zoom { change: Zoom::In });
    let _task = app::update(&mut harness.app, Message::Zoom { change: Zoom::In });
    assert_eq!(harness.app.zoom(), 2.5);
    let task = app::update(
        &mut harness.app,
        Message::Zoom {
            change: Zoom::Reset,
        },
    );
    harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.zoom(), 1.0);

    // The content is at 72 dpi: 792 px per page, 10 apart.
    let mut sim = harness::view_simulator(&harness.app);
    let (content, _) = harness::pane_content(&mut sim, Pane::Main);
    assert_eq!(content.height, 10.0 * 792.0 + 9.0 * 10.0);
}

/// Task 059: while Ctrl is held, a wheel over the main pane zooms
/// instead of scrolling; without Ctrl, the wheel still scrolls.
#[test]
fn ctrl_wheel_zooms_instead_of_scrolling() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // Ctrl + wheel up zooms in: exactly one message, the zoom — the
    // wheel never reaches the scrollable, so there is no scroll report.
    let messages = harness::ctrl_wheel(harness::view_simulator(&harness.app), Pane::Main, 100.0);
    let [Message::Zoom { change }] = messages.as_slice() else {
        panic!(
            "Ctrl + wheel produces exactly the zoom, got {} message(s)",
            messages.len()
        )
    };
    assert_eq!(*change, Zoom::In, "wheel up zooms in");
    let task = app::update(&mut harness.app, Message::Zoom { change: Zoom::In });
    harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.zoom(), 2.25);

    // A plain wheel still scrolls the pane.
    let (offset, _) = harness::wheel_scrolled(&harness.app, Pane::Main, 500.0);
    assert!(offset > 0.0, "the plain wheel still scrolls: {offset}");

    // Ctrl + wheel down zooms out, back to the default.
    let messages = harness::ctrl_wheel(harness::view_simulator(&harness.app), Pane::Main, -100.0);
    let [Message::Zoom { change }] = messages.as_slice() else {
        panic!(
            "Ctrl + wheel produces exactly the zoom, got {} message(s)",
            messages.len()
        )
    };
    assert_eq!(*change, Zoom::Out, "wheel down zooms out");
    let task = app::update(&mut harness.app, Message::Zoom { change: Zoom::Out });
    harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.zoom(), 2.0);
}

/// Task 059: a zoom keeps the current page in view: the re-prepare
/// preserves the synced page, and the re-render targets that page's
/// viewport at the new scale (the scroll command aims at its top).
#[test]
fn zoom_keeps_current_page() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The user scrolls to page 3: at the default zoom its top is
    // 3 * 1594, so a 5000 px wheel lands within page 3.
    let (offset, viewport_height) = harness::wheel_scrolled(&harness.app, Pane::Main, 5000.0);
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    );
    harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.current_page(), 3);

    // The zoom keeps the panes synced on page 3 and re-renders that
    // page's viewport range at the new scale.
    let task = app::update(&mut harness.app, Message::Zoom { change: Zoom::In });
    let rendered = harness::feed_task(&mut harness.app, task);
    assert_eq!(
        harness.app.current_page(),
        3,
        "the synced page survives the zoom"
    );

    // At 2.25, page 3's top is 3 * (1782 + 10), and the viewport shows
    // page 3 alone: the request is that page ± the render buffer. The
    // re-prepare cleared the requested set, so even the buffer's pages
    // are new; of the boot's pages (0..=2), only page 0 is out of range
    // now and does not come back.
    assert_eq!(page_indices(&rendered), BTreeSet::from([1, 2, 3, 4, 5]));
}

/// Task 059: a zoom leaves the left pane untouched: the thumbnail
/// geometry and the rendered thumbnails stay where they are.
#[test]
fn zoom_ignores_left_view() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.thumbnails_rendered(), 3);

    // The left pane's content: the thumbnail column, each entry 396 px
    // plus the 16-px page-number line under it (task 061), 10 apart.
    let before = {
        let mut sim = harness::view_simulator(&harness.app);
        let (left, _) = harness::pane_content(&mut sim, Pane::Left);
        left.height
    };
    assert_eq!(before, 10.0 * (396.0 + 2.0 + 14.0) + 9.0 * 10.0);

    let task = app::update(&mut harness.app, Message::Zoom { change: Zoom::In });
    let rendered = harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.zoom(), 2.25);

    // The main pane re-prepared (its content grew)…
    let mut sim = harness::view_simulator(&harness.app);
    let (main, _) = harness::pane_content(&mut sim, Pane::Main);
    assert_eq!(main.height, 10.0 * 1782.0 + 9.0 * 10.0);
    // …and the left pane did not move.
    let (left, _) = harness::pane_content(&mut sim, Pane::Left);
    assert_eq!(left.height, before, "the thumbnails do not zoom");
    assert!(
        thumbnail_indices(&rendered).is_empty(),
        "no thumbnails re-render"
    );
    assert_eq!(
        harness.app.thumbnails_rendered(),
        3,
        "the rendered thumbnails are untouched"
    );
}
