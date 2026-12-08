//! The cosmic application (task 101): the message type, the `Application`
//! impl, the boot and update wiring, and the background render task.
//! `main.rs` runs it with `cosmic::app::run`; the UI integration tests
//! (`tests/ui/`) drive the same functions headlessly.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cosmic::ApplicationExt;
use cosmic::iced::futures::{StreamExt, stream};
use cosmic::iced::widget::image::Handle;
use cosmic::iced::widget::operation::{AbsoluteOffset, focus, scroll_to};
use cosmic::iced::{Point, Size, Subscription, Task, window};

use crate::core;
use crate::ui::{self, THUMBNAIL_SCALE};

/// A page, a thumbnail, the user's scroll, a clicked thumbnail, the
/// search field, the left pane's mode tab (task 069), the file menu
/// (task 065), the properties popup (task 066), or the file
/// picker's result. Task 136: every window-scoped message also
/// carries the [`window::Id`] of the window it came from — the
/// per-window view and subscription closures capture it — so
/// `update` routes it to that window's state; the two main-window-only
/// messages, `SaveDue` and `Surface`, carry no id.
#[derive(Clone, Debug)]
pub enum Message {
    PageRendered {
        window: window::Id,
        index: usize,
        image: Handle,
    },
    ThumbnailRendered {
        window: window::Id,
        index: usize,
        image: Handle,
    },
    /// `pane` reports its scroll offset `offset` (in pixels from the top
    /// of its content) and its viewport height — a user scroll, or the
    /// pane's own report when its content or bounds change (a mode
    /// switch, a document change, a window resize, a programmatic
    /// scroll's confirmation).
    Scrolled {
        window: window::Id,
        pane: ui::Pane,
        offset: f32,
        viewport_height: f32,
    },
    /// The user clicked the thumbnail of page `page`, or the outline or
    /// user-bookmark row that points to it: scroll the main pane to that
    /// page.
    ThumbnailClicked { window: window::Id, page: usize },
    /// The user pressed the search open or close button.
    SearchToggled { window: window::Id },
    /// The user typed `query` into the search field.
    QueryChanged { window: window::Id, query: String },
    /// The user pressed the search next or previous button.
    SearchStep {
        window: window::Id,
        step: ui::SearchStep,
    },
    /// The user toggled the search's "Aa" match-case flag (task 071) to
    /// `case_sensitive`: re-run the open query with it.
    SearchCaseToggled {
        window: window::Id,
        case_sensitive: bool,
    },
    /// The user pressed the left pane's mode tab for `mode` (task 069).
    LeftModeChanged {
        window: window::Id,
        mode: ui::LeftMode,
    },
    /// The user pressed the header's left-pane toggle (task 128): hide
    /// the pane, or show it again at its previous width.
    LeftPaneToggled { window: window::Id },
    /// The user pressed the Bookmarks mode's add button (task 070):
    /// record the current page as a bookmark with the default title and
    /// persist it.
    BookmarkAdded { window: window::Id },
    /// The user pressed the × on the `index`-th user bookmark row (task
    /// 070) — the storage file's order: remove it from state and persist
    /// it.
    BookmarkRemoved { window: window::Id, index: usize },
    /// The user pressed the `index`-th user bookmark row (task 070) —
    /// the storage file's order: navigates to the row's page.
    BookmarkClicked { window: window::Id, index: usize },
    /// The user double-pressed the `index`-th user bookmark row (task
    /// 094, the fork's native double-click, task 122): starts editing
    /// the row's title, focused.
    BookmarkDoubleClicked { window: window::Id, index: usize },
    /// The user typed `title` into the editing row's field (task 094):
    /// the app keeps the draft, the field renders it.
    BookmarkEditInput { window: window::Id, title: String },
    /// The user pressed Enter in the editing row's field (task 094):
    /// save the typed title — trimmed; a blank title is rejected, the
    /// row keeps its title — and persist it; the edit ends either way.
    BookmarkEditSubmitted { window: window::Id },
    /// The user pressed Esc while a row was being edited (task 094):
    /// cancel the edit — the title and the store are untouched.
    BookmarkEditCanceled { window: window::Id },
    /// The user zoomed the main pane — the View menu's zoom rows
    /// (task 134) or Ctrl+wheel over it.
    Zoom {
        window: window::Id,
        change: ui::Zoom,
    },
    /// The user typed `text` into the header's jump-to-page field
    /// (task 060; task 102 moved it into the header): the field shows it
    /// until it is submitted or a scroll report makes it mirror the
    /// scroll state again.
    JumpField { window: window::Id, text: String },
    /// The user submitted the header's jump-to-page field (task 060;
    /// task 102) with `text`: scroll both panes to the page it names.
    JumpSubmitted { window: window::Id, text: String },
    /// The user pressed the file menu's "Open file…" entry (task 065):
    /// pick a file.
    OpenFile { window: window::Id },
    /// The user pressed the file menu's "Document properties…" entry
    /// (task 066): open the properties popup.
    DocumentProperties { window: window::Id },
    /// The user pressed anywhere while the properties popup is open
    /// (task 066) — its backdrop catches the press: close it.
    PropertiesClosed { window: window::Id },
    /// The user chose a file to open — the picker returned `path`, or they
    /// pressed a recent-files entry: open it, replacing the loaded document.
    FileChosen { window: window::Id, path: PathBuf },
    /// The user pressed the header File menu's `index`-th recent entry
    /// (task 102): the menu's actions must be `Copy`, so the entry is
    /// referenced by its index in the recents list as displayed; the app
    /// resolves it against that list.
    RecentOpened { window: window::Id, index: usize },
    /// The user cancelled the file picker.
    FilePickerCancelled { window: window::Id },
    /// A window opened (task 136): the app registers the window's
    /// state if it has none yet — the registration point for every
    /// secondary window; the main window's own boot event finds its
    /// seeded state and does nothing. `position` is the opened
    /// position — `None` on Wayland; secondary windows' layouts are
    /// not persisted (task 136's known limitation), so it is dropped.
    WindowOpened {
        window: window::Id,
        position: Option<Point>,
    },
    /// A window closed (task 136): the app removes its state.
    WindowClosed { window: window::Id },
    /// A window's close was requested — the secondary window's own
    /// header's close button, or the compositor (task 136): the app
    /// closes it.
    WindowCloseRequested { window: window::Id },
    /// The window reports its size (task 063): update the stored window
    /// layout; the debounced save persists it.
    WindowResized { window: window::Id, size: Size },
    /// The window reports its position (task 063): update the stored window
    /// layout; the debounced save persists it.
    WindowMoved { window: window::Id, position: Point },
    /// The user dragged the pane divider (task 064): the grid reports the
    /// split's new ratio; the app moves the split to it and persists the
    /// resulting left-pane width.
    PaneResized {
        window: window::Id,
        event: cosmic::iced::widget::pane_grid::ResizeEvent,
    },
    /// The debounced-save tick fired (task 063): persist the layout state if
    /// it changed. Main-window-only (task 136) — the single state file is
    /// the main window's — so the tick carries no window id.
    SaveDue,
    /// A shortcut key press the view's widgets left unconsumed (task 130):
    /// the key with the modifiers held. While a header text field is
    /// focused, the field keeps its own keys (typing — including the
    /// hotkeys' letters as plain typed characters — Ctrl+A/C/V/X, Enter,
    /// Backspace/Delete, Home/End, arrows, Escape) and they never arrive
    /// here. The hotkeys themselves pass the focused field through
    /// (task 133): a Ctrl+letter arrives with its control character as
    /// its typed text, which the widget filters, and F9 delivers no text
    /// at all — evince's accelerator semantics. Auto-repeat arrives as
    /// repeated messages. The app-level hotkeys (task 131's page
    /// navigation, task 132's zoom, task 133's actions) match it.
    Key {
        window: window::Id,
        key: cosmic::iced::keyboard::Key,
        modifiers: cosmic::iced::keyboard::Modifiers,
    },
    /// The cosmic header's surface channel (task 102): the header's menu
    /// bar reports its responsive state through it; the message is
    /// re-emitted as `cosmic::Action::Surface` for the runtime to
    /// intercept (the pinned libcosmic's own examples handle it the same
    /// way). The runtime tracks the state by the menu bar's id, so the
    /// channel carries no window id either (task 136).
    Surface(cosmic::surface::Action<Message>),
}

/// The main window's id (task 136): the runtime opens it with the
/// reserved id at boot. The UI tests' state is one window's — this
/// window's — so their messages carry this id.
pub const MAIN_WINDOW: window::Id = window::Id::RESERVED;

impl Message {
    /// The window the message is for (task 136): every window-scoped
    /// message carries its id; the two main-window-only messages — the
    /// debounced save's tick and the menu bar's surface channel — do
    /// not, and route to the main window.
    fn window(&self) -> Option<window::Id> {
        match self {
            Message::PageRendered { window, .. }
            | Message::ThumbnailRendered { window, .. }
            | Message::Scrolled { window, .. }
            | Message::ThumbnailClicked { window, .. }
            | Message::SearchToggled { window }
            | Message::QueryChanged { window, .. }
            | Message::SearchStep { window, .. }
            | Message::SearchCaseToggled { window, .. }
            | Message::LeftModeChanged { window, .. }
            | Message::LeftPaneToggled { window }
            | Message::BookmarkAdded { window }
            | Message::BookmarkRemoved { window, .. }
            | Message::BookmarkClicked { window, .. }
            | Message::BookmarkDoubleClicked { window, .. }
            | Message::BookmarkEditInput { window, .. }
            | Message::BookmarkEditSubmitted { window }
            | Message::BookmarkEditCanceled { window }
            | Message::Zoom { window, .. }
            | Message::JumpField { window, .. }
            | Message::JumpSubmitted { window, .. }
            | Message::OpenFile { window }
            | Message::DocumentProperties { window }
            | Message::PropertiesClosed { window }
            | Message::FileChosen { window, .. }
            | Message::RecentOpened { window, .. }
            | Message::FilePickerCancelled { window }
            | Message::WindowOpened { window, .. }
            | Message::WindowClosed { window }
            | Message::WindowCloseRequested { window }
            | Message::WindowResized { window, .. }
            | Message::WindowMoved { window, .. }
            | Message::PaneResized { window, .. }
            | Message::Key { window, .. } => Some(*window),
            Message::SaveDue | Message::Surface(_) => None,
        }
    }
}

/// How often the debounced save runs (task 063): a resize or a zoom marks the
/// state dirty, and the next tick after that writes it — so a layout change
/// is persisted within about half a second, and a drag's many resize events
/// batch into one write.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// What the app is named in the desktop (task 101): the app id libcosmic
/// gives the window, in reverse-domain notation.
const APP_ID: &str = "dev.pablo.provoli";

/// The app's startup flags (task 101): the document named by a command-line
/// argument, if any. `main.rs` builds them; the UI integration tests boot
/// through `boot_with` instead.
#[derive(Clone, Debug, Default)]
pub struct Flags {
    pub path: Option<PathBuf>,
}

/// The header File menu's action (task 102): the cosmic menu's items route
/// every press through a `Copy` action, so the recents entries carry their
/// index in the recents list as displayed — the app resolves it against
/// that list in `update`. The action's message is the app's `Message`
/// itself, so the menu publishes it directly; only the header's responsive
/// state travels the `Surface` channel. Task 136: the action carries the
/// id of the window whose header publishes it, so the row's message
/// routes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeaderAction {
    /// The "Open file…" entry: pick a file.
    OpenFile { window: window::Id },
    /// The `index`-th recent entry: open it (its path, as displayed).
    Recent { window: window::Id, index: usize },
    /// The "Document properties…" entry: open the properties popup.
    DocumentProperties { window: window::Id },
    /// A zoom row (task 099 moved them into the menu; task 134's
    /// View menu).
    Zoom {
        window: window::Id,
        change: ui::Zoom,
    },
}

impl cosmic::widget::menu::Action for HeaderAction {
    type Message = Message;

    fn message(&self) -> Message {
        match self {
            HeaderAction::OpenFile { window } => Message::OpenFile { window: *window },
            HeaderAction::Recent { window, index } => Message::RecentOpened {
                window: *window,
                index: *index,
            },
            HeaderAction::DocumentProperties { window } => {
                Message::DocumentProperties { window: *window }
            }
            HeaderAction::Zoom { window, change } => Message::Zoom {
                window: *window,
                change: *change,
            },
        }
    }
}

/// The header's menu bar's id (task 102): stable across builds, so the
/// responsive menu bar's state (its collapse, tracked by the runtime
/// under this id) survives view rebuilds. The tests' frame compositor
/// (task 118) uses it to find the menu bar's container — the "File"
/// label itself is unreachable to the simulator (the cosmic menu
/// widget reports no candidates, task 104's finding).
pub fn menu_bar_id() -> cosmic::iced::id::Id {
    static ID: std::sync::OnceLock<cosmic::iced::id::Id> = std::sync::OnceLock::new();
    ID.get_or_init(|| cosmic::iced::id::Id::new("file-menu"))
        .clone()
}

/// The header menus' items (task 102; the View menu, task 134): the
/// File menu — "Open file…", the recent files (newest first) in a
/// "Recents" folder that opens on cursor hover, and — while a document
/// is open — "Document properties…" (task 066) — then the View menu,
/// the zoom rows moved out of the File menu (task 099). Task 101's
/// in-content rows, now typed on the header's [`HeaderAction`]; the
/// widget's own `Item`s give the rows the menu's geometry, icons, and
/// middle-ellipsis for free.
fn header_menu_items(
    app: &ui::App,
    window: window::Id,
) -> Vec<(
    String,
    Vec<cosmic::widget::menu::Item<HeaderAction, String>>,
)> {
    use cosmic::widget::menu::Item;

    let mut file = vec![Item::Button(
        ui::menu_bar::OPEN_FILE_TEXT.into(),
        None,
        HeaderAction::OpenFile { window },
    )];
    if !app.recents().is_empty() {
        file.push(Item::Divider);
        // The action carries the index, not the path: the app resolves
        // it against the recents list as displayed.
        file.push(Item::Folder(
            ui::menu_bar::RECENTS_TEXT.into(),
            app.recents()
                .iter()
                .enumerate()
                .map(|(index, path)| {
                    Item::Button(
                        ui::menu_bar::file_name(path),
                        None,
                        HeaderAction::Recent { window, index },
                    )
                })
                .collect(),
        ));
    }
    // Only with a document open: there is nothing to show otherwise.
    if app.document().is_some() {
        file.push(Item::Divider);
        file.push(Item::Button(
            ui::menu_bar::PROPERTIES_TEXT.into(),
            None,
            HeaderAction::DocumentProperties { window },
        ));
    }
    // The View menu (task 134): the zoom rows, moved out of the File
    // menu — always present.
    let view = vec![
        Item::Button(
            ui::menu_bar::ZOOM_IN_TEXT.into(),
            None,
            HeaderAction::Zoom {
                window,
                change: ui::Zoom::In,
            },
        ),
        Item::Button(
            ui::menu_bar::ZOOM_OUT_TEXT.into(),
            None,
            HeaderAction::Zoom {
                window,
                change: ui::Zoom::Out,
            },
        ),
        Item::Button(
            ui::menu_bar::ZOOM_RESET_TEXT.into(),
            None,
            HeaderAction::Zoom {
                window,
                change: ui::Zoom::Reset,
            },
        ),
    ];
    vec![
        (ui::menu_bar::FILE_MENU_LABEL.into(), file),
        (ui::menu_bar::VIEW_MENU_LABEL.into(), view),
    ]
}

/// The header menus' key bindings (task 135): the hotkeys that have a
/// menu row, mapped to their row's action — the widget renders each
/// row's binding (its `KeyBind`'s display, "Ctrl + O" et al)
/// right-aligned, the identical path COSMIC Files' menus use. The
/// hotkeys are `key_pressed`' (tasks 131–133) as the user presses them
/// (`Character` keys, exactly Ctrl); the ones without a menu row
/// (Ctrl+F / Ctrl+L / F9) have no entry. The actions carry `window` —
/// the window whose header publishes them (task 136) — so a binding
/// matches only its own window's rows.
fn header_key_binds(
    window: window::Id,
) -> std::collections::HashMap<cosmic::widget::menu::KeyBind, HeaderAction> {
    use cosmic::iced::keyboard::Key;
    use cosmic::widget::menu::key_bind::Modifier;

    let ctrl = |key: Key| cosmic::widget::menu::KeyBind {
        modifiers: vec![Modifier::Ctrl],
        key,
    };
    [
        (
            ctrl(Key::Character("o".into())),
            HeaderAction::OpenFile { window },
        ),
        (
            ctrl(Key::Character("=".into())),
            HeaderAction::Zoom {
                window,
                change: ui::Zoom::In,
            },
        ),
        (
            ctrl(Key::Character("-".into())),
            HeaderAction::Zoom {
                window,
                change: ui::Zoom::Out,
            },
        ),
        (
            ctrl(Key::Character("0".into())),
            HeaderAction::Zoom {
                window,
                change: ui::Zoom::Reset,
            },
        ),
    ]
    .into_iter()
    .collect()
}

