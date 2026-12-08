//! Headless UI tests: boot the real app with a fixture PDF and drive it
//! through iced's test simulator. Task 023 covers opening a file (the
//! pages render) and the panes' scroll sync; task 024 covers the search
//! flow; task 025 covers bookmarks; task 056 covers on-demand page
//! rendering; task 057 covers the eviction of off-screen images; task
//! 058 covers the large-document acceptance; task 059 covers the main
//! pane's zoom; task 060 covers the jump-to-page field; task 061 covers
//! the page numbers under the thumbnails; task 064 covers the resizable
//! pane divider; task 085 covers the icon-only controls' tooltips. The
//! file menu (task 065), the recents (task 025's other half) and the
//! document-properties popup (task 066) are covered data-level in
//! `src/app.rs` instead: the cosmic menu widget and the header's
//! controls are unreachable to the simulator (task 104's re-scope).

mod harness;

use std::collections::BTreeSet;

use iced_test::{
    Simulator, runtime,
    selector::{Candidate, Target},
};
use provoli::app::{self, Message, left_pane_toggle_id, menu_bar_id};
use provoli::ui::{
    App, EVICTION_BUFFER, LeftMode, Pane, RENDER_BUFFER, SearchStep, Zoom, bookmark_edit_field_id,
    current_thumbnail_number_id, jump_field_id, magnifier_button_id, search_field_id,
    tab_button_id, tab_ink_nudge,
};

/// The main-pane page indices in `messages`, as a set: the renders land
/// in completion order (task 056), never in document order.
fn page_indices(messages: &[Message]) -> BTreeSet<usize> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::PageRendered { index, .. } => Some(*index),
            _ => None,
        })
        .collect()
}

/// The left-pane thumbnail indices in `messages`, as a set.
fn thumbnail_indices(messages: &[Message]) -> BTreeSet<usize> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::ThumbnailRendered { index, .. } => Some(*index),
            _ => None,
        })
        .collect()
}

/// The first 0-based index not in `rendered`: the first page the pane
/// has not yet rendered — its first pending page.
fn first_pending(rendered: &BTreeSet<usize>) -> usize {
    (0..)
        .find(|&index| !rendered.contains(&index))
        .expect("a finite document has a first pending page")
}

/// The jump-to-page input's content in the app's view (task 060;
/// task 111): whatever the editable input currently shows — the bare
/// current page while it mirrors the scroll state. The static
/// `" / total"` suffix beside it is a separate widget
/// (`jump_field_suffix`). The field lives in the header (task 102), so
/// the frame simulator (task 118) is what builds it.
fn jump_field_content(app: &App) -> String {
    let mut sim = harness::frame_simulator(app);
    let field = sim.find(jump_field_id()).expect("the field is present");
    let Target::TextInput { content, .. } = field else {
        panic!("the field is not a text input: {field:?}")
    };
    content
}

/// The jump field's static `" / total"` suffix in the app's view
/// (task 111; task 113): the plain text widget beside the input, or
/// `None` while no document is open (the field itself is absent then,
/// task 114). The match is anchored to the field's own bounds — the
/// text must sit to the right of the input and on its row (the
/// candidate's vertical extent overlaps the input's) — so a bookmark
/// title or document name starting with " / " cannot false-positive.
/// As with the input, the field lives in the header, so the frame
/// simulator (task 118) is what builds it.
fn jump_field_suffix(app: &App) -> Option<String> {
    let mut sim = harness::frame_simulator(app);
    let field = sim.find(jump_field_id()).ok()?;
    let field_bounds = field.bounds();
    sim.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content, bounds, ..
        } if content.starts_with(" / ")
            && bounds.x > field_bounds.x + field_bounds.width
            && bounds.y < field_bounds.y + field_bounds.height
            && bounds.y + bounds.height > field_bounds.y =>
        {
            Some(content.to_string())
        }
        _ => None,
    })
    .ok()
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
                window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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

/// Query → results exist, and the next/previous buttons navigate between
/// them (wrapping at the ends), commanding both panes to the result's page.
#[test]
fn ui_search_navigate() {
    let mut harness = harness::Harness::boot("sample.pdf");
    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(rendered.len(), 4, "both fixture pages render");
    assert_eq!(harness.app.page_tops(Pane::Main).len(), 2);

    // Open the field: it appears in the menu bar with no results yet, and
    // the magnifier that opened it moves into the field's left end — it is
    // no longer a bar control (task 100).
    let _task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    assert_eq!(harness.app.search().current_position(), None);
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(
            sim.find(search_field_id()).is_ok(),
            "the search field is present"
        );
        assert!(
            sim.find(harness::text_match("no results")).is_ok(),
            "an open field shows no results"
        );
        assert!(
            sim.find(magnifier_button_id()).is_err(),
            "the magnifier is in the field, not the bar"
        );
    }

    // Type the query: the fixture has two matches, one per page, in
    // document order; the field lands on the first.
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
            step: SearchStep::Next,
        },
    );
    assert_eq!(harness.app.search().current_position(), Some((1, 2)));
    assert_eq!(harness.app.current_page(), 0);
    let _step = app::update(
        &mut harness.app,
        Message::SearchStep {
            window: app::MAIN_WINDOW,
            step: SearchStep::Previous,
        },
    );
    assert_eq!(harness.app.search().current_position(), Some((2, 2)));
    assert_eq!(harness.app.current_page(), 1);

    // The main pane's counter (task 067) tracks the result the field is
    // on.
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(
            sim.find(harness::text_match("2 of 2 results")).is_ok(),
            "the counter shows the current result"
        );
    }
}

/// A gap between the File menu and the magnifier that proves the
/// magnifier is right-aligned (the fill space, not the file menu, takes
/// the width between them). A magnifier next to the menu would leave a
/// gap of the header's spacing; right-aligned it leaves hundreds.
const SEARCH_RIGHT_END_GAP: f32 = 200.0;

/// The search works like COSMIC Files (task 100): the magnifier at the
/// bar's right end opens the field in its place — the magnifier inside the
/// field's left end, the field focused, the `Aa` `‹` `›` `×` controls to
/// its right — and `×` closes it, restoring the magnifier.
#[test]
fn ui_search_magnifier_opens_and_closes() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // Closed bar: the magnifier is the bar's right-end control (before the
    // jump field — the field needs a document, task 114 — hence the
    // booted fixture), not the "Search" text it used to be.
    {
        let mut sim = harness::frame_simulator(&harness.app);
        let icon = sim.find(magnifier_button_id()).expect("the magnifier");
        let jump = sim.find(jump_field_id()).expect("the jump field");
        assert!(
            icon.bounds().x < jump.bounds().x,
            "the magnifier sits before the jump field: icon {:?} vs jump {:?}",
            icon.bounds(),
            jump.bounds()
        );
        // Right end: the fill space — not the file menu — takes the width
        // between the menu bar and the magnifier (the menu bar reports
        // its container; the "File" label inside it is unreachable to
        // the simulator — the cosmic menu reports no candidates,
        // task 104's finding).
        let menu = sim.find(menu_bar_id()).expect("the file menu");
        let gap = icon.bounds().x - (menu.bounds().x + menu.bounds().width);
        assert!(
            gap > SEARCH_RIGHT_END_GAP,
            "the magnifier is right-aligned, not next to the file menu: gap {gap}"
        );
        assert!(sim.find("Search").is_err(), "no 'Search' text in the bar");
    }

    // Clicking the magnifier reports the toggle; opening the search issues
    // the field's focus command (the focused field is the view's single
    // accent element, task 100).
    let open = {
        let mut sim = harness::frame_simulator(&harness.app);
        sim.click(magnifier_button_id()).expect("the magnifier");
        sim.into_messages().collect::<Vec<_>>()
    };
    let [Message::SearchToggled { .. }] = open.as_slice() else {
        panic!(
            "the magnifier's press reports the toggle, got {} message(s)",
            open.len()
        )
    };
    let open_task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    assert!(
        runtime::task::into_stream(open_task).is_some(),
        "opening the search focuses the field"
    );

    // Open bar: the field is present, its `Aa` `‹` `›` `×` controls sit to
    // its right in order, and the magnifier is in the field, not the bar.
    {
        let mut sim = harness::frame_simulator(&harness.app);
        let mut previous_x = sim
            .find(search_field_id())
            .expect("the field is present")
            .bounds()
            .x;
        for control in ["Aa", "‹", "›", "×"] {
            let bounds = sim
                .find(harness::text_match(control))
                .expect(control)
                .bounds();
            assert!(
                bounds.x > previous_x,
                "{control} sits to the right of the field / prior control: \
                 {previous_x} vs {bounds:?}"
            );
            previous_x = bounds.x;
        }
        assert!(
            sim.find(magnifier_button_id()).is_err(),
            "the magnifier is in the field, not the bar"
        );
    }

    // The open bar's `×` closes the search, restoring the magnifier;
    // closing issues no command.
    let close = {
        let mut sim = harness::frame_simulator(&harness.app);
        sim.click(harness::text_match("×"))
            .expect("the close button");
        sim.into_messages().collect::<Vec<_>>()
    };
    let [Message::SearchToggled { .. }] = close.as_slice() else {
        panic!(
            "the close button's press reports the toggle, got {} message(s)",
            close.len()
        )
    };
    let close_task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    assert!(!harness.app.search().is_open(), "the search is closed");
    assert!(
        runtime::task::into_stream(close_task).is_none(),
        "closing the search issues no command"
    );
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(
            sim.find(magnifier_button_id()).is_ok(),
            "the magnifier is back"
        );
        assert!(sim.find(search_field_id()).is_err(), "the field is gone");
    }
}

