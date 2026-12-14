//! Jump-to-page-field tests: the page indicator, the submit scrolling both panes, and the field's absence without a document.

use crate::harness;
use crate::harness::jump_field_content;
use iced_test::{runtime, selector::Candidate};
use provoli::app::{self, Message};
use provoli::ui::{App, jump_field_id};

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
    let _task = app::update(&mut harness.app, Message::JumpField { text: "3".into() });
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
        Message::JumpSubmitted { text: "3".into() },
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
        Message::JumpSubmitted { text: "7".into() },
    );
    assert!(
        runtime::task::into_stream(task).is_some(),
        "the submit commands both panes"
    );
    assert_eq!(harness.app.current_page(), 6, "the panes sync on page 7");

    // Above the total clamps to the last page.
    let task = app::update(
        &mut harness.app,
        Message::JumpSubmitted { text: "99".into() },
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
            text: "no digits".into(),
        },
    );
    assert!(
        runtime::task::into_stream(task).is_none(),
        "a digit-less submit commands nothing"
    );
    assert_eq!(harness.app.current_page(), 9, "the panes did not move");
}

/// Task 203: a book's frame carries no jump field — its chapter-local
/// numbers reset at every chapter and read as broken, so the owner
/// (2026-12-14) removed it for books; the header's right end is the
/// magnifier alone. A PDF's field is untouched (the pins above).
#[test]
fn a_books_frame_carries_no_jump_field() {
    let mut harness = harness::Harness::boot("book.epub");
    harness::feed_task(&mut harness.app, harness.boot_task);
    assert!(
        harness.app.has_book(),
        "the fixture opens a book — the field's absence means something"
    );
    let mut sim = harness::frame_simulator(&harness.app);
    assert!(
        sim.find(jump_field_id()).is_err(),
        "no jump field for a book"
    );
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
            text: String::new(),
        },
    );
    {
        let mut sim = harness::frame_simulator(&harness.app);
        assert!(sim.find(PLACEHOLDER).is_ok(), "the placeholder guides");
    }
}
