//! Shared harness for the UI integration tests: boot the real app
//! headlessly with a fixture PDF, isolated from the user's recents
//! store (which starts empty for every test), and drive its view
//! through iced's test simulator.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use cosmic::iced::futures::StreamExt;
use iced_test::{
    Simulator, runtime,
    selector::{Candidate, Selector, Target, Text},
    simulator,
};

use provoli::app::{self, Message};
use provoli::ui::{App, LeftMode, Pane, jump_field_id};

/// The fixtures directory, resolved at compile time. Integration tests
/// are not compiled under `cfg(test)`, so the core's test-only helper
/// is out of reach.
pub fn fixtures_dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}

/// The temp HOME every test's boot records its recents into. One per
/// process: `HOME` is process-wide and the tests run on parallel
/// threads, so each test also holds `HOME_LOCK` for its whole run.
static TEMP_HOME: OnceLock<PathBuf> = OnceLock::new();
static HOME_LOCK: Mutex<()> = Mutex::new(());

fn temp_home() -> &'static Path {
    TEMP_HOME.get_or_init(|| {
        std::env::temp_dir().join(format!("provoli-ui-test-home-{}", std::process::id()))
    })
}

/// The recents store the app writes: the production default file, which
/// `HomeGuard` points at the temp HOME. Only call it with a live guard —
/// the test binary links the production lib (not compiled under
/// `cfg(test)`), so the app's store is this file under `$HOME`.
pub fn recents_file() -> PathBuf {
    provoli::core::recents::default_file()
}

/// The user-bookmarks store the app writes (task 070): the production
/// default file, which `HomeGuard` points at the temp HOME. Only call
/// it with a live guard — as with `recents_file`, the app's store is
/// this file under `$HOME`.
pub fn bookmarks_file() -> PathBuf {
    provoli::core::user_bookmarks::default_file()
}

/// Points `HOME` at the temp dir for the guard's life, so a test's boot
/// and opens never touch the user's real recents store. Dropping it
/// restores the previous value.
pub struct HomeGuard {
    _lock: MutexGuard<'static, ()>,
    previous_home: Option<OsString>,
}

impl HomeGuard {
    pub fn new() -> Self {
        // Recover from poison: a sibling test panicking while holding
        // the lock must not take this test down with it.
        let lock = HOME_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous_home = std::env::var_os("HOME");
        std::fs::create_dir_all(temp_home().join(".config/provoli")).expect("temp HOME config dir");
        // `set_var` is unsafe in edition 2024: we hold `HOME_LOCK`, so
        // no other test thread reads or writes the environment in the
        // meantime.
        unsafe {
            std::env::set_var("HOME", temp_home());
        }
        Self {
            _lock: lock,
            previous_home,
        }
    }
}

impl Drop for HomeGuard {
    fn drop(&mut self) {
        if let Some(home) = self.previous_home.take() {
            unsafe { std::env::set_var("HOME", home) }
        } else {
            unsafe { std::env::remove_var("HOME") }
        }
    }
}

/// The app booted headlessly with a fixture, as if it were the
/// command-line argument, still holding its boot task and the recents
/// guard.
pub struct Harness {
    pub app: App,
    /// The boot task: the renders the boot request names (the document's
    /// top in both panes, task 056), one message each, in completion
    /// order.
    pub boot_task: cosmic::iced::Task<Message>,
    _home: HomeGuard,
}

impl Harness {
    /// Boot the app with `fixture` (from `tests/fixtures`), under the
    /// temp HOME.
    pub fn boot(fixture: &str) -> Self {
        let home = HomeGuard::new();
        // Every test boots with an empty recents list and no user
        // bookmarks. The guard's lock serializes the tests, so nothing
        // records between this clear and the boot's own record.
        let _ = std::fs::remove_file(recents_file());
        let _ = std::fs::remove_file(bookmarks_file());
        let (app, boot_task) = app::boot_with(&fixtures_dir().join(fixture));
        Self {
            app,
            boot_task,
            _home: home,
        }
    }
}

