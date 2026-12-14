//! Open-failure tests (task 188): a failed open shows the banner over
//! the panes — the owner's report of 2026-12-13 (a moved file's
//! recents entry, nothing happening) — and the × dismisses it.

use crate::harness;
use iced_test::selector::{Candidate, Selector, Text};
use provoli::app::{self, Message};

/// A selector for the banner's message: the frame's text candidate
/// opening with "Could not open" — the notice names the failed open's
/// path, and the error behind it. The prefix match stays inline: this
/// is the only prefix selector that yields a `Text` candidate like
/// `text_match` — the suite's other prefix matches select bounds
/// (`book.rs`) or a String (`jump.rs`). A second Text-yielding one
/// would justify hoisting a `text_starting_with` helper into the
/// harness, next to `text_match` (task 201's review NIT).
fn failure_notice<'a>() -> impl Selector<Output = Text> + 'a {
    move |candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content,
            id,
            bounds,
            visible_bounds,
        } if content.starts_with("Could not open") => Some(Text::Raw {
            id: id.cloned(),
            bounds,
            visible_bounds,
        }),
        _ => None,
    }
}

/// Task 188: a failed open from the recents shows the banner over the
/// panes, and the × dismisses it — the owner's report (2026-12-13):
/// clicking a moved file's recents entry did nothing. The entry's
/// open fails; the frame carries the notice naming the path over the
/// still-open document, and the press's × clears it. The cosmic menu
/// is unreachable to the simulator (task 104), so the row's press
/// enters as the message the row publishes.
#[test]
fn a_failed_recent_open_shows_a_dismissible_banner() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    // The gone entry: a recents row whose file moved away.
    let gone = harness::fixtures_dir().join("gone.pdf");
    provoli::core::recents::add(&harness::recents_file(), &gone, None);
    harness.app.load_recents(&harness::recents_file());

    // The row's press: the message the recents row publishes.
    let _task = app::update(&mut harness.app, Message::RecentOpened { index: 0 });

    // The banner over the panes: the notice naming the gone path.
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find(failure_notice()).is_ok(),
        "the frame carries the failure's notice"
    );

    // The × dismisses it: the press emits the dismiss message, and
    // the frame no longer carries the notice.
    sim.click("×").expect("the banner's ×");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::OpenFailureDismissed] = messages.as_slice() else {
        panic!("the × emits exactly the dismiss message, got {messages:?}");
    };
    let _task = app::update(&mut harness.app, Message::OpenFailureDismissed);
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find(failure_notice()).is_err(),
        "the × clears the notice"
    );
    // The app stays usable: the document that was open is still open.
    assert!(harness.app.has_document());
}
