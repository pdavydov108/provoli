//! Book-view tests (tasks 179, 185): opening a fixture EPUB boots into
//! the book view — the left pane's Chapters mode lists the table of
//! contents, the main pane renders the selected chapter's pages through
//! the page seam (task 185: rendered pages, not the text view), and
//! clicking a chapter renders that chapter's pages. The tab row follows
//! the open file (task 195): a book's row leads with Chapters and hides
//! the two modes a book cannot serve, a PDF's keeps its three.

use crate::harness;
use cosmic::widget::container::Catalog as _;
use image::Pixel as _;
use provoli::app::{self, Message};
use provoli::ui::{LeftMode, Pane, tab_button_id};
use std::collections::BTreeSet;

/// The `(unit, page)` pairs of the book render messages in `messages`:
/// which chapter's which page rendered.
fn book_page_indices(messages: &[Message]) -> BTreeSet<(usize, usize)> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::BookPageRendered { unit, page, .. } => Some((*unit, *page)),
            _ => None,
        })
        .collect()
}

/// Task 179, 185: opening the fixture EPUB boots into the book view —
/// the book is open with its first chapter, the left pane opens in the
/// Chapters mode listing the table of contents, and the main pane
/// renders the first chapter's pages in place of the empty state's hint.
#[test]
fn opening_an_epub_lists_its_chapters_and_renders_the_first() {
    let mut harness = harness::Harness::boot("book.epub");
    // The book view's state: the book is open, no document with it, its
    // first chapter shows, and the left pane opens in the Chapters mode.
    {
        let app = &harness.app;
        assert!(app.has_book());
        assert!(!app.has_document(), "a book loads no document");
        assert_eq!(app.book_chapter(), 0);
        assert_eq!(app.left_mode(), LeftMode::Chapters);
    }

    // The left pane lists the table of contents, and the empty state's
    // hint gives way to the book's pages.
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(
            sim.find(harness::text_match("Chapter 1")).is_ok(),
            "the table of contents lists chapter 1"
        );
        assert!(
            sim.find(harness::text_match("Chapter 2")).is_ok(),
            "the table of contents lists chapter 2"
        );
        assert!(
            sim.find("No document open — open a file from the File menu")
                .is_err(),
            "the book's pages stand in for the empty state's hint"
        );
    }

    // The boot renders the first chapter's top (task 185): the
    // fixture's chapter is a single page, so the render buffer clamps
    // at the chapter's end. The messages reach the real `update`, as
    // iced's event loop would deliver them.
    let rendered = harness::feed_task(&mut harness.app, harness.boot_task);
    assert_eq!(
        book_page_indices(&rendered),
        BTreeSet::from([(0, 0)]),
        "the chapter's single page renders"
    );
    assert_eq!(harness.app.pages_rendered(), 1, "the rendered page landed");

    // The main pane lays out the chapter's pages: the content is the
    // page column at the blitz page's geometry — the CSS page size at
    // the viewer's zoom (task 185: the slots are `page_size(zoom)`).
    let page_height = provoli::core::pages::page_size(harness.app.zoom()).1 as f32;
    let mut sim = harness::view_simulator(&harness.app);
    let (content, translation) = harness::pane_content(&mut sim, Pane::Main);
    assert_eq!(
        content.height, page_height,
        "the main pane's content is the chapter's page column"
    );
    assert_eq!(
        translation,
        cosmic::iced::Vector::new(0.0, 0.0),
        "settled at the top"
    );
}

