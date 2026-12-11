//! Key-plumbing tests: the focused field's suppression, the
//! page-navigation hotkeys, Ctrl+O, the action hotkeys with a focused
//! field, and the chat editor's Enter and Shift+Enter (task 175).

use crate::harness;
use crate::harness::{jump_field_content, key_press_message, key_press_task};
use cosmic::widget::text_editor::{Action, Edit};
use iced_test::runtime;
use iced_test::selector::{Candidate, Selector, Text};
use provoli::app::{self, Message};
use provoli::ui::jump_field_id;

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
        let Message::Key { key, modifiers } = message else {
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
        let Message::JumpField { text } = message else {
            panic!("the field keeps its key, got {message:?}")
        };
        // The field mirrored the current page ("1") before the press;
        // the typed character lands where the click put the cursor.
        assert_eq!(text, "15");
    }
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
    let Message::Key { key, modifiers } = message else {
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
    let Message::Key { key, modifiers } = key_report(&ctrl_o, ctrl_o_status) else {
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

/// The chat panel's input field: the editor's focusable candidate
/// (task 175) — the field is a multiline `TextEditor` now, so it
/// reports `Candidate::Focusable` rather than a `TextInput` candidate.
/// It carries no id (the vendored wrapper's named-state bug, task
/// 175's Notes), so the selector tells it apart by size: the editor
/// is the fixed five-line field (~108 px tall), while the only other
/// focusables are the header's jump field (~32–48 px) and the panel's
/// checkbox (~24 px) — a `> 80` height picks the editor alone. Task
/// 173's silence test. The candidate's state is never probed: the
/// vendored field leaves `text()` a `todo!()` (the harness's
/// `text_match` docs).
fn chat_input_target() -> impl Selector<Output = Text> {
    move |candidate: Candidate<'_>| match candidate {
        Candidate::Focusable {
            id,
            bounds,
            visible_bounds,
            ..
        } if bounds.size().height > 80.0 => Some(Text::Input {
            id: id.cloned(),
            bounds,
            visible_bounds,
        }),
        _ => None,
    }
}

/// The quote hotkey against the focused chat input (task 173): the
/// binding's silence rule — Ctrl+Shift+Q reaches the app even while
/// the chat panel's input field is focused. The backend delivers the
/// press as the control character `\u{11}` — xkbcommon's C0
/// transformation applies to Ctrl+Shift+letters too (verified against
/// the linked libxkbcommon 1.13.1: both Ctrl+Q and Ctrl+Shift+Q
/// deliver `\u{11}`) — and the focused field captures only non-control
/// text and the keys it handles, so the press passes through. The
/// reported press is the menu row's own message, and its arm lands the
/// quote in the draft.
#[test]
fn ui_quote_hotkey_fires_with_a_focused_chat_input() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);

    // The selection to quote — the fixture's first glyph, the same
    // point tests/ui/selection.rs pins, at the default zoom 2.0.
    harness
        .app
        .selection_press(Some(0), cosmic::iced::Point::new(145.0, 132.0));

    // The chat panel open: its input field is in the tree.
    let _task = app::update(&mut harness.app, Message::ChatPanelToggled);
    assert!(harness.app.chat_panel().open());

    // Focus the field, then prove the focus: the plain letter is the
    // field's own input (Captured, as the jump field's test pins),
    // while the Ctrl+Shift+Q press — delivered as the control
    // character `\u{11}` — is ignored by the focused field.
    let plain_x = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("x")),
        cosmic::iced::keyboard::Modifiers::empty(),
        Some(cosmic::iced::core::SmolStr::new_inline("x")),
    );
    let quote_event = harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(cosmic::iced::core::SmolStr::new_inline("q")),
        cosmic::iced::keyboard::Modifiers::CTRL | cosmic::iced::keyboard::Modifiers::SHIFT,
        Some(cosmic::iced::core::SmolStr::new_inline("\u{11}")),
    );
    let (plain_status, quote_status) = {
        let mut sim = harness::frame_simulator(&harness.app);
        // Focus the field by clicking its centre. The click goes
        // through the raw events, not `Simulator::click`: the
        // candidate's visible bounds are clipped away — the vendored
        // traversal leaks the panes' scrollable viewports to the
        // Stack's later children (the scrollable candidate feeds after
        // its siblings, `vendor/libcosmic/iced/widget/src/scrollable.rs`'s
        // operate) — while mouse routing needs only the cursor
        // position over the widget's bounds.
        let target = sim.find(chat_input_target()).expect("the chat input");
        sim.point_at(target.bounds().center());
        let _statuses = sim.simulate(iced_test::simulator::click());
        let mut pressed = |event: &cosmic::iced::Event| {
            sim.simulate([event.clone()])
                .first()
                .copied()
                .expect("the simulated press has a status")
        };
        (pressed(&plain_x), pressed(&quote_event))
    };
    assert_eq!(
        plain_status,
        cosmic::iced::event::Status::Captured,
        "the focused field types its own plain letter — the click focused it"
    );
    assert_eq!(
        quote_status,
        cosmic::iced::event::Status::Ignored,
        "the focused chat input does not capture the hotkey — \\u{{11}} is a control character"
    );

    // The reported press reaches the app as the menu row's own
    // message, and the arm's work is the quote in the draft.
    let task = app::update(&mut harness.app, key_report(&quote_event, quote_status));
    let messages = harness::task_messages(task);
    let [Message::QuoteSelection] = messages.as_slice() else {
        panic!("the press dispatches the quote action, got {messages:?}");
    };
    for message in messages {
        let _task = app::update(&mut harness.app, message);
    }
    assert_eq!(
        harness.app.chat_panel().input(),
        "> P",
        "the hotkey quoted the selection into the draft"
    );
}

