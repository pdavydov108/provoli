//! Search-flow tests: navigate, the magnifier, highlight clearing, the case toggle, the empty query, and Ctrl+F.

use crate::harness;
use crate::harness::key_press_task;
use iced_test::runtime;
use provoli::app::{self, Message, menu_bar_id};
use provoli::ui::{App, Pane, SearchStep, jump_field_id, magnifier_button_id, search_field_id};

/// Drive the settling tick until a typed query runs (task 168): two
/// ticks — the first clears the change flag, the second runs the
/// query — the way the runtime's subscription drives the field while
/// the user types. The search tests type and then expect results, so
/// each query is followed by this drive.
fn settle(app: &mut App) {
    let _ = app::update(app, Message::SearchSettle);
    let _ = app::update(app, Message::SearchSettle);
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
    let _task = app::update(&mut harness.app, Message::SearchToggled);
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
            query: "Provoli fixture".to_string(),
        },
    );
    // The typed query lands on the settling tick (task 168).
    settle(&mut harness.app);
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
    let [Message::SearchToggled] = open.as_slice() else {
        panic!(
            "the magnifier's press reports the toggle, got {} message(s)",
            open.len()
        )
    };
    let open_task = app::update(&mut harness.app, Message::SearchToggled);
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
    let [Message::SearchToggled] = close.as_slice() else {
        panic!(
            "the close button's press reports the toggle, got {} message(s)",
            close.len()
        )
    };
    let close_task = app::update(&mut harness.app, Message::SearchToggled);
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
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            query: "Provoli fixture".to_string(),
        },
    );
    // The typed query lands on the settling tick (task 168).
    settle(&mut harness.app);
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
    let _task = app::update(&mut harness.app, Message::SearchToggled);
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
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            query: "PROVOLI".to_string(),
        },
    );
    // The typed query lands on the settling tick (task 168), so the
    // case-sensitive miss the first assert pins has happened.
    settle(&mut harness.app);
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
    let [Message::SearchCaseToggled { case_sensitive }] = messages.as_slice() else {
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
    let _task = app::update(&mut harness.app, Message::SearchToggled);
    let _task = app::update(
        &mut harness.app,
        Message::QueryChanged {
            query: "no such string".to_string(),
        },
    );
    // The typed query lands on the settling tick (task 168), so the
    // zero-match hold the first assert pins has happened.
    settle(&mut harness.app);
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