/// Task 179, 185, 197: clicking a chapter row navigates — the row's
/// press names the chapter it points to, and the main pane then renders
/// that chapter's pages. The click goes beyond the run's span, so the
/// run re-origins with the buffer chapter — the target's predecessor,
/// putting the landing above the run's floor so there is always
/// something to scroll back to — and the clicked chapter's page renders
/// with the buffer's above it.
#[test]
fn clicking_a_chapter_renders_its_pages() {
    let mut harness = harness::Harness::boot("book.epub");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let mut sim = harness::view_simulator(&harness.app);
    sim.click("Chapter 2").expect("the chapter row");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::ChapterClicked { chapter }] = messages.as_slice() else {
        panic!(
            "the click emits exactly the chapter message, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(*chapter, 1, "the row names the chapter it points to");
    // The selection moved: the run re-origins with the buffer chapter
    // (task 197), and the clicked chapter's page renders with the
    // buffer's above it — the render ask covers the landing and its
    // buffer.
    let task = app::update(&mut harness.app, Message::ChapterClicked { chapter: 1 });
    let rendered = harness::feed_task(&mut harness.app, task);
    assert_eq!(
        book_page_indices(&rendered),
        BTreeSet::from([(0, 0), (1, 0)]),
        "the clicked chapter's page renders, with the buffer above it"
    );
    assert_eq!(harness.app.book_chapter(), 1);
    assert_eq!(
        harness.app.pages_rendered(),
        2,
        "the clicked chapter's page and the buffer's landed"
    );
}

/// Task 186: the Chapters list separates its rows — the fixture's two
/// top-level entries sit at the theme's row gap on both sides of the
/// top-level break (the spacer), so a big book's TOC reads as groups
/// instead of one solid block. The expected gap reads the same theme
/// scale the view reads, so it holds at every density.
#[test]
fn chapter_rows_carry_the_break_and_the_row_gap() {
    let harness = harness::Harness::boot("book.epub");
    let mut sim = harness::view_simulator(&harness.app);
    let first = sim
        .find(harness::text_match("Chapter 1"))
        .expect("the chapter 1 row")
        .bounds();
    let second = sim
        .find(harness::text_match("Chapter 2"))
        .expect("the chapter 2 row")
        .bounds();
    let spacing = cosmic::theme::spacing();
    let expected = 2.0 * spacing.space_xxs as f32 + spacing.space_s as f32;
    assert_eq!(
        second.y - (first.y + first.height),
        expected,
        "the top-level break frames the row gap"
    );
}

/// Task 189: chapter rows are single lines — a long label ellipsizes at
/// the pane's width, so the row stands as tall as the list's short row,
/// and hovering the row brings up its tooltip. The tooltip body is not
/// findable in the sim (task 085: iced's tooltip overlay exposes no
/// operation), so the rendered frame is the observable: hovering adds
/// the tooltip — the pane's only place the full label can be read — and
/// leaving restores the baseline frame.
#[test]
fn chapter_rows_are_single_lines_with_the_full_label_in_a_tooltip() {
    // The long fixture label: far wider than the left pane, so a wrapped
    // row would stack lines while an ellipsized one keeps only its head.
    const HEAD: &str = "A chapter title lo";
    // A point in the main pane with no hover styling of its own, so
    // leaving changes nothing but the tooltip.
    const LEAVE_AT: cosmic::iced::Point = cosmic::iced::Point::new(800.0, 400.0);

    let harness = harness::Harness::boot("long-toc.epub");
    let mut sim = harness::view_simulator(&harness.app);

    // The long row: the ellipsized label still starts with the label's
    // head. Single line: as tall as the list's short row — no hardcoded
    // pixels, the two rows share the theme's line height. A wrapped row
    // would stack as many lines as the label needs.
    let row = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some(visible_bounds.unwrap_or(bounds)),
                _ => None,
            },
        )
        .expect("the single-line chapter row");
    let short = sim
        .find(harness::text_match("Chapter 2"))
        .expect("the short row")
        .bounds();
    assert!(
        row.height <= short.height * 1.2,
        "the long row is one line tall like the short row: {} vs {}",
        row.height,
        short.height
    );

    // The tooltip: the rendered frame is the observable (task 085). The
    // app runs on the always-dark cosmic theme (task 101), so the
    // snapshot's theme is the dark one; the per-process hash base keeps
    // a stale baseline from a previous run out of the comparison (task
    // 085's contract).
    let theme = cosmic::Theme::dark();
    let hash_base = format!("provoli-chapter-tooltip-{}-hash", std::process::id());
    let hash_file = std::env::temp_dir().join(&hash_base);
    let baseline = sim.snapshot(&theme).expect("snapshot");
    assert!(baseline.matches_hash(&hash_file).expect("hash"));

    // Hovering the row opens its tooltip (zero delay — the gesture
    // iced's tooltip opens on): the frame gains it.
    let center = row.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let hovered = sim.snapshot(&theme).expect("snapshot");
    assert!(
        !hovered.matches_hash(&hash_file).expect("hash"),
        "hovering the chapter row renders its tooltip"
    );

    // Leaving restores the baseline frame — the tooltip is not stuck open.
    sim.point_at(LEAVE_AT);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: LEAVE_AT },
    )]);
    let left = sim.snapshot(&theme).expect("snapshot");
    assert!(
        left.matches_hash(&hash_file).expect("hash"),
        "leaving the row restores the baseline frame"
    );
    harness::remove_temp_files_prefixed(&hash_base);
}