/// A headless simulator over the app's current view, at the default
/// 1024x768.
pub fn view_simulator(app: &App) -> Simulator<'_, Message, cosmic::Theme, cosmic::Renderer> {
    simulator(app::view(app))
}

/// A headless simulator over the app's frame — the runtime's header
/// (the left-pane toggle and the File menu at the start, the search's
/// controls and the jump-to-page field at the end) over the content —
/// at the default 1024x768, built the way the runtime builds it
/// (`vendor/libcosmic/src/app/mod.rs`, `view`): `header_bar()` with the
/// `Application`'s `header_start`/`header_end` elements, the content
/// below in a 2-item column (task 118). The header's inputs and buttons
/// are plain iced widgets, so the simulator finds and presses them.
/// The window controls (close/maximize/minimize, drag) are omitted —
/// they act on the OS, not the app state. The header's tests use this;
/// the content-only tests use `view_simulator` (which leaves the
/// content's geometry — and their assertions — untouched).
pub fn frame_simulator(app: &App) -> Simulator<'_, Message, cosmic::Theme, cosmic::Renderer> {
    // The title is the owned `String` (not a borrow): the header takes
    // a `Cow`, and the simulator outlives the `window_title()`
    // temporary.
    let mut header = cosmic::widget::header_bar().title(app.window_title());
    for element in app::header_start(&cosmic::Core::default(), app) {
        header = header.start(element);
    }
    for element in app::header_end(app) {
        header = header.end(element);
    }
    let frame = cosmic::widget::column::with_capacity(2)
        .push(header)
        .push(app::view(app))
        .width(cosmic::iced::Length::Fill)
        .height(cosmic::iced::Length::Fill);
    simulator(frame)
}

/// A selector for the first text candidate with exactly `content`
/// (task 118): the string selector is no use while the search field is
/// open — `Selector for &str` probes every `TextInput` candidate via
/// `state.text()`, which the vendored cosmic text input leaves as
/// `todo!()`, so any string find panics with the field in the tree.
/// This match reads no state, and its output is `Bounded`, so it works
/// for `find` and `click` alike.
pub fn text_match<'a>(content: &'a str) -> impl Selector<Output = Text> + 'a {
    move |candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content: text,
            id,
            bounds,
            visible_bounds,
        } if text == content => Some(Text::Raw {
            id: id.cloned(),
            bounds,
            visible_bounds,
        }),
        _ => None,
    }
}

/// The geometry of the scrollable the `pane` id names, in `sim`: its
/// bounds, its content bounds (the full page column, scrolled or not),
/// and the current scroll translation. The iced fork's scrollable
/// reports a `PreOperation` candidate for its id before the
/// scrollable's own candidate, so the plain id selector stops there —
/// select the scrollable's candidate directly instead.
pub fn pane_scrollable(
    sim: &mut Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    pane: Pane,
) -> (
    cosmic::iced::Rectangle,
    cosmic::iced::Rectangle,
    cosmic::iced::Vector,
) {
    let id = pane.id();
    sim.find(move |candidate: Candidate<'_>| match candidate {
        Candidate::Scrollable {
            id: Some(candidate_id),
            bounds,
            content_bounds,
            translation,
            ..
        } if *candidate_id == id => Some((bounds, content_bounds, translation)),
        _ => None,
    })
    .expect("the pane's scrollable")
}

/// The content geometry of `pane`'s scrollable in `sim`: the content's
/// bounds (the full page column, scrolled or not) and the current scroll
/// translation.
pub fn pane_content(
    sim: &mut Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    pane: Pane,
) -> (cosmic::iced::Rectangle, cosmic::iced::Vector) {
    let (_, content_bounds, translation) = pane_scrollable(sim, pane);
    (content_bounds, translation)
}

