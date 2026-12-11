//! Text selection tests (tasks 169–172): the selection model on the app
//! state — the press anchors on the glyph under it, the drag extends
//! the focus across pages (a drag into a margin extends to the page's
//! nearest edge char, dragging back to the anchor's page shrinks the
//! selection to it), a new press resets, and the document swap clears —
//! the hit test's zoom conversion, the wrapper's press and drag through
//! the real scrollable (the cursor translated into content space, the
//! scroll and the zoom untouched), the double-press's word selection,
//! the copy through the injected clipboard (pages' slices joined
//! with a single newline), and the selection's context menu (task 172:
//! the right-press opens it at the cursor over the selection's rects,
//! the Copy item writes through the same seam, the backdrop dismisses).

use cosmic::iced::{ContentFit, Point, Rectangle, Size, Vector};
use provoli::app::{self, Message};
use provoli::ui::{Pane, Zoom, context_menu_copy_id};

use crate::harness;

/// The fixture's first glyph: the span "Provoli fixture: page one"
/// starts at PDF point (72, 720), 12 pt tall, on a 612x792 pt page —
/// at the default zoom (2.0) the page is 1224x1584 px, and the core's
/// tests pin `char_at(72.5, 726)` as glyph 0. In page-pixel space that
/// point is (145, 132): the x doubled, the y doubled and flipped
/// against the page's pixel height.
const GLYPH_P: Point = Point { x: 145.0, y: 132.0 };

/// A point mid-line — PDF (100, 726), which the core's tests pin as a
/// glyph — in page-pixel space at the default zoom: (200, 132).
const GLYPH_MID: Point = Point { x: 200.0, y: 132.0 };

/// A press over the first glyph anchors a one-glyph selection there
/// (task 169): the page, the text, the range, and the glyph's rects.
#[test]
fn selection_press_anchors_one_glyph() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    let selection = harness
        .app
        .selection()
        .expect("the press anchors a selection");
    assert_eq!(selection.pages.len(), 1, "one page's slice");
    assert_eq!(selection.text, "P", "the anchor's own glyph");
    let slice = selection.slice(0).expect("the page's slice");
    assert_eq!(slice.range, 0..1, "one glyph, both endpoints");
    assert_eq!(slice.rects.len(), 1, "the glyph's box for the overlay");
    assert_eq!(slice.rects[0].x, 72.0, "the fixture's span origin");
}

/// A drag extends the focus from the anchor (task 169): the selection
/// covers both endpoint glyphs, their text, and their rects.
#[test]
fn selection_drag_extends_the_focus() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);
    let selection = harness
        .app
        .selection()
        .expect("the drag extends the selection");
    assert_eq!(selection.pages.len(), 1, "one page's slice");
    assert!(
        selection.text.starts_with('P'),
        "the range starts at the anchor"
    );
    assert!(
        selection.text.chars().count() > 1,
        "the focus passed the anchor: {:?}",
        selection.text
    );
    let slice = selection.slice(0).expect("the page's slice");
    assert_eq!(
        slice.range.start, 0,
        "the range starts at the anchor's byte"
    );
    assert!(
        !slice.rects.is_empty(),
        "the covered glyphs' boxes for the overlay"
    );
    assert!(
        slice.rects.len() <= selection.text.chars().count(),
        "at most one rect per character"
    );

    // Dragging backwards re-covers the same range (the endpoints are
    // inclusive of both, in either order).
    harness.app.selection_drag(Some(0), GLYPH_P);
    let selection = harness.app.selection().expect("the selection stays");
    assert_eq!(selection.slice(0).expect("the page's slice").range.start, 0);
    assert!(selection.text.starts_with('P'));
}

/// A new press resets the selection (task 169): the anchor becomes the
/// new press's glyph, the focus with it — one glyph again.
#[test]
fn selection_new_press_resets() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);
    assert!(
        harness
            .app
            .selection()
            .expect("a selection")
            .text
            .chars()
            .count()
            > 1
    );

    harness.app.selection_press(Some(0), GLYPH_P);
    let selection = harness.app.selection().expect("the new press anchors");
    assert_eq!(
        selection.text, "P",
        "the selection is the new anchor's glyph"
    );
    assert_eq!(selection.slice(0).expect("the page's slice").range, 0..1);
}