/// A plain letter press — the shape the editor types with (task 175):
/// a character key carrying its own character as text, no modifiers.
fn letter_press(c: char) -> cosmic::iced::Event {
    let typed = cosmic::iced::core::SmolStr::new_inline(&c.to_string());
    harness::key_press_event(
        cosmic::iced::keyboard::Key::Character(typed.clone()),
        cosmic::iced::keyboard::Modifiers::empty(),
        Some(typed),
    )
}

/// An Enter press — `modifiers` as given; Enter types no text.
fn enter_press(modifiers: cosmic::iced::keyboard::Modifiers) -> cosmic::iced::Event {
    harness::key_press_event(
        cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::Enter),
        modifiers,
        None,
    )
}

/// The editor's Enter, end to end (task 175): with the field focused,
/// a bare Enter is the send — the editor's key binding carries the
/// send message, and driving the reported messages lands the typed
/// turn in the history and clears the draft. The letters type through
/// the field's own edits first: each press is captured and reported as
/// a `ChatEdit` action the app applies to the content it owns.
#[test]
fn ui_bare_enter_sends_the_typed_draft() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let _task = app::update(&mut harness.app, Message::ChatPanelToggled);

    let mut sim = harness::frame_simulator(&harness.app);
    // Focus the field by clicking its centre — the same raw-event
    // click the quote test above uses.
    let target = sim.find(chat_input_target()).expect("the chat editor");
    sim.point_at(target.bounds().center());
    let _statuses = sim.simulate(iced_test::simulator::click());

    // Type "hi", then the bare Enter.
    let _statuses = sim.simulate([letter_press('h'), letter_press('i')]);
    let _statuses = sim.simulate([enter_press(cosmic::iced::keyboard::Modifiers::empty())]);
    let messages = sim.into_messages().collect::<Vec<_>>();

    // Drive every reported message through the real update — the
    // send's task stays undriven, as the runtime would hold it.
    for message in &messages {
        let _task = app::update(&mut harness.app, message.clone());
    }
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, Message::ChatSend)),
        "the bare Enter reports the send, got {messages:?}"
    );
    assert_eq!(
        harness.app.chat_panel().history().len(),
        1,
        "the typed turn lands in the history"
    );
    assert_eq!(
        harness.app.chat_panel().input(),
        "",
        "the send clears the draft"
    );
}

/// The editor's Shift+Enter, end to end (task 175): the newline — the
/// press delegates to the default binding, which breaks the line, and
/// the app applies the edit: the draft gains the newline and no send
/// fires.
#[test]
fn ui_shift_enter_inserts_a_newline() {
    let mut harness = harness::Harness::boot("sample.pdf");
    harness::feed_task(&mut harness.app, harness.boot_task);
    let _task = app::update(&mut harness.app, Message::ChatPanelToggled);

    let mut sim = harness::frame_simulator(&harness.app);
    let target = sim.find(chat_input_target()).expect("the chat editor");
    sim.point_at(target.bounds().center());
    let _statuses = sim.simulate(iced_test::simulator::click());

    let _statuses = sim.simulate([enter_press(cosmic::iced::keyboard::Modifiers::SHIFT)]);
    let messages = sim.into_messages().collect::<Vec<_>>();
    for message in &messages {
        let _task = app::update(&mut harness.app, message.clone());
    }
    assert!(
        !messages
            .iter()
            .any(|message| matches!(message, Message::ChatSend)),
        "Shift+Enter does not send, got {messages:?}"
    );
    assert!(
        messages.iter().any(|message| matches!(
            message,
            Message::ChatEdit { action }
                if matches!(action, Action::Edit(Edit::Enter))
        )),
        "Shift+Enter reports the newline edit, got {messages:?}"
    );
    assert_eq!(
        harness.app.chat_panel().input(),
        "\n",
        "the draft gains the newline"
    );
}
