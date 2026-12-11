//! Rendering and scroll-sync tests: the boot render, the scroll sync between the panes, the viewport's render requests, the eviction bounds, the incremental large-document render, and the thumbnails' page numbers and highlight.

use crate::harness;
use crate::harness::{page_indices, thumbnail_indices};
use iced_test::{runtime, selector::Target};
use provoli::app::{self, Message};
use provoli::ui::{App, EVICTION_BUFFER, Pane, RENDER_BUFFER, current_thumbnail_number_id};
use std::collections::BTreeSet;

/// The first 0-based index not in `rendered`: the first page the pane
/// has not yet rendered — its first pending page.
fn first_pending(rendered: &BTreeSet<usize>) -> usize {
    (0..)
        .find(|&index| !rendered.contains(&index))
        .expect("a finite document has a first pending page")
}

/// Open a file → the main view contains the page images: the boot task's
/// messages reach the app through the real `update`, and the main pane
/// lays out the document's pages.
#[test]
fn ui_open_renders_pages() {
    let mut harness = harness::Harness::boot("sample.pdf");

    // The boot request (task 056) names the top of the document in both
    // panes — the viewport height is unknown while the panes have not
    // reported — and the render buffer reaches the fixture's two pages
    // in full. Feed the render messages to the real `update`, as iced's
    // event loop would; they land in completion order, so the indices
    // are compared as sets.
    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(rendered.len(), 4, "two pages, image and thumbnail each");
    assert_eq!(page_indices(&rendered), BTreeSet::from([0, 1]));
    assert_eq!(thumbnail_indices(&rendered), BTreeSet::from([0, 1]));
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
        cosmic::iced::Vector::new(0.0, 0.0),
        "settled at the top"
    );
    let (content, _) = harness::pane_content(&mut sim, Pane::Left);
    // Each entry is the thumbnail plus the 16-px page-number line under
    // it (task 061): the number's 2-px gap and its fixed 14-px height.
    assert_eq!(
        content.height,
        2.0 * (396.0 + 2.0 + 14.0) + 10.0,
        "the left pane's content is the thumbnail column"
    );
}

/// Task 177: the window's scale factor arriving (the `Opened` query's
/// answer, or the compositor's `Rescaled`) re-rasters both panes at the
/// new density — and the layout stays in logical space, so the pane's
/// content does not change size.
#[test]
fn ui_scale_factor_change_rerenders_at_the_same_layout() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The layout before the change: the two-page column at the logical
    // zoom. The simulator's borrow of the app ends with its scope — the
    // update below needs the app mutably.
    let before = {
        let mut sim = harness::view_simulator(&harness.app);
        let (content, _) = harness::pane_content(&mut sim, Pane::Main);
        content.height
    };

    // The factor arrives: both panes re-raster at 1.25× the logical
    // scales.
    let task = app::update(&mut harness.app, Message::ScaleFactor(1.25));
    let rendered = harness::feed_task(&mut harness.app, task);
    assert_eq!(
        page_indices(&rendered),
        BTreeSet::from([0, 1]),
        "the main pane re-rasters at the new density"
    );
    assert_eq!(
        thumbnail_indices(&rendered),
        BTreeSet::from([0, 1]),
        "the thumbnails re-raster too"
    );
    assert_eq!(harness.app.scale_factor(), 1.25);

    // The layout did not move: the slots keep their logical sizes.
    let mut sim = harness::view_simulator(&harness.app);
    let (content, _) = harness::pane_content(&mut sim, Pane::Main);
    assert_eq!(content.height, before, "the layout stays in logical space");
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

    // The left report settles the left viewport the sync's mark clamps
    // against (task 069: each pane's viewport comes from its own
    // reports) — scrolling the previews within the first page, so the
    // panes do not sync.
    let (left_offset, left_viewport) = harness::wheel_scrolled(&harness.app, Pane::Left, 100.0);
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Left,
            offset: left_offset,
            viewport_height: left_viewport,
        },
    );
    assert!(
        runtime::task::into_stream(task).is_none(),
        "the same page: no resync"
    );

    // Scroll the main view down, past page two's top (1584 + 10 = 1594).
    let (offset, viewport_height) = harness::wheel_scrolled(&harness.app, Pane::Main, 2500.0);
    assert!(offset > 1594.0, "scrolled past page two's top: {offset}");

    // The real `update` turns the report into a sync command for the
    // left pane, on the same page (index 1).
    let sync = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    );
    assert!(
        runtime::task::into_stream(sync).is_some(),
        "a page change commands the other pane"
    );
    assert_eq!(harness.app.current_page(), 1);

    // The command's confirmation — the left pane reporting at the offset
    // iced actually settles the command on (clamped to its own content),
    // with the left pane's own viewport height — is deduped: no new
    // command, so the panes cannot scroll each other in a loop.
    let commanded = harness.app.page_tops(Pane::Left)[1];
    let confirmation_offset = harness
        .app
        .settled_offset(Pane::Left, commanded, left_viewport);
    let confirmation = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Left,
            offset: confirmation_offset,
            viewport_height: left_viewport,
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
            viewport_height: left_viewport,
        },
    );
    assert!(
        runtime::task::into_stream(resync).is_some(),
        "a left-pane user scroll commands the main pane"
    );
    assert_eq!(harness.app.current_page(), 0);
}