/// A press off the text clears the selection (task 169): a gap between
/// glyphs, off the page entirely, or with no page under the cursor.
#[test]
fn selection_press_off_the_text_clears() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    assert!(harness.app.selection().is_some());

    // The page's middle: no glyph covers it (the fixture's only span is
    // at the top).
    harness
        .app
        .selection_press(Some(0), Point::new(612.0, 792.0));
    assert!(
        harness.app.selection().is_none(),
        "a press off the text clears"
    );

    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_press(None, GLYPH_P);
    assert!(
        harness.app.selection().is_none(),
        "a press off every page clears"
    );
}

/// A drag across the page boundary extends the selection into the next
/// page (task 171): the anchor's page selects whole from the anchor,
/// the next page's slice runs from its first char to the focus, and the
/// copy text joins the two pages' slices with a single newline.
#[test]
fn selection_drag_crosses_pages() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The anchor on page one's first glyph, the focus on page two's
    // first glyph.
    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(1), GLYPH_P);
    let selection = harness.app.selection().expect("the drag crosses pages");
    assert_eq!(selection.pages.len(), 2, "a slice per page");
    let first = selection.slice(0).expect("page one's slice");
    assert_eq!(first.range, 0..25, "page one selects whole from the anchor");
    assert_eq!(first.rects.len(), 25, "one box per char");
    let second = selection.slice(1).expect("page two's slice");
    assert_eq!(second.range, 0..1, "page two selects up to the focus");
    assert_eq!(second.rects.len(), 1, "the focus glyph's box");
    assert_eq!(
        selection.text, "Provoli fixture: page one\nP",
        "the copy joins the pages with a single newline"
    );
}

/// Dragging back to the anchor's page shrinks the selection to that
/// page (task 171): the next page's slice drops once the focus leaves
/// it, and the selection is the anchor page's range again.
#[test]
fn selection_drag_back_shrinks_to_one_page() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(1), GLYPH_P);
    assert_eq!(
        harness.app.selection().expect("a selection").pages.len(),
        2,
        "the drag crossed into page two"
    );

    // The focus back on page one: the selection shrinks to it.
    harness.app.selection_drag(Some(0), GLYPH_P);
    let selection = harness.app.selection().expect("the selection stays");
    assert_eq!(selection.pages.len(), 1, "one page's slice again");
    assert!(selection.slice(1).is_none(), "page two's slice is gone");
    assert_eq!(selection.slice(0).expect("the page's slice").range, 0..1);
    assert_eq!(selection.text, "P");
}

/// A drag up from the top selects into the previous page (task 171):
/// the anchor on the later page, the focus on the earlier one — the
/// previous page's slice runs from the focus's byte, the anchor's page
/// selects up to the anchor.
#[test]
fn selection_drag_up_selects_into_the_previous_page() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The mid-line glyph's byte on page one, through the same hit test
    // the drag runs (PDF (100, 726)).
    let document = std::sync::Arc::new(
        provoli::core::open::open_document(&harness::fixtures_dir().join("sample.pdf"))
            .expect("the fixture opens"),
    );
    let text = provoli::core::selection::PageText::build(&document, 0);
    let mid = text.char_at(100.0, 726.0).expect("the mid-line glyph");

    // The anchor on page two's first glyph, the focus up on page one's
    // mid-line glyph.
    harness.app.selection_press(Some(1), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);
    let selection = harness
        .app
        .selection()
        .expect("the drag selects into the previous page");
    assert_eq!(selection.pages.len(), 2, "a slice per page");
    let first = selection.slice(0).expect("page one's slice");
    assert_eq!(
        first.range,
        mid..25,
        "the previous page's slice runs from the focus's byte"
    );
    let second = selection.slice(1).expect("page two's slice");
    assert_eq!(second.range, 0..1, "the anchor's page selects up to it");
    assert_eq!(
        selection.text,
        format!("{}\nP", text.slice(mid..25)),
        "the join carries the pages' slices"
    );
}