/// Task 190: the tooltip's label sits on the theme's dark box, not
/// straight on the pane — the owner's report was white text unreadable
/// over a bright book cover. The pin reads the fill from the theme's
/// `Container::Tooltip` style (no hardcoded pixels) and counts matching
/// pixels in the baseline→hover diff region: on iced's bare `tooltip`
/// constructor — the default `Container::Transparent` class, no fill —
/// the region holds only the label's glyphs and the count stays zero.
/// The frames go through PNG dumps because the snapshot exposes no
/// pixels of its own (task 085: the rendered frame is the observable).
#[test]
fn tooltips_render_a_dark_box_behind_the_label() {
    const HEAD: &str = "A chapter title lo";

    let harness = harness::Harness::boot("long-toc.epub");
    let mut sim = harness::view_simulator(&harness.app);
    let row = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some(visible_bounds.unwrap_or(bounds)),
                _ => None,
            },
        )
        .expect("the chapter row");

    let theme = cosmic::Theme::dark();
    // The tooltip's fill — the theme's own style for the class the
    // cosmic helper attaches.
    let fill = match theme.style(&cosmic::theme::Container::Tooltip).background {
        Some(cosmic::iced::Background::Color(color)) => (
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
        ),
        background => panic!("the tooltip class carries a solid fill: {background:?}"),
    };

    let prefix = format!("provoli-tooltip-box-{}", std::process::id());
    // Stale dumps under a reused pid would be compared against instead
    // of rewritten, so the prefix is cleared first.
    harness::remove_temp_files_prefixed(&prefix);
    let base_png = dump_png(&mut sim, &theme, &prefix, "base");
    let center = row.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let hovered_png = dump_png(&mut sim, &theme, &prefix, "hover");

    let base = image::open(&base_png).expect("the baseline dump").to_rgb8();
    let hovered = image::open(&hovered_png)
        .expect("the hovered dump")
        .to_rgb8();
    assert_eq!(base.dimensions(), hovered.dimensions());

    // The box: pixels of the theme's fill inside the baseline→hover diff
    // region. The bare constructor leaves the region as nothing but
    // glyphs over the pane — the count stays zero there.
    let (changed, boxed) = fill_pixels_in_diff_region(&base, &hovered, fill);
    assert!(changed, "hovering paints the tooltip");
    // The floor: the box is a filled rectangle around the label —
    // thousands of pixels at the sim's 2x scale — while the red run has
    // none; 100 sits conservatively between the two.
    assert!(
        boxed >= 100,
        "the label sits on a box of the theme's tooltip fill, not on the pane: {boxed} px"
    );

    harness::remove_temp_files_prefixed(&prefix);
}