/// Task 056: after loading the ten-page fixture, only the viewport
/// range (± the render buffer) is rendered, not every page.
#[test]
fn render_requests_only_the_viewport() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    assert_eq!(harness.app.page_tops(Pane::Main).len(), 10);

    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    // The boot request names the top of the document in both panes
    // (the viewport height is unknown while the panes have not
    // reported), so the render buffer reaches a couple of pages past
    // it — a few of the ten, not all of them.
    let boot = (0..=RENDER_BUFFER).collect::<BTreeSet<usize>>();
    assert_eq!(page_indices(&rendered), boot);
    assert_eq!(thumbnail_indices(&rendered), boot);
    assert_eq!(
        harness.app.pages_rendered(),
        boot.len(),
        "few of the ten pages"
    );
    assert_eq!(
        harness.app.thumbnails_rendered(),
        boot.len(),
        "few of the ten"
    );
}

/// Task 056: scrolling the main pane to a far page requests and renders
/// that viewport's pages (± the render buffer); the left pane's
/// viewport did not move, so no thumbnails are requested.
#[test]
fn scroll_requests_the_new_viewport() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 3);

    // Wheel the main pane far down: the report names the new offset and
    // the pane's viewport height.
    let (offset, viewport_height) = harness::wheel_scrolled(&harness.app, Pane::Main, 5000.0);
    let top = harness
        .app
        .page_at_offset(Pane::Main, offset)
        .expect("a page is at the offset");
    assert!(top > 2, "scrolled past the boot request's pages: {top}");

    // The real `update` renders the viewport's range ± buffer (in
    // addition to commanding the left pane to the new page).
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    );
    let rendered = harness::feed_task(&mut harness.app, task);
    let pages = page_indices(&rendered);
    assert!(!pages.is_empty(), "the new viewport's pages render");
    assert!(pages.contains(&top), "the viewport's top page renders");
    // Every render is within the viewport's range ± the render buffer,
    // clamped at the document's end.
    let last = harness.app.page_tops(Pane::Main).len() - 1;
    let bottom = harness
        .app
        .page_at_offset(Pane::Main, offset + viewport_height - 1.0)
        .expect("a page at the viewport's bottom");
    let range = top.saturating_sub(RENDER_BUFFER)..=(bottom + RENDER_BUFFER).min(last);
    for index in &pages {
        assert!(range.contains(index), "page {index} is outside {range:?}");
    }
    assert_eq!(harness.app.current_page(), top);
    assert_eq!(
        thumbnail_indices(&rendered),
        BTreeSet::new(),
        "the left pane's viewport did not move"
    );
    assert_eq!(harness.app.thumbnails_rendered(), 3, "still only three");
}

