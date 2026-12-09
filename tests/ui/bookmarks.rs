//! Bookmark and outline tests: add, remove, rename, navigate, the Esc cancel, the restore-on-reopen, and the Outline mode.

use crate::harness;
use crate::harness::{press_add_bookmark, press_bookmarks_tab};
use iced_test::{Simulator, runtime, selector::Target};
use provoli::app::{self, Message};
use provoli::ui::{App, LeftMode, bookmark_edit_field_id};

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
    let [Message::ThumbnailClicked { page }] = messages.as_slice() else {
        panic!(
            "the press emits the entry's page, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(*page, 1, "the entry points at page two");
    let navigate = app::update(&mut harness.app, Message::ThumbnailClicked { page: *page });
    assert!(
        runtime::task::into_stream(navigate).is_some(),
        "the main pane is commanded to the page"
    );
    assert_eq!(harness.app.current_page(), 1);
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
        let [Message::BookmarkRemoved { index: pressed }] = messages.as_slice() else {
            panic!(
                "the press emits exactly the removal message, got {} message(s)",
                messages.len()
            );
        };
        assert_eq!(*pressed, 0, "the only row is the storage's entry 0");
        index = *pressed;
    }
    let _task = app::update(&mut harness.app, Message::BookmarkRemoved { index });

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
        let [Message::BookmarkClicked { index }] = messages.as_slice() else {
            panic!(
                "the press emits exactly the row's index, got {} message(s)",
                messages.len()
            );
        };
        assert_eq!(*index, 0, "the row is the only bookmark");
    }
    let navigate = app::update(&mut harness.app, Message::BookmarkClicked { index: 0 });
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
        Message::BookmarkClicked { index },
        Message::BookmarkDoubleClicked { .. },
    ] = messages.as_slice()
    else {
        panic!(
            "the pair emits the click then the double-click, got {} message(s)",
            messages.len()
        );
    };
    let _task = app::update(app, Message::BookmarkClicked { index: *index });
    let _task = app::update(app, Message::BookmarkDoubleClicked { index: *index });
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
            Message::BookmarkEditInput { .. } | Message::BookmarkEditSubmitted => {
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
        let [Message::BookmarkEditCanceled] = messages.as_slice() else {
            panic!(
                "Esc reports exactly the cancel, got {} message(s)",
                messages.len()
            );
        };
    }
    let _task = app::update(&mut harness.app, Message::BookmarkEditCanceled);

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
            path: bad_outline.clone(),
        },
    );
    assert!(
        harness.app.user_bookmarks().is_empty(),
        "the new document starts empty"
    );

    // ...and reopening the first restores its list from the file.
    let _task = app::update(&mut harness.app, Message::FileChosen { path: with_info });
    assert_eq!(harness.app.user_bookmarks().len(), 1);
    assert_eq!(harness.app.user_bookmarks()[0].title, "Page 1");
    press_bookmarks_tab(&mut harness.app);
    {
        let mut sim = harness::view_simulator(&harness.app);
        assert!(sim.find("Page 1").is_ok(), "the restored row is listed");
    }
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