/// Wheel `pixels` over `pane`'s center (positive scrolls down) and
/// return the messages the view produced. The scrollable only honors a
/// wheel with the cursor over it, so the cursor is pointed at the
/// pane's center first. Consumes the simulator: its scrollable state is
/// the simulation, and the messages are the point.
pub fn wheel(
    sim: Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    pane: Pane,
    pixels: f32,
) -> Vec<Message> {
    let mut sim = sim;
    let (bounds, _, _) = pane_scrollable(&mut sim, pane);
    sim.point_at(bounds.center());
    sim.simulate([cosmic::iced::Event::Mouse(
        cosmic::iced::mouse::Event::WheelScrolled {
            delta: cosmic::iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -pixels },
        },
    )]);
    sim.into_messages().collect()
}

/// Ctrl+wheel `zoom` over `pane`'s center (positive zooms in) and
/// return the messages the view produced. The Ctrl state is set in the
/// same simulation as the wheel, so the wrapper sees the held key: the
/// wheel is consumed as a zoom (task 059), never a scroll. Consumes the
/// simulator, as `wheel` does.
pub fn ctrl_wheel(
    sim: Simulator<'_, Message, cosmic::Theme, cosmic::Renderer>,
    pane: Pane,
    zoom: f32,
) -> Vec<Message> {
    let mut sim = sim;
    let (bounds, _, _) = pane_scrollable(&mut sim, pane);
    sim.point_at(bounds.center());
    sim.simulate([
        cosmic::iced::Event::Keyboard(cosmic::iced::keyboard::Event::ModifiersChanged(
            cosmic::iced::keyboard::Modifiers::CTRL,
        )),
        cosmic::iced::Event::Mouse(cosmic::iced::mouse::Event::WheelScrolled {
            delta: cosmic::iced::mouse::ScrollDelta::Pixels { x: 0.0, y: zoom },
        }),
    ]);
    sim.into_messages().collect()
}

/// A key-press event with `modifiers` held (task 130) — the press half
/// of a tap: the key plumbing reports only presses (the release and the
/// modifier changes carry no message), so the tests simulate the press
/// alone. `text` is the press's typed character: a character key
/// without it types nothing, as a physical key without a layout would.
pub fn key_press_event(
    key: impl Into<cosmic::iced::keyboard::Key>,
    modifiers: cosmic::iced::keyboard::Modifiers,
    text: Option<cosmic::iced::core::SmolStr>,
) -> cosmic::iced::Event {
    let key = key.into();
    cosmic::iced::Event::Keyboard(cosmic::iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: cosmic::iced::keyboard::key::Physical::Unidentified(
            cosmic::iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: cosmic::iced::keyboard::Location::Standard,
        modifiers,
        text,
        repeat: false,
    })
}

/// Feed the app's key subscription (task 130) the interaction a key
/// press produced — the event with the status the view decided (a
/// focused field captures its own keys) — and collect the messages it
/// reports. The runtime feeds the subscription exactly this
/// interaction: `vendor/libcosmic/iced/winit/src/lib.rs` zips each
/// window event with its status and broadcasts it.
pub fn key_subscription_messages(
    event: &cosmic::iced::Event,
    status: cosmic::iced::event::Status,
) -> Vec<Message> {
    use cosmic::iced::runtime::futures::subscription;

    let mut recipes = subscription::into_recipes(app::key_events());
    assert_eq!(recipes.len(), 1, "the key subscription is a single recipe");
    let stream = recipes.pop().expect("the single recipe").stream(Box::pin(
        cosmic::iced::futures::stream::iter([subscription::Event::Interaction {
            window: cosmic::iced::window::Id::unique(),
            event: event.clone(),
            status,
        }]),
    ));
    cosmic::iced::futures::executor::block_on(cosmic::iced::futures::StreamExt::collect(stream))
}