/// An active search shows its highlights (the matches the main view draws);
/// closing the search removes them all and returns the menu bar to its
/// closed layout.
#[test]
fn ui_search_highlights_clear() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 2);

    // An active search: the field is open, the query has two matches, and
    // those matches are the rectangles the main view highlights on pages 0
    // and 1.
    let _task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            window: app::MAIN_WINDOW,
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
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(sim.find(search_field_id()).is_ok(), "the field is open");
        assert!(
            sim.find(harness::text_match("1 of 2 results")).is_ok(),
            "the active search's counter floats on the main pane"
        );
    }

    // Closing the search removes every match (the main view draws no
    // highlights) and the field — the menu bar is back to its closed
    // layout.
    let _task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    assert!(!harness.app.search().is_open(), "the search is closed");
    assert!(
        harness.app.search().matches().is_empty(),
        "closing removes every highlight"
    );
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(sim.find(search_field_id()).is_err(), "the field is gone");
        assert!(
            sim.find(magnifier_button_id()).is_ok(),
            "the magnifier is back in the bar"
        );
    }
}

/// The key plumbing (task 130): the same character press — with no
/// field focused, the view leaves it unconsumed and the key
/// subscription reports it as `Message::Key`; with the jump field
/// focused, the field keeps its key — the view captures the press and
/// reports the typed character, and the key subscription stays silent.
#[test]
fn ui_key_plumbing_suppresses_the_focused_field() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let typed = cosmic::iced::core::SmolStr::new_inline("5");
    let event = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(typed.clone()),
        cosmic::iced::keyboard::Modifiers::empty(),
        Some(typed.clone()),
    );

    // No field focused: the view leaves the press unconsumed — it
    // reports nothing — and the key subscription reports the key.
    {
        let mut sim = harness::frame_simulator(&harness.app);
        let status = sim
            .simulate([event.clone()])
            .first()
            .copied()
            .expect("the simulated press has a status");
        assert_eq!(
            status,
            cosmic::iced::event::Status::Ignored,
            "with no field focused the view leaves the press unconsumed"
        );
        assert!(
            sim.into_messages().next().is_none(),
            "the view reports nothing"
        );

        let reported = harness::key_subscription_messages(&event, status);
        let [message] = reported.as_slice() else {
            panic!(
                "the key subscription reports the press, got {} message(s)",
                reported.len()
            )
        };
        let Message::Key { key, modifiers, .. } = message else {
            panic!("the press reports the key message, got {message:?}")
        };
        assert_eq!(key, &cosmic::iced::keyboard::Key::Character(typed.clone()));
        assert!(modifiers.is_empty(), "no modifiers were held");
    }

    // The jump field focused: the field keeps its key — the view
    // captures the press and reports the typed character, and the key
    // subscription stays silent.
    {
        let mut sim = harness::frame_simulator(&harness.app);
        sim.click(jump_field_id()).expect("the jump field");
        let status = sim
            .simulate([event.clone()])
            .first()
            .copied()
            .expect("the simulated press has a status");
        assert_eq!(
            status,
            cosmic::iced::event::Status::Captured,
            "the focused field captures its own key"
        );
        assert!(
            harness::key_subscription_messages(&event, status).is_empty(),
            "the focused field's key reports no shortcut"
        );

        let messages: Vec<Message> = sim.into_messages().collect();
        let [message] = messages.as_slice() else {
            panic!(
                "the field reports the typed character, got {} message(s)",
                messages.len()
            )
        };
        let Message::JumpField { text, .. } = message else {
            panic!("the field keeps its key, got {message:?}")
        };
        // The field mirrored the current page ("1") before the press;
        // the typed character lands where the click put the cursor.
        assert_eq!(text, "15");
    }
}

/// Press `event` in the app's view and return what the key
/// subscription reports (tasks 131–133): the simulator decides the
/// view's status — no field is focused, so the press is left
/// unconsumed — and the real key subscription reports it, as the
/// runtime would.
fn key_press_message(app: &App, event: &cosmic::iced::Event) -> Message {
    // The simulator's borrow of the app must end before the caller
    // uses the app mutably, so the status is the block's only
    // survivor.
    let status = {
        let mut sim = harness::frame_simulator(app);
        sim.simulate([event.clone()])
            .first()
            .copied()
            .expect("the simulated press has a status")
    };
    assert_eq!(
        status,
        cosmic::iced::event::Status::Ignored,
        "no field is focused, so the view leaves the press unconsumed"
    );
    let reported = harness::key_subscription_messages(event, status);
    let [message] = reported.as_slice() else {
        panic!(
            "the key subscription reports the press, got {} message(s)",
            reported.len()
        )
    };
    let Message::Key { key, modifiers, .. } = message else {
        panic!("the press reports the key message, got {message:?}")
    };
    // The slice borrow leaves `key` as a reference; the clone owns it
    // for the message.
    Message::Key {
        window: app::MAIN_WINDOW,
        key: key.clone(),
        modifiers: *modifiers,
    }
}

/// Press `event` in the app's view and route what the key subscription
/// reports through `update` (task 131). Returns the app's task for the
/// press.
fn key_press_task(app: &mut App, event: &cosmic::iced::Event) -> cosmic::iced::Task<Message> {
    app::update(app, key_press_message(app, event))
}

/// The page-navigation hotkeys (task 131): real key presses through the
/// real key subscription — Page Down lands both panes on the next page
/// (the jump field mirrors it), Page Up steps back, and Page Up on the
/// first page does nothing: no wrap.
#[test]
fn ui_page_navigation_hotkeys_step_the_pages() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(
        harness.app.current_page(),
        0,
        "the two-page fixture opens on page 1"
    );

    let page_down = harness::key_press_event(
        cosmic::iced::keyboard::key::Named::PageDown,
        cosmic::iced::keyboard::Modifiers::empty(),
        None,
    );
    let page_up = harness::key_press_event(
        cosmic::iced::keyboard::key::Named::PageUp,
        cosmic::iced::keyboard::Modifiers::empty(),
        None,
    );

    // Page Down: the press reports `Message::Key`, and the app
    // commands the panes to page 2 — the field mirrors it. The task
    // carries only the panes' scroll commands (the harness cannot apply
    // them), so the landing is asserted on the app's state.
    let task = key_press_task(&mut harness.app, &page_down);
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the panes are commanded to the next page"
    );
    assert_eq!(harness.app.current_page(), 1, "both panes on page 2");
    assert_eq!(jump_field_content(&harness.app), "2");

    // Page Up steps back to page 1.
    let task = key_press_task(&mut harness.app, &page_up);
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the panes are commanded to the previous page"
    );
    assert_eq!(harness.app.current_page(), 0, "both panes on page 1");
    assert_eq!(jump_field_content(&harness.app), "1");

    // Page Up on the first page does nothing: no command, no move.
    let task = key_press_task(&mut harness.app, &page_up);
    assert!(
        runtime::task::into_stream(task).is_none(),
        "the step that would not move commands nothing"
    );
    assert_eq!(harness.app.current_page(), 0, "the page never moved");
}

/// The Ctrl+F hotkey (task 133): real key presses through the real key
/// subscription — the first opens the search and issues the field's
/// focus command, and the second keeps the search open: evince's
/// Ctrl+F never toggles the bar closed.
#[test]
fn ui_ctrl_f_opens_the_search() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert!(!harness.app.search().is_open());

    let ctrl_f = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("f")),
        cosmic::iced::keyboard::Modifiers::CTRL,
        None,
    );

    // The first press opens the search and issues the field's focus
    // command (the harness cannot apply it; the state and the command
    // are the assertions).
    let task = key_press_task(&mut harness.app, &ctrl_f);
    assert!(harness.app.search().is_open(), "the search is open");
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the field's focus command"
    );

    // The second press keeps the search open and re-issues the focus.
    let task = key_press_task(&mut harness.app, &ctrl_f);
    assert!(
        harness.app.search().is_open(),
        "Ctrl+F does not toggle the bar closed"
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the focus command is re-issued"
    );
}

/// The Ctrl+O hotkey (task 133): the real press is left unconsumed by
/// the view and reported by the key subscription as exactly the
/// message the arm binds. The arm itself is the one-line
/// `open_file_picker()` call — the same call as the File → Open arm
/// (task 020) — and is not run in tests: it opens the native picker
/// dialog (task 065 tested the menu path only up to the message).
#[test]
fn ui_ctrl_o_is_reported_to_the_open_arm() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let ctrl_o = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("o")),
        cosmic::iced::keyboard::Modifiers::CTRL,
        None,
    );
    let message = key_press_message(&harness.app, &ctrl_o);
    let Message::Key { key, modifiers, .. } = message else {
        panic!("the press reports the key message");
    };
    assert_eq!(
        key,
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("o")),
        "the `o` character"
    );
    assert_eq!(
        modifiers,
        cosmic::iced::keyboard::Modifiers::CTRL,
        "exactly Ctrl"
    );
}