/// Task 191: the tooltip rides only the rows the pane truncates. The
/// fixture straddles any calibrated capacity — "Chapter 2" (9 chars)
/// fits at every sane threshold while the ~110-char label ellipsizes —
/// so hovering the short row must leave the frame at the baseline, and
/// hovering the long row must gain the box. The frames go through PNG
/// dumps for task 085's wall: the snapshot exposes no pixels of its own.
#[test]
fn tooltips_ride_only_the_rows_that_do_not_fit() {
    const HEAD: &str = "A chapter title lo";
    // A point in the main pane with no hover styling of its own, so the
    // leave between the two hovers changes nothing but the tooltips.
    const LEAVE_AT: cosmic::iced::Point = cosmic::iced::Point::new(800.0, 400.0);

    let harness = harness::Harness::boot("long-toc.epub");
    let mut sim = harness::view_simulator(&harness.app);
    let short = sim
        .find(harness::text_match("Chapter 2"))
        .expect("the fitting row")
        .bounds();
    let long = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some(visible_bounds.unwrap_or(bounds)),
                _ => None,
            },
        )
        .expect("the truncated row");

    let theme = cosmic::Theme::dark();
    // The tooltip's fill — the theme's own style for the class the
    // cosmic helper attaches.
    let fill = match theme.style(&cosmic::theme::Container::Tooltip).background {
        Some(cosmic::iced::Background::Color(color)) => (
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
        ),
        background => panic!("the tooltip class carries a solid fill: {background:?}"),
    };

    let prefix = format!("provoli-tooltip-fit-{}", std::process::id());
    // Stale dumps under a reused pid would be compared against instead
    // of rewritten, so the prefix is cleared first.
    harness::remove_temp_files_prefixed(&prefix);
    let base_png = dump_png(&mut sim, &theme, &prefix, "base");

    // Hovering the fitting row: the frame stays at the baseline — no
    // tooltip, neither the box nor the bare label's glyphs.
    let center = short.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let fitting_png = dump_png(&mut sim, &theme, &prefix, "fitting");

    // Leaving before the next hover closes the first tooltip, so the
    // second diff holds only the truncated row's box.
    sim.point_at(LEAVE_AT);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: LEAVE_AT },
    )]);
    let center = long.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let truncated_png = dump_png(&mut sim, &theme, &prefix, "truncated");

    let base = image::open(&base_png).expect("the baseline dump").to_rgb8();
    let fitting = image::open(&fitting_png)
        .expect("the fitting hover dump")
        .to_rgb8();
    let truncated = image::open(&truncated_png)
        .expect("the truncated hover dump")
        .to_rgb8();
    assert_eq!(base.dimensions(), fitting.dimensions());
    assert_eq!(base.dimensions(), truncated.dimensions());

    let (changed, quiet) = fill_pixels_in_diff_region(&base, &fitting, fill);
    assert!(
        !changed,
        "a row whose label fits opens no tooltip, so the frame stays at the baseline ({quiet} fill px)"
    );
    let (_, boxed) = fill_pixels_in_diff_region(&base, &truncated, fill);
    assert!(
        boxed >= 100,
        "a row the pane truncates keeps its tooltip box: {boxed} px"
    );

    harness::remove_temp_files_prefixed(&prefix);
}