/// The header's left-pane toggle's id (task 128), used to find it in
/// the tests: the icon itself reports no candidate to the simulator,
/// but the button's does — carrying this id (task 118's convention).
pub fn left_pane_toggle_id() -> cosmic::iced::id::Id {
    cosmic::iced::id::Id::new("left-pane-toggle")
}

/// The header's left-pane toggle button (task 128): the platform's own
/// sidebar-toggle look — `navbar-open-symbolic` while the pane is
/// visible, `navbar-closed-symbolic` while it is hidden — in an icon
/// button with the platform's toggle class and padding: the exact
/// appearance `cosmic::widget::nav_bar_toggle` renders, built by hand
/// so the button carries the stable id the tests' simulator finds.
fn left_pane_toggle(visible: bool, window: window::Id) -> cosmic::Element<'static, Message> {
    let icon = if visible {
        "navbar-open-symbolic"
    } else {
        "navbar-closed-symbolic"
    };
    cosmic::widget::button::icon(cosmic::widget::icon::from_name(icon))
        .id(left_pane_toggle_id())
        .on_press(Message::LeftPaneToggled { window })
        .class(cosmic::theme::Button::NavToggle)
        .padding([8, 16])
        .into()
}

/// The header's start elements (task 102; task 118): the left-pane
/// toggle (task 128), then the File and View menus (task 134), with
/// their rows' hotkeys shown right-aligned (task 135). The
/// `Application` impl and the tests' frame compositor
/// (`harness::frame_simulator`) build them from here, the one place.
/// The tests pass a default core: the menu bar's responsive state (its
/// collapse) is tracked in the real core by the runtime and is empty
/// here, so the bar renders expanded.
pub fn header_start<'a>(
    core: &cosmic::Core,
    app: &ui::App,
    window: window::Id,
) -> Vec<cosmic::Element<'a, Message>> {
    use cosmic::widget::menu::ItemWidth;

    let key_binds = header_key_binds(window);
    vec![
        left_pane_toggle(app.left_visible(), window),
        cosmic::widget::responsive_menu_bar()
            .item_width(ItemWidth::Uniform(ui::menu_bar::FILE_MENU_WIDTH))
            .into_element(
                core,
                &key_binds,
                menu_bar_id(),
                Message::Surface,
                header_menu_items(app, window),
            ),
    ]
}

/// The header's end elements (task 102; task 118): the search's
/// magnifier — or, while open, the field with its "Aa" ‹ › × — and the
/// jump-to-page field. The `Application` impl and the tests' frame
/// compositor build them from here, the one place.
pub fn header_end(app: &ui::App, window: window::Id) -> Vec<cosmic::Element<'_, Message>> {
    // `move`: the elements outlive this function, and a plain closure
    // would capture `window` by reference (task 136).
    ui::menu_bar::header_end(
        app,
        move || Message::SearchToggled { window },
        move |query| Message::QueryChanged { window, query },
        move |step| Message::SearchStep { window, step },
        move |case_sensitive| Message::SearchCaseToggled {
            window,
            case_sensitive,
        },
        move |text| Message::JumpField { window, text },
        move |text| Message::JumpSubmitted { window, text },
    )
}

/// The cosmic application (task 101): the COSMIC core, and the
/// windows' states it drives — one `ui::App` per window (task 136).
/// The UI integration tests keep driving a window's state through
/// `boot_with`/`update`/`view` directly.
pub struct App {
    core: cosmic::Core,
    windows: BTreeMap<window::Id, ui::App>,
}

impl App {
    /// The main window's id (task 136): the runtime sets it before
    /// `init` (vendor …/app/mod.rs, the boot); the reserved id is its
    /// value — and the fallback for a core without it (the tests').
    fn main_window(&self) -> window::Id {
        self.core.main_window_id().unwrap_or(window::Id::RESERVED)
    }
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, flags: Self::Flags) -> (Self, cosmic::app::Task<Message>) {
        // The main window — the runtime's, opened at boot with the
        // reserved id (task 136) — owns the document the flags name,
        // if any, and is the only window seeded: the rest register on
        // their own `WindowOpened`.
        let main = core.main_window_id().unwrap_or(window::Id::RESERVED);
        let (inner, task) = match flags.path {
            Some(path) => boot_with(&path, main),
            None => empty_app(),
        };
        let windows = BTreeMap::from([(main, inner)]);
        (Self { core, windows }, task.map(cosmic::Action::App))
    }

    fn update(&mut self, message: Message) -> cosmic::app::Task<Message> {
        if let Message::Surface(action) = message {
            // The header's surface channel (task 102): the runtime
            // intercepts it — the menu bar's responsive state is tracked
            // there, not in the app.
            return cosmic::task::message(cosmic::Action::Surface(action));
        }
        // The window lifecycle (task 136): the app acts on the map
        // itself — no per-window state routes these.
        match &message {
            Message::WindowOpened { window, .. } => {
                // The window is up: its state registers here — the
                // registration point for every secondary window.
                // Idempotent: the main window's own boot event finds
                // its seeded state.
                if !self.windows.contains_key(window) {
                    self.windows.insert(*window, fresh_window_state());
                }
                return Task::none();
            }
            Message::WindowClosed { window } => {
                self.windows.remove(window);
                return Task::none();
            }
            Message::WindowCloseRequested { window } => {
                return window::close(*window);
            }
            _ => {}
        }
        // Everything else is one window's own: the window the message
        // names, or the main window for the windowless messages.
        let main = self.main_window();
        let window = message.window().unwrap_or(main);
        let Some(app) = self.windows.get_mut(&window) else {
            // The window's state is gone (its close beat the message):
            // the message is dropped.
            return Task::none();
        };
        let task = update(app, message).map(cosmic::Action::App);
        // Each window's titles follow its own open document: the OS
        // window title — per window (task 136) — and, for the main
        // window only, the header bar's centered title (task 084,
        // task 109) — separate fields the runtime does not sync, so
        // set them from the same string (the clone because each
        // setter takes ownership).
        let title = app.window_title();
        let title_task = if window == main {
            self.set_header_title(title.clone());
            self.set_window_title(title, window)
        } else {
            self.set_window_title(title, window)
        };
        Task::batch([task, title_task])
    }

    fn subscription(&self) -> Subscription<Message> {
        subscription()
    }

    fn view(&self) -> cosmic::Element<'_, Message> {
        // The main window (task 136). Its state is seeded at boot and
        // removed only when the main window closes — the moment the
        // app is exiting (libcosmic's
        // `exit_on_main_window_closed`) — so the missing-state arm is
        // the exit's blank frame, not a live state.
        let main = self.main_window();
        match self.windows.get(&main) {
            Some(app) => view(app, main),
            None => empty_frame(),
        }
    }

    /// The non-main windows' view (task 136): the window's own header
    /// — the platform's header bar with the window's document title,
    /// its close button, and the same start and end elements the main
    /// window's runtime-built header carries — over the window's
    /// panes. The main window's header, with its full window controls,
    /// is the runtime's (`view_main`). A missing state — before the
    /// window's `WindowOpened` registers it, or after its close — is
    /// the blank frame, not a panic.
    fn view_window(&self, id: window::Id) -> cosmic::Element<'_, Message> {
        let Some(app) = self.windows.get(&id) else {
            return empty_frame();
        };
        let focused = self.core().focused_window() == Some(id);
        let mut header = cosmic::widget::header_bar()
            .title(app.window_title())
            .focused(focused)
            .on_close(Message::WindowCloseRequested { window: id });
        for element in header_start(self.core(), app, id) {
            header = header.start(element);
        }
        for element in header_end(app, id) {
            header = header.end(element);
        }
        cosmic::widget::container(
            cosmic::widget::column::with_capacity(2)
                .push(header)
                .push(view(app, id))
                .width(cosmic::iced::Length::Fill)
                .height(cosmic::iced::Length::Fill),
        )
        .class(cosmic::theme::Container::WindowBackground)
        .into()
    }

    /// The COSMIC header's start region (task 102; task 118): the
    /// left-pane toggle (task 128), then the File and View menus
    /// (task 134), with their rows' hotkeys shown right-aligned
    /// (task 135) — the in-content bar of task 101, now hosted by the
    /// real header. The menus publish their [`HeaderAction`]s as app
    /// messages directly; the `Surface` channel carries only their
    /// responsive state. The main window's (task 136); the other
    /// windows build the same elements into their own headers.
    fn header_start(&self) -> Vec<cosmic::Element<'_, Message>> {
        let main = self.main_window();
        self.windows
            .get(&main)
            .map_or(Vec::new(), |app| header_start(self.core(), app, main))
    }

    /// The COSMIC header's end region (task 102; task 118): the
    /// search's magnifier — or, while open, the field with its "Aa" ‹ ›
    /// × — and the jump-to-page field, at the header's right end (task
    /// 100's convention, now the header's own). The main window's
    /// (task 136); the other windows build the same elements into
    /// their own headers.
    fn header_end(&self) -> Vec<cosmic::Element<'_, Message>> {
        let main = self.main_window();
        self.windows
            .get(&main)
            .map_or(Vec::new(), |app| header_end(app, main))
    }
}

/// The frame a window renders while it has no state of its own (task
/// 136): before its `WindowOpened` registers the state, or after its
/// close — the platform's background, nothing else.
fn empty_frame() -> cosmic::Element<'static, Message> {
    cosmic::widget::container(
        cosmic::widget::space()
            .width(cosmic::iced::Length::Fill)
            .height(cosmic::iced::Length::Fill),
    )
    .class(cosmic::theme::Container::WindowBackground)
    .into()
}

/// The app with no document: the recent-files list loaded for display, the
/// layout state loaded, and the file menu's "Open file…" entry the way in.
fn empty_app() -> (ui::App, Task<Message>) {
    (fresh_window_state(), Task::none())
}

/// The state a window starts with before it has a document (task 136):
/// the recent-files list loaded for display, the layout state loaded.
/// The main window's no-document state, and the state every secondary
/// window registers with on its open — the File menu lists the recents
/// from there, and the state makes the window's first size report
/// dedupe, as the main window's does.
fn fresh_window_state() -> ui::App {
    let mut app = ui::App::new();
    app.load_recents(&recents_file());
    app.load_state(&state_file());
    app
}

/// Open the document at `path` and, on success, prepare the app for it.
/// On open error, log it and leave the app empty but usable. `window`
/// (task 136) is the window the document opens in — the boot's main
/// window — and the render it starts reports there.
pub fn boot_with(path: &Path, window: window::Id) -> (ui::App, Task<Message>) {
    match core::open::open_document(path) {
        Ok(document) => load_document(Arc::new(document), path, window),
        Err(e) => {
            tracing::error!(%e, "failed to open document");
            empty_app()
        }
    }
}

/// The recent-files store: the user's default file in production, a
/// per-process temp file under test (tests must not touch the real
/// `$HOME`). Every open records here; startup loads the list for display.
fn recents_file() -> PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("provoli-recents-{}.yaml", std::process::id()))
    } else {
        core::recents::default_file()
    }
}

/// The layout-state store (task 063): the user's default file in production,
/// a per-process temp file under test (tests must not touch the real
/// `$HOME`). Startup loads it; layout changes are saved into it, debounced.
fn state_file() -> PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("provoli-state-{}.yaml", std::process::id()))
    } else {
        core::state::default_file()
    }
}

/// The user-bookmarks store (task 070): the user's default file in
/// production, a per-process temp file under test (tests must not touch
/// the real `$HOME`). Every open loads its list; the Bookmarks mode's
/// add and × write into it.
fn user_bookmarks_file() -> PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("provoli-bookmarks-{}.yaml", std::process::id()))
    } else {
        core::user_bookmarks::default_file()
    }
}