/// The single key message `event`'s subscription reports for the
/// `status` the view decided (task 133): the extraction half of
/// `key_press_message`, for a test that collected the status from its
/// own simulated pass.
fn key_report(event: &cosmic::iced::Event, status: cosmic::iced::event::Status) -> Message {
    let reported = harness::key_subscription_messages(event, status);
    let [message] = reported.as_slice() else {
        panic!(
            "the key subscription reports the press, got {} message(s)",
            reported.len()
        )
    };
    message.clone()
}

/// The action hotkeys against a focused header field (task 133):
/// evince's accelerator semantics — the bindings fire even while a
/// field is focused. The fork's text input captures only the keys it
/// handles: typing (the field swallows a plain `f` as a typed
/// character), Ctrl+A/C/V/X, the editing keys, and Escape. The
/// backend delivers a Ctrl+letter as its control character (xkb's
/// utf8 for the press) and the widget filters control characters out
/// of the typed text, and F9 delivers no text at all — so the four
/// hotkeys pass through the focused field unconsumed and the key
/// subscription reports them as usual.
#[test]
fn ui_action_hotkeys_fire_even_with_a_focused_field() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert!(harness.app.left_visible());

    // The presses, each with the `text` the backend delivers: the
    // typed character for the plain key, its control character for
    // the Ctrl+letters, nothing for F9.
    let plain_f = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("f")),
        cosmic::iced::keyboard::Modifiers::empty(),
        Some(cosmic::iced::core::SmolStr::new_inline("f")),
    );
    let ctrl_f = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("f")),
        cosmic::iced::keyboard::Modifiers::CTRL,
        Some(cosmic::iced::core::SmolStr::new_inline("\u{6}")),
    );
    let ctrl_l = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("l")),
        cosmic::iced::keyboard::Modifiers::CTRL,
        Some(cosmic::iced::core::SmolStr::new_inline("\u{c}")),
    );
    let ctrl_o = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("o")),
        cosmic::iced::keyboard::Modifiers::CTRL,
        Some(cosmic::iced::core::SmolStr::new_inline("\u{f}")),
    );
    let f9 = harness::key_press_event(
        cosmic::iced::keyboard::key::Named::F9,
        cosmic::iced::keyboard::Modifiers::empty(),
        None,
    );

    // One simulated pass with the jump field focused: the plain
    // letter is the field's own input, and the four hotkeys pass
    // through unconsumed.
    let (plain_status, ctrl_f_status, ctrl_l_status, ctrl_o_status, f9_status) = {
        let mut sim = harness::frame_simulator(&harness.app);
        sim.click(jump_field_id()).expect("the jump field");
        let mut pressed = |event: &cosmic::iced::Event| {
            sim.simulate([event.clone()])
                .first()
                .copied()
                .expect("the simulated press has a status")
        };
        (
            pressed(&plain_f),
            pressed(&ctrl_f),
            pressed(&ctrl_l),
            pressed(&ctrl_o),
            pressed(&f9),
        )
    };

    assert_eq!(
        plain_status,
        cosmic::iced::event::Status::Captured,
        "the field types its own plain letter"
    );
    assert!(
        harness::key_subscription_messages(&plain_f, plain_status).is_empty(),
        "the field's own input reports no shortcut"
    );
    for status in [ctrl_f_status, ctrl_l_status, ctrl_o_status, f9_status] {
        assert_eq!(
            status,
            cosmic::iced::event::Status::Ignored,
            "the focused field does not capture the hotkey"
        );
    }

    // The reported hotkeys reach the app and it acts on each: the
    // search opens with its field's focus commanded.
    let task = app::update(&mut harness.app, key_report(&ctrl_f, ctrl_f_status));
    assert!(harness.app.search().is_open(), "the search opens");
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the field's focus command"
    );

    // The jump field gets its focus command.
    let task = app::update(&mut harness.app, key_report(&ctrl_l, ctrl_l_status));
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the field's focus command"
    );

    // Ctrl+O is reported to the open arm as exactly the message it
    // binds (the arm itself opens the native picker — not run here).
    let Message::Key { key, modifiers, .. } = key_report(&ctrl_o, ctrl_o_status) else {
        panic!("the press reports the key message");
    };
    assert_eq!(
        key,
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("o")),
        "the `o` character"
    );
    assert_eq!(
        modifiers,
        cosmic::iced::keyboard::Modifiers::CTRL,
        "exactly Ctrl"
    );

    // The pane toggles.
    let _task = app::update(&mut harness.app, key_report(&f9, f9_status));
    assert!(!harness.app.left_visible(), "the pane is hidden");
}

/// The "Aa" toggle re-runs the current query with the new case
/// sensitivity (task 071): an uppercase query goes from "no results" to
/// two matches, and back.
#[test]
fn ui_search_case_toggle() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 2);

    // Open the field and type a query that only matches case-insensitively:
    // the default search holds no results.
    let _task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            window: app::MAIN_WINDOW,
            query: "PROVOLI".to_string(),
        },
    );
    assert!(
        harness.app.search().matches().is_empty(),
        "the default search is case-sensitive"
    );
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(
            sim.find(harness::text_match("Aa")).is_ok(),
            "the match-case toggle is present"
        );
        assert!(
            sim.find(harness::text_match("no results")).is_ok(),
            "the uppercase query holds no results"
        );
    }

    // The press emits exactly the toggle's new state, and the real
    // `update` re-runs the query: the fixture line's uppercase prefix now
    // matches both pages.
    let _task = press_case_toggle(&mut harness.app, false);
    assert!(!harness.app.search().case_sensitive());
    assert_eq!(harness.app.search().matches().len(), 2);
    assert_eq!(harness.app.search().current_position(), Some((1, 2)));
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(
            sim.find(harness::text_match("1 of 2 results")).is_ok(),
            "the re-run found the two matches"
        );
    }

    // Toggling back restores the case-sensitive miss.
    let _task = press_case_toggle(&mut harness.app, true);
    assert!(harness.app.search().case_sensitive());
    assert!(harness.app.search().matches().is_empty());
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(
            sim.find(harness::text_match("no results")).is_ok(),
            "case-sensitive again: no matches"
        );
    }
}

/// Press the open search's "Aa" toggle and feed its exact message through
/// the real `update`. `expected` is the state the toggle must report —
/// its new state — so a desync between the widget and the app state fails
/// the test.
fn press_case_toggle(app: &mut App, expected: bool) -> cosmic::iced::Task<Message> {
    let mut sim = harness::frame_simulator(app);
    sim.click(harness::text_match("Aa"))
        .expect("the match-case toggle");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::SearchCaseToggled { case_sensitive, .. }] = messages.as_slice() else {
        panic!(
            "the press emits exactly the toggle message, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(
        *case_sensitive, expected,
        "the toggle reports its new state"
    );
    app::update(
        app,
        Message::SearchCaseToggled {
            window: app::MAIN_WINDOW,
            case_sensitive: *case_sensitive,
        },
    )
}

/// A zero-match query does not break the UI: it holds no results, the field
/// and the "no results" indicator stay usable, and stepping is a no-op.
#[test]
fn ui_search_empty() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 2);

    // Open the field and type a query the fixture has no match for.
    let _task = app::update(
        &mut harness.app,
        Message::SearchToggled {
            window: app::MAIN_WINDOW,
        },
    );
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            window: app::MAIN_WINDOW,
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
            window: app::MAIN_WINDOW,
            step: SearchStep::Next,
        },
    );
    assert!(
        runtime::task::into_stream(step).is_none(),
        "there is nothing to step to"
    );
    assert_eq!(harness.app.search().current_position(), None);

    // The UI is intact: the field is present, and the counter reports
    // no results. The query it displays is the app's (the vendored
    // cosmic text input exposes no readable text to the simulator —
    // its state's `text()` is a `todo!()`, task 118's Notes).
    assert_eq!(
        harness.app.search().query(),
        "no such string",
        "the field holds the query"
    );
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(sim.find(search_field_id()).is_ok(), "the field is present");
        assert!(
            sim.find(harness::text_match("no results")).is_ok(),
            "the counter reports no results"
        );
    }
}

/// Switching the left pane to the outline lists the document's outline
/// sorted by page, and clicking an entry navigates the main view to
/// that page (task 069).
#[test]
fn ui_outline_navigate() {
    let mut harness = harness::Harness::boot("bookmarks.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(harness.app.pages_rendered(), 2);

    // The fixture's outline resolves to three bookmarks, sorted by page
    // (the "ghost" entry points at nothing and is skipped).
    let bookmarks = harness
        .app
        .bookmarks()
        .iter()
        .map(|b| (b.title.as_str(), b.page))
        .collect::<Vec<_>>();
    assert_eq!(
        bookmarks,
        [
            ("Provoli bookmark: one", 0),
            ("Provoli bookmark: intro", 0),
            ("Provoli bookmark: two", 1),
        ]
    );

    // To the outline: its scrollable is commanded to its remembered
    // position (the top, while it has not reported), and the entries
    // replace the previews.
    let task = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Outline,
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "switching to the outline commands its scrollable"
    );
    assert_eq!(harness.app.left_mode(), LeftMode::Outline);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find("Provoli bookmark: one").is_ok(),
            "the first page's entries are listed"
        );
        assert!(sim.find("Provoli bookmark: intro").is_ok());
        assert!(
            sim.find("Provoli bookmark: two").is_ok(),
            "the second page's entry is listed after them"
        );
        assert!(
            sim.find("p. 2").is_ok(),
            "each entry shows its 1-based page"
        );
    }

    // Clicking an entry navigates: the press emits the entry's page, and
    // the real `update` commands the main pane to it.
    let mut sim = harness::view_simulator(&harness.app);
    sim.click("Provoli bookmark: two")
        .expect("the bookmark entry");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::ThumbnailClicked { page, .. }] = messages.as_slice() else {
        panic!(
            "the press emits the entry's page, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(*page, 1, "the entry points at page two");
    let navigate = app::update(
        &mut harness.app,
        Message::ThumbnailClicked {
            window: app::MAIN_WINDOW,
            page: *page,
        },
    );
    assert!(
        runtime::task::into_stream(navigate).is_some(),
        "the main pane is commanded to the page"
    );
    assert_eq!(harness.app.current_page(), 1);
}

/// Press the Bookmarks mode's add button and run the real `update`
/// (task 070).
fn press_add_bookmark(app: &mut App) {
    let mut sim = harness::view_simulator(app);
    sim.click("+ Add current page").expect("the add button");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::BookmarkAdded { .. }] = messages.as_slice() else {
        panic!(
            "the press emits exactly the add message, got {} message(s)",
            messages.len()
        );
    };
    let _task = app::update(
        app,
        Message::BookmarkAdded {
            window: app::MAIN_WINDOW,
        },
    );
}