/// A drag into a page's margin extends the selection to the page's
/// nearest edge char (task 171): the focus below the text lands on its
/// last char, so the page selects whole — and the copy carries both
/// pages' full text with the newline join.
#[test]
fn selection_drag_into_a_margin_extends_to_the_edge() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    // Page two's lower half: no glyph covers it (the fixture's text sits
    // at the top), so the edge rule lands the focus on the page's last
    // char.
    harness
        .app
        .selection_drag(Some(1), Point::new(612.0, 792.0));
    let selection = harness.app.selection().expect("the margin extends");
    assert_eq!(selection.pages.len(), 2, "a slice per page");
    assert_eq!(
        selection.slice(1).expect("page two's slice").range,
        0..25,
        "the page below the focus selects whole"
    );
    assert_eq!(
        selection.text, "Provoli fixture: page one\nProvoli fixture: page two",
        "the copy joins both pages' full text"
    );
}

/// The hit test converts by the zoom (task 169): the same glyph under
/// the same PDF point, hit at a different zoom through the correspondingly
/// scaled page-pixel point.
#[test]
fn selection_hit_test_converts_by_the_zoom() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // Two steps in: the zoom is 2.5, the page 1530x1980 px. The glyph
    // at PDF (72.5, 726) — page pixels (181.25, 165): the x scaled, the
    // y flipped against the new pixel height.
    let _ = harness.app.set_zoom(Zoom::In);
    let _ = harness.app.set_zoom(Zoom::In);
    harness
        .app
        .selection_press(Some(0), Point::new(181.25, 165.0));
    assert_eq!(
        harness
            .app
            .selection()
            .expect("the glyph is hit at the new zoom")
            .text,
        "P"
    );
}

/// The document swap clears the selection and its page texts (task
/// 169): the outgoing document's selection does not outlive it.
#[test]
fn selection_document_swap_clears() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    assert!(harness.app.selection().is_some());

    let document = std::sync::Arc::new(
        provoli::core::open::open_document(&harness::fixtures_dir().join("bookmarks.pdf"))
            .expect("the fixture opens"),
    );
    harness.app.set_document(document);
    assert!(
        harness.app.selection().is_none(),
        "the document swap clears the selection"
    );
}

/// The wrapper's press and drag through the real scrollable (task
/// 169): the scrollable translates the cursor into content space, the
/// wrapper finds the page under it and reports the point in the page's
/// pixel space — and the press, the drag, and the release leave the
/// scroll and the zoom untouched (the wrapper captures nothing).
#[test]
fn selection_press_drag_through_the_scrollable() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);

    // The press over the first glyph, the drag to the mid-line glyph,
    // the release — each through the real event dispatch.
    let press = window_point(content, translation, GLYPH_P);
    sim.point_at(press);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
    )]);
    let drag = window_point(content, translation, GLYPH_MID);
    sim.point_at(drag);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: drag },
    )]);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::ButtonReleased(cosmic::iced::mouse::Button::Left),
    )]);
    let messages = sim.into_messages().collect::<Vec<_>>();

    // The wrapper reports the press and the drag, with the page and the
    // point in the page's pixel space — and nothing else: the release
    // emits none, and the scroll and the zoom stay untouched.
    let [
        Message::SelectionPress { page, point },
        Message::SelectionDrag { .. },
    ] = messages.as_slice()
    else {
        panic!("the drag reports exactly the press and the drag, got {messages:?}",);
    };
    assert_eq!(*page, Some(0), "the page under the cursor");
    assert!(
        (point.x - GLYPH_P.x).abs() < 0.01 && (point.y - GLYPH_P.y).abs() < 0.01,
        "the point round-trips into the page's pixel space: {point:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|message| matches!(message, Message::Scrolled { .. } | Message::Zoom { .. })),
        "the drag leaves the scroll and the zoom alone"
    );

    // The real `update` turns the reports into the selection.
    for message in messages {
        let _task = app::update(&mut harness.app, message);
    }
    let selection = harness.app.selection().expect("the selection landed");
    assert_eq!(selection.pages.len(), 1, "one page's slice");
    assert!(
        selection.text.starts_with('P'),
        "the drag's focus passed the anchor: {:?}",
        selection.text
    );
}