/// The store key for a document (task 096): its canonical path —
/// absolute, symlink-resolved — so the same physical file opened via
/// different path strings (relative vs absolute, a symlink vs its
/// target) maps to one entry in the bookmarks and recents stores.
/// `document_path` itself stays raw (display, window title). If the
/// path cannot be canonicalized (it does not exist), fall back to the
/// raw path — the open fails anyway.
fn document_key(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The window's initial size (task 063; task 101): the stored window
/// layout's size, so the window opens at the right size. `main.rs` sets
/// it before the window is created — a post-create resize would be lost
/// to the compositor's initial size negotiation (Wayland), and the
/// window's first size report would then clobber the stored layout.
/// (The position is no longer restored, task 101: COSMIC places its
/// windows.)
pub fn window_size() -> Size {
    let window = core::state::load(&state_file()).window;
    Size::new(window.size.0 as f32, window.size.1 as f32)
}

/// A new secondary window's cascade offset per window already open
/// (task 136): each window sits one step below-right of the previous.
const WINDOW_CASCADE_STEP: f32 = 32.0;

/// The settings for a newly opened secondary window (task 136): the
/// stored window's size — the size the main window opens at — cascaded
/// from the origin by one step per window already open (the main
/// window's own position is the compositor's, so the cascade is not
/// from it), `decorations: false` so the window's only header is the
/// app's own hand-built `header_bar` (the compositor's title bar would
/// stack a second, duplicated header above it — libcosmic boots the
/// main window the same way, and the reference example sets this too),
/// and the default `exit_on_close_request` — the window closes on its
/// own close request, the process does not (it exits only when the main
/// window closes).
pub fn new_window_settings(open_windows: usize) -> window::Settings {
    let step = WINDOW_CASCADE_STEP * open_windows as f32;
    window::Settings {
        size: window_size(),
        position: window::Position::Specific(Point::new(step, step)),
        decorations: false,
        ..Default::default()
    }
}

/// The app's subscriptions (task 063): every window's resize and move
/// events update that window's stored layout, a periodic tick drives the
/// debounced save, and the key-capture stream reports the app-level
/// shortcut presses (task 130). Task 136: the windows' open, close and
/// close-request events route the windows' states — the map registers a
/// window's state on its open and removes it on its close. The
/// `Application::subscription` impl wires it into the runtime.
pub(crate) fn subscription() -> Subscription<Message> {
    Subscription::batch([
        window_events(),
        window_lifecycle_events(),
        cosmic::iced::time::every(SAVE_INTERVAL).map(|_| Message::SaveDue),
        key_events(),
    ])
}

/// The windows' resize and move events (task 063; task 136): each event
/// names the window it came from, so the layout lands in that window's
/// state.
fn window_events() -> Subscription<Message> {
    cosmic::iced::window::events().filter_map(|(window, event)| match event {
        cosmic::iced::window::Event::Resized(size) => Some(Message::WindowResized { window, size }),
        cosmic::iced::window::Event::Moved(position) => {
            Some(Message::WindowMoved { window, position })
        }
        _ => None,
    })
}

/// The windows' lifecycle events (task 136): a window's open registers
/// its state, its close removes it, and a close request — the window's
/// own header's close button, or the compositor's — closes it.
/// `event::listen_with` is the one listener that reports every event
/// with the window it came from — the fork's `keyboard::listen` and the
/// window events' own stream drop or keep it per event kind, so the
/// lifecycle rides the general stream.
fn window_lifecycle_events() -> Subscription<Message> {
    cosmic::iced::event::listen_with(window_lifecycle_event)
}

/// One window lifecycle event to its message (task 136). The other
/// window events — resize, move, scale, redraw — have their own stream
/// (`window_events`) or no app interest; the non-window events none.
fn window_lifecycle_event(
    event: cosmic::iced::event::Event,
    _status: cosmic::iced::event::Status,
    window: window::Id,
) -> Option<Message> {
    let cosmic::iced::event::Event::Window(window_event) = event else {
        return None;
    };
    Some(match window_event {
        cosmic::iced::window::Event::Opened { position, .. } => {
            Message::WindowOpened { window, position }
        }
        cosmic::iced::window::Event::Closed => Message::WindowClosed { window },
        cosmic::iced::window::Event::CloseRequested => Message::WindowCloseRequested { window },
        _ => return None,
    })
}

/// The key-capture stream for the app-level shortcuts (task 130; M13's
/// hotkeys, tasks 131–133, route through it): only the key presses the
/// view's widgets left unconsumed (`Status::Ignored`) reach the
/// shortcuts, so while a header text field is focused the field keeps
/// its own keys — typing, Enter, arrows — and they reach no shortcut.
/// The same unconsumed-keys contract the fork's own `keyboard_nav`
/// subscription (the runner's Ctrl+F, Esc, Tab) runs on. Task 136:
/// `event::listen_with` reports the ignored keys with the window's id —
/// the fork's `keyboard::listen` drops it — so each window's hotkeys act
/// on its own state. `tests/ui` feeds its recipe the simulator's
/// statuses directly.
pub fn key_events() -> Subscription<Message> {
    cosmic::iced::event::listen_with(key_event)
}

/// An unconsumed key press to the app's key message (task 130): only
/// `KeyPressed` — the key's release and the modifier changes carry no
/// shortcut — with the window the press came from (task 136).
fn key_event(
    event: cosmic::iced::event::Event,
    status: cosmic::iced::event::Status,
    window: window::Id,
) -> Option<Message> {
    let cosmic::iced::event::Status::Ignored = status else {
        return None;
    };
    let cosmic::iced::event::Event::Keyboard(cosmic::iced::keyboard::Event::KeyPressed {
        key,
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    Some(Message::Key {
        window,
        key,
        modifiers,
    })
}

/// Ask the user to pick a file, on a background thread: rfd's picker
/// blocks that thread until the user acts, so iced's event loop never
/// blocks, and the result reaches `update` as `FileChosen` or
/// `FilePickerCancelled`, for `window` (task 136) — the window that
/// asked.
fn open_file_picker(window: window::Id) -> Task<Message> {
    let (sender, receiver) = cosmic::iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let path = rfd::FileDialog::new().pick_file();
        let _ = sender.send(path);
    });
    // `move`: the task outlives this function (task 136).
    Task::perform(receiver, move |picked| match picked {
        Ok(Some(path)) => Message::FileChosen { window, path },
        // The user cancelled the picker, or the channel broke: nothing
        // to open.
        Ok(None) | Err(_) => Message::FilePickerCancelled { window },
    })
}

/// Open the file `path` the picker returned, replacing the loaded
/// document on success; on open error, log it and leave the current
/// document untouched. `window` (task 136) is the window the document
/// opens in — the render it starts reports there.
fn open_chosen(app: &mut ui::App, path: PathBuf, window: window::Id) -> Task<Message> {
    match core::open::open_document(&path) {
        Ok(document) => {
            let document = Arc::new(document);
            // Shared: `App` keeps one `Arc` for text search and
            // bookmarks; the render task takes the other. `load` also
            // records the outgoing document's layout under its path and
            // restores this document's stored zoom (task 063).
            app.load(Arc::clone(&document), &path);
            // The stores are keyed by the canonical path (task 096): the
            // same physical file opened via different path strings shares
            // one entry; `document_path` stays raw.
            let key = document_key(&path);
            // Record the open in the recent-files list (task 022): the core
            // moves it to the front, drops duplicates, keeps the top 5, and
            // persists it.
            app.record_recent(&recents_file(), &key);
            // Load the document's user bookmarks (task 070): the Bookmarks
            // mode lists them, and its add and × persist here.
            app.load_user_bookmarks(&user_bookmarks_file(), &key);
            // The panes' iced state — their offsets and last-reported
            // viewports — survives the document swap, but `App::load`
            // has forgotten it: without a command, the scrollables
            // would first report the offsets they kept from the
            // previous document, and those reports would be misread as
            // user scrolls, jumping the panes to stale pages of the
            // new document. Commanding the top opens the document on
            // page one and settles the panes at the offset the fresh
            // state knows (0), so their confirmation reports dedupe.
            // The first render request (task 056) covers the viewport
            // the panes are commanded to.
            // The document opened in `Pages` mode: the left command
            // targets the previews' scrollable.
            Task::batch(vec![
                first_render(app, document, window),
                scroll_main_and_left(0.0, Some(0.0)),
            ])
        }
        Err(e) => {
            tracing::error!(%e, "failed to open document");
            Task::none()
        }
    }
}

/// Command the scrollable with `id` to scroll to an absolute top
/// `offset`. Shared by the arms that scroll a pane to a known page: a
/// scroll that changed the visible page, a thumbnail click, and the
/// left pane's mode tabs' switches (task 069 — the id is the active
/// mode's scrollable).
fn command_scroll(id: cosmic::iced::widget::Id, offset: f32) -> Task<Message> {
    scroll_to(id, AbsoluteOffset { x: 0.0, y: offset })
}

/// Command the main pane to a top offset and, when `left_top` is
/// `Some`, the left pane to its own; used by the search-step and
/// jump-to-page arms (both panes land on the page — the left command is
/// absent while the left pane shows another mode, task 069) and by
/// opening a new document (both land on page one). The commands' own
/// confirmation reports (programmatic scrolls fire `on_scroll` on the
/// next redraw) name the same page when they arrive, so the app dedupes
/// them and the panes cannot sync-loop.
fn scroll_main_and_left(main_top: f32, left_top: Option<f32>) -> Task<Message> {
    let main = command_scroll(ui::Pane::Main.id(), main_top);
    match left_top {
        Some(left_top) => Task::batch(vec![main, command_scroll(ui::Pane::Left.id(), left_top)]),
        None => main,
    }
}

/// Focus the search field when it just opened; no command when it just
/// closed.
fn focus_search_if_open(open: bool) -> Task<Message> {
    if open {
        focus(ui::search_field_id())
    } else {
        Task::none()
    }
}

/// The `PageRendered` arm: store the page, evicting what the
/// viewports left behind.
fn page_rendered(app: &mut ui::App, index: usize, image: Handle) -> Task<Message> {
    app.complete_page(index, image);
    // The render can land after the user scrolled past its page
    // (task 057): evict what the viewports left behind.
    app.evict_offscreen();
    Task::none()
}

/// The `ThumbnailRendered` arm: store the thumbnail, evicting what
/// the viewports left behind.
fn thumbnail_rendered(app: &mut ui::App, index: usize, image: Handle) -> Task<Message> {
    app.complete_thumbnail(index, image);
    app.evict_offscreen();
    Task::none()
}

/// The `Scrolled` arm: sync the panes to the report, and request the
/// pages the reporting pane newly needs. `window` (task 136) is the
/// window the report came from — the renders it requests report there.
fn scrolled(
    app: &mut ui::App,
    pane: ui::Pane,
    offset: f32,
    viewport_height: f32,
    window: window::Id,
) -> Task<Message> {
    // The report's two consequences (task 056): the panes'
    // sync, and the pages the reporting pane newly needs
    // rendered.
    let (sync, pages) = app.on_scrolled(pane, offset, viewport_height).into_parts();
    // The report settled the pane's position: what the viewports
    // left behind is evicted (task 057).
    app.evict_offscreen();
    scrolled_task(app, pane, sync, pages, window)
}

/// The `ThumbnailClicked` arm: scroll the main pane to the clicked
/// page.
fn thumbnail_clicked(app: &mut ui::App, page: usize) -> Task<Message> {
    match app.on_thumbnail_click(page) {
        // Command the main pane to the clicked page's top.
        Some((target, offset)) => command_scroll(target.id(), offset),
        // No such page (nothing loaded): nothing to do.
        None => Task::none(),
    }
}

/// The `SearchToggled` arm: toggle the search field, focusing it when
/// it just opened.
fn search_toggled(app: &mut ui::App) -> Task<Message> {
    app.toggle_search();
    focus_search_if_open(app.search().is_open())
}

/// The Ctrl+F hotkey (task 133): open the search and focus its field.
/// A closed search takes the magnifier's path (open, then focus); an
/// already-open search just gets the focus command again — evince's
/// Ctrl+F opens (and refocuses) the bar; it never toggles it closed.
/// The command is idempotent, so a repeat press on the focused field
/// is a no-op that needs no focus state of its own.
fn search_opened(app: &mut ui::App) -> Task<Message> {
    if app.search().is_open() {
        focus(ui::search_field_id())
    } else {
        search_toggled(app)
    }
}

/// The `QueryChanged` arm: run the field's new query.
fn query_changed(app: &mut ui::App, query: String) -> Task<Message> {
    app.on_query(&query);
    Task::none()
}

/// The `SearchStep` arm: step through the results, scrolling both
/// panes to the result.
fn search_step(app: &mut ui::App, step: ui::SearchStep) -> Task<Message> {
    match app.on_search_step(step == ui::SearchStep::Next) {
        // Both panes land on the result's page (the left command is
        // absent while the left pane shows another mode, task 069);
        // their confirmation reports request the renders.
        Some((main_top, left_top)) => scroll_main_and_left(main_top, left_top),
        // Nothing to step to: closed, no matches, or unprepared page.
        None => Task::none(),
    }
}

/// The `SearchCaseToggled` arm: re-run the open query with the new
/// case sensitivity.
fn search_case_toggled(app: &mut ui::App, case_sensitive: bool) -> Task<Message> {
    // The "Aa" toggle re-runs the open query with the new
    // case sensitivity; no pane is commanded (task 071).
    app.set_search_case_sensitivity(case_sensitive);
    Task::none()
}

/// The `Zoom` arm: re-render the viewport at the new scale, keeping
/// the current page's top in view. `window` (task 136) is the window
/// zoomed — the re-render it requests reports there.
fn zoom(app: &mut ui::App, change: ui::Zoom, window: window::Id) -> Task<Message> {
    let Some((pages, offset, doc)) = app.set_zoom(change) else {
        // No document, or the scale did not move (a step at a
        // clamp, a 100% that is already at 100%).
        return Task::none();
    };
    // The scale moved: keep the current document's stored layout in
    // step (task 063); the debounced save persists it.
    app.mark_layout_dirty();
    // The pane's geometry changed: command it to the offset that
    // keeps the current page's top in view. The confirmation
    // report names that same page, so it dedupes (no sync loop);
    // a stale-geometry report that lands before the command is
    // the same self-healing race as a document change.
    // The viewport's pages re-render at the new scale (the
    // document is part of `set_zoom`'s result — it cannot be
    // absent here).
    let scroll = command_scroll(ui::Pane::Main.id(), offset);
    Task::batch([
        scroll,
        render_task(doc, ui::Pane::Main, app.zoom(), pages, window),
    ])
}

/// The `JumpField` arm: show the typed text in the jump field.
fn jump_field(app: &mut ui::App, text: String) -> Task<Message> {
    // The field shows the typed text until a submit or a scroll
    // report makes it mirror the scroll state again.
    app.on_jump_field(&text);
    Task::none()
}

/// The `JumpSubmitted` arm: scroll both panes to the page the text
/// names.
fn jump_submitted(app: &mut ui::App, text: String) -> Task<Message> {
    // The submit drops the typed text, so the field mirrors the
    // (new) current page again.
    app.clear_jump_field();
    match ui::parse_jump_page(&text).and_then(|page| app.jump_to_page(page)) {
        // Both panes land on the page (top-aligned, deduped);
        // their confirmation reports request the renders, as in
        // the search-step arm.
        Some((main_top, left_top)) => scroll_main_and_left(main_top, left_top),
        // No document, or the text named no page: nothing to do.
        None => Task::none(),
    }
}

/// The `Key` arm (task 130's plumbing; the app-level hotkeys, tasks
/// 131–133): route the unconsumed key press to its hotkey. Task 131
/// binds the page-navigation keys — Page Up / Page Down with no other
/// modifiers, Home / End with exactly Ctrl (evince's bindings); plain
/// Home/End and the modified Page presses stay unbound. Task 132
/// binds the zoom keys — Ctrl+= / Ctrl+- / Ctrl+0, the header's zoom
/// buttons' operations on the main view (the left view never zooms).
/// Task 133 binds the action keys — Ctrl+F / Ctrl+L / Ctrl+O with
/// exactly Ctrl, and the unmodified F9; the modified letter presses
/// and the modifier-held F9 stay unbound. An unbound press does
/// nothing.
fn key_pressed(
    app: &mut ui::App,
    key: cosmic::iced::keyboard::Key,
    modifiers: cosmic::iced::keyboard::Modifiers,
    window: window::Id,
) -> Task<Message> {
    use cosmic::iced::keyboard::{Key, Modifiers, key::Named};

    // `as_ref` makes `Key::Character` a `&str`, so the character
    // bindings match on the logical character the press produced.
    match (key.as_ref(), modifiers) {
        // The page-navigation hotkeys (task 131).
        (Key::Named(Named::PageUp), modifiers) if modifiers.is_empty() => {
            page_navigated(app, ui::PageStep::Previous)
        }
        (Key::Named(Named::PageDown), modifiers) if modifiers.is_empty() => {
            page_navigated(app, ui::PageStep::Next)
        }
        (Key::Named(Named::Home), Modifiers::CTRL) => page_navigated(app, ui::PageStep::First),
        (Key::Named(Named::End), Modifiers::CTRL) => page_navigated(app, ui::PageStep::Last),
        // The zoom hotkeys (task 132): the header's zoom buttons'
        // operations, on the main view only. Ctrl+= is matched on the
        // `=` character: the physical key is shared with `+` on most
        // layouts, so the "Ctrl++" users say is the same press (no
        // Shift involved); a shifted `+` stays unbound.
        (Key::Character("="), Modifiers::CTRL) => zoom(app, ui::Zoom::In, window),
        (Key::Character("-"), Modifiers::CTRL) => zoom(app, ui::Zoom::Out, window),
        (Key::Character("0"), Modifiers::CTRL) => zoom(app, ui::Zoom::Reset, window),
        // The action hotkeys (task 133): evince's Ctrl+F / Ctrl+L /
        // Ctrl+O and the unmodified side-pane key F9. The letters
        // match on the logical character, as the zoom keys do —
        // `winit` reports them as `Character(c)` even with Ctrl held
        // (no layout shift) — so a shifted letter stays unbound;
        // F9 with any modifier held does nothing.
        (Key::Character("f"), Modifiers::CTRL) => search_opened(app),
        (Key::Character("l"), Modifiers::CTRL) => focus(ui::jump_field_id()),
        (Key::Character("o"), Modifiers::CTRL) => open_file_picker(window),
        (Key::Named(Named::F9), modifiers) if modifiers.is_empty() => left_pane_toggled(app),
        _ => Task::none(),
    }
}

/// The page-navigation hotkeys' landing (task 131): the same as a jump
/// submitted in the jump field — both panes land on the page, the
/// current page updates, and the field mirrors it again.
fn page_navigated(app: &mut ui::App, step: ui::PageStep) -> Task<Message> {
    let Some(page) = app.navigation_target(step) else {
        // No document, or the step would not move the panes (the first
        // or last page already current — no wrap): nothing is done, and
        // the field keeps whatever it shows.
        return Task::none();
    };
    // The panes move, so the field mirrors the (new) current page
    // again, dropping any unsubmitted typed text, as a submitted jump
    // does.
    app.clear_jump_field();
    match app.jump_to_page(page) {
        // Both panes land on the page (top-aligned, deduped); their
        // confirmation reports request the renders, as in the
        // jump-submitted arm.
        Some((main_top, left_top)) => scroll_main_and_left(main_top, left_top),
        // `navigation_target` found pages, so the jump cannot miss.
        None => Task::none(),
    }
}

/// The `LeftModeChanged` arm: switch the left pane's mode, commanding
/// its scrollable to the mode's position.
fn left_mode_changed(app: &mut ui::App, mode: ui::LeftMode) -> Task<Message> {
    match app.set_left_mode(mode) {
        // Switched to pages: recenter the previews on the current
        // page; switched to bookmarks or outline: restore that
        // mode's remembered position (task 069). The commands'
        // confirmation reports are deduped, so no sync loop.
        Some((id, offset)) => command_scroll(id, offset),
        // The mode already shown (or nothing loaded): nothing to
        // command.
        None => Task::none(),
    }
}

/// The `LeftPaneToggled` arm (task 128): hide the left pane, or show
/// it again at its previous width.
fn left_pane_toggled(app: &mut ui::App) -> Task<Message> {
    match app.toggle_left_pane() {
        // The show commands the panes back: the left mode to its
        // position, the main pane to its offset. The commands' own
        // confirmation reports are deduped, so no sync loop.
        Some(commands) => Task::batch(
            commands
                .into_iter()
                .map(|(id, offset)| command_scroll(id, offset)),
        ),
        // A hide, or a show that commands nothing (no document loaded,
        // no main report to restore): the flag and the split have
        // changed, nothing to command.
        None => Task::none(),
    }
}

/// The `BookmarkAdded` arm: record the current page, persisting it
/// under the open document's canonical path (task 096).
fn bookmark_added(app: &mut ui::App) -> Task<Message> {
    // The add button (task 070): record the current page with
    // the default title, and persist it under the open
    // document's canonical path (task 096).
    let path = app.document_path().map(Path::to_path_buf);
    let Some(bookmark) = app.add_bookmark() else {
        // No document: there is no page to record.
        return Task::none();
    };
    if let Some(path) = path {
        // The store is keyed by the canonical path (task 096); the raw
        // open path only drives the display.
        let key = document_key(&path);
        core::user_bookmarks::add(&user_bookmarks_file(), &key, None, bookmark.page);
    }
    Task::none()
}

/// The `BookmarkRemoved` arm: drop the entry from state, persisting
/// it under the open document's canonical path (task 096).
fn bookmark_removed(app: &mut ui::App, index: usize) -> Task<Message> {
    // The row's × (task 070): drop the entry from state and
    // persist it — the index is the storage file's, which the
    // state mirrors.
    let Some(path) = app.document_path().map(Path::to_path_buf) else {
        // No document open: nothing to persist under — and the
        // rows, like the state, exist only with one.
        return Task::none();
    };
    // Persist only if the removal happened (in range). The store is
    // keyed by the canonical path (task 096).
    if app.remove_bookmark(index).is_some() {
        let key = document_key(&path);
        core::user_bookmarks::remove(&user_bookmarks_file(), &key, index);
    }
    Task::none()
}

/// The `BookmarkClicked` arm: a single press navigates to the row's
/// page (task 070).
fn bookmark_clicked(app: &mut ui::App, index: usize) -> Task<Message> {
    let Some(page) = app
        .user_bookmarks()
        .get(index)
        .map(|bookmark| bookmark.page)
    else {
        // No such row (nothing loaded): nothing to do.
        return Task::none();
    };
    thumbnail_clicked(app, page)
}

/// The `BookmarkDoubleClicked` arm (task 094, the fork's native
/// double-click, task 122): the row's title starts editing, its field
/// focused — the press that arrived with the double already navigated.
fn bookmark_double_clicked(app: &mut ui::App, index: usize) -> Task<Message> {
    if app.start_bookmark_edit(index).is_some() {
        focus(ui::bookmark_edit_field_id())
    } else {
        Task::none()
    }
}

/// The `BookmarkEditInput` arm: the field's new draft title, while the
/// app keeps the field's value in step (task 094).
fn bookmark_edit_input(app: &mut ui::App, title: String) -> Task<Message> {
    app.set_bookmark_draft(title);
    Task::none()
}

/// The `BookmarkEditSubmitted` arm: save the typed title, trimmed
/// (task 094). A blank title is rejected — the edit ends, the row keeps
/// its title, nothing is persisted. The store is keyed by the
/// canonical path (task 096).
fn bookmark_edit_submitted(app: &mut ui::App) -> Task<Message> {
    let title = app.bookmark_draft().trim().to_string();
    if title.is_empty() {
        app.cancel_bookmark_edit();
        return Task::none();
    }
    let Some(index) = app.rename_bookmark(title) else {
        // No row in edit (a stale submit): nothing to do.
        return Task::none();
    };
    let Some(path) = app.document_path().map(Path::to_path_buf) else {
        // No document open: the rows, like the state, exist only with
        // one, so the rename above was a no-op.
        return Task::none();
    };
    // The state is the title's truth now; persist it under the open
    // document's canonical key.
    let title = app.user_bookmarks()[index].title.clone();
    let key = document_key(&path);
    core::user_bookmarks::rename(&user_bookmarks_file(), &key, index, &title);
    Task::none()
}

/// The `BookmarkEditCanceled` arm: end the edit, leaving the entry —
/// and the store — untouched (task 094).
fn bookmark_edit_canceled(app: &mut ui::App) -> Task<Message> {
    app.cancel_bookmark_edit();
    Task::none()
}

/// The `DocumentProperties` arm: open the properties popup.
fn document_properties(app: &mut ui::App) -> Task<Message> {
    // The entry appears only with a document open, so there is
    // always something to show.
    app.open_properties();
    Task::none()
}

/// The `PropertiesClosed` arm: close the properties popup.
fn properties_closed(app: &mut ui::App) -> Task<Message> {
    app.close_properties();
    Task::none()
}

/// The `WindowResized` arm: the window's real size is the stored
/// truth.
fn window_resized(app: &mut ui::App, size: Size) -> Task<Message> {
    // The window's real size is the stored truth (task 063); the
    // debounced save persists it. The first report names the size
    // the window opened at — the stored layout, set in the initial
    // window settings — so it dedupes and marks nothing dirty.
    app.note_window_resized((size.width as u32, size.height as u32));
    Task::none()
}

/// The `WindowMoved` arm: the window's real position is the stored
/// truth.
fn window_moved(app: &mut ui::App, position: Point) -> Task<Message> {
    // The window's real position is the stored truth (task 063); the
    // debounced save persists it.
    app.note_window_moved((position.x as i32, position.y as i32));
    Task::none()
}

/// The `PaneResized` arm: move the split to the reported ratio,
/// persisting the resulting left-pane width.
fn pane_resized(
    app: &mut ui::App,
    event: cosmic::iced::widget::pane_grid::ResizeEvent,
) -> Task<Message> {
    // The divider drag (task 064): the grid only reports the
    // split's new ratio, the app moves the split to it and
    // persists the resulting left-pane width (task 063's
    // debounced save).
    app.note_pane_resize(event);
    Task::none()
}

/// The `SaveDue` arm: persist the layout state if it changed since
/// the last save.
fn save_due(app: &mut ui::App) -> Task<Message> {
    // The debounced tick (task 063): persist the layout state if it
    // changed since the last save.
    app.flush_state(&state_file());
    Task::none()
}

/// Store a rendered page or thumbnail (evicting what the viewports left
/// behind, task 057), resync the panes after the user scrolled one of
/// them, scroll the main pane to a clicked thumbnail's
/// page, update the search field's state (its query and stepping
/// through the results, which scrolls both panes), switch the left
/// pane's mode (re-centering the previews on the current page when
/// switching to them, restoring the mode's own position otherwise,
/// task 069), hide or show the left pane (task 128), open a picked
/// file (replacing the loaded document), or act on a shortcut key press
/// the view's widgets left unconsumed (task 130's plumbing — tasks
/// 131–133's hotkeys match it; any other press is dropped).
pub fn update(app: &mut ui::App, message: Message) -> Task<Message> {
    match message {
        Message::PageRendered { index, image, .. } => page_rendered(app, index, image),
        Message::ThumbnailRendered { index, image, .. } => thumbnail_rendered(app, index, image),
        Message::Scrolled {
            window,
            pane,
            offset,
            viewport_height,
        } => scrolled(app, pane, offset, viewport_height, window),
        Message::ThumbnailClicked { page, .. } => thumbnail_clicked(app, page),
        Message::SearchToggled { .. } => search_toggled(app),
        Message::QueryChanged { query, .. } => query_changed(app, query),
        Message::SearchStep { step, .. } => search_step(app, step),
        Message::SearchCaseToggled { case_sensitive, .. } => {
            search_case_toggled(app, case_sensitive)
        }
        Message::Zoom { change, window } => zoom(app, change, window),
        Message::JumpField { text, .. } => jump_field(app, text),
        Message::JumpSubmitted { text, .. } => jump_submitted(app, text),
        Message::LeftModeChanged { mode, .. } => left_mode_changed(app, mode),
        Message::LeftPaneToggled { .. } => left_pane_toggled(app),
        Message::BookmarkAdded { .. } => bookmark_added(app),
        Message::BookmarkRemoved { index, .. } => bookmark_removed(app, index),
        Message::BookmarkClicked { index, .. } => bookmark_clicked(app, index),
        Message::BookmarkDoubleClicked { index, .. } => bookmark_double_clicked(app, index),
        Message::BookmarkEditInput { title, .. } => bookmark_edit_input(app, title),
        Message::BookmarkEditSubmitted { .. } => bookmark_edit_submitted(app),
        Message::BookmarkEditCanceled { .. } => bookmark_edit_canceled(app),
        Message::OpenFile { window } => {
            // The picker blocks its own thread, not iced's event loop.
            open_file_picker(window)
        }
        Message::DocumentProperties { .. } => document_properties(app),
        Message::PropertiesClosed { .. } => properties_closed(app),
        Message::FileChosen { path, window } => open_chosen(app, path, window),
        Message::RecentOpened { window, index } => {
            // The menu's action carried the index, not the path (task
            // 102): resolve it against the recents list as displayed.
            match app.recents().get(index).cloned() {
                Some(path) => open_chosen(app, path, window),
                None => Task::none(),
            }
        }
        Message::FilePickerCancelled { .. } => Task::none(),
        // The window lifecycle is the windows' map, not one window's
        // state (task 136): the `Application` impl acts on the map
        // before these reach here — unreachable in the app, no state to
        // act on here.
        Message::WindowOpened { .. }
        | Message::WindowClosed { .. }
        | Message::WindowCloseRequested { .. } => Task::none(),
        Message::WindowResized { size, .. } => window_resized(app, size),
        Message::WindowMoved { position, .. } => window_moved(app, position),
        Message::PaneResized { event, .. } => pane_resized(app, event),
        Message::SaveDue => save_due(app),
        Message::Key {
            window,
            key,
            modifiers,
        } => key_pressed(app, key, modifiers, window),
        // The header's channel is intercepted by the `Application` impl
        // (task 102) before it reaches the app state — unreachable here.
        Message::Surface(_) => Task::none(),
    }
}

/// Full window layout (task 102): the panes only — the top row is the
/// COSMIC header (the left-pane toggle, the File menu, the search and
/// the jump field), built by the `Application` impl's
/// `header_start`/`header_end`. The pane
/// scrollables report the user's scrolling, the left pane reports clicked
/// thumbnails, the Bookmarks mode reports its add button, the pressed
/// row's × (task 070), a pressed row (a single press navigates; the
/// double the app times into the row's rename, task 094), and the editing
/// row's field — its typed title, Enter (save) and Esc (cancel) (task
/// 094) — the left pane's mode tabs (task 069), and the main pane's
/// zoom; the properties popup's backdrop (task 066) reports its close;
/// all other messages come from the background render task or the header
/// (its menu's [`HeaderAction`]s, its search and jump fields).
pub fn view(app: &ui::App, window: window::Id) -> cosmic::Element<'_, Message> {
    // `move` on every closure: the widgets outlive this function, and a
    // plain closure would capture `window` by reference (task 136).
    ui::properties::popup(
        app.view(
            move |offset, viewport_height| Message::Scrolled {
                window,
                pane: ui::Pane::Left,
                offset,
                viewport_height,
            },
            move |page| Message::ThumbnailClicked { window, page },
            move |offset, viewport_height| Message::Scrolled {
                window,
                pane: ui::Pane::Main,
                offset,
                viewport_height,
            },
            // `window` is captured, so the pane's resize report is a
            // closure, not a plain variant constructor (task 136).
            move |event| Message::PaneResized { window, event },
            move |mode| Message::LeftModeChanged { window, mode },
            move || Message::BookmarkAdded { window },
            move |index| Message::BookmarkRemoved { window, index },
            move |index| Message::BookmarkClicked { window, index },
            move |index| Message::BookmarkDoubleClicked { window, index },
            move |title| Message::BookmarkEditInput { window, title },
            move || Message::BookmarkEditSubmitted { window },
            move || Message::BookmarkEditCanceled { window },
            move |change| Message::Zoom { window, change },
        )
        .into(),
        app.properties(),
        move || Message::PropertiesClosed { window },
    )
}