/// Task 056: a report naming a viewport whose pages are already
/// requested is a no-op — the dedupe of in-flight requests.
#[test]
fn duplicate_request_is_ignored() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // A report at the top of page four (index 3), its viewport not
    // reaching page five.
    fn report() -> Message {
        Message::Scrolled {
            pane: Pane::Main,
            offset: 3.0 * 1594.0,
            viewport_height: 400.0,
        }
    }

    // The first report requests the viewport's range ± buffer, minus
    // what the boot request already asked for.
    let first = app::update(&mut harness.app, report());
    let rendered = harness::feed_task(&mut harness.app, first);
    assert_eq!(page_indices(&rendered), BTreeSet::from([3, 4, 5]));
    assert_eq!(harness.app.current_page(), 3);

    // The same report again names nothing new: no task at all — no
    // render stream, no command.
    let second = app::update(&mut harness.app, report());
    assert!(
        runtime::task::into_stream(second).is_none(),
        "the duplicate report asks for nothing"
    );
}

/// Scroll to the bottom of the document in steps, feeding each
/// report's render task: the descent setup for the keep-window bound
/// tests. Each wheel starts a fresh simulation at the top of the
/// content, so the pixel value is the offset the pane reports: 5000,
/// 10000, and the clamped bottom. Returns the final offset.
fn descend_to_bottom(app: &mut App) -> f32 {
    let mut offset = 0.0;
    for pixels in [5000.0, 10_000.0, 20_000.0] {
        let (new_offset, viewport_height) = harness::wheel_scrolled(app, Pane::Main, pixels);
        offset = new_offset;
        let task = app::update(
            app,
            Message::Scrolled {
                pane: Pane::Main,
                offset,
                viewport_height,
            },
        );
        harness::feed_task(app, task);
    }
    offset
}

/// Task 057: scrolling to the bottom of the document keeps the
/// rendered set bounded — the pages the viewports leave behind are
/// evicted back to the pending placeholder.
#[test]
fn descent_to_bottom_bounds_rendered() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let all = harness.app.page_tops(Pane::Main).len();

    let offset = descend_to_bottom(&mut harness.app);
    let top = harness
        .app
        .page_at_offset(Pane::Main, offset)
        .expect("the report names a page at the bottom");
    assert_eq!(top, all - 1, "scrolled to the bottom");
    // At the bottom, the keep window runs from the top page minus the
    // eviction buffer to the document's end (task 057): no more pages
    // than that stay rendered — a wider buffer would show up in the
    // bound.
    let bottom_bound = all - top.saturating_sub(EVICTION_BUFFER);
    assert!(
        harness.app.pages_rendered() <= bottom_bound,
        "the rendered set is bounded by the keep window, not the whole document: {} of {} pages",
        harness.app.pages_rendered(),
        bottom_bound
    );
}

/// Task 057: scrolling back to the top after a descent renders the
/// evicted pages again, bounding the rendered set from the top.
#[test]
fn return_scroll_bounds_rendered() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let all = harness.app.page_tops(Pane::Main).len();
    descend_to_bottom(&mut harness.app);

    // Scroll back to the top: the evicted top pages are requested again
    // and render.
    let (offset, viewport_height) = harness::wheel_scrolled(&harness.app, Pane::Main, -20_000.0);
    assert_eq!(offset, 0.0, "back at the top");
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    );
    let rendered = harness::feed_task(&mut harness.app, task);
    assert!(
        page_indices(&rendered).contains(&0),
        "the evicted top page renders again"
    );
    // Back at the top, the keep window runs from page 0 to the last
    // page the viewport crosses, plus the buffer: the bottom pages are
    // evicted in turn.
    let last = harness
        .app
        .page_at_offset(Pane::Main, viewport_height)
        .expect("the viewport crosses a page at the top");
    let top_bound = all.min(last.saturating_add(EVICTION_BUFFER) + 1);
    assert!(
        harness.app.pages_rendered() <= top_bound,
        "the bottom pages are evicted in turn: {} of {} pages",
        harness.app.pages_rendered(),
        top_bound
    );
}