/// The hit test under a scroll offset (task 169): the scrollable
/// translates the cursor into content space, so the wrapper reports the
/// same page-pixel point for the same glyph wherever the pane is
/// scrolled — the selection is scroll-invariant. The wheel's own scroll
/// report comes first; the press reports exactly the selection.
#[test]
fn selection_hit_test_under_a_scroll_offset() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let mut sim = harness::view_simulator(&harness.app);
    // Wheel down over the pane: the first page moves up, the glyph
    // stays in view.
    let (bounds, _, _) = harness::pane_scrollable(&mut sim, Pane::Main);
    sim.point_at(bounds.center());
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::WheelScrolled {
            delta: cosmic::iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -300.0 },
        },
    )]);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    assert!(translation.y > 0.0, "the pane scrolled down");

    // The same glyph, through the same contain-fit mapping — the window
    // point moved with the scroll, and the content-space cursor moved
    // with it, so the report is the same page-pixel point.
    let press = window_point(content, translation, GLYPH_P);
    sim.point_at(press);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
    )]);
    let messages = sim.into_messages().collect::<Vec<_>>();

    let [
        Message::Scrolled { .. },
        Message::SelectionPress { page, point },
    ] = messages.as_slice()
    else {
        panic!("the wheel reports the scroll and the press the selection, got {messages:?}",);
    };
    assert_eq!(*page, Some(0), "the page under the cursor");
    assert!(
        (point.x - GLYPH_P.x).abs() < 0.01 && (point.y - GLYPH_P.y).abs() < 0.01,
        "the scrolled press reports the same page-pixel point: {point:?}"
    );
}

/// Ctrl+C copies the selection through the injected clipboard (task
/// 169): the wrapper writes the selected text to the clipboard and
/// captures the press — and with no selection, it writes nothing.
#[test]
fn selection_ctrl_c_copies() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // No selection: the copy writes nothing and captures nothing.
    let mut clipboard = harness::MockClipboard::default();
    let (statuses, _messages) = harness::simulate_with_clipboard(
        app::view(&harness.app),
        &mut clipboard,
        &[copy_event()],
        cosmic::iced::mouse::Cursor::Unavailable,
    );
    assert!(clipboard.written.is_empty(), "no selection, no copy");
    assert!(
        !statuses.contains(&cosmic::iced::event::Status::Captured),
        "the press stays unconsumed"
    );

    // A selection: the copy writes its text and captures the press.
    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);
    let text = harness.app.selection().expect("a selection").text.clone();
    let mut clipboard = harness::MockClipboard::default();
    let (statuses, _messages) = harness::simulate_with_clipboard(
        app::view(&harness.app),
        &mut clipboard,
        &[copy_event()],
        cosmic::iced::mouse::Cursor::Unavailable,
    );
    assert_eq!(clipboard.written, vec![text], "the selection copies");
    assert!(
        statuses.contains(&cosmic::iced::event::Status::Captured),
        "the copy captures the press"
    );
}

/// Ctrl+C copies a selection that crosses pages (task 171): the
/// clipboard receives the pages' slices joined with the single-newline
/// rule — the copy seam carries the join.
#[test]
fn selection_ctrl_c_copies_a_cross_page_selection() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(1), GLYPH_P);
    let text = harness.app.selection().expect("a selection").text.clone();
    assert_eq!(text, "Provoli fixture: page one\nP");

    let mut clipboard = harness::MockClipboard::default();
    let (_statuses, _messages) = harness::simulate_with_clipboard(
        app::view(&harness.app),
        &mut clipboard,
        &[copy_event()],
        cosmic::iced::mouse::Cursor::Unavailable,
    );
    assert_eq!(clipboard.written, vec![text], "the joined text copies");
}

/// A double-press on a word's glyph selects exactly that word (task
/// 170): the text, the range, and the rects are the word's chars and
/// glyph boxes — the space after the word excluded.
#[test]
fn selection_word_selects_the_word() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The press over 'P' (byte 0): the word run is "Provoli", its
    // seven glyphs' boxes; the space at byte 7 is the boundary
    // neighbour, excluded.
    harness.app.selection_word(Some(0), GLYPH_P);
    let selection = harness.app.selection().expect("the press anchors the word");
    assert_eq!(selection.text, "Provoli");
    let slice = selection.slice(0).expect("the page's slice");
    assert_eq!(slice.range, 0..7);
    assert_eq!(slice.rects.len(), 7, "one box per char");

    // The mid-line glyph: whatever word it lands in, the selection is a
    // word run — no space inside, one rect per char.
    harness.app.selection_word(Some(0), GLYPH_MID);
    let selection = harness
        .app
        .selection()
        .expect("the mid-line press anchors a word");
    assert!(!selection.text.is_empty());
    assert!(
        !selection.text.chars().any(char::is_whitespace),
        "the word carries no space: {:?}",
        selection.text
    );
    assert_eq!(
        selection.slice(0).expect("the page's slice").rects.len(),
        selection.text.chars().count(),
        "one box per char"
    );
}