/// Task 192: the tooltip threshold scales with the pane. At the sim's
/// default pane the fixture's 110-character label is truncated and
/// keeps its tooltip; then the divider is dragged wide — the owner's
/// real gesture, pressed within the grid's leeway of the split — and
/// the same row fits the wide pane, so its hover must leave the frame
/// at the baseline. Task 191's fixed character count fails the wide
/// leg (110 characters overflow a 14-character threshold however wide
/// the pane is); the width-scaled capacity fits the label at the
/// dragged ratio and stays quiet.
#[test]
fn tooltips_scale_with_the_pane_width() {
    const HEAD: &str = "A chapter title lo";
    // How far past the divider the cursor travels: the label's 110
    // characters need ~770px of pane, so this lands the split at ~90%
    // of the window — the row fits the wide pane with margin.
    const DRAG_PAST: f32 = 800.0;

    let mut harness = harness::Harness::boot("long-toc.epub");
    let before_width = harness.app.left_width();
    let theme = cosmic::Theme::dark();
    let fill = match theme.style(&cosmic::theme::Container::Tooltip).background {
        Some(cosmic::iced::Background::Color(color)) => (
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
        ),
        background => panic!("the tooltip class carries a solid fill: {background:?}"),
    };
    let prefix = format!("provoli-tooltip-width-{}", std::process::id());
    // Stale dumps under a reused pid would be compared against instead
    // of rewritten, so the prefix is cleared first.
    harness::remove_temp_files_prefixed(&prefix);

    // The default pane: the long row is truncated and its hover opens
    // the box — the invariant the width-scaled threshold keeps.
    let mut sim = harness::view_simulator(&harness.app);
    let narrow = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some(visible_bounds.unwrap_or(bounds)),
                _ => None,
            },
        )
        .expect("the chapter row");
    let base_png = dump_png(&mut sim, &theme, &prefix, "base");
    let center = narrow.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let narrow_png = dump_png(&mut sim, &theme, &prefix, "narrow");
    // The borrow of the app ends here: the next sim is built for the
    // drag, and the drag's messages go back into the app.
    drop(sim);

    // The drag, the way task 064's pin drives it: the divider's
    // position measured from the pane's bounds (its right edge plus
    // the spacing's half, at the panes' vertical middle), pressed
    // within the grid's leeway, moved wide, released. The widget reads
    // the cursor from the simulator's state, not the event, so each
    // event is pointed at the position it names first.
    let divider = {
        let mut sim = harness::view_simulator(&harness.app);
        let id = LeftMode::Chapters.id();
        let bounds = sim
            .find(
                move |candidate: iced_test::selector::Candidate<'_>| match candidate {
                    iced_test::selector::Candidate::Scrollable {
                        id: Some(candidate_id),
                        bounds,
                        ..
                    } if *candidate_id == id => Some(bounds),
                    _ => None,
                },
            )
            .expect("the Chapters scrollable");
        cosmic::iced::Point::new(bounds.x + bounds.width + 15.0, bounds.center().y)
    };
    let wide_at = cosmic::iced::Point::new(divider.x + DRAG_PAST, divider.y);
    let messages: Vec<Message> = {
        let mut sim = harness::view_simulator(&harness.app);
        sim.point_at(divider);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonPressed(cosmic::iced::mouse::Button::Left),
        )]);
        sim.point_at(wide_at);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::CursorMoved { position: wide_at },
        )]);
        sim.simulate([cosmic::iced::Event::Mouse(
            cosmic::iced::mouse::Event::ButtonReleased(cosmic::iced::mouse::Button::Left),
        )]);
        sim.into_messages().collect()
    };
    assert!(
        !messages.is_empty(),
        "the drag reports the split's new ratio"
    );
    for message in messages {
        let _task = app::update(&mut harness.app, message);
    }
    assert!(
        harness.app.left_width() > before_width,
        "the drag widened the left pane: {before_width} -> {}",
        harness.app.left_width()
    );

    // The wide pane: the same row now fits, and its hover leaves the
    // frame at the baseline.
    let mut sim = harness::view_simulator(&harness.app);
    let (wide, wide_bounds) = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some((visible_bounds.unwrap_or(bounds), bounds)),
                _ => None,
            },
        )
        .expect("the chapter row");
    let wide_base_png = dump_png(&mut sim, &theme, &prefix, "wide-base");
    let center = wide.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let wide_png = dump_png(&mut sim, &theme, &prefix, "wide");

    let base = image::open(&base_png).expect("the baseline dump").to_rgb8();
    let narrow_frame = image::open(&narrow_png)
        .expect("the narrow hover dump")
        .to_rgb8();
    let wide_base = image::open(&wide_base_png)
        .expect("the wide baseline dump")
        .to_rgb8();
    let wide_frame = image::open(&wide_png)
        .expect("the wide hover dump")
        .to_rgb8();

    let (changed, boxed) = fill_pixels_in_diff_region(&base, &narrow_frame, fill);
    assert!(
        changed && boxed >= 100,
        "at the default pane the truncated row keeps its box: changed {changed}, {boxed} px"
    );
    let (changed, _) = fill_pixels_in_diff_region(&wide_base, &wide_frame, fill);
    assert!(
        !changed,
        "the label fits the wide pane, so its hover leaves the frame at the baseline"
    );
    // The row's text lays out at its full width, not clipped at the
    // pane's edge: the 110-character label spans ~742px at the
    // calibrated 6.744px/char advance, while the ellipsized narrow row
    // is clipped at the pane's text width (~100px, task 191's probe) —
    // 500px sits between, so this fails if the label still truncates.
    assert!(
        wide_bounds.size().width > 500.0,
        "the label lays out at its full width in the wide pane: {}",
        wide_bounds.size().width
    );

    harness::remove_temp_files_prefixed(&prefix);
}