/// Task 058: opening a genuinely large document renders only the
/// viewport range at load — a handful of the fifty pages per pane, not
/// the whole document.
#[test]
fn large_fixture_renders_incrementally() {
    let mut harness = harness::Harness::boot("large.pdf");
    let all = harness.app.page_tops(Pane::Main).len();
    assert_eq!(all, 50, "the fixture is the large document");

    // The boot request names the top of the document in both panes (the
    // viewport height is unknown while the panes have not reported), so
    // the render buffer reaches a couple of pages past it — a few of the
    // fifty, not all of them.
    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    let boot = (0..=RENDER_BUFFER).collect::<BTreeSet<usize>>();
    assert_eq!(page_indices(&rendered), boot);
    assert_eq!(thumbnail_indices(&rendered), boot);
    assert_eq!(
        harness.app.pages_rendered(),
        boot.len(),
        "few of the fifty pages, not the whole document"
    );
    assert_eq!(
        harness.app.thumbnails_rendered(),
        boot.len(),
        "few of the fifty thumbnails"
    );
    assert!(
        harness.app.pages_rendered() < all,
        "incremental: {} of {} pages rendered at load",
        harness.app.pages_rendered(),
        all
    );
}

/// Task 058: the pending placeholder names the page still loading (its
/// 1-based number), in both panes — the bare "Loading…" note is gone.
///
/// The panes draw the identical "Page N — loading…" text, so a `find`
/// for one number proves only that *some* pane shows it. To pin each
/// pane, the test makes the panes' pending sets diverge: the boot
/// request leaves both panes pending from the same page on; scrolling
/// the main pane down advances only its request, so the left pane's
/// first pending number then exists only in the left pane; the left
/// pane's own report (the sync command's confirmation) advances its
/// request in turn, so the main pane's first pending number exists
/// only in the main pane. Each phase then also negative-finds the
/// 0-based number of its pinned page, so the pinning holds for both
/// off-by-one directions (an up-shifted `index + 2` and a 1-based→
/// 0-based `index` regression).
#[test]
fn pending_page_shows_its_number() {
    let mut harness = harness::Harness::boot("large.pdf");
    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    // The boot request renders pages 1 to `RENDER_BUFFER + 1` (1-based)
    // in both panes; the first pending page is the next one.
    let boot = (0..=RENDER_BUFFER).collect::<BTreeSet<usize>>();
    assert_eq!(page_indices(&rendered), boot);
    assert_eq!(thumbnail_indices(&rendered), boot);
    let mut main_rendered = boot.clone();
    let mut left_rendered = boot;

    // Wheel the main pane to page 5's top (the fresh simulation starts
    // at the top of the content, so the pixels are the reported
    // offset): its request advances past the boot's, the left pane's
    // does not — the left pane's first pending number now exists only
    // in the left pane, so finding it pins the left pane's numbering.
    let (offset, viewport_height) = harness::wheel_scrolled(
        &harness.app,
        Pane::Main,
        harness.app.page_tops(Pane::Main)[4],
    );
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    );
    main_rendered.extend(page_indices(&harness::feed_task(&mut harness.app, task)));
    let left_first = first_pending(&left_rendered);
    let main_first = first_pending(&main_rendered);
    assert!(
        left_first < main_first,
        "the left pane's first pending page ({} 1-based) is rendered in the main pane (from {} on)",
        left_first + 1,
        main_first + 1
    );
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(format!("Page {} — loading…", left_first + 1))
                .is_ok(),
            "the left pane's first pending page names itself — only the left pane shows it"
        );
        assert!(
            sim.find(format!("Page {} — loading…", left_first)).is_err(),
            "the 0-based number exists in no pane — page {} (1-based) is rendered in both panes",
            left_first
        );
    }

    // The left pane's own report — the sync command's confirmation,
    // `ui_scroll_sync`'s pattern — advances its request in turn: now
    // the main pane's first pending number exists only in the main
    // pane, pinning its numbering.
    let (offset, viewport_height) = harness::wheel_scrolled(
        &harness.app,
        Pane::Left,
        harness.app.page_tops(Pane::Left)[4],
    );
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            pane: Pane::Left,
            offset,
            viewport_height,
        },
    );
    left_rendered.extend(thumbnail_indices(&harness::feed_task(
        &mut harness.app,
        task,
    )));
    assert!(
        main_first < first_pending(&left_rendered),
        "the main pane's first pending page ({} 1-based) is rendered in the left pane",
        main_first + 1
    );
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(format!("Page {} — loading…", main_first + 1))
                .is_ok(),
            "the main pane's first pending page names itself — only the main pane shows it"
        );
        assert!(
            sim.find(format!("Page {} — loading…", main_first)).is_err(),
            "the 0-based number exists in no pane — page {} (1-based) is rendered in both panes",
            main_first
        );
        assert!(
            sim.find("Page 50 — loading…").is_ok(),
            "the last pending page names itself too"
        );
        assert!(sim.find("Loading…").is_err(), "the bare note is gone");
    }
}