/// A double-press off the text selects nothing (task 170): bare page
/// and off-page clear, as a press does — including a selection already
/// there.
#[test]
fn selection_word_off_the_text_clears() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    harness.app.selection_word(Some(0), GLYPH_P);
    assert!(harness.app.selection().is_some());

    // A space inside the span: it carries a glyph box, so the hit test
    // lands on it for real — and the word run around a space selects
    // nothing (the lib test pins `word_range` on spaces; here the
    // press lands on one).
    let document = std::sync::Arc::new(
        provoli::core::open::open_document(&harness::fixtures_dir().join("sample.pdf"))
            .expect("the fixture opens"),
    );
    let text = provoli::core::selection::PageText::build(&document, 0);
    let space = text
        .rects(7..8)
        .first()
        .copied()
        .expect("the space carries a glyph box");
    harness.app.selection_word(
        Some(0),
        Point::new(
            (space.x + space.width / 2.0) * 2.0,
            (1584.0 - (space.y + space.height / 2.0)) * 2.0,
        ),
    );
    assert!(harness.app.selection().is_none(), "a space selects nothing");

    harness.app.selection_word(Some(0), GLYPH_P);
    // The page's middle: no glyph covers it.
    harness
        .app
        .selection_word(Some(0), Point::new(612.0, 792.0));
    assert!(
        harness.app.selection().is_none(),
        "bare page selects nothing"
    );

    harness.app.selection_word(Some(0), GLYPH_P);
    harness.app.selection_word(None, GLYPH_P);
    assert!(
        harness.app.selection().is_none(),
        "a double-press off every page clears"
    );
}

/// The double-press through the real scrollable (task 170): the pair
/// of presses within the fork's double window reports the press and
/// then the word — the second press in place of a drag start — and the
/// selection lands on exactly the word under the pointer.
#[test]
fn double_press_selects_the_word() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, GLYPH_P);
    sim.point_at(press);
    for _ in 0..2 {
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
        )]);
    }
    let messages = sim.into_messages().collect::<Vec<_>>();

    let [
        Message::SelectionPress { .. },
        Message::SelectionWord { page, point },
    ] = messages.as_slice()
    else {
        panic!("the pair emits the press then the word, got {messages:?}",);
    };
    assert_eq!(*page, Some(0), "the page under the cursor");
    assert!(
        (point.x - GLYPH_P.x).abs() < 0.01 && (point.y - GLYPH_P.y).abs() < 0.01,
        "the word's point round-trips into the page's pixel space: {point:?}"
    );

    // The real `update` turns the reports into the selection.
    for message in messages {
        let _task = app::update(&mut harness.app, message);
    }
    let selection = harness.app.selection().expect("the word is selected");
    assert_eq!(selection.text, "Provoli", "the word under the press");
    assert_eq!(
        selection.slice(0).expect("the page's slice").range,
        0..7,
        "the boundary neighbour excluded"
    );
}

/// The window point of a page-pixel point on the first page: the
/// column's first child is the page's element in content space, and the
/// page image is contain-fit and centered inside it — the same fit the
/// wrapper inverts — so the page-pixel point maps to the window through
/// it, less the scrollable's translation.
fn window_point(content: Rectangle, translation: Vector, point: Point) -> Point {
    let element = Rectangle::new(
        Point::new(content.x, content.y),
        Size::new(content.width, 1584.0),
    );
    let page_size = Size::new(1224.0, 1584.0);
    let fit = ContentFit::Contain.fit(page_size, element.size());
    let scale = fit.width / page_size.width;
    let origin = Vector::new(
        (element.width - fit.width) / 2.0,
        (element.height - fit.height) / 2.0,
    );
    element.position() + origin + Vector::new(point.x * scale, point.y * scale) - translation
}