/// Wheel `pixels` over `pane`'s center and return the report's
/// `(offset, viewport_height)`: the wheel event reaches the real view,
/// which reports its new offset as a single `Scrolled` naming `pane`.
pub fn wheel_scrolled(app: &App, pane: Pane, pixels: f32) -> (f32, f32) {
    let messages = wheel(view_simulator(app), pane, pixels);
    let [
        Message::Scrolled {
            pane: reported,
            offset,
            viewport_height,
        },
    ] = messages.as_slice()
    else {
        panic!(
            "the wheel produced exactly one scroll report, got {} message(s)",
            messages.len()
        )
    };
    assert_eq!(*reported, pane, "the report names the wheeled pane");
    (*offset, *viewport_height)
}

/// Drain a task's messages and feed each to the real `update`, in
/// order, as iced's event loop would; return them (one per rendered
/// page or thumbnail, in completion order). Consumes the task.
pub fn feed_task(app: &mut App, task: cosmic::iced::Task<Message>) -> Vec<Message> {
    let rendered = task_messages(task);
    for message in &rendered {
        // `update` takes the message by value; the clone lets the vector
        // be returned as well.
        let _task = app::update(app, message.clone());
    }
    rendered
}

/// Remove every file in the temp dir whose name starts with `prefix` —
/// the `<prefix>-<renderer>.sha256` hash file a `Snapshot::matches_hash`
/// call leaves behind (its real path is derived from the base name;
/// task 085, shared with task 189's tooltip frame diff).
pub fn remove_temp_files_prefixed(prefix: &str) {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The messages a task produces, in order. Widget-operation actions
/// (the panes' scroll commands) carry no message: they act on the UI
/// directly.
pub fn task_messages(task: cosmic::iced::Task<Message>) -> Vec<Message> {
    let Some(stream) = runtime::task::into_stream(task) else {
        return Vec::new();
    };
    cosmic::iced::futures::executor::block_on(async {
        stream
            .filter_map(|action| async {
                match action {
                    runtime::Action::Output(message) => Some(message),
                    _ => None,
                }
            })
            .collect()
            .await
    })
}

/// The main-pane page indices in `messages`, as a set: the renders land
/// in completion order (task 056), never in document order.
pub fn page_indices(messages: &[Message]) -> BTreeSet<usize> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::PageRendered { index, .. } => Some(*index),
            _ => None,
        })
        .collect()
}

/// The left-pane thumbnail indices in `messages`, as a set.
pub fn thumbnail_indices(messages: &[Message]) -> BTreeSet<usize> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::ThumbnailRendered { index, .. } => Some(*index),
            _ => None,
        })
        .collect()
}

/// The jump-to-page input's content in the app's view (task 060;
/// task 111): whatever the editable input currently shows — the bare
/// current page while it mirrors the scroll state. The static
/// `" / total"` suffix beside it is a separate widget
/// (`jump_field_suffix`). The field lives in the header (task 102), so
/// the frame simulator (task 118) is what builds it.
pub fn jump_field_content(app: &App) -> String {
    let mut sim = frame_simulator(app);
    let field = sim.find(jump_field_id()).expect("the field is present");
    let Target::TextInput { content, .. } = field else {
        panic!("the field is not a text input: {field:?}")
    };
    content
}

/// Press `event` in the app's view and return what the key
/// subscription reports (tasks 131–133): the simulator decides the
/// view's status — no field is focused, so the press is left
/// unconsumed — and the real key subscription reports it, as the
/// runtime would.
pub fn key_press_message(app: &App, event: &cosmic::iced::Event) -> Message {
    // The simulator's borrow of the app must end before the caller
    // uses the app mutably, so the status is the block's only
    // survivor.
    let status = {
        let mut sim = frame_simulator(app);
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
    let reported = key_subscription_messages(event, status);
    let [message] = reported.as_slice() else {
        panic!(
            "the key subscription reports the press, got {} message(s)",
            reported.len()
        )
    };
    let Message::Key { key, modifiers } = message else {
        panic!("the press reports the key message, got {message:?}")
    };
    // The slice borrow leaves `key` as a reference; the clone owns it
    // for the message.
    Message::Key {
        key: key.clone(),
        modifiers: *modifiers,
    }
}

/// Press `event` in the app's view and route what the key subscription
/// reports through `update` (task 131). Returns the app's task for the
/// press.
pub fn key_press_task(app: &mut App, event: &cosmic::iced::Event) -> cosmic::iced::Task<Message> {
    app::update(app, key_press_message(app, event))
}

/// Press the Bookmarks mode's add button and run the real `update`
/// (task 070).
pub fn press_add_bookmark(app: &mut App) {
    let mut sim = view_simulator(app);
    sim.click("+ Add current page").expect("the add button");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::BookmarkAdded] = messages.as_slice() else {
        panic!(
            "the press emits exactly the add message, got {} message(s)",
            messages.len()
        );
    };
    let _task = app::update(app, Message::BookmarkAdded);
}