/// Press the Bookmarks mode's tab and run the real `update` (task
/// 070).
fn press_bookmarks_tab(app: &mut App) {
    let mut sim = harness::view_simulator(app);
    sim.click("★").expect("the bookmarks tab");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::LeftModeChanged { mode, .. }] = messages.as_slice() else {
        panic!(
            "the press emits exactly the mode message, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(*mode, LeftMode::Bookmarks, "the star tab names its mode");
    let _task = app::update(
        app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Bookmarks,
        },
    );
}

/// Pressing the Bookmarks mode's add button records the current page
/// with the default title: the row appears in the mode, and the state
/// and the storage file hold the entry (task 070).
#[test]
fn ui_bookmark_add() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    press_bookmarks_tab(&mut harness.app);

    // The empty state: the add button and the hint.
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find("+ Add current page").is_ok(),
            "the add button is present"
        );
        assert!(
            sim.find("No bookmarks yet").is_ok(),
            "the empty state shows the hint"
        );
    }

    // The add button records the current page (page one at boot) with
    // the default title.
    press_add_bookmark(&mut harness.app);
    assert_eq!(harness.app.user_bookmarks().len(), 1);
    assert_eq!(harness.app.user_bookmarks()[0].title, "Page 1");
    assert_eq!(harness.app.user_bookmarks()[0].page, 0);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("Page 1").is_ok(), "the row's title");
        assert!(sim.find("p. 1").is_ok(), "the row's 1-based page");
        assert!(
            sim.find("No bookmarks yet").is_err(),
            "the hint is gone with its empty state"
        );
    }

    // The storage file (the temp HOME's) holds the entry under the
    // fixture's path.
    let stored = provoli::core::user_bookmarks::load(&harness::bookmarks_file())
        .get(
            harness::fixtures_dir()
                .join("many-pages.pdf")
                .to_str()
                .expect("the path is UTF-8"),
        )
        .cloned()
        .expect("the fixture's entry");
    assert_eq!(stored, harness.app.user_bookmarks());
}

/// Pressing a row's × removes the entry from the state and the storage
/// file: with the last entry gone, the file drops the document's key
/// (task 070).
#[test]
fn ui_bookmark_remove() {
    let mut harness = harness::Harness::boot("bookmarks.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    press_bookmarks_tab(&mut harness.app);
    press_add_bookmark(&mut harness.app);
    assert_eq!(harness.app.user_bookmarks().len(), 1);

    // The row's × emits exactly the removal of that row's index (the
    // storage file's order).
    let index;
    {
        let mut sim = harness::view_simulator(&harness.app);
        sim.click("×").expect("the row's remove button");
        let messages = sim.into_messages().collect::<Vec<_>>();
        let [Message::BookmarkRemoved { index: pressed, .. }] = messages.as_slice() else {
            panic!(
                "the press emits exactly the removal message, got {} message(s)",
                messages.len()
            );
        };
        assert_eq!(*pressed, 0, "the only row is the storage's entry 0");
        index = *pressed;
    }
    let _task = app::update(
        &mut harness.app,
        Message::BookmarkRemoved {
            window: app::MAIN_WINDOW,
            index,
        },
    );

    assert!(
        harness.app.user_bookmarks().is_empty(),
        "the state is empty"
    );
    let mut sim = harness::view_simulator(&harness.app);
    assert!(sim.find("Page 1").is_err(), "the row is gone");
    assert!(
        sim.find("No bookmarks yet").is_ok(),
        "the empty state is back"
    );
    // The file dropped the document's key with its last entry.
    let stored = provoli::core::user_bookmarks::load(&harness::bookmarks_file());
    assert!(
        !stored.contains_key(
            harness::fixtures_dir()
                .join("bookmarks.pdf")
                .to_str()
                .expect("the path is UTF-8")
        ),
        "the fixture's key is gone"
    );
}

/// Clicking a user-bookmark row navigates to its page: the press emits
/// the row's page, and the real `update` commands the main pane to it
/// (task 070) — the same wiring the Outline rows use.
#[test]
fn ui_bookmark_navigate() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    press_bookmarks_tab(&mut harness.app);

    // Current page two, then its bookmark.
    let _task = app::update(
        &mut harness.app,
        Message::JumpSubmitted {
            window: app::MAIN_WINDOW,
            text: "2".to_string(),
        },
    );
    assert_eq!(harness.app.current_page(), 1);
    press_add_bookmark(&mut harness.app);
    assert_eq!(harness.app.user_bookmarks()[0].title, "Page 2");

    // A single press on the row emits its index — and only it (the ×
    // sits inside the row, so a press on the row's text is a navigation,
    // not a removal); the handler navigates to the row's page.
    {
        let mut sim = harness::view_simulator(&harness.app);
        sim.click("Page 2").expect("the bookmark row");
        let messages = sim.into_messages().collect::<Vec<_>>();
        let [Message::BookmarkClicked { index, .. }] = messages.as_slice() else {
            panic!(
                "the press emits exactly the row's index, got {} message(s)",
                messages.len()
            );
        };
        assert_eq!(*index, 0, "the row is the only bookmark");
    }
    let navigate = app::update(
        &mut harness.app,
        Message::BookmarkClicked {
            window: app::MAIN_WINDOW,
            index: 0,
        },
    );
    assert!(
        runtime::task::into_stream(navigate).is_some(),
        "the main pane is commanded to the row's page"
    );
    assert_eq!(harness.app.current_page(), 1);
}

/// Press the user bookmark row twice (task 122): the first press is a
/// single one (it navigates), the second falls within the vendored
/// fork's double window (the same point, microseconds later) and fires
/// the row's `on_double_press` in place of `on_press` — starting the
/// rename. Both presses must reach one simulator: the double lives in
/// the `MouseArea`'s widget state, which a fresh simulator would
/// reset. The pair's messages are drained in order, then fed to the
/// app.
fn double_press_bookmark_row(app: &mut App, title: &str) {
    let mut sim = harness::view_simulator(app);
    sim.click(title).expect("the bookmark row");
    sim.click(title).expect("the bookmark row");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [
        Message::BookmarkClicked { index, .. },
        Message::BookmarkDoubleClicked { .. },
    ] = messages.as_slice()
    else {
        panic!(
            "the pair emits the click then the double-click, got {} message(s)",
            messages.len()
        );
    };
    let _task = app::update(
        app,
        Message::BookmarkClicked {
            window: app::MAIN_WINDOW,
            index: *index,
        },
    );
    let _task = app::update(
        app,
        Message::BookmarkDoubleClicked {
            window: app::MAIN_WINDOW,
            index: *index,
        },
    );
}

/// The editing row's title field in `sim`, as its text input's content
/// and visible bounds (task 094).
fn editing_field(
    sim: &mut Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
) -> (String, cosmic::iced::Rectangle) {
    let target = sim
        .find(bookmark_edit_field_id())
        .expect("the editing field");
    let Target::TextInput {
        content,
        visible_bounds,
        ..
    } = target
    else {
        panic!("the editing field's target is a text input");
    };
    let visible_bounds = visible_bounds.expect("the field is visible");
    (content, visible_bounds)
}