/// Task 193: the chapter tooltip wraps at a capped width — the owner's
/// ask (2026-12-13) — instead of stretching the full label on one line
/// across the window. The rendered frame stays the observable (task
/// 085: the tooltip overlay exposes no operation): the baseline→hover
/// diff region's bounding box is the tooltip's painted box. The
/// fixture's 110-character label spans ~742px on one line (task 192's
/// calibration); a box wrapped at the cap is the cap plus the
/// tooltip's padding wide and several lines tall. The full label still
/// rides in it — the tooltip's content is the same `text(node.label())`
/// task 189 pins, only width-constrained — and the fill floor (task
/// 190's helper) holds for the wrapped box.
#[test]
fn the_chapter_tooltip_wraps_at_a_capped_width() {
    const HEAD: &str = "A chapter title lo";
    // The view's wrap cap (task 193), mirrored here because the view
    // keeps it private: the label wraps at this width, and the box adds
    // the tooltip's padding on each side.
    const TOOLTIP_WRAP_CAP: f32 = 360.0;
    // The tooltip's padding — the theme's `space_xxs`, the value the
    // cosmic helper attaches (not iced's own 5px default).
    let padding = cosmic::theme::spacing().space_xxs as f32;

    let harness = harness::Harness::boot("long-toc.epub");
    let mut sim = harness::view_simulator(&harness.app);
    let row = sim
        .find(
            |candidate: iced_test::selector::Candidate<'_>| match candidate {
                iced_test::selector::Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } if content.starts_with(HEAD) => Some(visible_bounds.unwrap_or(bounds)),
                _ => None,
            },
        )
        .expect("the truncated chapter row");

    let theme = cosmic::Theme::dark();
    // The tooltip's fill — the theme's own style for the class the
    // cosmic helper attaches.
    let fill = match theme.style(&cosmic::theme::Container::Tooltip).background {
        Some(cosmic::iced::Background::Color(color)) => (
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
        ),
        background => panic!("the tooltip class carries a solid fill: {background:?}"),
    };

    let prefix = format!("provoli-tooltip-wrap-{}", std::process::id());
    // Stale dumps under a reused pid would be compared against instead
    // of rewritten, so the prefix is cleared first.
    harness::remove_temp_files_prefixed(&prefix);
    let base_png = dump_png(&mut sim, &theme, &prefix, "base");
    let center = row.center();
    sim.point_at(center);
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::CursorMoved { position: center },
    )]);
    let hover_png = dump_png(&mut sim, &theme, &prefix, "hover");

    let base = image::open(&base_png).expect("the baseline dump").to_rgb8();
    let hovered = image::open(&hover_png).expect("the hovered dump").to_rgb8();
    assert_eq!(base.dimensions(), hovered.dimensions());
    // The dump's pixels per logical pixel: the sim's window is 1024
    // logical px wide, the dump carries the renderer's scale.
    let scale = base.width() as f32 / 1024.0;

    let (width, height) =
        diff_region_size(&base, &hovered).expect("hovering the truncated row opens its tooltip");

    // Capped: the box is the cap plus the padding, well under the
    // single-line width the unwrapped label stretched to.
    let capped = (TOOLTIP_WRAP_CAP + 2.0 * padding) * scale;
    assert!(
        width as f32 <= capped + 4.0 * scale,
        "the tooltip box stays within the wrap cap: {width}px vs {capped}px"
    );

    // Wrapped: taller than a single line's box (the row is one line
    // tall; the box adds the padding) — the label stacks lines at the
    // cap instead of stretching.
    let single_line = (row.height + 2.0 * padding) * scale;
    assert!(
        height as f32 > single_line,
        "the label wraps to more than one line: {height}px vs a single-line box's {single_line}px"
    );

    // The fill floor still holds for the wrapped box (task 190).
    let (changed, boxed) = fill_pixels_in_diff_region(&base, &hovered, fill);
    assert!(changed, "hovering paints the tooltip");
    assert!(
        boxed >= 100,
        "the wrapped label sits on a box of the theme's tooltip fill: {boxed} px"
    );

    harness::remove_temp_files_prefixed(&prefix);
}