/// Prepare the app for `document` (already opened from `path`) and start
/// background rendering of the pages both viewports name at the top of
/// the document (task 056). The document is only shared, never opened:
/// `App::load` stores one `Arc` for text search and bookmarks, the render
/// tasks take the others. The open is recorded in the recent-files list
/// (task 022).
fn load_document(
    document: Arc<core::open::Document>,
    path: &Path,
    window: window::Id,
) -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    // Load the state before `load`, so its `documents` map is populated when
    // `load` restores this document's stored zoom (task 063).
    app.load_state(&state_file());
    app.load(Arc::clone(&document), path);
    // The stores are keyed by the canonical path (task 096);
    // `document_path` stays raw.
    let key = document_key(path);
    app.record_recent(&recents_file(), &key);
    // The document's user bookmarks (task 070): the Bookmarks mode lists
    // them, and its add and × persist here.
    app.load_user_bookmarks(&user_bookmarks_file(), &key);
    let render = first_render(&mut app, document, window);
    (app, render)
}

/// The background render for a document that just loaded (task 056):
/// the viewport at the top of the document plus the render buffer on
/// each side, one background render per page, in both panes. The
/// viewport height is unknown while the panes have not reported, so the
/// first report — which always carries it — refines the range.
fn first_render(
    app: &mut ui::App,
    doc: Arc<core::open::Document>,
    window: window::Id,
) -> Task<Message> {
    let main_pages = app.request_rendering(ui::Pane::Main, 0.0, None);
    let left_pages = app.request_rendering(ui::Pane::Left, 0.0, None);
    Task::batch(vec![
        render_task(
            Arc::clone(&doc),
            ui::Pane::Main,
            app.zoom(),
            main_pages,
            window,
        ),
        render_task(doc, ui::Pane::Left, THUMBNAIL_SCALE, left_pages, window),
    ])
}

/// Render `pages` of `doc` for `pane` at `scale` in the background (task
/// 056), one background render per page, nearest first (the requested
/// order): each page renders on its own future, so they run in parallel,
/// and each lands as soon as its render finishes — not in document order.
/// Pages that fail to render are logged and skipped (their placeholder
/// stays pending). `scale` is the caller's: the main pane renders at the
/// user's zoom, the left pane at `THUMBNAIL_SCALE` (task 059).
fn render_task(
    doc: Arc<core::open::Document>,
    pane: ui::Pane,
    scale: f32,
    pages: Vec<usize>,
    window: window::Id,
) -> Task<Message> {
    Task::stream(
        stream::iter(pages)
            .then(move |index| {
                let doc = Arc::clone(&doc);
                async move {
                    match core::render::render_page(&doc, index, scale) {
                        Ok(page) => Some(render_message(pane, index, page, window)),
                        Err(e) => {
                            match pane {
                                ui::Pane::Main => {
                                    tracing::error!(page = index, %e, "failed to render page")
                                }
                                ui::Pane::Left => tracing::error!(
                                    page = index,
                                    %e,
                                    "failed to render thumbnail"
                                ),
                            }
                            None
                        }
                    }
                }
            })
            .filter_map(|page| async move { page }),
    )
}

/// The `Scrolled` arm's task composition (task 056): the sync's command
/// and the report's new pages' render task, batched while both arrive.
/// No task while neither does — the panes' own confirmation, the same
/// page again: that keeps the panes from scrolling each other in a
/// loop.
fn scrolled_task(
    app: &ui::App,
    pane: ui::Pane,
    sync: Option<(ui::Pane, f32)>,
    pages: Vec<usize>,
    window: window::Id,
) -> Task<Message> {
    let sync_task = sync.map(|(target, offset)| {
        // The visible page changed: command the other pane to it.
        command_scroll(target.id(), offset)
    });
    let render_task = if pages.is_empty() {
        None
    } else {
        // The viewport the report names: one background render per new
        // page, nearest first. A report cannot name pages while no
        // document is loaded.
        app.document().map(|doc| {
            let scale = match pane {
                // The main pane renders at the user's zoom; the
                // thumbnails never do (task 059).
                ui::Pane::Main => app.zoom(),
                ui::Pane::Left => THUMBNAIL_SCALE,
            };
            render_task(doc, pane, scale, pages, window)
        })
    };
    match (sync_task, render_task) {
        (None, None) => Task::none(),
        (Some(task), None) | (None, Some(task)) => task,
        (Some(first), Some(second)) => Task::batch([first, second]),
    }
}