/// Double-clicking the row's title renames the user bookmark: the
/// second press within the double-click window replaces the title with
/// the row's editing field, pre-filled with the title; Enter saves the
/// typed title to the state and the storage file (task 094).
#[test]
fn ui_bookmark_rename() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    press_bookmarks_tab(&mut harness.app);
    press_add_bookmark(&mut harness.app);
    assert_eq!(harness.app.user_bookmarks()[0].title, "Page 1");

    // The first press is a single one (it navigates, no edit starts);
    // the second, within the fork's double window, makes the row
    // editable, its field pre-filled with the title.
    double_press_bookmark_row(&mut harness.app, "Page 1");
    assert_eq!(
        harness.app.editing_bookmark(),
        Some(0),
        "the row is the editing one"
    );
    assert_eq!(harness.app.bookmark_draft(), "Page 1");

    // Focus the field, move the cursor to the end of the pre-filled
    // title, clear it, type the new title, and submit with Enter. The
    // field reports the draft as it changes, and Enter the submit.
    let messages = {
        let mut sim = harness::view_simulator(&harness.app);
        let (content, bounds) = editing_field(&mut sim);
        assert_eq!(content, "Page 1", "the field is pre-filled");
        sim.point_at(cosmic::iced::Point::new(
            bounds.x + bounds.width / 2.0,
            bounds.y + bounds.height / 2.0,
        ));
        let _ = sim.simulate(iced_test::simulator::click());
        sim.tap_key(cosmic::iced::keyboard::key::Named::End);
        for _ in 0..6 {
            sim.tap_key(cosmic::iced::keyboard::key::Named::Backspace);
        }
        assert!(sim.find("Page 1").is_err(), "the title is cleared");
        sim.typewrite("Intro");
        sim.tap_key(cosmic::iced::keyboard::key::Named::Enter);
        sim.into_messages().collect::<Vec<_>>()
    };
    for message in messages {
        match message {
            Message::BookmarkEditInput { .. } | Message::BookmarkEditSubmitted { .. } => {
                let _task = app::update(&mut harness.app, message);
            }
            _ => panic!("the field reports only its inputs"),
        }
    }

    // The edit is saved: the state and the storage file hold the new
    // title, and the row shows it as a plain title again.
    assert_eq!(
        harness.app.user_bookmarks()[0].title,
        "Intro",
        "the state's title"
    );
    assert_eq!(harness.app.editing_bookmark(), None, "the edit ended");
    let stored = provoli::core::user_bookmarks::load(&harness::bookmarks_file())
        .get(
            harness::fixtures_dir()
                .join("sample.pdf")
                .to_str()
                .expect("the path is UTF-8"),
        )
        .cloned()
        .expect("the fixture's entry");
    assert_eq!(stored, harness.app.user_bookmarks(), "the file's title");
    let mut sim = harness::view_simulator(&harness.app);
    assert!(sim.find("Intro").is_ok(), "the row's new title");
    assert!(
        sim.find(bookmark_edit_field_id()).is_err(),
        "the field is gone with the edit"
    );
    assert!(sim.find("p. 1").is_ok(), "the row's page is kept");
}

/// Esc in the editing row's field cancels the rename: the edit ends,
/// the row keeps its title, and the storage file is untouched (task
/// 094).
#[test]
fn ui_bookmark_rename_esc_cancels() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    press_bookmarks_tab(&mut harness.app);
    press_add_bookmark(&mut harness.app);
    assert_eq!(harness.app.user_bookmarks()[0].title, "Page 1");

    // The double-click starts the edit (as in `ui_bookmark_rename`).
    double_press_bookmark_row(&mut harness.app, "Page 1");
    assert_eq!(harness.app.editing_bookmark(), Some(0));
    let file_before = std::fs::read(harness::bookmarks_file()).expect("the file reads");

    // Focus the field, then Esc: exactly the cancel is reported — the
    // wrapper intercepts the key the field would otherwise consume.
    {
        let mut sim = harness::view_simulator(&harness.app);
        let (_, bounds) = editing_field(&mut sim);
        sim.point_at(cosmic::iced::Point::new(
            bounds.x + bounds.width / 2.0,
            bounds.y + bounds.height / 2.0,
        ));
        let _ = sim.simulate(iced_test::simulator::click());
        sim.tap_key(cosmic::iced::keyboard::key::Named::Escape);
        let messages = sim.into_messages().collect::<Vec<_>>();
        let [Message::BookmarkEditCanceled { .. }] = messages.as_slice() else {
            panic!(
                "Esc reports exactly the cancel, got {} message(s)",
                messages.len()
            );
        };
    }
    let _task = app::update(
        &mut harness.app,
        Message::BookmarkEditCanceled {
            window: app::MAIN_WINDOW,
        },
    );

    // The edit ended; the title and the file are exactly what they
    // were before the edit started.
    assert_eq!(harness.app.editing_bookmark(), None, "the edit ended");
    assert_eq!(
        harness.app.user_bookmarks()[0].title,
        "Page 1",
        "the title is kept"
    );
    assert_eq!(
        std::fs::read(harness::bookmarks_file()).expect("the file reads"),
        file_before,
        "the file is untouched"
    );
    let mut sim = harness::view_simulator(&harness.app);
    assert!(sim.find("Page 1").is_ok(), "the row's title is back");
    assert!(
        sim.find(bookmark_edit_field_id()).is_err(),
        "the field is gone with the edit"
    );
}

/// Reopening a document restores its user bookmarks from the storage
/// file (task 070): the document swap empties the list, and the reopen
/// reloads what the add persisted.
#[test]
fn ui_bookmarks_restore_on_reopen() {
    let with_info = harness::fixtures_dir().join("with-info.pdf");
    let bad_outline = harness::fixtures_dir().join("bad_outline.pdf");
    let mut harness = harness::Harness::boot("with-info.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    press_bookmarks_tab(&mut harness.app);
    press_add_bookmark(&mut harness.app);
    assert_eq!(harness.app.user_bookmarks().len(), 1);

    // A second document opens with no bookmarks...
    let _task = app::update(
        &mut harness.app,
        Message::FileChosen {
            window: app::MAIN_WINDOW,
            path: bad_outline.clone(),
        },
    );
    assert!(
        harness.app.user_bookmarks().is_empty(),
        "the new document starts empty"
    );

    // ...and reopening the first restores its list from the file.
    let _task = app::update(
        &mut harness.app,
        Message::FileChosen {
            window: app::MAIN_WINDOW,
            path: with_info,
        },
    );
    assert_eq!(harness.app.user_bookmarks().len(), 1);
    assert_eq!(harness.app.user_bookmarks()[0].title, "Page 1");
    press_bookmarks_tab(&mut harness.app);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("Page 1").is_ok(), "the restored row is listed");
    }
}

/// Switching the left pane back to previews re-centers the previews on
/// the current page: the mode tab commands the left pane, and that
/// command's confirmation is deduped, not treated as a user scroll
/// (task 069).
#[test]
fn ui_preview_recenter() {
    let mut harness = harness::Harness::boot("bookmarks.pdf");

    // The left report settles the left viewport the recenter clamps
    // against (task 069: each pane's viewport comes from its own
    // reports) — scrolling the previews within the first page, so the
    // panes do not sync.
    let (left_offset, left_viewport) = harness::wheel_scrolled(&harness.app, Pane::Left, 100.0);
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Left,
            offset: left_offset,
            viewport_height: left_viewport,
        },
    );
    assert!(
        runtime::task::into_stream(task).is_none(),
        "the same page: no resync"
    );

    // Scroll the main view onto page two: the panes sync there.
    let (offset, viewport_height) = harness::wheel_scrolled(&harness.app, Pane::Main, 2500.0);
    assert!(offset > 1594.0, "scrolled past page two's top: {offset}");
    let sync = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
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

    // To the outline: its scrollable is commanded to its remembered
    // position, and the entries replace the previews.
    let to_outline = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Outline,
        },
    );
    assert!(
        runtime::task::into_stream(to_outline).is_some(),
        "switching to the outline commands its scrollable"
    );
    assert_eq!(harness.app.left_mode(), LeftMode::Outline);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("Provoli bookmark: two").is_ok());
    }

    // The outline's scrollable enters the tree at the top and reports
    // its position: the pane's own report, not a user scroll.
    let report = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Left,
            offset: 0.0,
            viewport_height: left_viewport,
        },
    );
    assert!(
        runtime::task::into_stream(report).is_none(),
        "a content-change report syncs nothing"
    );

    // Back to previews: a recenter is commanded, the current page is
    // kept, and the previews replace the entries.
    let recenter = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Pages,
        },
    );
    assert_eq!(harness.app.left_mode(), LeftMode::Pages);
    assert_eq!(harness.app.current_page(), 1);
    assert!(
        runtime::task::into_stream(recenter).is_some(),
        "switching back commands the recenter"
    );
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find("Provoli bookmark: two").is_err(),
            "the entries are gone"
        );
    }

    // The recenter's confirmation — the left pane settling at the offset
    // that centers the current page (index 1) in its viewport — is
    // deduped: if the command's mark were missing, the report would read
    // as a user scroll and command the main pane. The fixture's
    // thumbnails are 396 px tall (792-pt pages at half scale), and the
    // recenter clamps against the left viewport, from the left report.
    let top = harness.app.page_tops(Pane::Left)[1];
    let centered = top - (left_viewport - 396.0) / 2.0;
    let confirmation_offset = harness
        .app
        .settled_offset(Pane::Left, centered, left_viewport);
    let confirmation = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Left,
            offset: confirmation_offset,
            viewport_height: left_viewport,
        },
    );
    assert!(
        runtime::task::into_stream(confirmation).is_none(),
        "the recenter's confirmation is deduped"
    );
}