/// Press the Bookmarks mode's tab and run the real `update` (task
/// 070).
pub fn press_bookmarks_tab(app: &mut App) {
    let mut sim = view_simulator(app);
    sim.click("★").expect("the bookmarks tab");
    let messages = sim.into_messages().collect::<Vec<_>>();
    let [Message::LeftModeChanged { mode }] = messages.as_slice() else {
        panic!(
            "the press emits exactly the mode message, got {} message(s)",
            messages.len()
        );
    };
    assert_eq!(*mode, LeftMode::Bookmarks, "the star tab names its mode");
    let _task = app::update(
        app,
        Message::LeftModeChanged {
            mode: LeftMode::Bookmarks,
        },
    );
}

/// A clipboard mock for the copy tests (task 169): records the text
/// written to it, in order. The app's runtime injects the platform's
/// clipboard and `iced_test`'s `Simulator` a null one, so the copy
/// tests drive the view through `UserInterface::update` directly with
/// this mock instead (`simulate_with_clipboard`).
#[derive(Default)]
pub struct MockClipboard {
    /// The text written so far, in order.
    pub written: Vec<String>,
}

impl cosmic::iced::advanced::Clipboard for MockClipboard {
    fn read(&self, _kind: cosmic::iced::advanced::clipboard::Kind) -> Option<String> {
        None
    }

    fn write(&mut self, _kind: cosmic::iced::advanced::clipboard::Kind, contents: String) {
        self.written.push(contents);
    }
}

/// Drives `events` through the app's view with `clipboard` injected,
/// returning the per-event statuses and the messages the view produced
/// (task 169; the messages since task 172, whose Copy pick reports the
/// menu's close). `iced_test`'s `Simulator` hardcodes a null clipboard,
/// so the copy tests drive the same view through
/// `UserInterface::update` directly — built the way `Simulator::with_size`
/// builds it (the same settings, the 1024x768 size, the headless
/// renderer), so the layout matches `view_simulator`'s.
pub fn simulate_with_clipboard(
    element: cosmic::Element<'_, Message>,
    clipboard: &mut MockClipboard,
    events: &[cosmic::iced::Event],
    cursor: cosmic::iced::mouse::Cursor,
) -> (Vec<cosmic::iced::event::Status>, Vec<Message>) {
    use cosmic::iced::core::renderer::Headless;

    let settings = cosmic::iced::Settings::default();
    let font = cosmic::iced::Font::with_name("Fira Sans");
    let backend = std::env::var("ICED_TEST_BACKEND").ok();
    let mut renderer = cosmic::iced::futures::executor::block_on(cosmic::Renderer::new(
        font,
        settings.default_text_size,
        backend.as_deref(),
    ))
    .expect("Create new headless renderer");
    let mut ui = cosmic::iced::runtime::UserInterface::build(
        element,
        cosmic::iced::Size::new(1024.0, 768.0),
        cosmic::iced::runtime::user_interface::Cache::default(),
        &mut renderer,
    );
    let mut messages = Vec::new();
    let (_state, statuses) = ui.update(events, cursor, &mut renderer, clipboard, &mut messages);
    (statuses, messages)
}