/// The message for `pane`'s render of `index`, in `window` (task 136).
fn render_message(
    pane: ui::Pane,
    index: usize,
    page: core::render::PageImage,
    window: window::Id,
) -> Message {
    let image = Handle::from_rgba(page.width, page.height, page.rgba);
    match pane {
        ui::Pane::Main => Message::PageRendered {
            window,
            index,
            image,
        },
        ui::Pane::Left => Message::ThumbnailRendered {
            window,
            index,
            image,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The bookmark store file is shared between the parallel lib
    /// tests, and the core store's read-modify-write is not
    /// synchronized: two tests writing it concurrently can lose or
    /// resurrect each other's entries (a late write loads the map
    /// before the other's removal and re-writes it). The bookmark
    /// tests own distinct fixture keys and serialize on this lock, so
    /// each sees a stable file.
    static BOOKMARK_STORE_LOCK: Mutex<()> = Mutex::new(());

    /// The test state file (the shared `state_file()`) is written by
    /// `boot_loads_window_layout` while the parallel lib tests run: a
    /// test reading the stored window size (`window_size()`) mid-write
    /// would see that test's layout. The state-file tests serialize on
    /// this lock so each sees a stable file (task 136).
    static STATE_FILE_LOCK: Mutex<()> = Mutex::new(());

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn fixture_path(name: &str) -> PathBuf {
        core::fixtures_dir().join(name)
    }

    fn page_indices_of(messages: &[Message]) -> Vec<usize> {
        messages
            .iter()
            .filter_map(|message| match message {
                Message::PageRendered { index, .. } => Some(*index),
                _ => None,
            })
            .collect()
    }

    fn thumbnail_indices_of(messages: &[Message]) -> Vec<usize> {
        messages
            .iter()
            .filter_map(|message| match message {
                Message::ThumbnailRendered { index, .. } => Some(*index),
                _ => None,
            })
            .collect()
    }

    /// The windows map is seeded with the main window at boot (task
    /// 136): exactly one entry, the main window's.
    #[test]
    fn init_seeds_the_main_window() {
        use cosmic::Application;

        let (app, _task) = App::init(cosmic::Core::default(), Flags { path: None });

        assert_eq!(app.windows.len(), 1);
        assert!(app.windows.contains_key(&MAIN_WINDOW));
    }

    /// A `WindowOpened` registers the window's state (task 136); a
    /// repeated event — the main window's own boot event among them —
    /// finds its existing state and registers nothing.
    #[test]
    fn window_opened_registers_the_window_state() {
        use cosmic::Application;

        let mut app = App::init(cosmic::Core::default(), Flags { path: None }).0;
        let secondary = window::Id::unique();

        let _task = app.update(Message::WindowOpened {
            window: secondary,
            position: None,
        });
        assert_eq!(app.windows.len(), 2);
        assert!(app.windows.contains_key(&secondary));

        // Idempotent: the main window's own boot event finds its
        // seeded state; a second event for the same window does too.
        let _task = app.update(Message::WindowOpened {
            window: MAIN_WINDOW,
            position: None,
        });
        let _task = app.update(Message::WindowOpened {
            window: secondary,
            position: None,
        });
        assert_eq!(app.windows.len(), 2);
    }

    /// A `WindowClosed` removes the window's state (task 136); the
    /// other windows — the main's among them — keep theirs.
    #[test]
    fn window_closed_removes_the_window_state() {
        use cosmic::Application;

        let mut app = App::init(cosmic::Core::default(), Flags { path: None }).0;
        let secondary = window::Id::unique();
        let _task = app.update(Message::WindowOpened {
            window: secondary,
            position: None,
        });
        assert_eq!(app.windows.len(), 2);

        let _task = app.update(Message::WindowClosed { window: secondary });

        assert_eq!(app.windows.len(), 1);
        assert!(app.windows.contains_key(&MAIN_WINDOW));
    }

    /// A new secondary window's settings (task 136): the stored window
    /// size, a position cascaded one step from the origin per window
    /// already open, and the default `exit_on_close_request` — the
    /// window closes on its own close request, the process does not.
    #[test]
    fn new_window_settings_cascades_the_position_per_open_window() {
        use cosmic::iced::window::Position;

        // The settings' size is the shared state file's stored size:
        // serialize with the other state-file test so it is stable.
        let _guard = STATE_FILE_LOCK
            .lock()
            .expect("the state file lock is not poisoned");
        let assert_specific = |position: window::Position, expected: Point| match position {
            Position::Specific(p) => assert_eq!(p, expected),
            other => panic!("expected a specific position, got {other:?}"),
        };

        let (none, one, two) = (
            new_window_settings(0),
            new_window_settings(1),
            new_window_settings(2),
        );

        // The stored window's size, whatever it is.
        let size = window_size();
        assert_eq!(none.size, size);
        assert_eq!(one.size, size);
        assert_eq!(two.size, size);

        // One cascade step from the origin per window already open.
        assert_specific(none.position, Point::new(0.0, 0.0));
        assert_specific(
            one.position,
            Point::new(WINDOW_CASCADE_STEP, WINDOW_CASCADE_STEP),
        );
        assert_specific(
            two.position,
            Point::new(2.0 * WINDOW_CASCADE_STEP, 2.0 * WINDOW_CASCADE_STEP),
        );

        // The window closes on its own close request; the process exits
        // only when the main window closes.
        assert!(none.exit_on_close_request);

        // No compositor title bar: the window's only header is the
        // app's own hand-built `header_bar` (matching the main window
        // and the reference example).
        assert!(!none.decorations);
    }

    /// The properties popup's content (task 066): a document with /Info
    /// lists every field with its value, a document without /Info lists
    /// dashes for the metadata, and without `open_properties` the panel
    /// is absent.
    #[test]
    fn properties_popup_content() {
        use iced_test::simulator;

        // With /Info, its popup open: the panel lists every field with
        // its value.
        let path = fixture_path("with-info.pdf");
        let document = core::open::open_document(&path).expect("fixture opens");
        let (mut app, _task) = load_document(Arc::new(document), &path, MAIN_WINDOW);
        app.open_properties();
        let mut ui = simulator(view(&app, MAIN_WINDOW));
        for value in [
            "Title",
            "Provoli Properties Fixture",
            "Author",
            "Pablo Test",
            "Subject",
            "A two-page properties fixture",
            "Keywords",
            "provoli; fixture; pdf",
            "Creator",
            "provoli-fixture-gen",
            "Producer",
            "provoli-fixture-gen",
            "Created",
            "2026-01-02 03:04:05 +02:00",
            "Modified",
            "2026-02-03 04:05:06 -05:30",
            "Pages",
            "2",
            "File size",
            "Page size",
            "612 × 792 pt",
        ] {
            assert!(ui.find(value).is_ok(), "the panel lists {value:?}");
        }

        // Without `open_properties` the panel is absent.
        let document = core::open::open_document(&path).expect("fixture opens");
        let (app, _task) = load_document(Arc::new(document), &path, MAIN_WINDOW);
        let mut ui = simulator(view(&app, MAIN_WINDOW));
        assert!(
            ui.find("Provoli Properties Fixture").is_err(),
            "no panel while the popup is closed"
        );

        // Without /Info, the metadata rows are dashes, the facts still
        // report.
        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path).expect("fixture opens");
        let (mut app, _task) = load_document(Arc::new(document), &path, MAIN_WINDOW);
        app.open_properties();
        let mut ui = simulator(view(&app, MAIN_WINDOW));
        assert!(ui.find("—").is_ok(), "a missing value shows a dash");
        assert!(ui.find("612 × 792 pt").is_ok(), "the page size reports");
        // Every metadata row is present, and none of the /Info fixture's
        // values leak in: without /Info, all eight are dashes.
        for label in [
            "Title", "Author", "Subject", "Keywords", "Creator", "Producer", "Created", "Modified",
        ] {
            assert!(ui.find(label).is_ok(), "the row for {label} is present");
        }
        for value in [
            "Provoli Properties Fixture",
            "Pablo Test",
            "A two-page properties fixture",
            "provoli; fixture; pdf",
            "provoli-fixture-gen",
            "2026-01-02 03:04:05 +02:00",
            "2026-02-03 04:05:06 -05:30",
        ] {
            assert!(ui.find(value).is_err(), "no {value:?} without /Info");
        }
    }

    #[test]
    fn boot_with_error_keeps_app_usable() {
        let (app, _task) = boot_with(
            Path::new("/nonexistent/provoli-test-missing.pdf"),
            MAIN_WINDOW,
        );
        assert!(!app.has_page());
        let _element = app.view(
            |_, _| (),
            |_| (),
            |_, _| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
            |_| (),
        );
    }

    #[test]
    fn load_document_render_error_keeps_app_usable() -> Result<(), core::open::OpenError> {
        // The fixture opens fine (once — `load_document` only shares the
        // document); its zero-size MediaBox makes every render fail, so
        // no page ever lands: the app stays usable, the placeholders
        // pending. The render task does not run in unit tests.
        let document = core::open::open_document(&fixture_path("render-error.pdf"))?;
        let (app, _task) = load_document(
            Arc::new(document),
            &fixture_path("render-error.pdf"),
            MAIN_WINDOW,
        );
        assert!(!app.has_page());
        let _element = app.view(
            |_, _| (),
            |_| (),
            |_, _| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
            |_| (),
        );
        Ok(())
    }

    /// The messages a task produces, in order — the renders the task
    /// starts, as their background futures complete. Widget-operation
    /// actions (the panes' scroll commands) carry no message.
    fn task_messages(task: Task<Message>) -> Vec<Message> {
        let Some(stream) = iced_test::runtime::task::into_stream(task) else {
            return Vec::new();
        };
        cosmic::iced::futures::executor::block_on(async {
            stream
                .filter_map(|action| async {
                    match action {
                        iced_test::runtime::Action::Output(message) => Some(message),
                        _ => None,
                    }
                })
                .collect()
                .await
        })
    }

    #[test]
    fn page_sizes_fixture() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        // The fixture page is 612x792 pt; at scale 0.5 (36 dpi) that is
        // 306x396 px, and at the default zoom 2.0 (144 dpi) 1224x1584 —
        // the value the main-view placeholders rely on, so the layout
        // does not jump when a render lands.
        assert_eq!(
            ui::page_sizes(&doc, THUMBNAIL_SCALE),
            vec![(306, 396), (306, 396)]
        );
        assert_eq!(
            ui::page_sizes(&doc, ui::DEFAULT_ZOOM),
            vec![(1224, 1584), (1224, 1584)]
        );
        Ok(())
    }

    /// Assert `ui::page_sizes(doc, scale)` equals the size `render_page` actually
    /// produces, for every page.
    fn assert_sizes_match_render(doc: &core::open::Document, scale: f32) {
        for (index, &(width, height)) in ui::page_sizes(doc, scale).iter().enumerate() {
            let image = core::render::render_page(doc, index, scale)
                .unwrap_or_else(|e| panic!("page {index} renders at scale {scale}: {e}"));
            assert_eq!(
                (width, height),
                (image.width, image.height),
                "placeholder must match the render at scale {scale}, page {index}"
            );
        }
    }

    #[test]
    fn page_sizes_matches_render_at_fixture_scales() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        assert_sizes_match_render(&doc, THUMBNAIL_SCALE);
        assert_sizes_match_render(&doc, ui::DEFAULT_ZOOM);
        Ok(())
    }

    #[test]
    fn page_sizes_matches_render_at_non_integral_scale() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        // 1.5 (the task's example) and 0.3: the latter quantizes to 22 dpi,
        // where the old `round(pt * scale)` diverged from the render.
        assert_sizes_match_render(&doc, 1.5);
        assert_sizes_match_render(&doc, 0.3);
        Ok(())
    }

    #[test]
    fn page_sizes_sub_dpi_does_not_collapse_to_zero() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        // A scale below ~1/144 quantizes to 0 dpi and clamps to 1; the old
        // `round(pt * scale)` produced (0, 0) here.
        let sizes = ui::page_sizes(&doc, 0.0001);
        assert!(
            sizes.iter().all(|(w, h)| *w > 0 && *h > 0),
            "sizes: {sizes:?}"
        );
        assert_sizes_match_render(&doc, 0.0001);
        Ok(())
    }

    #[test]
    fn render_task_all_fail_produces_no_messages() -> Result<(), core::open::OpenError> {
        // The fixture's zero-size MediaBox fails every render: the task
        // logs and skips each page, so it produces no messages.
        let doc = Arc::new(core::open::open_document(&fixture_path(
            "render-error.pdf",
        ))?);
        let pages: Vec<usize> = (0..doc.page_count().unwrap_or(0)).collect();
        assert!(
            task_messages(render_task(doc, ui::Pane::Main, 1.0, pages, MAIN_WINDOW)).is_empty()
        );
        Ok(())
    }

    #[test]
    fn update_scrolled_requests_the_new_viewport() -> Result<(), core::open::OpenError> {
        // The fixture opens on page 1: the boot request covers it and
        // the render buffer on each side (0-based pages 0-2).
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
            MAIN_WINDOW,
        );
        // A report naming a far page (its top is the 5th of the
        // 1594-px rows) requests that page's viewport plus buffer,
        // main pane only — the left pane's viewport did not move.
        let task = update(
            &mut app,
            Message::Scrolled {
                window: MAIN_WINDOW,
                pane: ui::Pane::Main,
                offset: 5.0 * 1594.0,
                viewport_height: 100.0,
            },
        );
        let messages = task_messages(task);
        let pages: std::collections::BTreeSet<usize> =
            page_indices_of(&messages).into_iter().collect();
        assert_eq!(
            pages,
            std::collections::BTreeSet::from([3, 4, 5, 6, 7]),
            "the report's viewport plus buffer"
        );
        assert!(
            thumbnail_indices_of(&messages).is_empty(),
            "the left pane's viewport did not move"
        );
        assert_eq!(app.current_page(), 5);
        Ok(())
    }

    #[test]
    fn update_scrolled_duplicate_report_is_ignored() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
            MAIN_WINDOW,
        );
        fn report() -> Message {
            Message::Scrolled {
                window: MAIN_WINDOW,
                pane: ui::Pane::Main,
                offset: 5.0 * 1594.0,
                viewport_height: 100.0,
            }
        }
        // The first report requests the viewport's pages: the task
        // carries a render stream.
        let first = update(&mut app, report());
        assert!(
            iced_test::runtime::task::into_stream(first).is_some(),
            "the new viewport's pages are requested"
        );
        // The same report again names nothing new: no task at all — the
        // dedupe of in-flight requests.
        let second = update(&mut app, report());
        assert!(
            iced_test::runtime::task::into_stream(second).is_none(),
            "the duplicate report asks for nothing"
        );
        Ok(())
    }

    #[test]
    fn update_zoom_rerenders_the_viewport() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
            MAIN_WINDOW,
        );
        // The viewport is the top of the document (nothing scrolled, the
        // height unknown): a zoom re-prepares the pages at the new scale
        // and re-requests the same range, plus a command that keeps the
        // current page's top in view.
        let task = update(
            &mut app,
            Message::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::In,
            },
        );
        let messages = task_messages(task);
        assert_eq!(
            page_indices_of(&messages)
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from([0, 1, 2]),
            "the viewport's pages re-render at the new scale"
        );
        assert!(
            thumbnail_indices_of(&messages).is_empty(),
            "the left pane never zooms"
        );
        assert_eq!(app.zoom(), 2.25, "the step moved the scale");
        Ok(())
    }

    #[test]
    fn update_zoom_reset_goes_to_100_percent() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
            MAIN_WINDOW,
        );
        let task = update(
            &mut app,
            Message::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::Reset,
            },
        );
        assert!(
            !task_messages(task).is_empty(),
            "100% re-renders the viewport at the new scale"
        );
        assert_eq!(app.zoom(), 1.0);
        Ok(())
    }

    #[test]
    fn update_zoom_at_a_clamp_is_a_noop() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
            MAIN_WINDOW,
        );
        // Step to the top clamp: the steps that no longer move the scale
        // are no-ops, with no task.
        while app.set_zoom(ui::Zoom::In).is_some() {}
        assert_eq!(app.zoom(), ui::MAX_ZOOM);
        let task = update(
            &mut app,
            Message::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::In,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "a step at the clamp asks for nothing"
        );
        Ok(())
    }

    #[test]
    fn update_stores_rendered_page() {
        let mut app = ui::App::new();
        app.prepare_pages(&[(2, 2)]);
        let _task = update(
            &mut app,
            Message::PageRendered {
                window: MAIN_WINDOW,
                index: 0,
                image: dummy_page(),
            },
        );
        assert!(app.has_page());
    }

    #[test]
    fn update_stores_rendered_thumbnail() {
        let mut app = ui::App::new();
        app.prepare_thumbnails(&[(2, 2)]);
        let _task = update(
            &mut app,
            Message::ThumbnailRendered {
                window: MAIN_WINDOW,
                index: 0,
                image: dummy_page(),
            },
        );
        assert!(app.has_thumbnail());
    }

    #[test]
    fn update_file_chosen_opens_document() {
        // The picker's result (not the picker itself, which tests never
        // trigger): the fixture opens, its pages and thumbnails are
        // prepared, and the document is usable for search.
        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: fixture_path("sample.pdf"),
            },
        );
        // The fixture's two pages are prepared in both panes (the images
        // arrive with the background render task, which tests do not run)
        // and the document is usable for search.
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        assert_eq!(app.page_tops(ui::Pane::Left).len(), 2);
        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "Provoli fixture".to_string(),
            },
        );
        assert_eq!(app.search().current_position(), Some((1, 2)));
    }

    #[test]
    fn update_file_chosen_rejects_non_pdf() -> Result<(), core::open::OpenError> {
        // A non-PDF file is rejected gracefully: the error is logged,
        // the loaded document untouched.
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "Provoli fixture".to_string(),
            },
        );
        assert_eq!(app.search().current_position(), Some((1, 2)));

        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: fixture_path("not-a-pdf.txt"),
            },
        );

        // Same document: the same prepared pages, thumbnails, and
        // results.
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        assert_eq!(app.page_tops(ui::Pane::Left).len(), 2);
        assert_eq!(app.search().current_position(), Some((1, 2)));
        Ok(())
    }

    #[test]
    fn update_file_chosen_missing_recent_is_graceful() -> Result<(), core::open::OpenError> {
        // A recent entry whose file no longer exists: pressing it fails
        // gracefully — the error is logged, the loaded document untouched.
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "Provoli fixture".to_string(),
            },
        );
        assert_eq!(app.search().current_position(), Some((1, 2)));

        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: PathBuf::from("/nonexistent/provoli-stale-recent.pdf"),
            },
        );

        // Same document: the loaded pages and results are untouched.
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        assert_eq!(app.page_tops(ui::Pane::Left).len(), 2);
        assert_eq!(app.search().current_position(), Some((1, 2)));
        Ok(())
    }

    #[test]
    fn header_action_maps_to_the_app_messages() {
        use cosmic::widget::menu::Action;

        // The header menus' rows publish these actions (task 102):
        // each must translate to the app message its handler expects.
        assert!(matches!(
            HeaderAction::OpenFile {
                window: MAIN_WINDOW
            }
            .message(),
            Message::OpenFile { .. }
        ));
        assert!(matches!(
            HeaderAction::Recent {
                window: MAIN_WINDOW,
                index: 2
            }
            .message(),
            Message::RecentOpened { index: 2, .. }
        ));
        assert!(matches!(
            HeaderAction::DocumentProperties {
                window: MAIN_WINDOW
            }
            .message(),
            Message::DocumentProperties { .. }
        ));
        assert!(matches!(
            HeaderAction::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::In
            }
            .message(),
            Message::Zoom {
                change: ui::Zoom::In,
                ..
            }
        ));
        assert!(matches!(
            HeaderAction::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::Out
            }
            .message(),
            Message::Zoom {
                change: ui::Zoom::Out,
                ..
            }
        ));
        assert!(matches!(
            HeaderAction::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::Reset
            }
            .message(),
            Message::Zoom {
                change: ui::Zoom::Reset,
                ..
            }
        ));
    }

    /// The View menu's rows (task 134): the zoom rows moved out of the
    /// File menu — exactly three, in order, each row its action and
    /// text.
    fn assert_view_menu(items: &[cosmic::widget::menu::Item<HeaderAction, String>]) {
        use cosmic::widget::menu::Item;

        match items {
            [
                Item::Button(
                    zoom_in,
                    _,
                    HeaderAction::Zoom {
                        window: MAIN_WINDOW,
                        change: ui::Zoom::In,
                    },
                ),
                Item::Button(
                    zoom_out,
                    _,
                    HeaderAction::Zoom {
                        window: MAIN_WINDOW,
                        change: ui::Zoom::Out,
                    },
                ),
                Item::Button(
                    zoom_reset,
                    _,
                    HeaderAction::Zoom {
                        window: MAIN_WINDOW,
                        change: ui::Zoom::Reset,
                    },
                ),
            ] => {
                assert_eq!(zoom_in, ui::menu_bar::ZOOM_IN_TEXT);
                assert_eq!(zoom_out, ui::menu_bar::ZOOM_OUT_TEXT);
                assert_eq!(zoom_reset, ui::menu_bar::ZOOM_RESET_TEXT);
            }
            _ => panic!("the View menu: the zoom rows, in order"),
        }
    }

    /// The File menu without a document and without recents (task
    /// 104's re-scope, the widget test's data-level successor):
    /// "Open file…" — nothing else; the zoom rows sit in the View
    /// menu (task 134).
    #[test]
    fn file_menu_without_document_or_recents() {
        use cosmic::widget::menu::Item;

        let app = ui::App::new();
        let menu = header_menu_items(&app, MAIN_WINDOW);
        let [(file_label, file), (view_label, view)] = menu.as_slice() else {
            panic!("the File and View menu roots");
        };
        assert_eq!(file_label, ui::menu_bar::FILE_MENU_LABEL);
        assert_eq!(view_label, ui::menu_bar::VIEW_MENU_LABEL);
        match file.as_slice() {
            [Item::Button(open, _, HeaderAction::OpenFile { .. })] => {
                assert_eq!(open, ui::menu_bar::OPEN_FILE_TEXT);
            }
            _ => panic!("no document, no recents: the open entry only"),
        }
        assert_view_menu(view);
    }

    /// The File menu with recents (task 104's re-scope): the
    /// "Recents" folder lists the recents' displayed names — the
    /// core keeps the 5 newest, newest first — each entry its own
    /// action, indexed as displayed.
    #[test]
    fn file_menu_lists_the_recents_behind_the_folder() {
        use cosmic::widget::menu::Item;

        let file = temp_state_file("file-menu-recents");
        let mut app = ui::App::new();
        for name in [
            "oldest.pdf",
            "sixth.pdf",
            "fifth.pdf",
            "fourth.pdf",
            "third.pdf",
            "newest.pdf",
        ] {
            app.record_recent(&file, Path::new(name));
        }

        let menu = header_menu_items(&app, MAIN_WINDOW);
        let [(label, items), (_, view)] = menu.as_slice() else {
            panic!("the File and View menu roots");
        };
        assert_eq!(label, ui::menu_bar::FILE_MENU_LABEL);
        match items.as_slice() {
            [
                Item::Button(_, _, HeaderAction::OpenFile { .. }),
                Item::Divider,
                Item::Folder(recents, children),
            ] => {
                assert_eq!(recents, ui::menu_bar::RECENTS_TEXT);
                match children.as_slice() {
                    [
                        Item::Button(
                            n0,
                            _,
                            HeaderAction::Recent {
                                window: MAIN_WINDOW,
                                index: 0,
                            },
                        ),
                        Item::Button(
                            n1,
                            _,
                            HeaderAction::Recent {
                                window: MAIN_WINDOW,
                                index: 1,
                            },
                        ),
                        Item::Button(
                            n2,
                            _,
                            HeaderAction::Recent {
                                window: MAIN_WINDOW,
                                index: 2,
                            },
                        ),
                        Item::Button(
                            n3,
                            _,
                            HeaderAction::Recent {
                                window: MAIN_WINDOW,
                                index: 3,
                            },
                        ),
                        Item::Button(
                            n4,
                            _,
                            HeaderAction::Recent {
                                window: MAIN_WINDOW,
                                index: 4,
                            },
                        ),
                    ] => {
                        // The 5 the core keeps, newest first — the
                        // 6th is dropped.
                        assert_eq!(n0, "newest.pdf");
                        assert_eq!(n1, "third.pdf");
                        assert_eq!(n2, "fourth.pdf");
                        assert_eq!(n3, "fifth.pdf");
                        assert_eq!(n4, "sixth.pdf");
                    }
                    _ => {
                        panic!("the folder lists the 5 recents, newest first, indexed as displayed")
                    }
                }
            }
            _ => panic!("with recents: the open entry, the Recents folder"),
        }
        assert_view_menu(view);
        let _ = std::fs::remove_file(&file);
    }

    /// The File menu with a document open (task 104's re-scope):
    /// the "Document properties…" row stands behind the (absent
    /// here) recents — it is the only entry conditioned on the
    /// document state; the zoom rows sit in the View menu (task 134).
    #[test]
    fn file_menu_lists_properties_with_a_document() -> Result<(), core::open::OpenError> {
        use cosmic::widget::menu::Item;

        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path)?;
        let mut app = ui::App::new();
        app.load(Arc::new(document), &path);

        let menu = header_menu_items(&app, MAIN_WINDOW);
        let [(label, items), (_, view)] = menu.as_slice() else {
            panic!("the File and View menu roots");
        };
        assert_eq!(label, ui::menu_bar::FILE_MENU_LABEL);
        match items.as_slice() {
            [
                Item::Button(_, _, HeaderAction::OpenFile { .. }),
                Item::Divider,
                Item::Button(properties, _, HeaderAction::DocumentProperties { .. }),
            ] => {
                assert_eq!(properties, ui::menu_bar::PROPERTIES_TEXT);
            }
            _ => panic!("with a document: the open entry, the properties row"),
        }
        assert_view_menu(view);
        Ok(())
    }

    /// The header menus' key bindings (task 135): exactly the four
    /// hotkeys with a menu row — Ctrl+O, Ctrl+=, Ctrl+-, Ctrl+0 — each
    /// mapping to its row's action (the row's own action equality is
    /// what the widget matches on). Ctrl+F / Ctrl+L / F9 have no menu
    /// row, so no entry.
    #[test]
    fn header_key_binds_maps_the_menu_hotkeys() {
        use cosmic::iced::keyboard::Key;
        use cosmic::widget::menu::key_bind::Modifier;

        let ctrl = |key: Key| cosmic::widget::menu::KeyBind {
            modifiers: vec![Modifier::Ctrl],
            key,
        };
        let binds = header_key_binds(MAIN_WINDOW);
        assert_eq!(binds.len(), 4);
        assert_eq!(
            binds.get(&ctrl(Key::Character("o".into()))),
            Some(&HeaderAction::OpenFile {
                window: MAIN_WINDOW
            })
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("=".into()))),
            Some(&HeaderAction::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::In
            })
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("-".into()))),
            Some(&HeaderAction::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::Out
            })
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("0".into()))),
            Some(&HeaderAction::Zoom {
                window: MAIN_WINDOW,
                change: ui::Zoom::Reset
            })
        );
    }

    #[test]
    fn update_recent_opened_opens_the_entry_as_displayed() -> Result<(), core::open::OpenError> {
        // The menu's action carries the entry's index, not its path
        // (task 102): the app resolves it against the recents list as
        // displayed and opens that file.
        let file = std::env::temp_dir().join(format!(
            "provoli-app-recent-opened-{}.yaml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&file);
        // Newest first: with-info.pdf ahead of the sample just loaded.
        core::recents::add(&file, &document_key(&fixture_path("sample.pdf")));
        core::recents::add(&file, &document_key(&fixture_path("with-info.pdf")));

        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"), MAIN_WINDOW);
        app.load_recents(&file);
        let expected = app.recents()[0].clone();
        assert_eq!(ui::menu_bar::file_name(&expected), "with-info.pdf");

        let _task = update(
            &mut app,
            Message::RecentOpened {
                window: MAIN_WINDOW,
                index: 0,
            },
        );

        // The first entry's file opened: the title mirrors it.
        assert_eq!(app.window_title(), "with-info.pdf — Provoli");
        Ok(())
    }

    #[test]
    fn update_recent_opened_out_of_range_is_graceful() -> Result<(), core::open::OpenError> {
        // An index past the list's end (the list holds at most 5, the
        // core's cap): no entry resolves, so nothing opens — the loaded
        // document stays untouched (task 102's edge case).
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );

        let _task = update(
            &mut app,
            Message::RecentOpened {
                window: MAIN_WINDOW,
                index: 99,
            },
        );

        // Same document: the title and the loaded pages are untouched.
        assert_eq!(app.window_title(), "sample.pdf — Provoli");
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        Ok(())
    }

    #[test]
    fn update_sets_the_header_title_without_a_document() {
        use cosmic::Application;

        // The runtime draws the header's centered title from
        // `core.window.header_title` — separate from the OS window
        // title, and the runtime does not sync the two (task 109).
        let mut app = App::init(cosmic::Core::default(), Flags { path: None }).0;

        let _task = app.update(Message::SearchToggled {
            window: MAIN_WINDOW,
        });

        assert_eq!(app.core().window.header_title, "Provoli");
    }

    #[test]
    fn update_sets_the_header_title_to_the_loaded_document() {
        use cosmic::Application;

        let mut app = App::init(
            cosmic::Core::default(),
            Flags {
                path: Some(fixture_path("sample.pdf")),
            },
        )
        .0;

        let _task = app.update(Message::SearchToggled {
            window: MAIN_WINDOW,
        });

        assert_eq!(app.core().window.header_title, "sample.pdf — Provoli");
    }

    #[test]
    fn document_change_settles_on_page_one() {
        // The user scrolls the first document's left pane down: the
        // report syncs the panes and remembers the left offset.
        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: fixture_path("sample.pdf"),
            },
        );
        let page_two = app.page_tops(ui::Pane::Left)[1];
        let _task = update(
            &mut app,
            Message::Scrolled {
                window: MAIN_WINDOW,
                pane: ui::Pane::Left,
                offset: page_two,
                viewport_height: 500.0,
            },
        );
        assert_eq!(app.current_page(), 1);

        // A second document opens: `open_chosen` commands both panes to
        // the top, so the left pane's first report for the new content
        // arrives at the top — the document-change report, not a user
        // scroll: the panes settle on page one. (Without the command,
        // iced would report the offset kept from the first document,
        // and it would be misread as a user scroll, jumping the panes
        // to a stale page of the second document.)
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: fixture_path("bookmarks.pdf"),
            },
        );
        let _task = update(
            &mut app,
            Message::Scrolled {
                window: MAIN_WINDOW,
                pane: ui::Pane::Left,
                offset: 0.0,
                viewport_height: 500.0,
            },
        );
        assert_eq!(app.current_page(), 0);

        // A real user scroll in the new document still syncs the panes.
        let page_two = app.page_tops(ui::Pane::Left)[1];
        let _task = update(
            &mut app,
            Message::Scrolled {
                window: MAIN_WINDOW,
                pane: ui::Pane::Left,
                offset: page_two,
                viewport_height: 500.0,
            },
        );
        assert_eq!(app.current_page(), 1);
    }

    #[test]
    fn update_search_query_populates_results() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) =
            load_document(Arc::new(document), &fixture_path("sample.pdf"), MAIN_WINDOW);

        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        assert!(app.search().is_open());
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "Provoli fixture".to_string(),
            },
        );
        assert_eq!(app.search().current_position(), Some((1, 2)));
        Ok(())
    }

    /// The "Aa" toggle re-runs the open query with the new case
    /// sensitivity (task 071): an uppercase query goes from no match to
    /// two, and back.
    #[test]
    fn update_search_case_toggle_re_runs_the_query() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) =
            load_document(Arc::new(document), &fixture_path("sample.pdf"), MAIN_WINDOW);

        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "PROVOLI".to_string(),
            },
        );
        assert!(
            app.search().matches().is_empty(),
            "case-sensitive by default: no match"
        );

        let _task = update(
            &mut app,
            Message::SearchCaseToggled {
                window: MAIN_WINDOW,
                case_sensitive: false,
            },
        );
        assert!(!app.search().case_sensitive());
        assert_eq!(app.search().matches().len(), 2);
        assert_eq!(app.search().current_position(), Some((1, 2)));

        let _task = update(
            &mut app,
            Message::SearchCaseToggled {
                window: MAIN_WINDOW,
                case_sensitive: true,
            },
        );
        assert!(app.search().case_sensitive());
        assert!(app.search().matches().is_empty());
        Ok(())
    }

    #[test]
    fn update_search_step_moves_to_next_result() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) =
            load_document(Arc::new(document), &fixture_path("sample.pdf"), MAIN_WINDOW);

        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "Provoli fixture".to_string(),
            },
        );
        let _task = update(
            &mut app,
            Message::SearchStep {
                window: MAIN_WINDOW,
                step: ui::SearchStep::Next,
            },
        );
        assert_eq!(app.search().current_position(), Some((2, 2)));
        Ok(())
    }

    #[test]
    fn update_left_mode_changed_switches_modes() {
        let mut app = ui::App::new();
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);

        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                window: MAIN_WINDOW,
                mode: ui::LeftMode::Outline,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Outline);

        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                window: MAIN_WINDOW,
                mode: ui::LeftMode::Bookmarks,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Bookmarks);

        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                window: MAIN_WINDOW,
                mode: ui::LeftMode::Pages,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);

        // Pressing the tab of the mode already shown is a no-op.
        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                window: MAIN_WINDOW,
                mode: ui::LeftMode::Pages,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);
    }

    #[test]
    fn update_bookmark_added_without_a_document_is_a_noop() {
        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::BookmarkAdded {
                window: MAIN_WINDOW,
            },
        );
        assert!(app.user_bookmarks().is_empty());
    }

    #[test]
    fn update_bookmark_edit_submit_rejects_a_blank_title() {
        // The Plan's rejected blank title (task 094): a whitespace-only
        // submission ends the edit and leaves the title and the store
        // untouched. Like the other bookmark tests it serializes on
        // `BOOKMARK_STORE_LOCK`, owns the fixture's key, and leaves the
        // file empty again.
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let a = fixture_path("bookmarks.pdf");
        let ka = document_key(&a);
        let file = user_bookmarks_file();
        core::user_bookmarks::clear(&file, &ka);

        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: a.clone(),
            },
        );
        let _task = update(
            &mut app,
            Message::BookmarkAdded {
                window: MAIN_WINDOW,
            },
        );
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");
        let file_before = std::fs::read(&file).expect("the file reads");

        // The double press starts the edit (the first press navigates),
        // and the draft follows the whitespace typing.
        let _task = update(
            &mut app,
            Message::BookmarkClicked {
                window: MAIN_WINDOW,
                index: 0,
            },
        );
        assert_eq!(app.editing_bookmark(), None, "the first press navigates");
        let _task = update(
            &mut app,
            Message::BookmarkDoubleClicked {
                window: MAIN_WINDOW,
                index: 0,
            },
        );
        assert_eq!(
            app.editing_bookmark(),
            Some(0),
            "the double press starts the edit"
        );
        let _task = update(
            &mut app,
            Message::BookmarkEditInput {
                window: MAIN_WINDOW,
                title: "   ".into(),
            },
        );

        // The blank submission: the edit ends, the title — and the
        // store — kept.
        let _task = update(
            &mut app,
            Message::BookmarkEditSubmitted {
                window: MAIN_WINDOW,
            },
        );
        assert_eq!(app.editing_bookmark(), None, "the edit ends");
        assert_eq!(app.bookmark_draft(), "");
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");
        assert_eq!(
            std::fs::read(&file).expect("the file reads"),
            file_before,
            "the store is untouched"
        );

        core::user_bookmarks::clear(&file, &ka);
    }

    #[test]
    fn update_bookmark_add_and_remove_persist_and_reopen_restores() {
        // The add and × arms persist through the storage file, and a
        // document reopened after a swap loads its list back (task
        // 070). The test file is shared between the parallel tests, so
        // the bookmark tests serialize on `BOOKMARK_STORE_LOCK`, own
        // distinct fixture keys, and leave the file empty again. The
        // stores are keyed by the canonical path (task 096), so the
        // lookups below use those keys — the test holds on a machine
        // whose fixture path contains a symlink.
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let a = fixture_path("sample.pdf");
        let b = fixture_path("bookmarks.pdf");
        let ka = document_key(&a);
        let kb = document_key(&b);
        let file = user_bookmarks_file();
        core::user_bookmarks::clear(&file, &ka);
        core::user_bookmarks::clear(&file, &kb);

        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: a.clone(),
            },
        );
        assert!(app.user_bookmarks().is_empty());

        // The add arm records the current page (page one at boot) with
        // the default title, in state and in the file.
        let _task = update(
            &mut app,
            Message::BookmarkAdded {
                window: MAIN_WINDOW,
            },
        );
        assert_eq!(app.user_bookmarks().len(), 1);
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");
        assert_eq!(app.document_path().map(Path::to_path_buf), Some(a.clone()));
        let stored_a = core::user_bookmarks::load(&file)
            .get(ka.to_str().expect("the path is UTF-8"))
            .cloned()
            .expect("the file holds the entry");
        assert_eq!(stored_a, app.user_bookmarks());

        // The × arm removes the entry from state and the file; the last
        // entry's removal drops the document's key.
        let _task = update(
            &mut app,
            Message::BookmarkRemoved {
                window: MAIN_WINDOW,
                index: 0,
            },
        );
        assert!(app.user_bookmarks().is_empty());
        assert!(
            !core::user_bookmarks::load(&file)
                .contains_key(ka.to_str().expect("the path is UTF-8")),
            "the key is dropped with its last entry"
        );
        // An out-of-range removal is a no-op.
        let _task = update(
            &mut app,
            Message::BookmarkRemoved {
                window: MAIN_WINDOW,
                index: 0,
            },
        );
        assert!(app.user_bookmarks().is_empty());

        // A bookmark that survives a document swap: add, swap away,
        // reopen — the list comes back from the file.
        let _task = update(
            &mut app,
            Message::BookmarkAdded {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: b.clone(),
            },
        );
        assert!(
            app.user_bookmarks().is_empty(),
            "the second document opens empty"
        );
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: a.clone(),
            },
        );
        assert_eq!(app.user_bookmarks().len(), 1);
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");

        core::user_bookmarks::clear(&file, &ka);
    }

    // `cfg(unix)`: the test builds a symlink, and `std::os::unix::fs`
    // does not exist elsewhere — without the guard the suite would
    // not compile on a non-unix target.
    #[cfg(unix)]
    #[test]
    fn bookmark_survives_reopen_via_a_symlinked_path() {
        // The stores are keyed by the canonical path (task 096): the
        // same physical file opened through different path strings —
        // here a symlink and the real path — shares one entry, so a
        // bookmark added via one representation is loaded after
        // reopening via the other. Uses `with-info.pdf`, a key no
        // other test owns; like the other bookmark test it takes
        // `BOOKMARK_STORE_LOCK` (the storage file is shared between
        // the parallel tests).
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let real = fixture_path("with-info.pdf");
        let link =
            std::env::temp_dir().join(format!("provoli-bookmark-link-{}.pdf", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).expect("the symlink is created");
        let file = user_bookmarks_file();
        let key = document_key(&real);
        core::user_bookmarks::clear(&file, &key);

        // Open via the symlink: `document_path` is the raw link, the
        // store entry goes under the canonical key.
        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: link.clone(),
            },
        );
        assert_eq!(
            app.document_path().map(Path::to_path_buf),
            Some(link.clone())
        );
        assert!(app.user_bookmarks().is_empty());
        let _task = update(
            &mut app,
            Message::BookmarkAdded {
                window: MAIN_WINDOW,
            },
        );
        assert_eq!(app.user_bookmarks().len(), 1);

        // Reopen the same file via its real path: the bookmark comes
        // back from the file, under the shared canonical key.
        let _task = update(
            &mut app,
            Message::FileChosen {
                window: MAIN_WINDOW,
                path: real.clone(),
            },
        );
        assert_eq!(
            app.document_path().map(Path::to_path_buf),
            Some(real.clone())
        );
        assert_eq!(app.user_bookmarks().len(), 1);
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");

        // Leave the store as we found it.
        core::user_bookmarks::clear(&file, &key);
        let _ = std::fs::remove_file(&link);
    }

    #[test]
    fn update_search_step_without_matches_is_a_noop() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) =
            load_document(Arc::new(document), &fixture_path("sample.pdf"), MAIN_WINDOW);

        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "no such string".to_string(),
            },
        );
        let _task = update(
            &mut app,
            Message::SearchStep {
                window: MAIN_WINDOW,
                step: ui::SearchStep::Next,
            },
        );
        assert_eq!(app.search().current_position(), None);
        Ok(())
    }

    /// The search result's counter, floating in the main pane's top
    /// corner while the search is open (task 067): "N of M results" on
    /// a match — on the main pane, not in the header (task 102) —
    /// "no results" for an open search with zero matches, and gone when
    /// the search closes.
    #[test]
    fn search_counter_on_main_pane() -> Result<(), core::open::OpenError> {
        use iced_test::simulator;

        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) =
            load_document(Arc::new(document), &fixture_path("sample.pdf"), MAIN_WINDOW);
        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "Provoli fixture".to_string(),
            },
        );

        // The counter shows the current result, placed on the main
        // pane — not in the left pane's territory (task 102: the top
        // row is the header, outside the content's view).
        counter_on_main_pane(&app, "1 of 2 results");

        // An open search with zero matches: "no results", in the same
        // spot.
        let _task = update(
            &mut app,
            Message::QueryChanged {
                window: MAIN_WINDOW,
                query: "no such string".to_string(),
            },
        );
        counter_on_main_pane(&app, "no results");

        // Closing the search removes the counter.
        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        let mut sim = simulator(view(&app, MAIN_WINDOW));
        assert!(
            sim.find("no results").is_err(),
            "the counter is gone with the search"
        );
        assert!(
            sim.find("1 of 2 results").is_err(),
            "the counter is gone with the search"
        );
        Ok(())
    }

    /// The search's counter `label` floats on the main pane (task 067;
    /// task 102): since task 102 the top row is the COSMIC header,
    /// outside the content's view, so the counter's placement is pinned
    /// against the pane split — the panes share the content's width
    /// by ratio, so the left pane renders at `left_width` scaled to
    /// the simulator's width, not the stored value — and the counter
    /// is never in the left pane's territory. The counter's own
    /// padding is smaller than the pane's, so it floats over the
    /// main pane's padding, at the left of its scrollable's content.
    fn counter_on_main_pane(app: &ui::App, label: &str) {
        use iced_test::selector::Candidate;
        use iced_test::simulator;

        let mut sim = simulator(view(app, MAIN_WINDOW));
        let bounds = sim
            .find(label)
            .map(|text| text.bounds())
            .unwrap_or_else(|other| panic!("the main pane's {label:?} counter: {other:?}"));
        // The panes' scrollables, by their ids: the iced fork's
        // scrollable reports a `PreOperation` candidate for its id
        // before the scrollable's own candidate, so select the
        // candidate directly.
        let mut pane_bounds = |pane_id: cosmic::widget::Id| {
            sim.find(move |candidate: Candidate<'_>| match candidate {
                Candidate::Scrollable {
                    id: Some(candidate_id),
                    bounds,
                    ..
                } if *candidate_id == pane_id => Some(bounds),
                _ => None,
            })
            .expect("the pane's scrollable")
        };
        let left = pane_bounds(ui::Pane::Left.id());
        let main = pane_bounds(ui::Pane::Main.id());
        let left_right = left.x + left.width;
        assert!(
            left_right < bounds.x && bounds.x <= main.x,
            "the counter floats on the main pane (between the panes' content edges: {left_right} < {x} <= {main_x}), not in the left pane",
            left_right = left_right,
            x = bounds.x,
            main_x = main.x
        );
    }

    /// A state file in the system temp dir, unique to `test` (and this
    /// process), never the shared test state file — removed first (a leftover
    /// from a crashed run); the caller removes it after.
    fn temp_state_file(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("provoli-state-{test}-{}.yaml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn boot_loads_window_layout() {
        // The shared state file: serialize with the other state-file test.
        let _guard = STATE_FILE_LOCK
            .lock()
            .expect("the state file lock is not poisoned");
        // A stored window layout in the (test) state file boot reads.
        let file = state_file();
        let _ = std::fs::remove_file(&file);
        let layout = core::state::WindowLayout {
            size: (900, 700),
            position: (12, 34),
        };
        core::state::save(
            &file,
            &core::state::WindowState {
                window: layout,
                ..Default::default()
            },
        );

        // The window opens at the stored size: the initial size that
        // `main.rs` applies carries it (the position is no longer
        // restored — task 101: COSMIC places its windows)...
        let size = window_size();
        assert_eq!(
            (size.width, size.height),
            (900.0, 700.0),
            "the initial size carries the stored size"
        );

        // ...and booting reads the same layout into the app: the baseline
        // the window's resize and move events update, and the per-document
        // layouts are available to `load`.
        let (app, _boot) = empty_app();
        assert_eq!(
            app.window_layout(),
            layout,
            "boot loads the stored window layout"
        );
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn open_applies_stored_zoom() -> Result<(), core::open::OpenError> {
        // A stored zoom for the fixture in a temp state file.
        let file = temp_state_file("open-zoom");
        let fixture = fixture_path("sample.pdf");
        core::state::set_document(
            &file,
            &fixture,
            core::state::DocLayout {
                left_width: 300.0,
                zoom: 1.5,
                left_visible: true,
            },
        );

        // Opening the document with that state loaded restores its zoom.
        let mut app = ui::App::new();
        app.load_state(&file);
        app.load(Arc::new(core::open::open_document(&fixture)?), &fixture);
        assert_eq!(app.zoom(), 1.5, "the stored zoom is applied on open");
        let _ = std::fs::remove_file(&file);
        Ok(())
    }

    #[test]
    fn closing_document_saves_layout() -> Result<(), core::open::OpenError> {
        let file = temp_state_file("close-save");
        let mut app = ui::App::new();
        app.load_state(&file);

        // Open the first document and change its zoom...
        let first = fixture_path("sample.pdf");
        app.load(Arc::new(core::open::open_document(&first)?), &first);
        assert!(app.set_zoom(ui::Zoom::In).is_some(), "the scale moves");
        app.mark_layout_dirty();

        // ...then open a second (closing the first): the first document's
        // layout is kept under its path.
        let second = fixture_path("bookmarks.pdf");
        app.load(Arc::new(core::open::open_document(&second)?), &second);

        // The debounced save writes it to the state file.
        app.flush_state(&file);
        let state = core::state::load(&file);
        assert_eq!(
            state
                .documents
                .get(first.to_str().expect("the fixture path is UTF-8")),
            Some(&core::state::DocLayout {
                // The document had no stored layout, so the width is the
                // app's default — the narrow pane width (task 064) — and
                // the pane is visible (task 128's default).
                left_width: ui::DEFAULT_LEFT_PANE_WIDTH,
                zoom: 2.25,
                left_visible: true,
            }),
            "the closed document's layout is saved under its path"
        );
        let _ = std::fs::remove_file(&file);
        Ok(())
    }

    #[test]
    fn resize_updates_window_layout() {
        let mut app = ui::App::new();
        let before = app.window_layout();

        // A resize updates the stored size (not the position).
        let _task = update(
            &mut app,
            Message::WindowResized {
                window: MAIN_WINDOW,
                size: Size::new(1300.0, 800.0),
            },
        );
        let after = app.window_layout();
        assert_eq!(
            after.size,
            (1300, 800),
            "the resize updates the stored size"
        );
        assert_eq!(
            after.position, before.position,
            "a resize does not touch the position"
        );

        // A move updates the stored position (not the size).
        let _task = update(
            &mut app,
            Message::WindowMoved {
                window: MAIN_WINDOW,
                position: Point::new(-40.0, 55.0),
            },
        );
        assert_eq!(
            app.window_layout().position,
            (-40, 55),
            "the move updates the stored position"
        );

        // A repeat of the same size changes nothing new.
        let _task = update(
            &mut app,
            Message::WindowResized {
                window: MAIN_WINDOW,
                size: Size::new(1300.0, 800.0),
            },
        );
        assert_eq!(app.window_layout().size, (1300, 800));
    }

    #[test]
    fn matching_report_writes_nothing() {
        // A stored layout the app loads, and a fresh target file the debounced
        // save would write to if anything were dirty.
        let source = temp_state_file("dedupe-src");
        let target = temp_state_file("dedupe-dst");
        let layout = core::state::WindowLayout {
            size: (900, 700),
            position: (12, 34),
        };
        core::state::save(
            &source,
            &core::state::WindowState {
                window: layout,
                ..Default::default()
            },
        );
        let mut app = ui::App::new();
        app.load_state(&source);

        // Reports that match the stored layout mark nothing dirty...
        let _task = update(
            &mut app,
            Message::WindowResized {
                window: MAIN_WINDOW,
                size: Size::new(900.0, 700.0),
            },
        );
        let _task = update(
            &mut app,
            Message::WindowMoved {
                window: MAIN_WINDOW,
                position: Point::new(12.0, 34.0),
            },
        );

        // ...so the debounced save writes nothing: restoring the layout on a
        // launch does not rewrite the state file.
        app.flush_state(&target);
        assert!(
            !target.exists(),
            "matching reports mark nothing dirty, so nothing is written"
        );
        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_file(&target);
    }

    /// The app on the 10-page fixture, settled on its third page — the
    /// navigation hotkeys' mid-document starting point (task 131).
    fn mid_document_app() -> Result<ui::App, core::open::OpenError> {
        let path = fixture_path("many-pages.pdf");
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&path)?),
            &path,
            MAIN_WINDOW,
        );
        // A submitted jump settles the panes on the named page.
        let _task = update(
            &mut app,
            Message::JumpSubmitted {
                window: MAIN_WINDOW,
                text: "3".into(),
            },
        );
        Ok(app)
    }

    /// The Page Down hotkey (task 131): from mid-document it lands both
    /// panes on the next page — the task commands the scroll, the
    /// current page updates, and the jump field mirrors it.
    #[test]
    fn update_key_page_down_steps_to_the_next_page() -> Result<(), core::open::OpenError> {
        let mut app = mid_document_app()?;
        assert_eq!(app.current_page(), 2);

        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(
                    cosmic::iced::keyboard::key::Named::PageDown,
                ),
                modifiers: cosmic::iced::keyboard::Modifiers::empty(),
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the panes are commanded to the next page"
        );
        assert_eq!(app.current_page(), 3, "the panes land on the 4th page");
        assert_eq!(
            app.jump_field_text(),
            "4",
            "the field mirrors the landed page"
        );
        Ok(())
    }

    /// The Page Up hotkey (task 131): from mid-document it lands both
    /// panes on the previous page.
    #[test]
    fn update_key_page_up_steps_to_the_previous_page() -> Result<(), core::open::OpenError> {
        let mut app = mid_document_app()?;
        assert_eq!(app.current_page(), 2);

        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageUp),
                modifiers: cosmic::iced::keyboard::Modifiers::empty(),
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the panes are commanded to the previous page"
        );
        assert_eq!(app.current_page(), 1, "the panes land on the 2nd page");
        assert_eq!(app.jump_field_text(), "2");
        Ok(())
    }

    /// The Ctrl+Home hotkey (task 131): from mid-document it lands both
    /// panes on the first page.
    #[test]
    fn update_key_ctrl_home_lands_on_the_first_page() -> Result<(), core::open::OpenError> {
        let mut app = mid_document_app()?;
        assert_eq!(app.current_page(), 2);

        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::Home),
                modifiers: cosmic::iced::keyboard::Modifiers::CTRL,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the panes are commanded to the first page"
        );
        assert_eq!(app.current_page(), 0);
        assert_eq!(app.jump_field_text(), "1");
        Ok(())
    }

    /// The Ctrl+End hotkey (task 131): from mid-document it lands both
    /// panes on the last page.
    #[test]
    fn update_key_ctrl_end_lands_on_the_last_page() -> Result<(), core::open::OpenError> {
        let mut app = mid_document_app()?;
        assert_eq!(app.current_page(), 2);

        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::End),
                modifiers: cosmic::iced::keyboard::Modifiers::CTRL,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the panes are commanded to the last page"
        );
        assert_eq!(app.current_page(), 9, "the 10th page");
        assert_eq!(app.jump_field_text(), "10");
        Ok(())
    }

    /// The navigation hotkeys' no-wrap (task 131): Page Up on the first
    /// page and Page Down on the last page do nothing — no command, no
    /// page change.
    #[test]
    fn update_key_navigation_does_not_wrap() -> Result<(), core::open::OpenError> {
        let path = fixture_path("many-pages.pdf");
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&path)?),
            &path,
            MAIN_WINDOW,
        );

        // Page Up on the first page (the document opens there): the
        // press does nothing.
        assert_eq!(app.current_page(), 0);
        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageUp),
                modifiers: cosmic::iced::keyboard::Modifiers::empty(),
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "no command at the first page"
        );
        assert_eq!(app.current_page(), 0, "the page never moved");

        // Page Down on the last page: the press does nothing.
        let _task = update(
            &mut app,
            Message::JumpSubmitted {
                window: MAIN_WINDOW,
                text: "10".into(),
            },
        );
        assert_eq!(app.current_page(), 9);
        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(
                    cosmic::iced::keyboard::key::Named::PageDown,
                ),
                modifiers: cosmic::iced::keyboard::Modifiers::empty(),
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "no command at the last page"
        );
        assert_eq!(app.current_page(), 9, "the page never moved");
        Ok(())
    }

    /// The unbound presses (task 131): plain Home/End (evince maps them
    /// to the page's top/bottom, which our page-based scrolling has no
    /// use for) and a modified Page press leave the app alone.
    #[test]
    fn update_key_leaves_the_unbound_presses_alone() -> Result<(), core::open::OpenError> {
        let mut app = mid_document_app()?;
        assert_eq!(app.current_page(), 2);

        for (key, modifiers) in [
            (
                cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::Home),
                cosmic::iced::keyboard::Modifiers::empty(),
            ),
            (
                cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::End),
                cosmic::iced::keyboard::Modifiers::empty(),
            ),
            (
                cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageDown),
                cosmic::iced::keyboard::Modifiers::SHIFT,
            ),
        ] {
            let task = update(
                &mut app,
                Message::Key {
                    window: MAIN_WINDOW,
                    key,
                    modifiers,
                },
            );
            assert!(
                iced_test::runtime::task::into_stream(task).is_none(),
                "the press is unbound"
            );
        }
        assert_eq!(app.current_page(), 2, "the page never moved");
        Ok(())
    }

    /// The navigation hotkeys drop the jump field's typed text (task
    /// 131): the panes move, so the field mirrors the landed page
    /// again, as a submitted jump does.
    #[test]
    fn update_key_navigation_drops_the_field_typed_text() -> Result<(), core::open::OpenError> {
        let mut app = mid_document_app()?;
        // The user has a number typed but not submitted…
        let _task = update(
            &mut app,
            Message::JumpField {
                window: MAIN_WINDOW,
                text: "7".into(),
            },
        );
        assert_eq!(app.jump_field_text(), "7");
        // …and Page Down moves the panes: the typed text is dropped and
        // the field mirrors the new page.
        let _task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(
                    cosmic::iced::keyboard::key::Named::PageDown,
                ),
                modifiers: cosmic::iced::keyboard::Modifiers::empty(),
            },
        );
        assert_eq!(
            app.jump_field_text(),
            "4",
            "the landed page, not the typed 7"
        );
        Ok(())
    }

    /// A Ctrl+character key message (task 132's tests): the zoom
    /// hotkeys' presses.
    fn ctrl_char(c: char) -> Message {
        Message::Key {
            window: MAIN_WINDOW,
            key: cosmic::iced::keyboard::Key::Character(c.into()),
            modifiers: cosmic::iced::keyboard::Modifiers::CTRL,
        }
    }

    /// The Ctrl+= hotkey (task 132): one step in from the default zoom,
    /// the header's zoom-in button's operation — the viewport
    /// re-renders at the new scale.
    #[test]
    fn update_key_ctrl_equal_zooms_in_one_step() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        assert_eq!(app.zoom(), ui::DEFAULT_ZOOM, "the default zoom");

        let task = update(&mut app, ctrl_char('='));
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the viewport re-renders at the new scale"
        );
        assert_eq!(app.zoom(), 2.25, "one step up (2.0 + 0.25)");
        Ok(())
    }

    /// The Ctrl+- hotkey (task 132): one step out from the default
    /// zoom, the header's zoom-out button's operation.
    #[test]
    fn update_key_ctrl_minus_zooms_out_one_step() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        assert_eq!(app.zoom(), ui::DEFAULT_ZOOM, "the default zoom");

        let task = update(&mut app, ctrl_char('-'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the viewport re-renders at the new scale"
        );
        assert_eq!(app.zoom(), 1.75, "one step down (2.0 - 0.25)");
        Ok(())
    }

    /// The zoom hotkeys' clamping (task 132): the steps stop at
    /// `MIN_ZOOM` and `MAX_ZOOM` — the step that moves nothing
    /// commands nothing.
    #[test]
    fn update_key_zoom_steps_clamp_at_the_limits() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        // Step out to the bottom clamp: the step that no longer moves
        // the scale commands nothing.
        while iced_test::runtime::task::into_stream(update(&mut app, ctrl_char('-'))).is_some() {}
        assert_eq!(app.zoom(), 0.5, "the bottom clamp (MIN_ZOOM)");
        let task = update(&mut app, ctrl_char('-'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "a step at the clamp asks for nothing"
        );

        // Step in to the top clamp, and stop there.
        while iced_test::runtime::task::into_stream(update(&mut app, ctrl_char('='))).is_some() {}
        assert_eq!(app.zoom(), ui::MAX_ZOOM, "the top clamp");
        let task = update(&mut app, ctrl_char('='));
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "a step at the clamp asks for nothing"
        );
        Ok(())
    }

    /// The Ctrl+0 hotkey (task 132): restores `ZOOM_RESET` (100%) from
    /// any zoom.
    #[test]
    fn update_key_ctrl_zero_resets_the_zoom() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        // From the default zoom...
        let task = update(&mut app, ctrl_char('0'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the viewport re-renders at 100%"
        );
        assert_eq!(app.zoom(), 1.0, "the reset (ZOOM_RESET)");
        // ...and from a stepped zoom.
        let _task = update(&mut app, ctrl_char('='));
        assert_eq!(app.zoom(), 1.25, "one step up");
        let task = update(&mut app, ctrl_char('0'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the viewport re-renders at 100%"
        );
        assert_eq!(app.zoom(), 1.0, "the reset (ZOOM_RESET)");
        Ok(())
    }

    /// The Ctrl+0 hotkey at 100% (task 132): the reset that would not
    /// move the scale does nothing — no command.
    #[test]
    fn update_key_ctrl_zero_at_the_reset_zoom_does_nothing() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        let _task = update(&mut app, ctrl_char('0'));
        assert_eq!(app.zoom(), 1.0, "the reset (ZOOM_RESET)");

        let task = update(&mut app, ctrl_char('0'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the reset at 100% asks for nothing"
        );
        assert_eq!(app.zoom(), 1.0, "the scale never moved");
        Ok(())
    }

    /// An unmodified character key press (task 133's tests): the
    /// letters the hotkeys bind, without Ctrl.
    fn plain_char(c: char) -> Message {
        Message::Key {
            window: MAIN_WINDOW,
            key: cosmic::iced::keyboard::Key::Character(c.into()),
            modifiers: cosmic::iced::keyboard::Modifiers::empty(),
        }
    }

    /// An unmodified named-key press (task 133's tests): F9.
    fn named_key(n: cosmic::iced::keyboard::key::Named) -> Message {
        Message::Key {
            window: MAIN_WINDOW,
            key: cosmic::iced::keyboard::Key::Named(n),
            modifiers: cosmic::iced::keyboard::Modifiers::empty(),
        }
    }

    /// The Ctrl+F hotkey (task 133): opens the search, as the
    /// magnifier does, and focuses its field — no document involved.
    #[test]
    fn update_key_ctrl_f_opens_the_search() {
        let mut app = ui::App::new();
        assert!(!app.search().is_open());

        let task = update(&mut app, ctrl_char('f'));
        assert!(app.search().is_open(), "the search is open");
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the field's focus command"
        );
    }

    /// The Ctrl+F hotkey on an open search (task 133): it keeps the
    /// search open — evince's Ctrl+F never toggles the bar closed —
    /// and re-issues the focus command.
    #[test]
    fn update_key_ctrl_f_on_an_open_search_keeps_it_open() {
        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::SearchToggled {
                window: MAIN_WINDOW,
            },
        );
        assert!(app.search().is_open());

        let task = update(&mut app, ctrl_char('f'));
        assert!(app.search().is_open(), "Ctrl+F does not toggle it closed");
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the focus command is re-issued"
        );
    }

    /// The Ctrl+L hotkey (task 133): focuses the jump-to-page field —
    /// the command is issued even without a document, where the field
    /// is absent and the command finds nothing.
    #[test]
    fn update_key_ctrl_l_focuses_the_jump_field() {
        let mut app = ui::App::new();

        let task = update(&mut app, ctrl_char('l'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the field's focus command"
        );
    }

    /// The F9 hotkey (task 133): toggles the left pane (task 128's
    /// deferred shortcut). The hide commands nothing; the show
    /// commands the panes back (the main pane's remembered offset,
    /// the previews' recentering needs the left viewport this app
    /// never reported).
    #[test]
    fn update_key_f9_toggles_the_left_pane() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
            MAIN_WINDOW,
        );
        assert!(app.left_visible());
        // The main pane settles in: its remembered offset is what the
        // show commands back.
        let _task = update(
            &mut app,
            Message::Scrolled {
                window: MAIN_WINDOW,
                pane: ui::Pane::Main,
                offset: 0.0,
                viewport_height: 500.0,
            },
        );

        // F9 hides the pane: the split collapses, nothing is commanded.
        let task = update(&mut app, named_key(cosmic::iced::keyboard::key::Named::F9));
        assert!(!app.left_visible(), "the pane is hidden");
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "a hide commands nothing"
        );

        // F9 shows it again: the split returns, the main pane is
        // commanded to its offset.
        let task = update(&mut app, named_key(cosmic::iced::keyboard::key::Named::F9));
        assert!(app.left_visible(), "the pane is back");
        assert!(
            iced_test::runtime::task::into_stream(task).is_some(),
            "the show commands the panes back"
        );
        Ok(())
    }

    /// The action hotkeys' exact modifiers (task 133): the letters
    /// without Ctrl and F9 with a modifier held are unbound — they do
    /// nothing.
    #[test]
    fn update_key_unbound_action_presses_do_nothing() {
        let mut app = ui::App::new();

        for message in [plain_char('f'), plain_char('l'), plain_char('o')] {
            let task = update(&mut app, message);
            assert!(
                iced_test::runtime::task::into_stream(task).is_none(),
                "the unmodified letter is unbound"
            );
        }
        assert!(!app.search().is_open(), "the search never opened");
        let task = update(
            &mut app,
            Message::Key {
                window: MAIN_WINDOW,
                key: cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::F9),
                modifiers: cosmic::iced::keyboard::Modifiers::SHIFT,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the modifier-held F9 is unbound"
        );
        assert!(app.left_visible(), "the pane never toggled");
    }

    /// Feed the key subscription (task 130) a single interaction with the
    /// given status, and collect the messages it reports — the pipeline the
    /// runtime runs: the view decides the status (a focused field consumes
    /// its own keys), and the subscription reports the unconsumed events.
    fn key_subscription_messages(
        event: cosmic::iced::Event,
        status: cosmic::iced::event::Status,
    ) -> Vec<Message> {
        use cosmic::iced::runtime::futures::subscription;

        let mut recipes = subscription::into_recipes(key_events());
        assert_eq!(recipes.len(), 1, "the key subscription is a single recipe");
        let stream = recipes.pop().expect("the single recipe").stream(Box::pin(
            cosmic::iced::futures::stream::iter([subscription::Event::Interaction {
                window: cosmic::iced::window::Id::unique(),
                event,
                status,
            }]),
        ));
        cosmic::iced::futures::executor::block_on(cosmic::iced::futures::StreamExt::collect(stream))
    }

    /// A key-press event with `modifiers` held (task 130) — the press half
    /// of a tap: the key plumbing reports only presses.
    fn key_press_event(
        key: cosmic::iced::keyboard::Key,
        modifiers: cosmic::iced::keyboard::Modifiers,
    ) -> cosmic::iced::Event {
        cosmic::iced::Event::Keyboard(cosmic::iced::keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: cosmic::iced::keyboard::key::Physical::Unidentified(
                cosmic::iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: cosmic::iced::keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    /// The key subscription (task 130): an unconsumed press reports
    /// `Message::Key` with the key and the modifiers held.
    #[test]
    fn key_subscription_reports_the_unconsumed_press() {
        let event = key_press_event(
            cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageUp),
            cosmic::iced::keyboard::Modifiers::CTRL,
        );

        let messages = key_subscription_messages(event, cosmic::iced::event::Status::Ignored);
        let [message] = messages.as_slice() else {
            panic!("the unconsumed press reports exactly one message")
        };
        let Message::Key { key, modifiers, .. } = message else {
            panic!("the press reports the key message, got {message:?}")
        };
        assert_eq!(
            key,
            &cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageUp),
            "the key reaches the message"
        );
        assert!(modifiers.control(), "the modifiers reach the message");
    }

    /// The key subscription (task 130): the same press the view consumed —
    /// a focused field kept its key — reports no shortcut.
    #[test]
    fn key_subscription_stays_silent_on_a_consumed_press() {
        let event = key_press_event(
            cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageUp),
            cosmic::iced::keyboard::Modifiers::CTRL,
        );

        assert!(
            key_subscription_messages(event, cosmic::iced::event::Status::Captured).is_empty(),
            "a consumed press reports no shortcut"
        );
    }

    /// The key subscription (task 130): the key's release and the modifier
    /// changes carry no shortcut, consumed or not.
    #[test]
    fn key_subscription_ignores_releases_and_modifier_changes() {
        let release = cosmic::iced::Event::Keyboard(cosmic::iced::keyboard::Event::KeyReleased {
            key: cosmic::iced::keyboard::Key::Named(cosmic::iced::keyboard::key::Named::PageUp),
            modified_key: cosmic::iced::keyboard::Key::Named(
                cosmic::iced::keyboard::key::Named::PageUp,
            ),
            physical_key: cosmic::iced::keyboard::key::Physical::Unidentified(
                cosmic::iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: cosmic::iced::keyboard::Location::Standard,
            modifiers: cosmic::iced::keyboard::Modifiers::CTRL,
        });
        let modifiers_changed =
            cosmic::iced::Event::Keyboard(cosmic::iced::keyboard::Event::ModifiersChanged(
                cosmic::iced::keyboard::Modifiers::CTRL,
            ));

        assert!(
            key_subscription_messages(release, cosmic::iced::event::Status::Ignored).is_empty(),
            "the release reports no shortcut"
        );
        assert!(
            key_subscription_messages(modifiers_changed, cosmic::iced::event::Status::Ignored)
                .is_empty(),
            "the modifier change reports no shortcut"
        );
    }
}