/// Task 061: each thumbnail in the left pane is followed by its 1-based
/// page number: the numbers are the pages' 1-based indices, under their
/// thumbnails, stacked one entry apart.
#[test]
fn thumbnails_show_page_numbers() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let mut sim = harness::view_simulator(&harness.app);
    // The fixture's two pages: "1" and "2", each unique in pages mode —
    // the pending notes are "Page N — loading…", the jump field is a
    // text input.
    let first = sim.find("1").expect("the first page's number");
    let second = sim.find("2").expect("the second page's number");

    // The first number sits under the first thumbnail: its top is the
    // thumbnail's bottom plus the 2-px gap, the content's top while
    // nothing is scrolled. The fixture's thumbnails are 396 px tall.
    let (content, translation) = harness::pane_content(&mut sim, Pane::Left);
    assert_eq!(
        translation,
        cosmic::iced::Vector::new(0.0, 0.0),
        "nothing scrolled"
    );
    assert_eq!(
        first.bounds().y,
        content.y + 396.0 + 2.0,
        "the number is under its thumbnail"
    );
    // The numbers stack one entry apart, in the left pane's own
    // geometry: the entry pitch its tops name.
    let tops = harness.app.page_tops(Pane::Left);
    assert_eq!(
        second.bounds().y - first.bounds().y,
        tops[1] - tops[0],
        "the numbers are one entry row apart"
    );
    // Centered on the column, like the thumbnails.
    assert_eq!(
        first.bounds().center().x,
        second.bounds().center().x,
        "the numbers share the column's center line"
    );
}

/// Task 061: the current page's number is visually distinguished: at
/// boot the chip is under page 1's number, and clicking page 2's
/// thumbnail moves it under page 2's.
#[test]
fn current_page_thumbnail_highlighted() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // At boot page 1 is current: the chip wraps its number — zero
    // padding, so the chip and the number have the same bounds — and
    // nothing else.
    {
        let mut sim = harness::view_simulator(&harness.app);
        let chip_target = sim
            .find(current_thumbnail_number_id())
            .expect("the chip is present");
        assert!(
            matches!(chip_target, Target::Container { .. }),
            "the chip is a container: {chip_target:?}"
        );
        let chip = chip_target.bounds();
        assert_eq!(
            chip,
            sim.find("1").expect("page 1's number").bounds(),
            "the chip wraps page 1's number"
        );
        assert_ne!(
            chip,
            sim.find("2").expect("page 2's number").bounds(),
            "page 2's number is not highlighted"
        );
    }

    // Clicking page 2's thumbnail makes it current, and the highlight
    // moves with it.
    let task = app::update(&mut harness.app, Message::ThumbnailClicked { page: 1 });
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the click commands the panes"
    );
    assert_eq!(harness.app.current_page(), 1, "page 2 is current");

    let mut sim = harness::view_simulator(&harness.app);
    let chip = sim
        .find(current_thumbnail_number_id())
        .expect("the chip is present")
        .bounds();
    assert_eq!(
        chip,
        sim.find("2").expect("page 2's number").bounds(),
        "the chip wraps page 2's number"
    );
    assert_ne!(
        chip,
        sim.find("1").expect("page 1's number").bounds(),
        "page 1's number is no longer highlighted"
    );
}
