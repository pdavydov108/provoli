//! Left-pane tests: the preview recenter, the per-mode scroll memory, the mode tabs, the header's hide/show toggle, and the divider drag.

use crate::harness;
use iced_test::{runtime, selector::Candidate};
use provoli::app::{self, Message, left_pane_toggle_id, menu_bar_id};
use provoli::ui::{LeftMode, Pane};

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
            mode: LeftMode::Outline,
        },
    );
    assert!(runtime::task::into_stream(task).is_some(), "switches modes");
    let report = app::update(
        &mut harness.app,
        Message::Scrolled {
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
        let [Message::LeftModeChanged { mode: pressed }] = messages.as_slice() else {
            panic!(
                "the press emits the tab's mode, got {} message(s)",
                messages.len()
            );
        };
        assert_eq!(*pressed, mode, "the {glyph} tab names its mode");
        // The real `update` switches the mode.
        let _task = app::update(
            &mut harness.app,
            Message::LeftModeChanged { mode: *pressed },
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
    let [Message::PaneResized(event)] = messages.as_slice() else {
        panic!(
            "the drag reports the split's new ratio, got {} message(s)",
            messages.len()
        )
    };

    // The real `update` moved the split to the ratio: the left pane is
    // wider, as the grid reported.
    let _task = app::update(&mut harness.app, Message::PaneResized(*event));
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
    let [Message::LeftPaneToggled] = hide.as_slice() else {
        panic!(
            "the toggle's press reports the toggle, got {} message(s)",
            hide.len()
        )
    };
    let hide_task = app::update(&mut harness.app, Message::LeftPaneToggled);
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
    let [Message::LeftPaneToggled] = show.as_slice() else {
        panic!(
            "the toggle's press reports the toggle, got {} message(s)",
            show.len()
        )
    };
    let show_task = app::update(&mut harness.app, Message::LeftPaneToggled);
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