/// The bounding box (inclusive) of the pixels two same-size frames
/// differ on, or `None` when the frames are identical — the changed
/// region's extent, which the tooltip pins read the box from.
fn diff_region(before: &image::RgbImage, after: &image::RgbImage) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (index, (a, b)) in before.pixels().zip(after.pixels()).enumerate() {
        if a != b {
            let (x, y) = (index as u32 % before.width(), index as u32 / before.width());
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x1 < x0 || y1 < y0 {
        None
    } else {
        Some((x0, y0, x1, y1))
    }
}

/// The bounding box's `(width, height)` in pixels, or `None` when the
/// frames are identical (task 193's wrap pin measures the tooltip
/// box's extent with it).
fn diff_region_size(before: &image::RgbImage, after: &image::RgbImage) -> Option<(u32, u32)> {
    diff_region(before, after).map(|(x0, y0, x1, y1)| (x1 - x0 + 1, y1 - y0 + 1))
}

/// Diffs two same-size frames and returns `(changed, boxed)`: whether
/// the second frame differs from the first at all, and how many pixels
/// inside the changed region's bounding box match `fill` (±2) in the
/// second frame — the tooltip box's fill when a box opened, zero when
/// the changed region holds no fill (a fitting row's hover paints
/// nothing, and a boxless label's glyphs match no fill).
fn fill_pixels_in_diff_region(
    before: &image::RgbImage,
    after: &image::RgbImage,
    fill: (u8, u8, u8),
) -> (bool, usize) {
    let Some((x0, y0, x1, y1)) = diff_region(before, after) else {
        return (false, 0);
    };
    let boxed = after
        .pixels()
        .enumerate()
        .filter(|&(index, pixel)| {
            let (x, y) = (index as u32 % after.width(), index as u32 / after.width());
            let channels = pixel.channels();
            x0 <= x
                && x <= x1
                && y0 <= y
                && y <= y1
                && channels[0].abs_diff(fill.0) <= 2
                && channels[1].abs_diff(fill.1) <= 2
                && channels[2].abs_diff(fill.2) <= 2
        })
        .count();
    (true, boxed)
}

/// Dumps the simulator's current frame as a PNG under `prefix-{stem}`
/// and returns the written path: `matches_image` appends the renderer's
/// name before the extension, and the snapshot exposes no pixels of its
/// own, so the file is found by prefix.
fn dump_png(
    sim: &mut iced_test::simulator::Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    theme: &cosmic::Theme,
    prefix: &str,
    stem: &str,
) -> std::path::PathBuf {
    let requested = std::env::temp_dir().join(format!("{prefix}-{stem}.png"));
    sim.snapshot(theme)
        .expect("snapshot")
        .matches_image(&requested)
        .expect("frame dump");
    let written = format!("{prefix}-{stem}-");
    std::fs::read_dir(std::env::temp_dir())
        .expect("the temp dir")
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(&written))
        })
        .expect("the written dump")
}

/// The x of a mode tab's zone (its button's center), found by its id.
fn tab_x(
    sim: &mut iced_test::simulator::Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    mode: LeftMode,
) -> f32 {
    sim.find(tab_button_id(mode))
        .expect("the tab")
        .visible_bounds()
        .expect("the tab is visible")
        .center()
        .x
}

/// Task 179, 195: the tab row follows the open file — a PDF's left pane
/// keeps its three document tabs (the PDF view is untouched), and a
/// book's shows Chapters and Bookmarks only, Pages and Outline hidden
/// (the book serves neither), with Chapters leading the row.
#[test]
fn the_tab_row_follows_the_open_file() {
    // A PDF: the three document tabs, and no Chapters tab. The guard is
    // scoped: one test boots one harness at a time (the home lock is
    // not reentrant).
    {
        let mut harness = harness::Harness::boot("sample.pdf");
        harness::feed_task(&mut harness.app, harness.boot_task);
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("▦").is_ok(), "the pages tab");
        assert!(sim.find("★").is_ok(), "the bookmarks tab");
        assert!(sim.find("☰").is_ok(), "the outline tab");
        assert!(sim.find("▤").is_err(), "a PDF's pane has no Chapters tab");
    }

    // The book: Chapters and Bookmarks only, Chapters first.
    let mut harness = harness::Harness::boot("book.epub");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let mut sim = harness::view_simulator(&harness.app);
    assert!(
        sim.find("▤").is_ok(),
        "a book's pane carries the Chapters tab"
    );
    assert!(sim.find("★").is_ok(), "and the Bookmarks tab");
    assert!(sim.find("▦").is_err(), "Pages is hidden for a book");
    assert!(sim.find("☰").is_err(), "Outline is hidden for a book");
    let chapters_x = tab_x(&mut sim, LeftMode::Chapters);
    let bookmarks_x = tab_x(&mut sim, LeftMode::Bookmarks);
    assert!(
        chapters_x < bookmarks_x,
        "Chapters leads the row: {chapters_x} against {bookmarks_x}"
    );
    assert_eq!(harness.app.left_mode(), LeftMode::Chapters);
}