/// The outline mode lists the document's outline sorted by page — the
/// entries' vertical order follows their pages — and shows the empty
/// note on a document without an outline (task 069).
#[test]
fn outline_mode_shows_outline() {
    // bookmarks.pdf's outline resolves to three entries, two of them on
    // the first page. The harness (and its HOME guard, which holds
    // HOME_LOCK) must drop before the sample.pdf boot below.
    {
        let mut harness = harness::Harness::boot("bookmarks.pdf");
        harness::feed_task(&mut harness.app, harness.boot_task);
        let task = app::update(
            &mut harness.app,
            Message::LeftModeChanged {
                window: app::MAIN_WINDOW,
                mode: LeftMode::Outline,
            },
        );
        assert!(
            runtime::task::into_stream(task).is_some(),
            "the switch commands the outline's scrollable"
        );
        {
            let mut sim = harness::view_simulator(&harness.app);
            let top = |sim: &mut Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
                       title: &str| {
                sim.find(title).expect("the entry").bounds().y
            };
            // Sorted by page: the first page's two entries first, the second
            // page's entry below them.
            let one = top(&mut sim, "Provoli bookmark: one");
            let intro = top(&mut sim, "Provoli bookmark: intro");
            let two = top(&mut sim, "Provoli bookmark: two");
            assert!(one < intro, "the first page's entries come first");
            assert!(intro < two, "the second page's entry comes after them");
        }
    }

    // sample.pdf has no outline: the empty note.
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert!(harness.app.bookmarks().is_empty());
    let task = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Outline,
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the switch commands the outline's scrollable"
    );
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("No bookmarks").is_ok(), "the empty note is shown");
    }
}

/// Each left-pane mode keeps its own scroll position in its own
/// content's space (task 069): a switch to a mode commands its
/// scrollable to the offset the mode last reported, and the other
/// modes' reports never clobber it.
#[test]
fn modes_keep_their_scroll() {
    let mut harness = harness::Harness::boot("bookmarks.pdf");

    // The previews settle a little in; the report is the same page, so
    // the panes do not sync.
    let (pages_offset, viewport) = harness::wheel_scrolled(&harness.app, Pane::Left, 100.0);
    let task = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Left,
            offset: pages_offset,
            viewport_height: viewport,
        },
    );
    assert!(runtime::task::into_stream(task).is_none(), "the same page");

    // The outline settles a little in; its report must not clobber the
    // previews' remembered offset.
    let task = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Outline,
        },
    );
    assert!(runtime::task::into_stream(task).is_some(), "switches modes");
    let report = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Left,
            offset: 40.0,
            viewport_height: viewport,
        },
    );
    assert!(
        runtime::task::into_stream(report).is_none(),
        "the outline's offset has no page meaning"
    );
    assert_eq!(harness.app.left_offset(LeftMode::Outline), 40.0);
    assert_eq!(harness.app.left_offset(LeftMode::Pages), pages_offset);

    // Back to the previews: the remembered offset, not the outline's —
    // the switch's command is the point, the unit tests assert its
    // exact target and offset.
    let task = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Pages,
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the switch commands the previews' scrollable"
    );
    // And to the outline: the outline's remembered offset, not the
    // previews'.
    let task = app::update(
        &mut harness.app,
        Message::LeftModeChanged {
            window: app::MAIN_WINDOW,
            mode: LeftMode::Outline,
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the switch commands the outline's scrollable"
    );
    assert_eq!(harness.app.left_offset(LeftMode::Outline), 40.0);
    assert_eq!(harness.app.left_offset(LeftMode::Pages), pages_offset);
}

/// The left pane's mode tabs: pressing each tab emits its mode, and all
/// three modes are reachable (task 069).
#[test]
fn ui_mode_tabs_switch_modes() {
    let mut harness = harness::Harness::boot("bookmarks.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    for (glyph, mode) in [
        ("▦", LeftMode::Pages),
        ("★", LeftMode::Bookmarks),
        ("☰", LeftMode::Outline),
    ] {
        let mut sim = harness::view_simulator(&harness.app);
        sim.click(glyph).expect("the mode tab");
        let messages = sim.into_messages().collect::<Vec<_>>();
        let [Message::LeftModeChanged { mode: pressed, .. }] = messages.as_slice() else {
            panic!(
                "the press emits the tab's mode, got {} message(s)",
                messages.len()
            );
        };
        assert_eq!(*pressed, mode, "the {glyph} tab names its mode");
        // The real `update` switches the mode.
        let _task = app::update(
            &mut harness.app,
            Message::LeftModeChanged {
                window: app::MAIN_WINDOW,
                mode: *pressed,
            },
        );
        assert_eq!(harness.app.left_mode(), mode);
    }

    // The menu bar no longer has the mode-toggle button (task 069).
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find("Pages").is_err(),
        "no mode-toggle button in the menu bar"
    );
    assert!(sim.find("Bookmarks").is_err(), "no mode-toggle button");
    assert!(sim.find("Outline").is_err(), "no mode-toggle button");
}

/// Task 059: the "100%" button resets the main pane to scale 1.0 (72
/// dpi), whatever the zoom was.
#[test]
fn zoom_reset() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // Two zoom-ins, then the reset.
    let _task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
            change: Zoom::In,
        },
    );
    let _task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
            change: Zoom::In,
        },
    );
    assert_eq!(harness.app.zoom(), 2.5);
    let task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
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
    let [Message::Zoom { change, .. }] = messages.as_slice() else {
        panic!(
            "Ctrl + wheel produces exactly the zoom, got {} message(s)",
            messages.len()
        )
    };
    assert_eq!(*change, Zoom::In, "wheel up zooms in");
    let task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
            change: Zoom::In,
        },
    );
    harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.zoom(), 2.25);

    // A plain wheel still scrolls the pane.
    let (offset, _) = harness::wheel_scrolled(&harness.app, Pane::Main, 500.0);
    assert!(offset > 0.0, "the plain wheel still scrolls: {offset}");

    // Ctrl + wheel down zooms out, back to the default.
    let messages = harness::ctrl_wheel(harness::view_simulator(&harness.app), Pane::Main, -100.0);
    let [Message::Zoom { change, .. }] = messages.as_slice() else {
        panic!(
            "Ctrl + wheel produces exactly the zoom, got {} message(s)",
            messages.len()
        )
    };
    assert_eq!(*change, Zoom::Out, "wheel down zooms out");
    let task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
            change: Zoom::Out,
        },
    );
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
            window: app::MAIN_WINDOW,
            pane: Pane::Main,
            offset,
            viewport_height,
        },
    );
    harness::feed_task(&mut harness.app, task);
    assert_eq!(harness.app.current_page(), 3);

    // The zoom keeps the panes synced on page 3 and re-renders that
    // page's viewport range at the new scale.
    let task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
            change: Zoom::In,
        },
    );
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

    let task = app::update(
        &mut harness.app,
        Message::Zoom {
            window: app::MAIN_WINDOW,
            change: Zoom::In,
        },
    );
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

/// Task 060 (task 111's split): the header's jump field mirrors the
/// scroll state in its input — the bare current page — beside a static
/// " / total" suffix that typing never touches: typing and submitting a
/// page number scrolls both panes to it.
#[test]
fn ui_jump_field_shows_the_page_indicator() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The input mirrors the scroll state: page 1, beside the static
    // " / 10" suffix (the fixture's ten pages).
    assert_eq!(jump_field_content(&harness.app), "1");
    assert_eq!(
        jump_field_suffix(&harness.app),
        Some(" / 10".into()),
        "the total is static text"
    );

    // Typed text overrides the mirror — the suffix is untouched...
    let _task = app::update(
        &mut harness.app,
        Message::JumpField {
            window: app::MAIN_WINDOW,
            text: "3".into(),
        },
    );
    assert_eq!(jump_field_content(&harness.app), "3");
    assert_eq!(
        jump_field_suffix(&harness.app),
        Some(" / 10".into()),
        "the suffix is immutable"
    );

    // ...until the submit lands the panes on page 3, where the mirror
    // moves to it — the suffix is still " / 10".
    let task = app::update(
        &mut harness.app,
        Message::JumpSubmitted {
            window: app::MAIN_WINDOW,
            text: "3".into(),
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the submit commands both panes"
    );
    assert_eq!(harness.app.current_page(), 2, "page 3 is current");
    assert_eq!(
        jump_field_content(&harness.app),
        "3",
        "the input mirrors the landing"
    );
    assert_eq!(
        jump_field_suffix(&harness.app),
        Some(" / 10".into()),
        "the suffix is untouched by the landing"
    );
}

