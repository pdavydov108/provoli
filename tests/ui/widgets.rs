//! Widget tests: the empty-state hint, the tooltips, the icon controls' findability, and the tab glyphs' centering.

use crate::harness;
use crate::harness::{press_add_bookmark, press_bookmarks_tab};
use iced_test::Simulator;
use provoli::app::{self, Message};
use provoli::ui::{App, LeftMode, tab_button_id, tab_ink_nudge};

/// Task 195: the mode tab row is not greeted by an empty session — the
/// icons start showing once a file opens.
#[test]
fn the_tab_row_starts_showing_once_a_file_opens() {
    // The empty app: no tab glyph and no tab zone.
    let app = App::new();
    let mut sim = harness::view_simulator(&app);
    assert!(sim.find("▦").is_err(), "no pages tab while nothing is open");
    assert!(
        sim.find("★").is_err(),
        "no bookmarks tab while nothing is open"
    );
    assert!(
        sim.find("☰").is_err(),
        "no outline tab while nothing is open"
    );
    assert!(
        sim.find("▤").is_err(),
        "no chapters tab while nothing is open"
    );
    assert!(
        sim.find(tab_button_id(LeftMode::Pages)).is_err(),
        "no tab zone while nothing is open"
    );

    // A document: the row is back.
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let mut sim = harness::view_simulator(&harness.app);
    assert!(sim.find("▦").is_ok(), "the document's row shows the tabs");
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
    // A point with no hover styling of its own: the main pane (the
    // panes, the divider, the page images — nothing on hover), so any
    // frame change is the tooltip's.

    // The tab row starts showing once a file opens (task 195), so the
    // tabs are hovered on the opened pane.
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let mut sim = harness::view_simulator(&harness.app);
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
    harness::remove_temp_files_prefixed(&hash_base);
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

    // Mode tabs — the row shows once a file opens (task 195), so the
    // harness boots one. Task 099 removed the ⋮ trigger (now
    // the plain "File" label, no tooltip) and the zoom buttons (now
    // rows in the "File" menu, not bar controls), and task 110 dropped
    // the search's tooltips — so the only tooltip-wrapped header
    // controls are the mode tabs.
    {
        let mut harness = harness::Harness::boot("sample.pdf");
        harness::feed_task(&mut harness.app, harness.boot_task);
        let mut sim = harness::view_simulator(&harness.app);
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

    let _task = app::update(&mut harness.app, Message::DocumentProperties);
    {
        let mut sim = harness::view_simulator(&harness.app);
        hover_over(&mut sim, "×", LEAVE_AT);
        assert!(sim.find("×").is_ok(), "the × stays findable");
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

    // A document: the row shows once a file opens (task 195), so the
    // glyphs are measured on the opened pane.
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let mut sim = harness::view_simulator(&harness.app);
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