/// The Ctrl+C press: the key the wrapper's copy matches, held with the
/// control modifier.
fn copy_event() -> cosmic::iced::Event {
    harness::key_press_event(
        cosmic::iced::keyboard::Key::Character("c".into()),
        cosmic::iced::keyboard::Modifiers::CTRL,
        None,
    )
}

/// The right-press: the button the wrapper's context-menu arm matches.
fn right_press_event() -> cosmic::iced::Event {
    cosmic::iced::Event::Mouse(cosmic::iced::mouse::Event::ButtonPressed(
        cosmic::iced::mouse::Button::Right,
    ))
}

/// The context menu opens where the right-click landed, and moves with
/// it (task 172): the wrapper reports the raw right-press — the page,
/// the page-pixel point, the cursor's content-space position — and the
/// state decides over the selection's rects: over them the menu opens
/// at the cursor, a second right-press moves it, and a right-press off
/// the rects closes it.
#[test]
fn context_menu_opens_at_the_cursor_and_moves() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);

    // The right-press over the first glyph: exactly the open message,
    // at the press's content-space position (the pane is at the top, so
    // the window and the content points coincide — the expectation is
    // written in content space either way).
    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, GLYPH_P);
    sim.point_at(press);
    sim.simulate([right_press_event()]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::SelectionContextMenu { page, at, .. }] = messages.as_slice() else {
        panic!("the right-press reports the context menu, got {messages:?}",);
    };
    assert_eq!(*page, Some(0), "the page under the cursor");
    let expected = window_point(content, Vector::ZERO, GLYPH_P);
    assert!(
        at.distance(expected) < 0.01,
        "the menu opens at the cursor: {at:?} vs {expected:?}"
    );
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    let opened = harness.app.context_menu().expect("the state opens it");
    assert!(opened.distance(expected) < 0.01, "opened at the cursor");

    // The second right-press, over the mid-line glyph, while the menu is
    // open: the press falls through the menu's pieces (the backdrop's
    // close covers left presses only) to the wrapper, which reports it
    // again — the state moves the menu to the new press.
    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, GLYPH_MID);
    sim.point_at(press);
    sim.simulate([right_press_event()]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::SelectionContextMenu { page, at, .. }] = messages.as_slice() else {
        panic!("the right-press while open reports again, got {messages:?}",);
    };
    assert_eq!(*page, Some(0), "the page under the cursor");
    let expected = window_point(content, Vector::ZERO, GLYPH_MID);
    assert!(
        at.distance(expected) < 0.01,
        "the move reports the new press"
    );
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    let moved = harness.app.context_menu().expect("the menu stays open");
    assert!(
        moved.distance(expected) < 0.01,
        "the menu moved to the new press"
    );

    // A right-press off the selection's rects — lower on the page,
    // where no glyph of the selection is — closes it: the state's
    // decision, re-pinned (the wrapper reports the raw hit either
    // way). Not the page's middle: at the default zoom that lands
    // below the window, where the cursor levitates off the scrollable
    // and the wrapper reports nothing at all.
    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, Point::new(612.0, 400.0));
    sim.point_at(press);
    sim.simulate([right_press_event()]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::SelectionContextMenu { page: Some(0), .. }]
        ),
        "the off-rects press still reports, got {messages:?}"
    );
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    assert!(
        harness.app.context_menu().is_none(),
        "off the selection's rects, the menu closes"
    );
}

/// A right-press with no selection opens nothing (task 172): the
/// wrapper still reports the raw hit — reporting is its job — but the
/// state has no rects to open over, so nothing opens.
#[test]
fn context_menu_with_no_selection_opens_nothing() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, GLYPH_P);
    sim.point_at(press);
    sim.simulate([right_press_event()]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::SelectionContextMenu { page, .. }] = messages.as_slice() else {
        panic!("the right-press reports the raw hit, got {messages:?}",);
    };
    assert_eq!(*page, Some(0), "the page under the cursor");
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    assert!(
        harness.app.context_menu().is_none(),
        "no selection, no menu"
    );

    // The menu stays closed: no Copy item to find.
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find(context_menu_copy_id()).is_err(),
        "no menu, no Copy item"
    );
}