/// Task 060: submitting the jump field scrolls both panes to the typed
/// page — clamping above the total to the last page — and a submit that
/// names no page commands nothing.
#[test]
fn ui_jump_submit_scrolls_both_panes() {
    let mut harness = harness::Harness::boot("many-pages.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // Submit a page number: both panes are commanded to its top (the
    // deduped search-step pattern), and the panes sync on it.
    let task = app::update(
        &mut harness.app,
        Message::JumpSubmitted {
            window: app::MAIN_WINDOW,
            text: "7".into(),
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the submit commands both panes"
    );
    assert_eq!(harness.app.current_page(), 6, "the panes sync on page 7");

    // Above the total clamps to the last page.
    let task = app::update(
        &mut harness.app,
        Message::JumpSubmitted {
            window: app::MAIN_WINDOW,
            text: "99".into(),
        },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the clamp still commands both panes"
    );
    assert_eq!(
        harness.app.current_page(),
        9,
        "above the total lands on the last page"
    );

    // A submit that names no page is a no-op.
    let task = app::update(
        &mut harness.app,
        Message::JumpSubmitted {
            window: app::MAIN_WINDOW,
            text: "no digits".into(),
        },
    );
    assert!(
        runtime::task::into_stream(task).is_none(),
        "a digit-less submit commands nothing"
    );
    assert_eq!(harness.app.current_page(), 9, "the panes did not move");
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
    let task = app::update(
        &mut harness.app,
        Message::ThumbnailClicked {
            window: app::MAIN_WINDOW,
            page: 1,
        },
    );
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

/// Task 064: dragging the divider resizes the left pane: the grid
/// reports the split's new ratio on the drag's move, the real `update`
/// moves the split to it, and the view re-lays the panes out at the new
/// width.
#[test]
fn divider_drag_resizes_the_left_pane() {
    let mut harness = harness::Harness::boot("sample.pdf");
    let before = harness.app.left_width();

    // The left pane's bounds, as the divider's position is measured
    // from: its right edge is the pane's right edge minus the pane's
    // 10-px padding, and the divider is half the panes' 10-px spacing
    // past that, at the panes' vertical middle.
    let before_bounds = {
        let mut sim = harness::view_simulator(&harness.app);
        let (bounds, _, _) = harness::pane_scrollable(&mut sim, Pane::Left);
        bounds
    };
    let divider = cosmic::iced::Point::new(
        before_bounds.x + before_bounds.width + 15.0,
        before_bounds.center().y,
    );

    // Grab the divider, drag it to the right, and release: the grid
    // reports the split's new ratio on the move. The widget reads the
    // cursor from the simulator's cursor state, not the event, so each
    // event is pointed at the position it names first (`point_at` sets
    // where the widget reads the cursor; the event only triggers it).
    let messages: Vec<Message> = {
        let mut sim = harness::view_simulator(&harness.app);
        sim.point_at(divider);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
        )]);
        sim.point_at(cosmic::iced::Point::new(divider.x + 60.0, divider.y));
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::CursorMoved {
                position: cosmic::iced::Point::new(divider.x + 60.0, divider.y),
            },
        )]);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonReleased(cosmic::iced::mouse::Button::Left),
        )]);
        sim.into_messages().collect()
    };

    // The drag reported exactly the resize — no click, no scroll.
    let [Message::PaneResized { event, .. }] = messages.as_slice() else {
        panic!(
            "the drag reports the split's new ratio, got {} message(s)",
            messages.len()
        )
    };

    // The real `update` moved the split to the ratio: the left pane is
    // wider, as the grid reported.
    let _task = app::update(
        &mut harness.app,
        Message::PaneResized {
            window: app::MAIN_WINDOW,
            event: *event,
        },
    );
    assert!(
        harness.app.left_width() > before,
        "the drag widened the left pane: {before} -> {}",
        harness.app.left_width()
    );

    // The view re-lays the panes out at the new width.
    let mut sim = harness::view_simulator(&harness.app);
    let (after, _, _) = harness::pane_scrollable(&mut sim, Pane::Left);
    assert!(
        after.width > before_bounds.width,
        "the pane is wider in the view: {} -> {}",
        before_bounds.width,
        after.width
    );
}

/// Task 128: the header's left-pane toggle hides and shows the left
/// pane. Hiding collapses the split to the main pane alone — the left
/// scrollable is gone and the main pane fills the row — and commands
/// nothing: the main pane's own state survives the collapse. Showing
/// returns the pane at its previous width, the mode and the mode's
/// scroll position kept, and commands the panes back to them; the
/// zoom is untouched by the toggle.
#[test]
fn ui_header_toggle_hides_and_shows_the_left_pane() {
    // The bookmarks fixture has two pages (612x792 pt each): the panes
    // have a page to sync to, and both overflow their viewports.
    let mut harness = harness::Harness::boot("bookmarks.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The toggle is the header's start element, ahead of the File menu.
    {
        let mut sim = harness::frame_simulator(&harness.app);
        let toggle = sim.find(left_pane_toggle_id()).expect("the toggle");
        let menu = sim.find(menu_bar_id()).expect("the file menu");
        assert!(
            toggle.bounds().x < menu.bounds().x,
            "the toggle sits ahead of the file menu: toggle {:?} vs menu {:?}",
            toggle.bounds(),
            menu.bounds()
        );
    }

    // The panes carry offsets: the previews scrolled within page one
    // (no sync), then the main pane scrolled past page two's top (1584
    // + 10 = 1594) — the sync commands the previews and marks the
    // command in flight.
    let (left_offset, left_viewport) = harness::wheel_scrolled(&harness.app, Pane::Left, 100.0);
    assert!(left_offset > 0.0, "the previews scrolled: {left_offset}");
    let _task = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Left,
            offset: left_offset,
            viewport_height: left_viewport,
        },
    );
    let (main_offset, main_viewport) = harness::wheel_scrolled(&harness.app, Pane::Main, 2500.0);
    assert!(
        main_offset > 1594.0,
        "scrolled past page two's top: {main_offset}"
    );
    let sync = app::update(
        &mut harness.app,
        Message::Scrolled {
            window: app::MAIN_WINDOW,
            pane: Pane::Main,
            offset: main_offset,
            viewport_height: main_viewport,
        },
    );
    assert!(
        runtime::task::into_stream(sync).is_some(),
        "the page change syncs the panes"
    );
    assert_eq!(harness.app.current_page(), 1);

    // The panes' pre-toggle geometry: the left pane's width, the main
    // pane's bounds.
    let (left_before, main_before) = {
        let mut sim = harness::view_simulator(&harness.app);
        (
            harness::pane_scrollable(&mut sim, Pane::Left).0,
            harness::pane_scrollable(&mut sim, Pane::Main).0,
        )
    };

    // Clicking the toggle reports LeftPaneToggled; the real update
    // hides the pane and commands nothing — the main pane's state
    // survives the collapse, so there is nothing to restore.
    let hide = {
        let mut sim = harness::frame_simulator(&harness.app);
        sim.click(left_pane_toggle_id()).expect("the toggle");
        sim.into_messages().collect::<Vec<_>>()
    };
    let [Message::LeftPaneToggled { .. }] = hide.as_slice() else {
        panic!(
            "the toggle's press reports the toggle, got {} message(s)",
            hide.len()
        )
    };
    let hide_task = app::update(
        &mut harness.app,
        Message::LeftPaneToggled {
            window: app::MAIN_WINDOW,
        },
    );
    assert!(
        runtime::task::into_stream(hide_task).is_none(),
        "a hide issues no command: the main pane's state survives"
    );
    assert!(!harness.app.left_visible(), "the pane is hidden");

    // Hidden: the left pane's scrollable is gone, and the main pane's
    // fills the row — it starts where the left pane was and is wider by
    // the left pane's width.
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(|candidate: Candidate<'_>| {
                matches!(
                    candidate,
                    Candidate::Scrollable {
                        id: Some(id),
                        ..
                    } if *id == Pane::Left.id()
                )
                .then_some(())
            })
            .is_err(),
            "the left pane's scrollable is gone"
        );
        let (main_hidden, _, _) = harness::pane_scrollable(&mut sim, Pane::Main);
        assert!(
            main_hidden.x < main_before.x,
            "the main pane starts where the left pane was: {:?} vs {:?}",
            main_hidden,
            main_before
        );
        assert!(
            main_hidden.width > main_before.width + left_before.width,
            "the main pane fills the row: {} vs {} + {}",
            main_hidden.width,
            main_before.width,
            left_before.width
        );
    }

    // The toggle touched nothing else: the mode, the mode's offset,
    // and the zoom are as before.
    assert_eq!(harness.app.left_mode(), LeftMode::Pages);
    assert_eq!(harness.app.left_offset(LeftMode::Pages), left_offset);
    let zoom = harness.app.zoom();

    // Clicking the toggle again reports it; the real update shows the
    // pane and commands the panes back — the previews recenter on the
    // current page, the main pane returns to its offset.
    let show = {
        let mut sim = harness::frame_simulator(&harness.app);
        sim.click(left_pane_toggle_id()).expect("the toggle");
        sim.into_messages().collect::<Vec<_>>()
    };
    let [Message::LeftPaneToggled { .. }] = show.as_slice() else {
        panic!(
            "the toggle's press reports the toggle, got {} message(s)",
            show.len()
        )
    };
    let show_task = app::update(
        &mut harness.app,
        Message::LeftPaneToggled {
            window: app::MAIN_WINDOW,
        },
    );
    assert!(
        runtime::task::into_stream(show_task).is_some(),
        "the show commands the panes back"
    );
    assert!(harness.app.left_visible(), "the pane is visible again");

    // The pane returns at its previous width, the mode and the mode's
    // offset kept, the zoom untouched.
    {
        let mut sim = harness::view_simulator(&harness.app);
        let (left_after, _, _) = harness::pane_scrollable(&mut sim, Pane::Left);
        assert_eq!(
            left_after.width, left_before.width,
            "the pane returns at its previous width: {:?} vs {:?}",
            left_after, left_before
        );
    }
    assert_eq!(harness.app.left_mode(), LeftMode::Pages);
    assert_eq!(harness.app.left_offset(LeftMode::Pages), left_offset);
    assert_eq!(harness.app.zoom(), zoom, "the zoom is untouched");
}

/// Task 081: with no document open, the main pane shows a centered
/// muted hint pointing at the file menu; it is gone once a document
/// opens.
#[test]
fn empty_state_hint() {
    const HINT: &str = "No document open — open a file from the File menu";

    // The empty app: the hint is in the main pane.
    let app = App::new();
    let mut sim = harness::view_simulator(&app);
    assert!(sim.find(HINT).is_ok(), "the empty-state hint is shown");

    // After a document opens, it is gone.
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find(HINT).is_err(),
        "the hint is gone with the document"
    );
}

/// Task 085: hover `control` (found by its visible text) at its
/// center, one cursor-move event — the gesture iced's tooltip opens on
/// (zero delay) — and return to `position`. The caller snapshots the
/// frame around the gesture.
fn hover_over(
    sim: &mut Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    control: &str,
    leave_at: cosmic::iced::Point,
) {
    let target = sim
        .find(control)
        .unwrap_or_else(|_| panic!("the {control} control is in the view"));
    let Some(center) = target.visible_bounds().map(|bounds| bounds.center()) else {
        panic!("the {control} control is visible")
    };
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    sim.point_at(leave_at);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: leave_at },
    )]);
}

/// Task 085: hovering the icon-only controls without their own hover
/// styling — the three mode tabs (whose tab style ignores the cursor
/// status) — renders their tooltip, and leaving restores the baseline
/// frame exactly: the tooltip is not stuck open. (The ⋮ trigger used to
/// be listed here too, but task 099 replaced it with the plain "File"
/// label, which carries no tooltip. The tooltip's label itself is not
/// findable in the sim — iced 0.14's tooltip overlay exposes no
/// operation, so the rendered frame is the observable; the labels are
/// pinned by the diff, task Acceptance, and the Notes.)
#[test]
fn tooltips_render_on_hover_and_clear_on_leave() {
    const LEAVE_AT: cosmic::iced::Point = cosmic::iced::Point::new(500.0, 400.0);
    // A point with no hover styling of its own: the main pane's empty
    // area (the panes, the divider, and the hint style nothing on
    // hover), so any frame change is the tooltip's.

    let app = App::new();
    let mut sim = harness::view_simulator(&app);
    // The app runs on the always-dark cosmic theme (task 101), so the
    // snapshot's theme is the dark one.
    let theme = cosmic::Theme::dark();
    // `Snapshot::matches_hash` derives its real path as
    // `<base>-<renderer>.sha256`, so a stale hash left by a previous run
    // (a different process) could be compared against the baseline. A
    // per-process base name guarantees a fresh baseline; the cleanup
    // removes the derived file.
    let hash_base = format!("provoli-tooltip-{}-hash", std::process::id());
    let hash_file = std::env::temp_dir().join(&hash_base);
    let baseline = sim.snapshot(&theme).expect("snapshot");
    assert!(baseline.matches_hash(&hash_file).expect("hash"));
    for control in ["▦", "★", "☰"] {
        // Hover: the frame gains the tooltip.
        let target = sim.find(control).expect("the control");
        let center = target.visible_bounds().expect("visible").center();
        sim.point_at(center);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::CursorMoved { position: center },
        )]);
        let hovered = sim.snapshot(&theme).expect("snapshot");
        assert!(
            !hovered.matches_hash(&hash_file).expect("hash"),
            "hovering {control} renders its tooltip"
        );
        // Leave: the frame returns to the baseline — the tooltip closed.
        sim.point_at(LEAVE_AT);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::CursorMoved { position: LEAVE_AT },
        )]);
        let left = sim.snapshot(&theme).expect("snapshot");
        assert!(
            left.matches_hash(&hash_file).expect("hash"),
            "leaving {control} restores the baseline frame"
        );
    }
    remove_temp_files_prefixed(&hash_base);
}

/// Remove every file in the temp dir whose name starts with `prefix` —
/// the `<prefix>-<renderer>.sha256` hash file a `Snapshot::matches_hash`
/// call leaves behind (its real path is derived from the base name).
fn remove_temp_files_prefixed(prefix: &str) {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Task 085: every icon-only control is wrapped in a tooltip; the
/// wrapper is transparent to the harness's find-by-text mechanism — in
/// each state the control exists in, it is found by its glyph, and it
/// stays found while its tooltip is open (the tooltip neither replaces
/// nor swallows the control). Task 110 dropped the search's tooltips
/// (the magnifier, the "Aa" toggle, the step and close buttons), so the
/// search's controls are no longer listed here.
#[test]
fn icon_controls_stay_findable_through_their_tooltips() {
    const LEAVE_AT: cosmic::iced::Point = cosmic::iced::Point::new(500.0, 400.0);

    // Mode tabs (the empty app). Task 099 removed the ⋮ trigger (now
    // the plain "File" label, no tooltip) and the zoom buttons (now
    // rows in the "File" menu, not bar controls), and task 110 dropped
    // the search's tooltips — so the only tooltip-wrapped header
    // controls are the mode tabs.
    {
        let app = App::new();
        let mut sim = harness::view_simulator(&app);
        for control in ["▦", "★", "☰"] {
            hover_over(&mut sim, control, LEAVE_AT);
            assert!(
                sim.find(control).is_ok(),
                "{control} stays findable through its tooltip"
            );
        }
    }

    // The bookmark row's × and the properties panel's × (a document is
    // needed for both).
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    press_bookmarks_tab(&mut harness.app);
    press_add_bookmark(&mut harness.app);
    {
        let mut sim = harness::view_simulator(&harness.app);
        hover_over(&mut sim, "×", LEAVE_AT);
        assert!(sim.find("×").is_ok(), "the × stays findable");
    }

    let _task = app::update(
        &mut harness.app,
        Message::DocumentProperties {
            window: app::MAIN_WINDOW,
        },
    );
    {
        let mut sim = harness::view_simulator(&harness.app);
        hover_over(&mut sim, "×", LEAVE_AT);
        assert!(sim.find("×").is_ok(), "the × stays findable");
    }
}

/// Task 114: while no document is open the jump field is absent — no
/// input, no " / total" suffix, and (with the field) no placeholder.
/// With a document, the bare-page mirror fills the input (no
/// placeholder) beside the suffix, and clearing the input brings the
/// placeholder back — the only state that shows it. (Iced's
/// text-input operation state reports the placeholder while the value
/// is empty, so the sim finds it.)
#[test]
fn jump_field_is_absent_without_a_document() {
    const PLACEHOLDER: &str = "Go to page…";

    // The empty app: no jump input and no " / total" suffix — and,
    // with the field, no placeholder either.
    let app = App::new();
    {
        let mut sim = harness::frame_simulator(&app);
        assert!(
            sim.find(jump_field_id()).is_err(),
            "no input without a document"
        );
        assert!(
            sim.find(PLACEHOLDER).is_err(),
            "no placeholder without a document"
        );
    }
    assert_eq!(
        jump_field_suffix(&app),
        None,
        "no suffix without a document"
    );

    // After a document opens, the mirror fills the input (no
    // placeholder) beside the " / 2" suffix...
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(sim.find(PLACEHOLDER).is_err(), "the mirror fills the input");
    }
    assert_eq!(
        jump_field_content(&harness.app),
        "1",
        "the mirror is the bare current page"
    );
    assert_eq!(
        jump_field_suffix(&harness.app),
        Some(" / 2".into()),
        "the fixture's two pages"
    );

    // ...and clearing the input brings the placeholder back — the
    // only state that shows it (task 114).
    let _task = app::update(
        &mut harness.app,
        Message::JumpField {
            window: app::MAIN_WINDOW,
            text: String::new(),
        },
    );
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(sim.find(PLACEHOLDER).is_ok(), "the placeholder guides");
    }
}

/// The mode tabs' glyphs are centered in their buttons (task 088). The
/// fallback fonts that provide the glyphs draw the ink off-center in
/// the line box (none of iced's bundled fonts have them), so each line
/// box sits its glyph's ink nudge (`tab_ink_nudge`) away from its zone's
/// center rather than in it; the test asserts that offset. The ink's
/// centering — font-specific — is verified on the task's screenshot
/// (task 088's Notes). (The ⋮ trigger's case was removed with the
/// glyph itself, task 099: the "File" label is plain text, centered by
/// iced like any label.)
#[test]
fn tab_glyphs_center_in_their_buttons() {
    const TOLERANCE: f32 = 2.0;

    let app = App::new();
    let mut sim = harness::view_simulator(&app);
    let cases: [(&str, cosmic::iced::widget::Id, f32); 3] = [
        (
            "▦",
            tab_button_id(LeftMode::Pages),
            tab_ink_nudge(LeftMode::Pages),
        ),
        (
            "★",
            tab_button_id(LeftMode::Bookmarks),
            tab_ink_nudge(LeftMode::Bookmarks),
        ),
        (
            "☰",
            tab_button_id(LeftMode::Outline),
            tab_ink_nudge(LeftMode::Outline),
        ),
    ];
    for (glyph, zone_id, nudge) in cases {
        let text = sim
            .find(glyph)
            .expect("the glyph")
            .visible_bounds()
            .expect("the glyph is visible");
        let zone = sim
            .find(zone_id)
            .expect("the zone")
            .visible_bounds()
            .expect("the zone is visible");
        let (tx, ty) = (text.center().x, text.center().y);
        let (zx, zy) = (zone.center().x, zone.center().y);
        assert!(
            (tx - zx).abs() <= TOLERANCE,
            "{glyph}: the glyph's line box is not centered in its zone \
             horizontally: text {tx}, zone {zx}"
        );
        assert!(
            (ty - (zy - nudge)).abs() <= TOLERANCE,
            "{glyph}: the glyph's line box is not lifted by its ink \
             nudge: text {ty}, zone {zy}, nudge {nudge}"
        );
    }
}