/// The Copy item's pick (task 172): a left press over the open menu's
/// item writes the selected text through task 169's copy seam — the
/// injected clipboard receives it — and reports the close, capturing:
/// the backdrop behind does not report a second close, and the base
/// tree stays untouched.
#[test]
fn context_menu_copy_picks_and_closes() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);
    let text = harness.app.selection().expect("a selection").text.clone();

    // The right-click over the selection's rects opens the menu at the
    // cursor (the open pinned in the test above; driven here to reach
    // the open state).
    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, GLYPH_MID);
    sim.point_at(press);
    sim.simulate([right_press_event()]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::SelectionContextMenu { page: Some(0), .. }]
        ),
        "the right-press opens the menu, got {messages:?}"
    );
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    assert!(harness.app.context_menu().is_some(), "the menu is open");

    // The Copy item is findable by its id while the menu is open —
    // the id the tests select it by, the menu bar's fields' way.
    // (Scoped: the simulator borrows the app, and the close below
    // mutates it.)
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(context_menu_copy_id()).is_ok(),
            "the Copy item, by its id"
        );
    }

    // The pick: the panel sits at the press's position — the pane is at
    // the top, so the overlay's scroll correction is zero — and the
    // press lands just inside the item's top-left corner.
    let click = press + Vector::new(8.0, 8.0);
    let mut clipboard = harness::MockClipboard::default();
    let (statuses, messages) = harness::simulate_with_clipboard(
        app::view(&harness.app),
        &mut clipboard,
        &[cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
        )],
        cosmic::iced::mouse::Cursor::Available(click),
    );
    assert_eq!(
        clipboard.written,
        vec![text],
        "the pick writes through the copy seam"
    );
    let [Message::ContextMenuClosed] = messages.as_slice() else {
        panic!("the pick reports exactly the close, got {messages:?}",);
    };
    assert!(
        statuses.contains(&cosmic::iced::event::Status::Captured),
        "the pick captures"
    );

    // The close lands in the state: the menu is closed.
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    assert!(
        harness.app.context_menu().is_none(),
        "the pick closes the menu"
    );
}

/// A press outside the menu closes it (task 172), per the popup
/// idiom's dismissal (task 066's, re-pinned here): the press lands on
/// the page, well clear of the panel — the backdrop's mouse area
/// reports the close and captures, and nothing is copied.
#[test]
fn context_menu_closes_on_a_press_outside() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    harness.app.selection_press(Some(0), GLYPH_P);
    harness.app.selection_drag(Some(0), GLYPH_MID);

    // The open, as above.
    let mut sim = harness::view_simulator(&harness.app);
    let (_, content, translation) = harness::pane_scrollable(&mut sim, Pane::Main);
    let press = window_point(content, translation, GLYPH_MID);
    sim.point_at(press);
    sim.simulate([right_press_event()]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::SelectionContextMenu { page: Some(0), .. }]
        ),
        "the right-press opens the menu, got {messages:?}"
    );
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    assert!(harness.app.context_menu().is_some(), "the menu is open");

    // The press outside: well clear of the panel (which spans a few
    // dozen pixels from its top-left), over the page behind.
    let click = press + Vector::new(200.0, 200.0);
    let mut clipboard = harness::MockClipboard::default();
    let (statuses, messages) = harness::simulate_with_clipboard(
        app::view(&harness.app),
        &mut clipboard,
        &[cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
        )],
        cosmic::iced::mouse::Cursor::Available(click),
    );
    let [Message::ContextMenuClosed] = messages.as_slice() else {
        panic!("the backdrop reports exactly the close, got {messages:?}",);
    };
    assert!(
        statuses.contains(&cosmic::iced::event::Status::Captured),
        "the backdrop captures"
    );
    assert!(
        clipboard.written.is_empty(),
        "the outside press copies nothing"
    );

    // The close lands in the state: the menu is closed.
    let _task = app::update(
        &mut harness.app,
        messages.into_iter().next().expect("the message"),
    );
    assert!(
        harness.app.context_menu().is_none(),
        "the outside press closes the menu"
    );
}
