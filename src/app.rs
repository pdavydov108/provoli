//! The cosmic application (task 101): the message type, the `Application`
//! impl, the boot and update wiring, and the background render task.
//! `main.rs` runs it with `cosmic::app::run`; the UI integration tests
//! (`tests/ui/`) drive the same functions headlessly.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cosmic::ApplicationExt;
use cosmic::iced::futures::{StreamExt, stream};
use cosmic::iced::widget::image::Handle;
use cosmic::iced::widget::operation::{AbsoluteOffset, focus, scroll_to};
use cosmic::iced::{Point, Size, Subscription, Task};
use cosmic::widget::text_editor;

use crate::core;
use crate::ui;

/// A page, a thumbnail, the user's scroll, a clicked thumbnail, the
/// search field, the left pane's mode tab (task 069), the file menu
/// (task 065), the properties popup (task 066), or the file
/// picker's result.
#[derive(Clone, Debug)]
pub enum Message {
    PageRendered {
        index: usize,
        /// The render generation the creating task captured (task
        /// 216): a stamp that no longer matches drops the landing —
        /// the render was queued for a document the reader no longer
        /// shows, and its pixels would land in the new one's slots.
        generation: u64,
        image: Handle,
    },
    /// A page of the open book's rendered view (task 185): the seam's
    /// worker painted page `page` of chapter `unit`. The pair rides
    /// along so a render whose `(unit, page)` the run no longer holds
    /// drops at the arm (task 194) — a chapter switch mid-render leaves
    /// the old run's jobs in flight; their images would land in another
    /// chapter's slots. The generation stamp drops renders queued
    /// before a book switch, which the pair cannot see: chapter 0's
    /// pairs are positionally identical across books (task 216).
    BookPageRendered {
        unit: usize,
        page: usize,
        /// The render generation the creating task captured (task
        /// 216), as `PageRendered`'s — the book-level counterpart of
        /// the pair's chapter-level guard.
        generation: u64,
        image: Handle,
    },
    ThumbnailRendered {
        index: usize,
        /// The render generation the creating task captured (task
        /// 216), as `PageRendered`'s.
        generation: u64,
        image: Handle,
    },
    /// `pane` reports its scroll offset `offset` (in pixels from the top
    /// of its content) and its viewport height — a user scroll, or the
    /// pane's own report when its content or bounds change (a mode
    /// switch, a document change, a window resize, a programmatic
    /// scroll's confirmation).
    Scrolled {
        pane: ui::Pane,
        offset: f32,
        viewport_height: f32,
    },
    /// The user clicked the thumbnail of page `page`, or the outline or
    /// user-bookmark row that points to it: scroll the main pane to that
    /// page.
    ThumbnailClicked { page: usize },
    /// The user clicked a chapter row of the open book's table of
    /// contents (task 179): show that chapter in the main pane, at its
    /// top.
    ChapterClicked { chapter: usize },
    /// The user pressed the search open or close button.
    SearchToggled,
    /// The user typed `query` into the search field: stored, and run
    /// by the settling tick (task 168), not per keystroke.
    QueryChanged { query: String },
    /// The settling tick (task 168): the search field went quiet
    /// between ticks — run the pending query, if any.
    SearchSettle,
    /// The user pressed the search next or previous button.
    SearchStep { step: ui::SearchStep },
    /// The user toggled the search's "Aa" match-case flag (task 071) to
    /// `case_sensitive`: re-run the open query with it.
    SearchCaseToggled { case_sensitive: bool },
    /// One chapter of the open book's search landed (task 206): the
    /// worker's hits for `query`, mapped to the book's overlay frame.
    /// The query and the dispatch's generation ride along so a result
    /// that lands after the field moved on — or after a newer dispatch
    /// superseded it — drops at the arm.
    BookSearched {
        query: String,
        generation: u64,
        hits: Vec<core::search::BookMatch>,
    },
    /// The open book's drag selection landed (task 207): the worker's
    /// slices for the drag — one per page the selection touches. The
    /// dispatch's generation rides along so an answer that lands after
    /// a newer press or dispatch superseded it drops at the arm (the
    /// `BookSearched` pattern).
    BookSelected {
        generation: u64,
        slices: Vec<core::pages::SelectionSlice>,
    },
    /// The user pressed the left pane's mode tab for `mode` (task 069).
    LeftModeChanged { mode: ui::LeftMode },
    /// The user pressed the header's left-pane toggle (task 128): hide
    /// the pane, or show it again at its previous width.
    LeftPaneToggled,
    /// The user pressed the Bookmarks mode's add button (task 070):
    /// record the current page as a bookmark with the default title and
    /// persist it.
    BookmarkAdded,
    /// The user pressed the × on the `index`-th user bookmark row (task
    /// 070) — the storage file's order: remove it from state and persist
    /// it.
    BookmarkRemoved { index: usize },
    /// The user pressed the `index`-th user bookmark row (task 070) —
    /// the storage file's order: navigates to the row's page.
    BookmarkClicked { index: usize },
    /// The user double-pressed the `index`-th user bookmark row (task
    /// 094, the fork's native double-click, task 122): starts editing
    /// the row's title, focused.
    BookmarkDoubleClicked { index: usize },
    /// The user typed `title` into the editing row's field (task 094):
    /// the app keeps the draft, the field renders it.
    BookmarkEditInput { title: String },
    /// The user pressed Enter in the editing row's field (task 094):
    /// save the typed title — trimmed; a blank title is rejected, the
    /// row keeps its title — and persist it; the edit ends either way.
    BookmarkEditSubmitted,
    /// The user pressed Esc while a row was being edited (task 094):
    /// cancel the edit — the title and the store are untouched.
    BookmarkEditCanceled,
    /// The user zoomed the main pane — the View menu's zoom rows
    /// (task 134) or Ctrl+wheel over it.
    Zoom { change: ui::Zoom },
    /// The user typed `text` into the header's jump-to-page field
    /// (task 060; task 102 moved it into the header): the field shows it
    /// until it is submitted or a scroll report makes it mirror the
    /// scroll state again.
    JumpField { text: String },
    /// The user submitted the header's jump-to-page field (task 060;
    /// task 102) with `text`: scroll both panes to the page it names.
    JumpSubmitted { text: String },
    /// The user pressed the File menu's "New window" row (task 137) or
    /// the Ctrl+Shift+N hotkey: spawn the independent `provoli`
    /// process that will own the new window — its own state, its own
    /// exit.
    NewWindowRequested,
    /// The user pressed the file menu's "Open file…" entry (task 065):
    /// pick a file.
    OpenFile,
    /// The user pressed the file menu's "Document properties…" entry
    /// (task 066): open the properties popup.
    DocumentProperties,
    /// The user pressed anywhere while the properties popup is open
    /// (task 066) — its backdrop catches the press: close it.
    PropertiesClosed,
    /// The user pressed the Help menu's "About provoli…" entry (task
    /// 153): open the About panel.
    About,
    /// The user pressed anywhere while the About panel is open (task
    /// 153) — its backdrop catches the press: close it.
    AboutClosed,
    /// The user opened the chat settings dialog (task 158): the chat
    /// panel's entry point (task 159 hangs off it) reports it — the
    /// dialog edits the base URL, the model, and the API key's store.
    ChatSettings,
    /// The user typed `text` into the chat settings dialog's base URL
    /// field (task 158): the app keeps the draft, the field renders it.
    ChatBaseUrlChanged { text: String },
    /// The user typed `text` into the chat settings dialog's model
    /// field (task 158).
    ChatModelChanged { text: String },
    /// The user typed `text` into the chat settings dialog's key field
    /// (task 158): blank keeps the stored key.
    ChatKeyChanged { text: String },
    /// The user pressed the chat settings dialog's Save (task 158):
    /// commit the settings, store a typed key, close.
    ChatSettingsSaved,
    /// The user pressed the chat settings dialog's Forget key (task
    /// 158): remove the stored key; the dialog stays open.
    ChatKeyForgotten,
    /// The user pressed anywhere while the chat settings dialog is
    /// open (task 158) — its backdrop catches the press: close it.
    ChatSettingsClosed,
    /// The user opened or closed the chat panel (task 159): the header
    /// menu's row — the panel is the session's chat overlay.
    ChatPanelToggled,
    /// The user pressed the chat panel's × (task 159): close it; the
    /// history survives.
    ChatPanelClosed,
    /// The user edited the chat panel's input field (task 175): the
    /// field reports every edit as an [`Action`](text_editor::Action);
    /// the app applies it to the content it owns — the field renders
    /// that content, and the only other writer is the wholesale
    /// install (the quote action's draft replacement).
    ChatEdit { action: text_editor::Action },
    /// The user pressed the chat panel's Send (task 159): the typed
    /// turn joins the history and the seam's request goes out.
    ChatSend,
    /// The user flipped the chat panel's "include current page" toggle
    /// (task 159).
    ChatIncludePageToggled,
    /// The seam's reply to the chat's send (task 159): `Ok` is the
    /// reply's text, `Err` the displayable failure — the panel shows
    /// the assistant's turn or the error row. `generation` (task 165)
    /// marks the conversation the send belonged to; a reply from a
    /// swapped-out document is dropped.
    ChatReplyArrived {
        generation: u64,
        result: Result<String, String>,
    },
    /// The user clicked a link in the assistant's markdown reply (task
    /// 166): open `uri` in the default browser.
    ChatLinkClicked { uri: String },
    /// The user chose a file to open — the picker returned `path`, or they
    /// pressed a recent-files entry: open it, replacing the loaded document.
    FileChosen { path: PathBuf },
    /// The user pressed the header File menu's `index`-th recent entry
    /// (task 102): the menu's actions must be `Copy`, so the entry is
    /// referenced by its index in the recents list as displayed; the app
    /// resolves it against that list.
    RecentOpened { index: usize },
    /// The user cancelled the file picker.
    FilePickerCancelled,
    /// The user pressed the open-failure banner's × (task 188):
    /// dismisses the notice; the app stays as it is.
    OpenFailureDismissed,
    /// The window reports its size (task 063): update the stored window
    /// layout; the debounced save persists it.
    WindowResized { size: Size },
    /// The window reports its position (task 063): update the stored window
    /// layout; the debounced save persists it.
    WindowMoved { position: Point },
    /// A window opened (task 177): ask the runtime for its scale factor —
    /// the initial density, which the compositor may never report as a
    /// `Rescaled` event. The query's answer is [`Message::ScaleFactor`].
    WindowOpened { id: cosmic::iced::window::Id },
    /// The window's scale factor (task 177): the display density moved —
    /// the `Opened` query's answer, or the compositor's `Rescaled`. The
    /// rasters re-render at the factor times the logical scales; the
    /// layout stays in logical space.
    ScaleFactor(f32),
    /// The user dragged the pane divider (task 064): the grid reports the
    /// split's new ratio; the app moves the split to it and persists the
    /// resulting left-pane width.
    PaneResized(cosmic::iced::widget::pane_grid::ResizeEvent),
    /// The debounced-save tick fired (task 063): persist the layout state if
    /// it changed.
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
    /// navigation, task 132's zoom, task 133's actions, task 137's
    /// new window) match it.
    Key {
        key: cosmic::iced::keyboard::Key,
        modifiers: cosmic::iced::keyboard::Modifiers,
    },
    /// A press over the main pane's pages (task 169): the page under
    /// the cursor (`None` off every page) and the point in the page's
    /// pixel space — the selection wrapper's press.
    SelectionPress { page: Option<usize>, point: Point },
    /// A drag over the main pane's pages (task 169), as the press: the
    /// selection wrapper's drag movement.
    SelectionDrag { page: Option<usize>, point: Point },
    /// A double-press over the main pane's pages (task 170), as the
    /// press: the selection wrapper's double-press, selecting the word
    /// under the cursor.
    SelectionWord { page: Option<usize>, point: Point },
    /// A right-press over the main pane's pages (task 172): the page
    /// under the cursor (`None` off every page), the point in the
    /// page's pixel space, and the cursor's content-space position —
    /// the selection wrapper's report; the state opens the selection's
    /// context menu at the position when the press is over the
    /// selection's rects, and closes it otherwise.
    SelectionContextMenu {
        page: Option<usize>,
        point: Point,
        at: Point,
    },
    /// The selection's context menu closed (task 172): the backdrop's
    /// press or the Copy item's pick — both report the same close.
    ContextMenuClosed,
    /// The user quoted the selection into the chat draft (task 173):
    /// the menu row's and the Ctrl+Shift+Q hotkey's message — the arm
    /// appends the quote to the draft and opens the panel when closed.
    QuoteSelection,
    /// The cosmic header's surface channel (task 102): the header's menu
    /// bar reports its responsive state through it; the message is
    /// re-emitted as `cosmic::Action::Surface` for the runtime to
    /// intercept (the pinned libcosmic's own examples handle it the same
    /// way).
    Surface(cosmic::surface::Action<Message>),
}

/// How often the debounced save runs (task 063): a resize or a zoom marks the
/// state dirty, and the next tick after that writes it — so a layout change
/// is persisted within about half a second, and a drag's many resize events
/// batch into one write.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// How often the search's settling tick runs (task 168): the typed
/// query lands two ticks after the last keystroke — the first tick
/// clears the "changed since the last tick" flag, the second runs the
/// query — so a fast typist's many keystrokes batch into one search.
const SEARCH_SETTLE_INTERVAL: Duration = Duration::from_millis(150);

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
/// state travels the `Surface` channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeaderAction {
    /// The "New window" entry (task 137): spawn the independent
    /// process for the new window. No payload — spawning a process
    /// targets no window.
    NewWindow,
    /// The "Open file…" entry: pick a file.
    OpenFile,
    /// The `index`-th recent entry: open it (its path, as displayed).
    Recent(usize),
    /// The "Document properties…" entry: open the properties popup.
    DocumentProperties,
    /// The "Chat panel" entry (task 159): open or close the chat
    /// panel — the session's chat overlay.
    Chat,
    /// The "Quote selection" entry (task 173): quote the current
    /// selection into the chat draft — disabled while no selection is
    /// open, the row carrying the action either way.
    Quote,
    /// The Help menu's "About provoli…" entry (task 153): open the
    /// build-info panel.
    About,
    /// A zoom row (task 099 moved them into the menu; task 134's
    /// View menu).
    Zoom(ui::Zoom),
}

impl cosmic::widget::menu::Action for HeaderAction {
    type Message = Message;

    fn message(&self) -> Message {
        match self {
            HeaderAction::NewWindow => Message::NewWindowRequested,
            HeaderAction::OpenFile => Message::OpenFile,
            HeaderAction::Recent(index) => Message::RecentOpened { index: *index },
            HeaderAction::DocumentProperties => Message::DocumentProperties,
            HeaderAction::Chat => Message::ChatPanelToggled,
            HeaderAction::Quote => Message::QuoteSelection,
            HeaderAction::About => Message::About,
            HeaderAction::Zoom(change) => Message::Zoom { change: *change },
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

/// The header menus' items (task 102; the View menu, task 134; the
/// Help menu, task 153): the File menu — "Open file…", "New window"
/// (task 137; behind "Open file…" since task 144), the recent files
/// (newest first) in a "Recents" folder that opens on cursor hover,
/// and — while a document is open — "Document properties…" (task
/// 066) — then the chat panel's row (task 159) and the "Quote
/// selection" row (task 173, disabled while no selection is open) —
/// then the View menu, the zoom rows moved out of the File menu
/// (task 099) — then the Help menu, the "About provoli…" row
/// (task 153). Task 101's in-content rows, now typed on the header's
/// [`HeaderAction`]; the widget's own `Item`s give the rows the menu's
/// geometry, icons, and middle-ellipsis for free.
fn header_menu_items(
    app: &ui::App,
) -> Vec<(
    String,
    Vec<cosmic::widget::menu::Item<HeaderAction, String>>,
)> {
    use cosmic::widget::menu::Item;

    let mut file = vec![
        Item::Button(
            ui::menu_bar::OPEN_FILE_TEXT.into(),
            None,
            HeaderAction::OpenFile,
        ),
        // The New window row (task 137; behind "Open file…" since
        // task 144): always present — spawning an empty window needs
        // no document and no state.
        Item::Button(
            ui::menu_bar::NEW_WINDOW_TEXT.into(),
            None,
            HeaderAction::NewWindow,
        ),
    ];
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
                        HeaderAction::Recent(index),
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
            HeaderAction::DocumentProperties,
        ));
    }
    // The chat panel's row (task 159): always present — the panel is
    // the session's chat, with or without a document.
    file.push(Item::Divider);
    file.push(Item::Button(
        ui::menu_bar::CHAT_PANEL_TEXT.into(),
        None,
        HeaderAction::Chat,
    ));
    // The quote row (task 173): quotes the selection into the chat
    // draft. Disabled while no selection is open — there is nothing to
    // quote then; the row keeps its place and its hotkey display.
    if app.selection().is_some() {
        file.push(Item::Button(
            ui::menu_bar::QUOTE_SELECTION_TEXT.into(),
            None,
            HeaderAction::Quote,
        ));
    } else {
        file.push(Item::ButtonDisabled(
            ui::menu_bar::QUOTE_SELECTION_TEXT.into(),
            None,
            HeaderAction::Quote,
        ));
    }
    // The View menu (task 134): the zoom rows, moved out of the File
    // menu — always present.
    let view = vec![
        Item::Button(
            ui::menu_bar::ZOOM_IN_TEXT.into(),
            None,
            HeaderAction::Zoom(ui::Zoom::In),
        ),
        Item::Button(
            ui::menu_bar::ZOOM_OUT_TEXT.into(),
            None,
            HeaderAction::Zoom(ui::Zoom::Out),
        ),
        Item::Button(
            ui::menu_bar::ZOOM_RESET_TEXT.into(),
            None,
            HeaderAction::Zoom(ui::Zoom::Reset),
        ),
    ];
    // The Help menu (task 153): the About row — always present; the
    // build facts need no document and no state.
    let help = vec![Item::Button(
        ui::menu_bar::ABOUT_TEXT.into(),
        None,
        HeaderAction::About,
    )];
    vec![
        (ui::menu_bar::FILE_MENU_LABEL.into(), file),
        (ui::menu_bar::VIEW_MENU_LABEL.into(), view),
        (ui::menu_bar::HELP_MENU_LABEL.into(), help),
    ]
}

/// The header menus' key bindings (task 135): the hotkeys that have a
/// menu row, mapped to their row's action — the widget renders each
/// row's binding (its `KeyBind`'s display, "Ctrl + O" et al)
/// right-aligned, the identical path COSMIC Files' menus use. The
/// hotkeys are `key_pressed`' (tasks 131–133) as the user presses them
/// (`Character` keys, exactly Ctrl — the New window binding, task
/// 137, and the quote binding, task 173, exactly Ctrl+Shift); the ones
/// without a menu row (Ctrl+F / Ctrl+L / F9) have no entry.
fn header_key_binds() -> std::collections::HashMap<cosmic::widget::menu::KeyBind, HeaderAction> {
    use cosmic::iced::keyboard::Key;
    use cosmic::widget::menu::key_bind::Modifier;

    let ctrl = |key: Key| cosmic::widget::menu::KeyBind {
        modifiers: vec![Modifier::Ctrl],
        key,
    };
    [
        // The vec's order is the label's (task 135): "Ctrl + Shift + N".
        (
            cosmic::widget::menu::KeyBind {
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
                key: Key::Character("n".into()),
            },
            HeaderAction::NewWindow,
        ),
        // The quote row's binding (task 173): "Ctrl + Shift + Q",
        // exactly Ctrl+Shift — the New window binding's shape.
        (
            cosmic::widget::menu::KeyBind {
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
                key: Key::Character("q".into()),
            },
            HeaderAction::Quote,
        ),
        (ctrl(Key::Character("o".into())), HeaderAction::OpenFile),
        (
            ctrl(Key::Character("=".into())),
            HeaderAction::Zoom(ui::Zoom::In),
        ),
        (
            ctrl(Key::Character("-".into())),
            HeaderAction::Zoom(ui::Zoom::Out),
        ),
        (
            ctrl(Key::Character("0".into())),
            HeaderAction::Zoom(ui::Zoom::Reset),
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
fn left_pane_toggle(visible: bool) -> cosmic::Element<'static, Message> {
    let icon = if visible {
        "navbar-open-symbolic"
    } else {
        "navbar-closed-symbolic"
    };
    cosmic::widget::button::icon(cosmic::widget::icon::from_name(icon))
        .id(left_pane_toggle_id())
        .on_press(Message::LeftPaneToggled)
        .class(cosmic::theme::Button::NavToggle)
        .padding([8, 16])
        .into()
}

/// The header's start elements (task 102; task 118): the left-pane
/// toggle (task 128), then the File, View and Help menus (tasks 134,
/// 153), with their rows' hotkeys shown right-aligned (task 135). The
/// `Application` impl and the tests' frame compositor
/// (`harness::frame_simulator`) build them from here, the one place.
/// The tests pass a default core: the menu bar's responsive state (its
/// collapse) is tracked in the real core by the runtime and is empty
/// here, so the bar renders expanded.
pub fn header_start<'a>(core: &cosmic::Core, app: &ui::App) -> Vec<cosmic::Element<'a, Message>> {
    use cosmic::widget::menu::ItemWidth;

    let key_binds = header_key_binds();
    vec![
        left_pane_toggle(app.left_visible()),
        cosmic::widget::responsive_menu_bar()
            .item_width(ItemWidth::Uniform(ui::menu_bar::FILE_MENU_WIDTH))
            .into_element(
                core,
                &key_binds,
                menu_bar_id(),
                Message::Surface,
                header_menu_items(app),
            ),
    ]
}

/// The header's end elements (task 102; task 118): the search's
/// magnifier — or, while open, the field with its "Aa" ‹ › × — and the
/// jump-to-page field. The `Application` impl and the tests' frame
/// compositor build them from here, the one place.
pub fn header_end(app: &ui::App) -> Vec<cosmic::Element<'_, Message>> {
    ui::menu_bar::header_end(
        app,
        || Message::SearchToggled,
        |query| Message::QueryChanged { query },
        |step| Message::SearchStep { step },
        |case_sensitive| Message::SearchCaseToggled { case_sensitive },
        |text| Message::JumpField { text },
        |text| Message::JumpSubmitted { text },
    )
}

/// The cosmic application (task 101): the COSMIC core, and the app state
/// it drives. The UI integration tests keep driving the state through
/// `boot_with`/`update`/`view` directly.
pub struct App {
    core: cosmic::Core,
    inner: ui::App,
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
        let (inner, task) = match flags.path {
            Some(path) => boot_with(&path),
            None => empty_app(),
        };
        (Self { core, inner }, task.map(cosmic::Action::App))
    }

    fn update(&mut self, message: Message) -> cosmic::app::Task<Message> {
        if let Message::Surface(action) = message {
            // The header's surface channel (task 102): the runtime
            // intercepts it — the menu bar's responsive state is tracked
            // there, not in the app.
            return cosmic::task::message(cosmic::Action::Surface(action));
        }
        let task = update(&mut self.inner, message);
        // Both titles follow the open document: the OS window title
        // (task 084) and the header bar's centered title (task 109) —
        // separate fields the runtime does not sync, so set them from
        // the same string (the clone because each setter takes
        // ownership).
        let title = self.inner.window_title();
        self.set_header_title(title.clone());
        // The `wayland` feature pulls in `multi-window`, whose setter
        // takes a window id — the main window's.
        let title_task = self
            .core()
            .main_window_id()
            .map(|id| self.set_window_title(title, id))
            .unwrap_or_else(cosmic::app::Task::none);
        Task::batch([task.map(cosmic::Action::App), title_task])
    }

    fn subscription(&self) -> Subscription<Message> {
        subscription(&self.inner)
    }

    fn view(&self) -> cosmic::Element<'_, Message> {
        view(&self.inner)
    }

    /// The COSMIC header's start region (task 102; task 118): the
    /// left-pane toggle (task 128), then the File, View and Help menus
    /// (tasks 134, 153), with their rows' hotkeys shown right-aligned
    /// (task 135) — the in-content bar of task 101, now hosted by the
    /// real header. The menus publish their [`HeaderAction`]s as app
    /// messages directly; the `Surface` channel carries only their
    /// responsive state.
    fn header_start(&self) -> Vec<cosmic::Element<'_, Message>> {
        header_start(self.core(), &self.inner)
    }

    /// The COSMIC header's end region (task 102; task 118): the
    /// search's magnifier — or, while open, the field with its "Aa" ‹ ›
    /// × — and the jump-to-page field, at the header's right end (task
    /// 100's convention, now the header's own).
    fn header_end(&self) -> Vec<cosmic::Element<'_, Message>> {
        header_end(&self.inner)
    }
}

/// The app with no document: the recent-files list loaded for display, the
/// layout state loaded, the chat settings loaded, and the file menu's
/// "Open file…" entry the way in.
fn empty_app() -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    app.load_recents(&store_file("recents", core::recents::default_file()));
    app.load_state(&store_file("state", core::state::default_file()));
    app.load_chat_settings(&store_file("chat", core::chat::default_file()));
    (app, Task::none())
}

/// Open the document at `path` and, on success, prepare the app for it.
/// On open error, report it ([`fail_open`]) and leave the app empty but
/// usable. The format
/// dispatch (task 179): an `.epub` opens through the book seam
/// ([`boot_book`]), anything else through the PDF one.
pub fn boot_with(path: &Path) -> (ui::App, Task<Message>) {
    if is_epub(path) {
        return boot_book(path);
    }
    match core::open::open_document(path) {
        Ok(document) => load_document(Arc::new(document), path),
        Err(e) => {
            let (mut app, task) = empty_app();
            fail_open(&mut app, path, &e);
            (app, task)
        }
    }
}

/// Boot with the EPUB at `path` (tasks 179, 185): the book seam's
/// counterpart of [`boot_with`]'s PDF path — open, load, and record
/// like [`load_book`]. An open error reports through [`fail_open`] and
/// leaves the app empty but usable, like the PDF path's.
fn boot_book(path: &Path) -> (ui::App, Task<Message>) {
    match open_book_halves(path) {
        Ok((book, source)) => load_book(book, path, source),
        Err(e) => {
            let (mut app, task) = empty_app();
            fail_open(&mut app, path, &e);
            (app, task)
        }
    }
}

/// Opens the book's two halves (task 185): the text seam
/// ([`core::epub::open_book`]) for the TOC and the chapters' metadata,
/// and the render seam ([`BlitzPageSource`][1]) for the pages — the
/// same file opened twice, the text half for reading and the render
/// half for painting. Either half failing fails the open; the error
/// reports to the caller (task 188), which raises the banner and keeps
/// its established shape (an empty app, or the document that was
/// open).
///
/// [1]: crate::core::pages::BlitzPageSource
fn open_book_halves(
    path: &Path,
) -> Result<(Arc<core::epub::Book>, Arc<dyn core::pages::PageSource>), core::pages::PageError> {
    let result: Result<_, core::pages::PageError> = core::epub::open_book(path)
        .map_err(core::pages::PageError::from)
        .and_then(|book| core::pages::BlitzPageSource::open(path).map(|source| (book, source)));
    match result {
        Ok((book, source)) => Ok((Arc::new(book), Arc::new(source))),
        Err(e) => Err(e),
    }
}

/// Reports a failed open (task 188): the log every failure arm always
/// emitted, plus the open-failure banner's message — the path and the
/// error — raised over whatever the app shows. The notice is
/// dismissible and the app stays usable, like the open's own shape:
/// the failed file replaces nothing.
fn fail_open(app: &mut ui::App, path: &Path, e: &impl std::fmt::Display) {
    tracing::error!(%e, "failed to open document");
    // The open errors' `Display` carries its own wrapper — "failed to
    // open document:" for a PDF's (src/core/open.rs), "failed to open
    // EPUB:" for a book's (src/core/epub.rs) — which the log line
    // above already says; the banner names the path and the reason,
    // not the wrapper twice (task 201, task 202). A reason without a
    // wrapper reads through untouched.
    let text = e.to_string();
    let reason = text
        .strip_prefix("failed to open document: ")
        .or_else(|| text.strip_prefix("failed to open EPUB: "))
        .unwrap_or(text.as_str());
    app.report_open_failure(format!("Could not open {}: {reason}", path.display()));
}

/// Whether `path` names an EPUB (task 179): the `.epub` extension,
/// case-insensitive — the format dispatch's only test. The extension is
/// all there is to go by: a mislabeled file fails the open, and the
/// error paths log and stay usable.
fn is_epub(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
}

/// The store `name`'s file (recents — every open records here and
/// startup loads the list for display; state, task 063 — startup
/// loads it, layout changes are saved into it, debounced; bookmarks,
/// task 070 — every open loads its list, the Bookmarks mode's add and
/// × write into it; chat, task 158 — startup loads it, the settings
/// dialog's Save writes into it): the user's default file in
/// production, a per-process temp file under test (tests must not
/// touch the real `$HOME`).
fn store_file(name: &str, default: PathBuf) -> PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("provoli-{name}-{}.yaml", std::process::id()))
    } else {
        default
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
    let window = core::state::load(&store_file("state", core::state::default_file())).window;
    Size::new(window.size.0 as f32, window.size.1 as f32)
}

/// The app's subscriptions (task 063): the window's resize and move events
/// update the stored window layout, a periodic tick drives the debounced
/// save, the key-capture stream reports the app-level shortcut presses
/// (task 130), and while the search field is open its settling tick
/// (task 168) reports the typing's quiet. The `Application::subscription`
/// impl wires it into the runtime.
pub(crate) fn subscription(app: &ui::App) -> Subscription<Message> {
    let mut subscriptions = vec![
        cosmic::iced::window::events().filter_map(|(id, event)| match event {
            cosmic::iced::window::Event::Resized(size) => Some(Message::WindowResized { size }),
            cosmic::iced::window::Event::Moved(position) => Some(Message::WindowMoved { position }),
            // Task 177: the window's first report asks for its scale
            // factor — the initial density, which the compositor may
            // never report as a `Rescaled` (integer scaling, X11) —
            // and later `Rescaled`s carry the factor's changes (a
            // monitor move). The runtime registers the window before it
            // pushes `Opened`, so the query always resolves.
            cosmic::iced::window::Event::Opened { .. } => Some(Message::WindowOpened { id }),
            cosmic::iced::window::Event::Rescaled(factor) => Some(Message::ScaleFactor(factor)),
            _ => None,
        }),
        cosmic::iced::time::every(SAVE_INTERVAL).map(|_| Message::SaveDue),
        key_events(),
    ];
    // The search's settling tick (task 168), only while the field is
    // open: a closed field has nothing to settle, and the tick would
    // wake the app for nothing.
    if app.search().is_open() {
        subscriptions
            .push(cosmic::iced::time::every(SEARCH_SETTLE_INTERVAL).map(|_| Message::SearchSettle));
    }
    Subscription::batch(subscriptions)
}

/// The key-capture stream for the app-level shortcuts (task 130;
/// M13's hotkeys, tasks 131–133, and task 137's new-window key route
/// through it): the fork's
/// `keyboard::listen` reports only the key presses the view's widgets
/// left unconsumed (`Status::Ignored`), so while a header text field is
/// focused the field keeps its own keys — typing, Enter, arrows — and
/// they reach no shortcut. The same unconsumed-keys contract the fork's
/// own `keyboard_nav` subscription (the runner's Ctrl+F, Esc, Tab) runs
/// on. `tests/ui` feeds its recipe the simulator's statuses directly.
pub fn key_events() -> Subscription<Message> {
    cosmic::iced::keyboard::listen().filter_map(key_message)
}

/// The key press to the app's key message (task 130): only `KeyPressed`
/// — the key's release and the modifier changes carry no shortcut.
fn key_message(event: cosmic::iced::keyboard::Event) -> Option<Message> {
    match event {
        cosmic::iced::keyboard::Event::KeyPressed { key, modifiers, .. } => {
            Some(Message::Key { key, modifiers })
        }
        _ => None,
    }
}

/// Ask the user to pick a file, on a background thread: rfd's picker
/// blocks that thread until the user acts, so iced's event loop never
/// blocks, and the result reaches `update` as `FileChosen` or
/// `FilePickerCancelled`.
fn open_file_picker() -> Task<Message> {
    let (sender, receiver) = cosmic::iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let path = rfd::FileDialog::new().pick_file();
        let _ = sender.send(path);
    });
    Task::perform(receiver, |picked| match picked {
        Ok(Some(path)) => Message::FileChosen { path },
        // The user cancelled the picker, or the channel broke: nothing
        // to open.
        Ok(None) | Err(_) => Message::FilePickerCancelled,
    })
}

/// The "New window" action (task 137): spawn the independent
/// `provoli` process that will own the new window — its own state, its
/// own exit (the process model, `memory/decisions.md`). One crash
/// never takes the other windows down.
fn new_window_requested() -> Task<Message> {
    spawn_new_window(new_window_command())
}

/// Attempt to spawn the given command (the new window's process — or a
/// test's stand-in): a spawn failure, the binary gone, is logged and
/// nothing more — a failed "New window" press never takes the app
/// down.
fn spawn_new_window(mut command: std::process::Command) -> Task<Message> {
    match command.spawn() {
        Ok(_) => Task::none(),
        Err(error) => {
            tracing::error!(%error, "failed to spawn the new window's process");
            Task::none()
        }
    }
}

/// The new window's process command (task 137): the current
/// executable, no arguments — the child boots exactly as a shell
/// launch does (task 101): empty, the same recents and state file,
/// the stored window size. Total by construction: an empty program
/// fails the spawn, which is logged — this function never panics.
fn new_window_command() -> std::process::Command {
    std::process::Command::new(std::env::args().next().unwrap_or_default())
}

/// Open the file `path` the picker returned, replacing the loaded
/// document on success; on open error, report it ([`fail_open`]) and
/// leave the current document untouched. The format dispatch (task
/// 179): an `.epub` opens
/// through the book seam ([`open_book_chosen`]), anything else through
/// the PDF one.
fn open_chosen(app: &mut ui::App, path: PathBuf) -> Task<Message> {
    if is_epub(&path) {
        return open_book_chosen(app, path);
    }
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
            // The document's content fingerprint (tasks 155, 156): the
            // stores' identity for it, so a relocated file keeps its
            // entries — the recents record and the bookmarks load
            // below both re-key on it.
            let fingerprint =
                core::fingerprint::fingerprint(&path, document.page_count().unwrap_or(0));
            // Record the open in the recent-files list (task 022): the core
            // moves it to the front, drops duplicates, keeps the top 5, and
            // persists it.
            app.record_recent(
                &store_file("recents", core::recents::default_file()),
                &key,
                fingerprint.as_deref(),
            );
            // Load the document's user bookmarks (task 070): the Bookmarks
            // mode lists them, and its add and × persist here.
            app.load_user_bookmarks(
                &store_file("bookmarks", core::user_bookmarks::default_file()),
                &key,
                fingerprint.as_deref(),
            );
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
                first_render(app, document),
                scroll_main_and_left(0.0, Some(0.0)),
            ])
        }
        Err(e) => {
            fail_open(app, &path, &e);
            Task::none()
        }
    }
}

/// The book's store handling, shared by the picker's and the boot's
/// book paths (task 182): records the open in the recent-files list
/// (task 022) and loads the book's user bookmarks (task 198), keyed
/// by the book's canonical path (task 096), like the PDF path's, and
/// identified by the book's content fingerprint (tasks 155, 156) —
/// the chapter count stands in for the page count the fingerprint was
/// built around. The bookmarks load is the book path's counterpart
/// of the document path's (task 070): the Bookmarks mode lists them,
/// and its add and × persist here — and it sets the state's
/// `document_fingerprint`, the identity the add arm's writes carry.
fn book_stores(app: &mut ui::App, path: &Path, book: &core::epub::Book) {
    let key = document_key(path);
    let fingerprint = core::fingerprint::fingerprint(path, book.chapters().len());
    app.record_recent(
        &store_file("recents", core::recents::default_file()),
        &key,
        fingerprint.as_deref(),
    );
    app.load_user_bookmarks(
        &store_file("bookmarks", core::user_bookmarks::default_file()),
        &key,
        fingerprint.as_deref(),
    );
}

/// The picker's EPUB (tasks 179, 185): [`open_chosen`]'s book path —
/// load the book, take its store handling like the PDF path's
/// (recents and bookmarks, task 198), render the first chapter's
/// pages, and command both panes to the top. The stale-offset
/// reasoning is `open_chosen`'s; the left command targets the
/// Chapters scrollable, the one a book opens in. An open error reports
/// through [`fail_open`] and leaves the current document untouched,
/// like the PDF path's.
fn open_book_chosen(app: &mut ui::App, path: PathBuf) -> Task<Message> {
    let (book, source) = match open_book_halves(&path) {
        Ok(halves) => halves,
        Err(e) => {
            fail_open(app, &path, &e);
            return Task::none();
        }
    };
    // Shared: `App` keeps the book for the book view. `load_book`
    // also records the outgoing file's layout under its path and
    // restores this book's stored layout (task 063).
    app.load_book(Arc::clone(&book), &path, source);
    book_stores(app, &path, &book);
    // The book's pages (task 185): render the chapter's top, and both
    // panes to the top — the main pane on the book's first chapter,
    // the left pane on the top of the Chapters list.
    let renders = book_first_render(app);
    Task::batch(vec![
        renders,
        command_scroll(ui::Pane::Main.id(), 0.0),
        command_scroll(ui::LeftMode::Chapters.id(), 0.0),
    ])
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
/// viewports left behind — but only while the stamp matches the
/// current render generation (task 216): a render queued for an
/// earlier document would paint the new one's slots.
fn page_rendered(app: &mut ui::App, index: usize, generation: u64, image: Handle) -> Task<Message> {
    if generation != app.render_generation() {
        return Task::none();
    }
    app.complete_page(index, image);
    // The render can land after the user scrolled past its page
    // (task 057): evict what the viewports left behind.
    app.evict_offscreen();
    Task::none()
}

/// The `BookPageRendered` arm (tasks 185, 194, 216): store the book's
/// page — but only while the stamp matches the current render
/// generation and the run still holds the image's `(unit, page)` pair.
/// The stamp drops renders queued for another book: a book-to-book
/// switch re-prepares chapter 0's slots positionally identically, and
/// the pair guard cannot see the swap. A chapter switch mid-render
/// re-prepares the slots for the new run: the pair is no longer in it,
/// and landing the image would paint another chapter's page. The
/// stale image drops; the new run's own render task fills its slots.
/// The pair's slot is the run's index — the column's read path.
fn book_page_rendered(
    app: &mut ui::App,
    unit: usize,
    page: usize,
    generation: u64,
    image: Handle,
) -> Task<Message> {
    if generation != app.render_generation() {
        return Task::none();
    }
    let slot = app
        .book_run()
        .iter()
        .position(|&(u, p)| u == unit && p == page);
    if let Some(slot) = slot {
        app.complete_page(slot, image);
        // The render can land after the user scrolled past its page
        // (task 057): evict what the viewports left behind.
        app.evict_offscreen();
    }
    Task::none()
}

/// The `ThumbnailRendered` arm: store the thumbnail, evicting what
/// the viewports left behind — with the generation guard as
/// [`page_rendered`]'s (task 216).
fn thumbnail_rendered(
    app: &mut ui::App,
    index: usize,
    generation: u64,
    image: Handle,
) -> Task<Message> {
    if generation != app.render_generation() {
        return Task::none();
    }
    app.complete_thumbnail(index, image);
    app.evict_offscreen();
    Task::none()
}

/// The `Scrolled` arm: sync the panes to the report, request the
/// pages the reporting pane newly needs, and — when the run's head
/// grew under the report (task 197) — command the main pane back to
/// where its content was.
fn scrolled(app: &mut ui::App, pane: ui::Pane, offset: f32, viewport_height: f32) -> Task<Message> {
    // The report's consequences (task 056): the panes' sync, the pages
    // the reporting pane newly needs rendered, and the head growth's
    // correction (task 197).
    let (sync, pages, correction) = app.on_scrolled(pane, offset, viewport_height).into_parts();
    // The report settled the pane's position: what the viewports
    // left behind is evicted (task 057).
    app.evict_offscreen();
    let task = scrolled_task(app, pane, sync, pages);
    match correction {
        // The prepended chapters pushed the reader's content down:
        // command the pane back to where it was (task 197). The
        // command is raw — iced clamps it — and the state's mark
        // swallows the confirmation it settles on.
        Some(correction) => {
            Task::batch(vec![command_scroll(ui::Pane::Main.id(), correction), task])
        }
        None => task,
    }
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

/// The `ChapterClicked` arm (tasks 179, 185, 197): show the clicked
/// chapter in the main pane — `select_chapter` lands on the chapter's
/// first slot (within the run when it spans it, re-origining with the
/// buffer chapter when the click goes beyond it), the pane is
/// commanded to the landing, and the pages render from there (the
/// pane's first report refines the range).
fn chapter_clicked(app: &mut ui::App, chapter: usize) -> Task<Message> {
    match app.select_chapter(chapter) {
        // Command the main pane to the landing.
        Some(offset) => {
            let pages = app.request_rendering(ui::Pane::Main, offset, None);
            Task::batch(vec![
                command_scroll(ui::Pane::Main.id(), offset),
                book_render(app, pages).unwrap_or(Task::none()),
            ])
        }
        // The chapter is out of range (or the book has none): nothing
        // to do.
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

/// The `QueryChanged` arm: store the field's new text (task 168) —
/// the search runs on the settling tick, not per keystroke.
fn query_changed(app: &mut ui::App, query: String) -> Task<Message> {
    app.on_query(&query);
    Task::none()
}

/// The `SearchSettle` arm (tasks 168, 206): the field went quiet
/// between ticks — run the pending query if the state says it is still
/// pending. A document's search runs inline; a book's is dispatched
/// here — the state marks the query dispatched — the per-chapter jobs
/// running on the render worker. The tick is subscribed only while the
/// field is open; the state's closed-field guard covers a tick in
/// flight across a close.
fn search_settled(app: &mut ui::App) -> Task<Message> {
    if app.settle_search() {
        book_search(app)
    } else {
        Task::none()
    }
}

/// The `SearchStep` arm: step through the results, scrolling both
/// panes to the result.
fn search_step(app: &mut ui::App, step: ui::SearchStep) -> Task<Message> {
    let Some((main_top, left_top)) = app.on_search_step(step == ui::SearchStep::Next) else {
        // Nothing to step to: closed, no matches, or unprepared page.
        return Task::none();
    };
    // Both panes land on the result's page (the left command is
    // absent while the left pane shows another mode, task 069);
    // their confirmation reports request the renders.
    let scroll = scroll_main_and_left(main_top, left_top);
    if !app.has_book() {
        return scroll;
    }
    // The book's landing (task 206): a re-origin just prepared fresh
    // slots, so the landed pages render from there — the chapter
    // click's shape, the pane's first report refining the range.
    let pages = app.request_rendering(ui::Pane::Main, main_top, None);
    let render = book_render(app, pages).unwrap_or(Task::none());
    Task::batch(vec![scroll, render])
}

/// The `SearchCaseToggled` arm: re-run the open query with the new
/// case sensitivity.
fn search_case_toggled(app: &mut ui::App, case_sensitive: bool) -> Task<Message> {
    // The "Aa" toggle re-runs the open query with the new
    // case sensitivity; no pane is commanded (task 071). A book's
    // search re-dispatches (task 206) — it runs off the UI thread.
    if app.set_search_case_sensitivity(case_sensitive) {
        book_search(app)
    } else {
        Task::none()
    }
}

/// The `BookSearched` arm (task 206): one chapter's hits landed —
/// appended to the book's matches when the query and the dispatch's
/// generation are still the dispatched ones; a stale result (the field
/// moved on, a newer dispatch superseded it, or the search closed)
/// drops in the state.
fn book_searched(
    app: &mut ui::App,
    query: String,
    generation: u64,
    hits: Vec<core::search::BookMatch>,
) -> Task<Message> {
    app.on_book_searched(query, generation, hits);
    Task::none()
}

/// The book's search dispatch (task 206): the per-chapter searches run
/// as jobs on the book's render worker — the same worker the page
/// renders run on, at the app's render scale, so the search and the
/// renders share the worker's resolved-document cache. The dispatch's
/// query and generation come from the state, which stamped them at the
/// settle or the case toggle; each chapter's results land as a
/// [`Message::BookSearched`] carrying both.
fn book_search(app: &ui::App) -> Task<Message> {
    let Some((query, generation)) = app.search().book_dispatch() else {
        // No search is dispatched: the settle or the toggle found
        // nothing to run.
        return Task::none();
    };
    let query = query.to_string();
    let case_sensitive = app.search().case_sensitive();
    let Some((source, scale)) = app.book_render_context() else {
        // The state says a book is open, so its source is; the
        // fallback pins the invariant rather than panicking.
        return Task::none();
    };
    book_search_task(source, scale, query, case_sensitive, generation)
}

/// The per-chapter search stream (task 206): chapters in spine order,
/// one at a time — the stream is sequential, so the results land in
/// chapter order and the matches read like the document's. A chapter
/// that fails to search logs and holds no hits; the search itself is a
/// book's job, so a source that is not the book's holds nothing to
/// search.
fn book_search_task(
    source: Arc<dyn core::pages::PageSource>,
    scale: f32,
    query: String,
    case_sensitive: bool,
    generation: u64,
) -> Task<Message> {
    let units = match source.unit_count() {
        Ok(units) => units,
        Err(e) => {
            tracing::error!(%e, "failed to count the book's chapters");
            return Task::none();
        }
    };
    Task::stream(
        stream::iter(0..units)
            .then(move |unit| {
                let source = Arc::clone(&source);
                // The async block owns its own copy: the outer closure
                // runs once per chapter, so it only borrows the query.
                let query = query.clone();
                async move {
                    let blitz = source
                        .as_any()
                        .downcast_ref::<core::pages::BlitzPageSource>()?;
                    match blitz.search_chapter(unit, &query, case_sensitive, scale) {
                        Ok(hits) => Some(Message::BookSearched {
                            query: query.clone(),
                            generation,
                            hits: core::search::BookMatch::from_hits(unit, hits),
                        }),
                        Err(e) => {
                            tracing::error!(unit, %e, "failed to search the chapter");
                            None
                        }
                    }
                }
            })
            .filter_map(|message| async move { message }),
    )
}

/// The book's selection dispatch (task 207): the drag's chapter
/// resolves on the book's render worker — the same worker the renders
/// and the search run on, at the app's render scale, so the selection
/// and the renders share the worker's resolved-document cache. The
/// answer carries the dispatch's generation; a failed resolve logs and
/// answers nothing — the selection stays as the press left it (the
/// press cleared it).
fn book_select_task(app: &ui::App, drag: ui::BookSelectDrag) -> Task<Message> {
    let Some((source, scale)) = app.book_render_context() else {
        // The state says a book is open, so its source is; the
        // fallback pins the invariant rather than panicking.
        return Task::none();
    };
    let generation = drag.generation;
    Task::perform(
        async move {
            // The downcast pins the invariant: a book's source is the
            // blitz source, and a foreign one holds nothing to select.
            let Some(blitz) = source
                .as_any()
                .downcast_ref::<core::pages::BlitzPageSource>()
            else {
                tracing::error!("the book's page source is not the blitz source");
                return Vec::new();
            };
            match blitz.select_range(drag.anchor, drag.focus, scale) {
                Ok(slices) => slices,
                Err(e) => {
                    tracing::error!(%e, "failed to select the range");
                    Vec::new()
                }
            }
        },
        move |slices| Message::BookSelected { generation, slices },
    )
}

/// The book's word hit-test dispatch (task 209): the double-press's
/// point resolves on the book's render worker — the same worker the
/// drag's range resolves on, at the app's render scale — and the
/// answer lands as a `BookSelected` through the same generation stamp
/// as the drag's. A failed resolve logs and answers nothing — the
/// dispatch cleared the selection, so the word stays unselected.
fn book_word_task(app: &ui::App, word: ui::BookSelectWord) -> Task<Message> {
    let Some((source, scale)) = app.book_render_context() else {
        // The state says a book is open, so its source is; the
        // fallback pins the invariant rather than panicking.
        return Task::none();
    };
    let generation = word.generation;
    Task::perform(
        async move {
            // The downcast pins the invariant: a book's source is the
            // blitz source, and a foreign one holds nothing to select.
            let Some(blitz) = source
                .as_any()
                .downcast_ref::<core::pages::BlitzPageSource>()
            else {
                tracing::error!("the book's page source is not the blitz source");
                return Vec::new();
            };
            match blitz.word_at(word.point, scale) {
                Ok(slices) => slices,
                Err(e) => {
                    tracing::error!(%e, "failed to select the word");
                    Vec::new()
                }
            }
        },
        move |slices| Message::BookSelected { generation, slices },
    )
}

/// The `Zoom` arm: re-render the viewport at the new scale, keeping
/// the current page's top in view — the document's pages or, with no
/// document open, the book's (task 185).
fn zoom(app: &mut ui::App, change: ui::Zoom) -> Task<Message> {
    let Some(refresh) = app.set_zoom(change) else {
        // Nothing loaded to zoom, or the scale did not move (a step at
        // a clamp, a 100% that is already at 100%).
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
    let (offset, render) = match refresh {
        ui::ZoomRefresh::Document { doc, pages, offset } => (
            offset,
            // The viewport's pages re-render at the new scale (the
            // document is part of the refresh — it cannot be absent
            // here).
            render_task(
                doc,
                ui::Pane::Main,
                app.render_scale(ui::Pane::Main),
                pages,
                app.render_generation(),
            ),
        ),
        // The book (tasks 185, 194): the seam re-renders the run's
        // pages at the new scale.
        ui::ZoomRefresh::Book { pages, offset } => {
            (offset, book_render(app, pages).unwrap_or(Task::none()))
        }
    };
    let scroll = command_scroll(ui::Pane::Main.id(), offset);
    Task::batch([scroll, render])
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
/// 131–133, the new-window key task 137): route the unconsumed key
/// press to its hotkey. Task 131 binds the page-navigation keys —
/// Page Up / Page Down with no other modifiers, Home / End with
/// exactly Ctrl (evince's bindings); plain Home/End and the modified
/// Page presses stay unbound. Task 132 binds the zoom keys — Ctrl+= /
/// Ctrl+- / Ctrl+0, the header's zoom buttons' operations on the main
/// view (the left view never zooms). Task 133 binds the action keys —
/// Ctrl+F / Ctrl+L / Ctrl+O with exactly Ctrl, and the unmodified F9;
/// the modified letter presses and the modifier-held F9 stay unbound.
/// Task 137 binds the new-window key — evince's Ctrl+Shift+N, exactly
/// Ctrl+Shift (the letter's other modified presses stay unbound); the
/// press dispatches the `NewWindowRequested` message, the menu row's
/// own — the spawn is that arm's work. Task 173 binds the quote key —
/// Ctrl+Shift+Q, exactly Ctrl+Shift, the new-window binding's shape —
/// dispatching the menu row's own `QuoteSelection` message. An unbound
/// press does nothing.
fn key_pressed(
    app: &mut ui::App,
    key: cosmic::iced::keyboard::Key,
    modifiers: cosmic::iced::keyboard::Modifiers,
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
        (Key::Character("="), Modifiers::CTRL) => zoom(app, ui::Zoom::In),
        (Key::Character("-"), Modifiers::CTRL) => zoom(app, ui::Zoom::Out),
        (Key::Character("0"), Modifiers::CTRL) => zoom(app, ui::Zoom::Reset),
        // The action hotkeys (task 133): evince's Ctrl+F / Ctrl+L /
        // Ctrl+O and the unmodified side-pane key F9. The letters
        // match on the logical character, as the zoom keys do —
        // `winit` reports them as `Character(c)` even with Ctrl held
        // (no layout shift) — so a shifted letter stays unbound;
        // F9 with any modifier held does nothing.
        (Key::Character("f"), Modifiers::CTRL) => search_opened(app),
        (Key::Character("l"), Modifiers::CTRL) => focus(ui::jump_field_id()),
        (Key::Character("o"), Modifiers::CTRL) => open_file_picker(),
        (Key::Named(Named::F9), modifiers) if modifiers.is_empty() => left_pane_toggled(app),
        // The new-window hotkey (task 137): evince's Ctrl+Shift+N,
        // exactly Ctrl+Shift — the letter's other modified presses
        // stay unbound. The comparison is a guard expression, not a
        // pattern: `|` in pattern position is alternation, not the
        // bitflag's union. The dispatch is the menu row's own message:
        // the spawn has one owner, the message's arm.
        (Key::Character("n"), modifiers) if modifiers == (Modifiers::CTRL | Modifiers::SHIFT) => {
            Task::done(Message::NewWindowRequested)
        }
        // The quote hotkey (task 173): Ctrl+Shift+Q, exactly Ctrl+Shift
        // — the letter's other modified presses stay unbound. The
        // dispatch is the menu row's own message: the quote has one
        // owner, the message's arm.
        (Key::Character("q"), modifiers) if modifiers == (Modifiers::CTRL | Modifiers::SHIFT) => {
            Task::done(Message::QuoteSelection)
        }
        _ => Task::none(),
    }
}

/// The page-navigation hotkeys' landing (task 131): the same as a jump
/// submitted in the jump field — both panes land on the page, the
/// current page updates, and the field mirrors it again.
fn page_navigated(app: &mut ui::App, step: ui::PageStep) -> Task<Message> {
    let Some(page) = app.navigation_target(step) else {
        // No document, a book open (task 203 — it has no page
        // numbering to step through), or the step would not move the
        // panes (the first or last page already current — no wrap):
        // nothing is done, and the field keeps whatever it shows.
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
        // open path only drives the display. The title rides through
        // (task 196): the state's — the document's "Page {n}" or the
        // book's chapter name — not the core's fallback, so a reload
        // keeps the name the row shows.
        let key = document_key(&path);
        core::user_bookmarks::add(
            &store_file("bookmarks", core::user_bookmarks::default_file()),
            &key,
            app.document_fingerprint(),
            Some(&bookmark.title),
            bookmark.page,
            bookmark.chapter,
        );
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
        core::user_bookmarks::remove(
            &store_file("bookmarks", core::user_bookmarks::default_file()),
            &key,
            index,
        );
    }
    Task::none()
}

/// The `BookmarkClicked` arm: a single press navigates to the row's
/// page (task 070). A book's bookmark (task 194) carries its chapter:
/// the pane lands on the chapter-local page within the run — the run
/// re-origins with the buffer chapter when the bookmark names a
/// chapter beyond its span (task 197), as a chapter click does.
fn bookmark_clicked(app: &mut ui::App, index: usize) -> Task<Message> {
    let Some((chapter, page)) = app
        .user_bookmarks()
        .get(index)
        .map(|bookmark| (bookmark.chapter, bookmark.page))
    else {
        // No such row (nothing loaded): nothing to do.
        return Task::none();
    };
    match chapter {
        Some(chapter) => match app.on_book_bookmark_click(chapter, page) {
            Some((target, offset)) => {
                let pages = app.request_rendering(ui::Pane::Main, offset, None);
                Task::batch(vec![
                    command_scroll(target.id(), offset),
                    book_render(app, pages).unwrap_or(Task::none()),
                ])
            }
            // No book open, or the bookmark names no page: nothing
            // to do.
            None => Task::none(),
        },
        // A document's bookmark: the bare page index, as before.
        None => thumbnail_clicked(app, page),
    }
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
    core::user_bookmarks::rename(
        &store_file("bookmarks", core::user_bookmarks::default_file()),
        &key,
        index,
        &title,
    );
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

/// The `About` arm: open the About panel (task 153). The entry is
/// always present, so there is always something to show.
fn about_opened(app: &mut ui::App) -> Task<Message> {
    app.open_about();
    Task::none()
}

/// The `AboutClosed` arm: close the About panel (task 153).
fn about_closed(app: &mut ui::App) -> Task<Message> {
    app.close_about();
    Task::none()
}

/// The `ChatSettings` arm: open the chat settings dialog (task 158).
/// The entry point is the chat panel's (task 159 hangs off it); the
/// dialog and its state are task 158's.
fn chat_settings_opened(app: &mut ui::App) -> Task<Message> {
    app.open_chat_settings();
    Task::none()
}

/// The `ChatBaseUrlChanged` arm: the base URL field's draft (task
/// 158).
fn chat_base_url_changed(app: &mut ui::App, text: String) -> Task<Message> {
    app.chat_base_url_changed(text);
    Task::none()
}

/// The `ChatModelChanged` arm: the model field's draft (task 158).
fn chat_model_changed(app: &mut ui::App, text: String) -> Task<Message> {
    app.chat_model_changed(text);
    Task::none()
}

/// The `ChatKeyChanged` arm: the key field's draft (task 158).
fn chat_key_changed(app: &mut ui::App, text: String) -> Task<Message> {
    app.chat_key_changed(text);
    Task::none()
}

/// The `ChatSettingsSaved` arm: commit the settings, store a typed
/// key, close (task 158).
fn chat_settings_saved(app: &mut ui::App) -> Task<Message> {
    app.save_chat_settings(&store_file("chat", core::chat::default_file()));
    Task::none()
}

/// The `ChatKeyForgotten` arm: remove the stored key; the dialog
/// stays open (task 158).
fn chat_key_forgotten(app: &mut ui::App) -> Task<Message> {
    app.forget_chat_key();
    Task::none()
}

/// The `ChatSettingsClosed` arm: close the chat settings dialog,
/// clearing the drafts (task 158).
fn chat_settings_closed(app: &mut ui::App) -> Task<Message> {
    app.close_chat_settings();
    Task::none()
}

/// The `ChatPanelToggled` arm: open or close the chat panel (task
/// 159).
fn chat_panel_toggled(app: &mut ui::App) -> Task<Message> {
    app.chat_panel_toggled();
    Task::none()
}

/// The `ChatPanelClosed` arm: close the chat panel, the history
/// surviving (task 159).
fn chat_panel_closed(app: &mut ui::App) -> Task<Message> {
    app.chat_panel_closed();
    Task::none()
}

/// The `ChatEdit` arm (task 175): the editor's edits — the app applies
/// the action to the content it owns; the field renders the result.
fn chat_edit(app: &mut ui::App, action: text_editor::Action) -> Task<Message> {
    app.chat_edit(action);
    Task::none()
}

/// The `ChatSend` arm (task 159): the typed turn joins the history and
/// the seam's request goes out as a background task — the reply lands
/// as `ChatReplyArrived`, carrying the send generation (task 165) so a
/// reply to a swapped-out document is dropped. A blank turn sends
/// nothing.
fn chat_send(app: &mut ui::App) -> Task<Message> {
    let Some(request) = app.chat_send_request() else {
        return Task::none();
    };
    let generation = app.chat_send_generation();
    let backend = app.chat_backend();
    Task::perform(async move { backend.chat(request).await }, move |result| {
        Message::ChatReplyArrived {
            generation,
            result: result.map_err(|e| e.to_string()),
        }
    })
}

/// The `ChatIncludePageToggled` arm: the page-context toggle (task
/// 159).
fn chat_include_page_toggled(app: &mut ui::App) -> Task<Message> {
    app.chat_include_page_toggled();
    Task::none()
}

/// The `QuoteSelection` arm (task 173): the selection's quote goes
/// into the chat draft — the panel opens when closed, so the quote
/// lands where the user sees it, and the quote appends after a blank
/// line: the draft the user had typed is never replaced, and an empty
/// draft takes the quote alone. With no selection (or a page's text
/// that will not extract) the action is a no-op — the panel and the
/// draft stay as they are.
fn quote_selection(app: &mut ui::App) -> Task<Message> {
    let Some(quote) = selection_quote(app) else {
        return Task::none();
    };
    if !app.chat_panel().open() {
        app.chat_panel_toggled();
    }
    let draft = app.chat_panel().input();
    let text = if draft.is_empty() {
        quote
    } else {
        format!("{draft}\n\n{quote}")
    };
    app.chat_install_draft(&text);
    Task::none()
}

/// The quote the action stages into the draft (task 173): the
/// selection's per-page slices as `> `-prefixed lines — each page's
/// text re-extracted with the searcher's rule, byte-identical to the
/// text the selection's ranges slice (the invariant the page text and
/// the searcher's share) — and the pages joined by a blank quoted
/// line (the quote's recorded join; the copy's single newline is the
/// copy's rule). `None` when there is no selection or a page's text
/// will not extract: the action is a no-op then.
///
/// With a book open the selection is the book's (task 207): the
/// slices' texts are the selection already — no page text to
/// re-extract — and the same blank-quoted-line join carries between
/// them.
fn selection_quote(app: &ui::App) -> Option<String> {
    if app.has_book() {
        return book_selection_quote(app);
    }
    let selection = app.selection()?;
    let document = app.document()?;
    let mut lines: Vec<String> = Vec::new();
    for (index, slice) in selection.pages.iter().enumerate() {
        if index > 0 {
            // The blank quoted line between the pages (task 173's
            // recorded join).
            lines.push(String::from(">"));
        }
        let text = match crate::core::search::page_text(&document, slice.page) {
            Ok(text) => text,
            Err(e) => {
                tracing::warn!(%e, page = slice.page, "quote: page text extraction failed");
                return None;
            }
        };
        // The range is the selection's own slice of the page's text —
        // the same text, so it is always in bounds and on a char
        // boundary; the `None` keeps the arm total regardless.
        let Some(slice_text) = text.get(slice.range.clone()) else {
            tracing::warn!(
                page = slice.page,
                "quote: selection range outside the page text"
            );
            return None;
        };
        for line in slice_text.lines() {
            lines.push(format!("> {line}"));
        }
    }
    Some(lines.join("\n"))
}

/// The book's selection quote (task 207): the slices' texts as `> `-
/// prefixed lines — the slices are the selection, their texts the
/// worker's own — joined by the blank quoted line between them, the
/// quote's recorded join. `None` while nothing is selected: the action
/// is a no-op then.
fn book_selection_quote(app: &ui::App) -> Option<String> {
    let slices = app.book_selection();
    let mut lines: Vec<String> = Vec::new();
    for (index, slice) in slices.iter().enumerate() {
        if index > 0 {
            // The blank quoted line between the slices — the join the
            // PDF's quote carries (task 173).
            lines.push(String::from(">"));
        }
        for line in slice.text.lines() {
            lines.push(format!("> {line}"));
        }
    }
    (!lines.is_empty()).then_some(lines.join("\n"))
}

/// The `ChatReplyArrived` arm (tasks 159, 165): the assistant's turn
/// joins the history, or the error row shows the failure; a reply from
/// a swapped-out document's generation is dropped.
fn chat_reply_arrived(
    app: &mut ui::App,
    generation: u64,
    result: Result<String, String>,
) -> Task<Message> {
    app.chat_reply_arrived(generation, result);
    Task::none()
}

/// The `ChatLinkClicked` arm (task 166): open the link in the default
/// browser — `xdg-open`, spawned detached the way the new-window spawn
/// is (a failed spawn never takes the app down): the error is logged
/// and the update returns nothing.
fn chat_link_clicked(uri: String) -> Task<Message> {
    match std::process::Command::new("xdg-open").arg(&uri).spawn() {
        Ok(_) => Task::none(),
        Err(error) => {
            tracing::warn!(%error, %uri, "failed to spawn xdg-open for the chat link");
            Task::none()
        }
    }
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

/// The `WindowOpened` arm (task 177): ask the runtime for the window's
/// scale factor — the initial density, which the compositor may never
/// report as a `Rescaled` event. The runtime registers the window
/// before it delivers `Opened`, so the query resolves; its answer is
/// the [`Message::ScaleFactor`] message.
fn window_opened(id: cosmic::iced::window::Id) -> Task<Message> {
    cosmic::iced::window::scale_factor(id).map(Message::ScaleFactor)
}

/// The `ScaleFactor` arm (task 177): the window's display density
/// moved — or was first reported. Re-raster the open file's panes at
/// the factor times the logical scales — the document's two panes, or
/// the book's main pane (task 185); a no-op when the factor did not
/// move or neither is open (the factor is recorded either way, so a
/// later load renders at it).
fn scale_factor(app: &mut ui::App, factor: f32) -> Task<Message> {
    let Some(refresh) = app.set_scale_factor(factor) else {
        return Task::none();
    };
    match refresh {
        ui::DensityRefresh::Document { doc, main, left } => Task::batch([
            render_task(
                Arc::clone(&doc),
                ui::Pane::Main,
                app.render_scale(ui::Pane::Main),
                main,
                app.render_generation(),
            ),
            render_task(
                doc,
                ui::Pane::Left,
                app.render_scale(ui::Pane::Left),
                left,
                app.render_generation(),
            ),
        ]),
        // The book (task 185): one pane, rendered through the seam at
        // the new density.
        ui::DensityRefresh::Book { main } => book_render(app, main).unwrap_or(Task::none()),
    }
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
    app.flush_state(&store_file("state", core::state::default_file()));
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
/// 131–133's hotkeys and task 137's new-window key match it; any other
/// press is dropped).
pub fn update(app: &mut ui::App, message: Message) -> Task<Message> {
    match message {
        Message::PageRendered {
            index,
            generation,
            image,
        } => page_rendered(app, index, generation, image),
        Message::BookPageRendered {
            unit,
            page,
            generation,
            image,
        } => book_page_rendered(app, unit, page, generation, image),
        Message::ThumbnailRendered {
            index,
            generation,
            image,
        } => thumbnail_rendered(app, index, generation, image),
        Message::Scrolled {
            pane,
            offset,
            viewport_height,
        } => scrolled(app, pane, offset, viewport_height),
        Message::ThumbnailClicked { page } => thumbnail_clicked(app, page),
        Message::ChapterClicked { chapter } => chapter_clicked(app, chapter),
        Message::SearchToggled => search_toggled(app),
        Message::QueryChanged { query } => query_changed(app, query),
        Message::SearchSettle => search_settled(app),
        Message::SearchStep { step } => search_step(app, step),
        Message::SearchCaseToggled { case_sensitive } => search_case_toggled(app, case_sensitive),
        Message::BookSearched {
            query,
            generation,
            hits,
        } => book_searched(app, query, generation, hits),
        // The book's selection answer (task 207): the slices become the
        // book's selection when the generation is still the dispatched
        // one — a stale answer drops in the state.
        Message::BookSelected { generation, slices } => {
            app.on_book_selected(generation, slices);
            Task::none()
        }
        Message::Zoom { change } => zoom(app, change),
        Message::JumpField { text } => jump_field(app, text),
        Message::JumpSubmitted { text } => jump_submitted(app, text),
        Message::LeftModeChanged { mode } => left_mode_changed(app, mode),
        Message::LeftPaneToggled => left_pane_toggled(app),
        Message::BookmarkAdded => bookmark_added(app),
        Message::BookmarkRemoved { index } => bookmark_removed(app, index),
        Message::BookmarkClicked { index } => bookmark_clicked(app, index),
        Message::BookmarkDoubleClicked { index } => bookmark_double_clicked(app, index),
        Message::BookmarkEditInput { title } => bookmark_edit_input(app, title),
        Message::BookmarkEditSubmitted => bookmark_edit_submitted(app),
        Message::BookmarkEditCanceled => bookmark_edit_canceled(app),
        Message::NewWindowRequested => new_window_requested(),
        Message::OpenFile => {
            // The picker blocks its own thread, not iced's event loop.
            open_file_picker()
        }
        Message::DocumentProperties => document_properties(app),
        Message::PropertiesClosed => properties_closed(app),
        Message::About => about_opened(app),
        Message::AboutClosed => about_closed(app),
        Message::ChatSettings => chat_settings_opened(app),
        Message::ChatBaseUrlChanged { text } => chat_base_url_changed(app, text),
        Message::ChatModelChanged { text } => chat_model_changed(app, text),
        Message::ChatKeyChanged { text } => chat_key_changed(app, text),
        Message::ChatSettingsSaved => chat_settings_saved(app),
        Message::ChatKeyForgotten => chat_key_forgotten(app),
        Message::ChatSettingsClosed => chat_settings_closed(app),
        Message::ChatPanelToggled => chat_panel_toggled(app),
        Message::ChatPanelClosed => chat_panel_closed(app),
        Message::ChatEdit { action } => chat_edit(app, action),
        Message::ChatSend => chat_send(app),
        Message::ChatIncludePageToggled => chat_include_page_toggled(app),
        Message::ChatReplyArrived { generation, result } => {
            chat_reply_arrived(app, generation, result)
        }
        Message::ChatLinkClicked { uri } => chat_link_clicked(uri),
        Message::FileChosen { path } => open_chosen(app, path),
        Message::RecentOpened { index } => {
            // The menu's action carried the index, not the path (task
            // 102): resolve it against the recents list as displayed.
            match app.recents().get(index).cloned() {
                Some(path) => open_chosen(app, path),
                None => Task::none(),
            }
        }
        Message::FilePickerCancelled => Task::none(),
        Message::OpenFailureDismissed => {
            app.dismiss_open_failure();
            Task::none()
        }
        Message::WindowResized { size } => window_resized(app, size),
        Message::WindowMoved { position } => window_moved(app, position),
        Message::WindowOpened { id } => window_opened(id),
        Message::ScaleFactor(factor) => scale_factor(app, factor),
        Message::PaneResized(event) => pane_resized(app, event),
        Message::SaveDue => save_due(app),
        Message::Key { key, modifiers } => key_pressed(app, key, modifiers),
        // The selection wrapper's press, drag, and double-press (tasks
        // 169 and 170): the state converts the page-pixel point and
        // drives the selection — no task, nothing to render beyond the
        // next frame's overlay. With a book open the press and the drag
        // drive the book's selection (task 207): the press anchors the
        // drag, and the drag dispatches the chapter's resolve as a task
        // — the answer lands as a `BookSelected`. The double-press
        // drives the book's word selection too (task 209): it
        // dispatches the worker's word hit-test as a task, landing
        // through the same generation stamp and `BookSelected`.
        Message::SelectionPress { page, point } => {
            if app.has_book() {
                app.book_selection_press(page, point);
            } else {
                app.selection_press(page, point);
            }
            Task::none()
        }
        Message::SelectionDrag { page, point } => {
            if app.has_book() {
                match app.book_select_drag(page, point) {
                    Some(drag) => book_select_task(app, drag),
                    None => Task::none(),
                }
            } else {
                app.selection_drag(page, point);
                Task::none()
            }
        }
        Message::SelectionWord { page, point } => {
            if app.has_book() {
                match app.book_select_word(page, point) {
                    Some(word) => book_word_task(app, word),
                    None => Task::none(),
                }
            } else {
                app.selection_word(page, point);
                Task::none()
            }
        }
        // The selection wrapper's right-press (task 172): the state
        // opens the context menu when the press lands on the
        // selection's rects, and closes it otherwise — no task, nothing
        // to render beyond the next frame's overlay.
        Message::SelectionContextMenu { page, point, at } => {
            app.selection_context_menu(page, point, at);
            Task::none()
        }
        // The context menu's close (task 172): the backdrop's press or
        // the Copy item's pick — both report the same close.
        Message::ContextMenuClosed => {
            app.context_menu_close();
            Task::none()
        }
        // The quote-into-draft action (task 173): the menu row's and
        // the Ctrl+Shift+Q hotkey's message.
        Message::QuoteSelection => quote_selection(app),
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
/// 094) — the left pane's mode tabs (task 069), the main pane's zoom,
/// and the selection wrapper's press and drag over the main pane's
/// pages (task 169); the properties popup's backdrop (task 066), the About panel's
/// backdrop (task 153), and the chat settings dialog's backdrop (task
/// 158) report their closes;
/// all other messages come from the background render task, the header
/// (its menu's [`HeaderAction`]s, its search and jump fields), or the
/// open-failure banner's × (task 188).
pub fn view(app: &ui::App) -> cosmic::Element<'_, Message> {
    // The panes, then — when the chat panel is open (task 159) — the
    // panel docked over them: an iced `Stack`, so the panel's own
    // widgets capture their events and everything else falls through
    // to the document (the user keeps reading while the model
    // answers). The popups nest above both.
    let panes: cosmic::Element<'_, Message> = ui::panes_row(
        app,
        |offset, viewport_height| Message::Scrolled {
            pane: ui::Pane::Left,
            offset,
            viewport_height,
        },
        |page| Message::ThumbnailClicked { page },
        |chapter| Message::ChapterClicked { chapter },
        |mode| Message::LeftModeChanged { mode },
        || Message::BookmarkAdded,
        |index| Message::BookmarkRemoved { index },
        |index| Message::BookmarkClicked { index },
        |index| Message::BookmarkDoubleClicked { index },
        |title| Message::BookmarkEditInput { title },
        || Message::BookmarkEditSubmitted,
        || Message::BookmarkEditCanceled,
        |offset, viewport_height| Message::Scrolled {
            pane: ui::Pane::Main,
            offset,
            viewport_height,
        },
        |change| Message::Zoom { change },
        |page, point| Message::SelectionPress { page, point },
        |page, point| Message::SelectionDrag { page, point },
        |page, point| Message::SelectionWord { page, point },
        |page, point, at| Message::SelectionContextMenu { page, point, at },
        || Message::ContextMenuClosed,
        Message::PaneResized,
    )
    .into();
    // The body is always a Stack, the chat panel an optional child
    // (task 167): switching the body's widget type between the panes
    // and a Stack made iced rebuild the whole subtree — the panes'
    // scroll state with it. The always-present Stack keeps the panes'
    // subtree shape stable as the panel opens and closes.
    let mut body_layers = vec![panes];
    if app.chat_panel().open() {
        body_layers.push(ui::chat::panel(
            app.chat_panel(),
            ui::chat::include_label(app.has_book()),
            |action| Message::ChatEdit { action },
            || Message::ChatSend,
            |uri| Message::ChatLinkClicked { uri },
            || Message::ChatIncludePageToggled,
            || Message::ChatSettings,
            || Message::ChatPanelClosed,
        ));
    }
    let body = cosmic::Element::from(cosmic::iced::widget::Stack::with_children(body_layers));
    // The open-failure banner (task 188): the notice row above the
    // body — the failed open's path and error, with its ×. The
    // column is always present, like the body's Stack (task 167):
    // the banner's coming and going must not rebuild the panes'
    // subtree — the reading position survives the notice.
    let content = cosmic::Element::from(cosmic::iced::widget::column![
        ui::open_failure_banner(app.open_failure(), || Message::OpenFailureDismissed),
        body,
    ]);
    ui::chat_settings::popup(
        ui::properties::popup(
            ui::about::popup(content, app.about_open(), || Message::AboutClosed),
            app.properties(),
            || Message::PropertiesClosed,
        ),
        app.chat(),
        |text| Message::ChatBaseUrlChanged { text },
        |text| Message::ChatModelChanged { text },
        |text| Message::ChatKeyChanged { text },
        || Message::ChatSettingsSaved,
        || Message::ChatKeyForgotten,
        || Message::ChatSettingsClosed,
    )
}

/// Prepare the app for `document` (already opened from `path`) and start
/// background rendering of the pages both viewports name at the top of
/// the document (task 056). The document is only shared, never opened:
/// `App::load` stores one `Arc` for text search and bookmarks, the render
/// tasks take the others. The open is recorded in the recent-files list
/// (task 022).
fn load_document(document: Arc<core::open::Document>, path: &Path) -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    // Load the state before `load`, so its `documents` map is populated when
    // `load` restores this document's stored zoom (task 063).
    app.load_state(&store_file("state", core::state::default_file()));
    // The chat settings (task 158): global, not per-document — `load`
    // preserves them across the reset like the layouts.
    app.load_chat_settings(&store_file("chat", core::chat::default_file()));
    app.load(Arc::clone(&document), path);
    // The stores are keyed by the canonical path (task 096);
    // `document_path` stays raw.
    let key = document_key(path);
    // The document's content fingerprint (tasks 155, 156): the stores'
    // identity for it, so a relocated file keeps its entries — the
    // recents record and the bookmarks load below both re-key on it.
    let fingerprint = core::fingerprint::fingerprint(path, document.page_count().unwrap_or(0));
    // Record the open in the recent-files list (task 022).
    app.record_recent(
        &store_file("recents", core::recents::default_file()),
        &key,
        fingerprint.as_deref(),
    );
    // The document's user bookmarks (task 070): the Bookmarks mode lists
    // them, and its add and × persist here.
    app.load_user_bookmarks(
        &store_file("bookmarks", core::user_bookmarks::default_file()),
        &key,
        fingerprint.as_deref(),
    );
    let render = first_render(&mut app, document);
    (app, render)
}

/// Load the EPUB `book` (opened from `path`) with its render seam
/// `source` (task 185) into a fresh app: the book seam's counterpart
/// of [`load_document`] — the same stores loaded around the load, the
/// recents record and the bookmarks load taken with the book's
/// fingerprint (the chapter count stands in for the page count,
/// task 198), and the first chapter's pages rendered like a
/// document's first render.
fn load_book(
    book: Arc<core::epub::Book>,
    path: &Path,
    source: Arc<dyn core::pages::PageSource>,
) -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    // The state and the chat settings load before the book, like a
    // document's (task 063, 158).
    app.load_state(&store_file("state", core::state::default_file()));
    app.load_chat_settings(&store_file("chat", core::chat::default_file()));
    app.load_book(Arc::clone(&book), path, source);
    book_stores(&mut app, path, &book);
    let render = book_first_render(&mut app);
    (app, render)
}

/// The background render for a document that just loaded (task 056):
/// the viewport at the top of the document plus the render buffer on
/// each side, one background render per page, in both panes. The
/// viewport height is unknown while the panes have not reported, so the
/// first report — which always carries it — refines the range.
fn first_render(app: &mut ui::App, doc: Arc<core::open::Document>) -> Task<Message> {
    let main_pages = app.request_rendering(ui::Pane::Main, 0.0, None);
    let left_pages = app.request_rendering(ui::Pane::Left, 0.0, None);
    Task::batch(vec![
        render_task(
            Arc::clone(&doc),
            ui::Pane::Main,
            app.render_scale(ui::Pane::Main),
            main_pages,
            app.render_generation(),
        ),
        render_task(
            doc,
            ui::Pane::Left,
            app.render_scale(ui::Pane::Left),
            left_pages,
            app.render_generation(),
        ),
    ])
}

/// The book's first render (task 185): the counterpart of
/// [`first_render`]'s main-pane half — the viewport at the chapter's
/// top plus the render buffer beyond it, one background render per
/// page, through the seam. The book's left pane is the TOC: no
/// thumbnails to render. The viewport height is unknown while the
/// pane has not reported, so the first report — which always carries
/// it — refines the range.
fn book_first_render(app: &mut ui::App) -> Task<Message> {
    let pages = app.request_rendering(ui::Pane::Main, 0.0, None);
    book_render(app, pages).unwrap_or(Task::none())
}

/// Render `pages` of `doc` for `pane` at `scale` in the background (task
/// 056), one background render per page, nearest first (the requested
/// order): each page renders on its own future, so they run in parallel,
/// and each lands as soon as its render finishes — not in document order.
/// Pages that fail to render are logged and skipped (their placeholder
/// stays pending). `scale` is the caller's: the main pane renders at the
/// user's zoom, the left pane at `THUMBNAIL_SCALE` (task 059) — each
/// times the window's scale factor, so the rasters match physical pixels
/// (task 177). Every message carries the `generation` captured at task
/// creation (task 216): a landing whose stamp no longer matches the
/// state's drops — the render was queued for a swapped-out file.
fn render_task(
    doc: Arc<core::open::Document>,
    pane: ui::Pane,
    scale: f32,
    pages: Vec<usize>,
    generation: u64,
) -> Task<Message> {
    Task::stream(
        stream::iter(pages)
            .then(move |index| {
                let doc = Arc::clone(&doc);
                async move {
                    match core::render::render_page(&doc, index, scale) {
                        Ok(page) => Some(render_message(pane, index, generation, page)),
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
) -> Task<Message> {
    let sync_task = sync.map(|(target, offset)| {
        // The visible page changed: command the other pane to it.
        command_scroll(target.id(), offset)
    });
    let render_task = if pages.is_empty() {
        None
    } else if app.has_book() && pane == ui::Pane::Main {
        // The book's viewport (tasks 185, 194): the seam renders the
        // run's pages — one job per page on its worker, nearest first.
        // The book's left pane is the TOC: its reports name no pages
        // (the previews are never prepared for it).
        book_render(app, pages)
    } else {
        // The viewport the report names: one background render per new
        // page, nearest first. A report cannot name pages while no
        // document is loaded.
        app.document().map(|doc| {
            // The main pane renders at the user's zoom, the thumbnails
            // never do (task 059) — both times the window's scale
            // factor (task 177), so the rasters match physical pixels.
            render_task(
                doc,
                pane,
                app.render_scale(pane),
                pages,
                app.render_generation(),
            )
        })
    };
    match (sync_task, render_task) {
        (None, None) => Task::none(),
        (Some(task), None) | (None, Some(task)) => task,
        (Some(first), Some(second)) => Task::batch([first, second]),
    }
}

/// The message for `pane`'s render of `index`, stamped with the
/// generation captured at task creation (task 216) — the landing arms
/// drop a stamp that no longer matches.
fn render_message(
    pane: ui::Pane,
    index: usize,
    generation: u64,
    page: core::render::PageImage,
) -> Message {
    let image = page_handle(page);
    match pane {
        ui::Pane::Main => Message::PageRendered {
            index,
            generation,
            image,
        },
        ui::Pane::Left => Message::ThumbnailRendered {
            index,
            generation,
            image,
        },
    }
}

/// The image handle for a rendered page: its pixels, at its size —
/// shared by the document's and the book's render messages.
fn page_handle(page: core::render::PageImage) -> Handle {
    Handle::from_rgba(page.width, page.height, page.rgba)
}

/// The book's render task for `pages` (tasks 185, 194): the seam and
/// the render scale come from the state in one lookup, and each slot
/// names its `(unit, page)` pair through the run. `None` while no book
/// is open or `pages` is empty — nothing to do.
fn book_render(app: &ui::App, pages: Vec<usize>) -> Option<Task<Message>> {
    if pages.is_empty() {
        return None;
    }
    let (source, scale) = app.book_render_context()?;
    // The slots are the run's indices (task 194): each names the
    // `(unit, page)` pair to render — a slot the run does not hold
    // (nothing prepared it) asks for nothing.
    let jobs: Vec<(usize, usize)> = pages
        .iter()
        .filter_map(|&slot| app.book_run().get(slot).copied())
        .collect();
    if jobs.is_empty() {
        return None;
    }
    Some(book_render_task(
        source,
        scale,
        jobs,
        app.render_generation(),
    ))
}

/// The book's background render (task 185): [`render_task`]'s stream
/// shape over the [`PageSource`][1] seam — one job per page, the
/// requests' order (nearest first) the workers' queue order, failures
/// logged and skipped like the document's, their placeholders staying
/// pending. The `(unit, page)` pair rides in every message (task 194),
/// so a render whose pair the run no longer holds drops at the arm;
/// the generation stamp (task 216) drops renders queued before a book
/// switch, which the pair cannot see.
///
/// [1]: crate::core::pages::PageSource
fn book_render_task(
    source: Arc<dyn core::pages::PageSource>,
    scale: f32,
    jobs: Vec<(usize, usize)>,
    generation: u64,
) -> Task<Message> {
    Task::stream(
        stream::iter(jobs)
            .then(move |(unit, page)| {
                let source = Arc::clone(&source);
                async move {
                    match source.render_page(unit, page, scale) {
                        Ok(image) => Some(book_render_message(unit, page, generation, image)),
                        Err(e) => {
                            tracing::error!(unit, page, %e, "failed to render book page");
                            None
                        }
                    }
                }
            })
            .filter_map(|message| async move { message }),
    )
}

/// The message for the book's render of page `page` of chapter
/// `unit` (tasks 185, 194), stamped with the generation captured at
/// task creation (task 216): the pair guards the chapter, the stamp
/// guards the book.
fn book_render_message(
    unit: usize,
    page: usize,
    generation: u64,
    image: core::render::PageImage,
) -> Message {
    Message::BookPageRendered {
        unit,
        page,
        generation,
        image: page_handle(image),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::THUMBNAIL_SCALE;
    use std::sync::Mutex;

    /// The bookmark store file is shared between the parallel lib
    /// tests, and the core store's read-modify-write is not
    /// synchronized: two tests writing it concurrently can lose or
    /// resurrect each other's entries (a late write loads the map
    /// before the other's removal and re-writes it). The bookmark
    /// tests own distinct fixture keys and serialize on this lock, so
    /// each sees a stable file.
    static BOOKMARK_STORE_LOCK: Mutex<()> = Mutex::new(());

    /// The chat settings store file is shared between the parallel lib
    /// tests like the bookmark store's (the `store_file` convention):
    /// the chat dialog tests serialize on this lock and own the file's
    /// lifecycle (the `BOOKMARK_STORE_LOCK` precedent), so each sees a
    /// stable file.
    static CHAT_STORE_LOCK: Mutex<()> = Mutex::new(());

    /// The shared chat settings file the save arm writes (task 158):
    /// the `store_file` convention's per-process temp file.
    fn chat_store_file() -> PathBuf {
        store_file("chat", core::chat::default_file())
    }

    /// A chat settings file unique to `test`, never the shared one —
    /// removed first (a leftover from a crashed run) and after the
    /// test (the `store.rs` pattern).
    fn chat_file(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("provoli-chat-{test}-{}.yaml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn fixture_path(name: &str) -> PathBuf {
        core::fixtures_dir().join(name)
    }

    /// Drive the settling tick until a pending query runs (task 168):
    /// two ticks — the first clears the change flag, the second runs
    /// the query — the way the runtime's subscription drives the field
    /// while the user types.
    fn settle(app: &mut ui::App) {
        let _ = update(app, Message::SearchSettle);
        let _ = update(app, Message::SearchSettle);
    }

    /// Settle a book's search (task 206): the two settling ticks like
    /// [`settle`], except the second dispatches the book's async search
    /// — the per-chapter jobs run on the render worker, and their
    /// results arrive as messages that land like any other.
    fn settle_book(app: &mut ui::App) {
        let _ = update(app, Message::SearchSettle);
        let task = update(app, Message::SearchSettle);
        for message in task_messages(task) {
            let _ = update(app, message);
        }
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
        let (mut app, _task) = load_document(Arc::new(document), &path);
        app.open_properties();
        let mut ui = simulator(view(&app));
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
        let (app, _task) = load_document(Arc::new(document), &path);
        let mut ui = simulator(view(&app));
        assert!(
            ui.find("Provoli Properties Fixture").is_err(),
            "no panel while the popup is closed"
        );

        // Without /Info, the metadata rows are dashes, the facts still
        // report.
        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path).expect("fixture opens");
        let (mut app, _task) = load_document(Arc::new(document), &path);
        app.open_properties();
        let mut ui = simulator(view(&app));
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

    /// The chat settings dialog opens with the saved settings and the
    /// key store's facts (task 158): the drafts pre-fill from the
    /// settings, the key field stays blank (the stored key never
    /// leaves its zeroizing home), and the panel renders — title,
    /// field labels, the key's status line, and the actions. The key
    /// store is the test's fake: no headless test touches D-Bus.
    #[test]
    fn chat_settings_dialog_opens_with_the_saved_settings() {
        use iced_test::simulator;

        let _guard = CHAT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let file = chat_file("open");
        core::chat::save(
            &file,
            &core::chat::Settings {
                base_url: "http://example:9999/v1".to_owned(),
                model: "test-model".to_owned(),
            },
        );
        let mut app = ui::App::new();
        let store = Arc::new(core::secrets::FakeKeyStore::with_key("stored-key"));
        app.set_chat_key_store(store);
        app.load_chat_settings(&file);
        let _task = update(&mut app, Message::ChatSettings);

        assert!(app.chat().open());
        assert_eq!(app.chat().base_url_draft(), "http://example:9999/v1");
        assert_eq!(app.chat().model_draft(), "test-model");
        assert!(app.chat().keyring_available());
        assert!(app.chat().key_stored());
        // The key field never pre-fills: blank keeps the stored key.
        assert_eq!(app.chat().key_draft(), "");

        let mut ui = simulator(view(&app));
        for expected in [
            "Chat settings",
            "Base URL",
            "Model",
            "API key",
            ui::chat_settings::KEY_STATUS_STORED,
            "Save",
            "Forget key",
        ] {
            assert!(ui.find(expected).is_ok(), "the panel shows {expected:?}");
        }
        let _ = std::fs::remove_file(&file);
    }

    /// The dialog's Save commits the drafts (trimmed) as the settings,
    /// persists them — the key never in the yaml — stores a typed key
    /// in the key store, and closes (task 158).
    #[test]
    fn chat_settings_save_commits_and_stores_a_typed_key() {
        let _guard = CHAT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let shared = chat_store_file();
        let _ = std::fs::remove_file(&shared);
        let mut app = ui::App::new();
        let store = Arc::new(core::secrets::FakeKeyStore::empty());
        let key_store: Arc<dyn core::secrets::KeyStore> = store.clone();
        app.set_chat_key_store(key_store);
        app.load_chat_settings(&shared);
        let _task = update(&mut app, Message::ChatSettings);
        let _task = update(
            &mut app,
            Message::ChatBaseUrlChanged {
                text: " http://localhost:9999/v1 ".to_owned(),
            },
        );
        let _task = update(
            &mut app,
            Message::ChatModelChanged {
                text: "mistral".to_owned(),
            },
        );
        let _task = update(
            &mut app,
            Message::ChatKeyChanged {
                text: "sk-typed-key".to_owned(),
            },
        );
        let _task = update(&mut app, Message::ChatSettingsSaved);

        // Committed and trimmed; the dialog closed.
        assert_eq!(app.chat().settings().base_url, "http://localhost:9999/v1");
        assert_eq!(app.chat().settings().model, "mistral");
        assert!(!app.chat().open());
        // Persisted — and the key never in the yaml (task 158's
        // acceptance: write a key, read the file back, assert its
        // absence).
        assert_eq!(core::chat::load(&shared), *app.chat().settings());
        let text = std::fs::read_to_string(&shared).expect("the yaml was written");
        assert!(
            !text.contains("sk-typed-key"),
            "the key leaked into the yaml: {text}"
        );
        assert!(text.contains("localhost"), "{text}");
        // The key went to the store, replacing nothing.
        assert_eq!(store.set_keys(), vec!["sk-typed-key"]);
        assert_eq!(store.stored().as_deref(), Some("sk-typed-key"));
        let _ = std::fs::remove_file(&shared);
    }

    /// A blank key field keeps the stored key (task 158): the save
    /// commits the settings without touching the store's key.
    #[test]
    fn a_blank_key_keeps_the_stored_one() {
        let _guard = CHAT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let shared = chat_store_file();
        let _ = std::fs::remove_file(&shared);
        let mut app = ui::App::new();
        let store = Arc::new(core::secrets::FakeKeyStore::with_key("stored-key"));
        let key_store: Arc<dyn core::secrets::KeyStore> = store.clone();
        app.set_chat_key_store(key_store);
        app.load_chat_settings(&shared);
        let _task = update(&mut app, Message::ChatSettings);
        let _task = update(
            &mut app,
            Message::ChatKeyChanged {
                text: "   ".to_owned(),
            },
        );
        let _task = update(&mut app, Message::ChatSettingsSaved);

        assert!(!app.chat().open());
        assert!(store.set_keys().is_empty(), "the blank key was not stored");
        assert_eq!(store.stored().as_deref(), Some("stored-key"));
        let _ = std::fs::remove_file(&shared);
    }

    /// The keyring-unavailable state (task 158's graceful state): the
    /// dialog says so, the Forget button is absent, and a typed key is
    /// never stored — local models still work. The key field's own
    /// disable is not asserted here: it rides on the vendored fork's
    /// mechanism (a `TextInput` without `on_input` renders
    /// `Status::Disabled`, text_input.rs), and the panel omits the
    /// `on_input` exactly when `keyring_available()` is false — the
    /// fact the status line below reports is the same one.
    #[test]
    fn the_unavailable_keyring_says_so_and_stores_nothing() {
        use iced_test::simulator;

        let _guard = CHAT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let shared = chat_store_file();
        let _ = std::fs::remove_file(&shared);
        let mut app = ui::App::new();
        let store = Arc::new(core::secrets::FakeKeyStore::unavailable());
        let key_store: Arc<dyn core::secrets::KeyStore> = store.clone();
        app.set_chat_key_store(key_store);
        app.load_chat_settings(&shared);
        let _task = update(&mut app, Message::ChatSettings);

        assert!(!app.chat().keyring_available());
        assert!(!app.chat().key_stored());
        {
            let mut ui = simulator(view(&app));
            assert!(
                ui.find(ui::chat_settings::KEY_STATUS_UNAVAILABLE).is_ok(),
                "the dialog says the keyring is unavailable"
            );
            assert!(ui.find("Save").is_ok(), "the settings still save");
            assert!(
                ui.find("Forget key").is_err(),
                "no key fact to act on: no Forget button"
            );
        }
        // Even a key that arrives by message is not stored.
        let _task = update(
            &mut app,
            Message::ChatKeyChanged {
                text: "sk-x".to_owned(),
            },
        );
        let _task = update(&mut app, Message::ChatSettingsSaved);
        assert!(store.set_keys().is_empty());
        let _ = std::fs::remove_file(&shared);
    }

    /// Forget key removes the stored key and keeps the dialog open —
    /// the user may still save the URL and the model (task 158).
    #[test]
    fn forget_key_removes_the_stored_key() {
        let _guard = CHAT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let shared = chat_store_file();
        let _ = std::fs::remove_file(&shared);
        let mut app = ui::App::new();
        let store = Arc::new(core::secrets::FakeKeyStore::with_key("stored-key"));
        let key_store: Arc<dyn core::secrets::KeyStore> = store.clone();
        app.set_chat_key_store(key_store);
        app.load_chat_settings(&shared);
        let _task = update(&mut app, Message::ChatSettings);
        assert!(app.chat().key_stored());

        let _task = update(&mut app, Message::ChatKeyForgotten);

        assert!(!app.chat().key_stored());
        assert_eq!(app.chat().key_draft(), "");
        assert_eq!(store.delete_count(), 1);
        assert_eq!(store.stored(), None);
        // The dialog stays open.
        assert!(app.chat().open());
        let _ = std::fs::remove_file(&shared);
    }

    /// The chat settings are global, not per-document (task 158): the
    /// dialog's state — its store, drafts, and open flag — survives
    /// the document swap's state reset, like the window layout.
    #[test]
    fn the_chat_dialog_survives_a_document_swap() {
        let _guard = CHAT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let file = chat_file("swap");
        core::chat::save(
            &file,
            &core::chat::Settings {
                base_url: "http://example:9999/v1".to_owned(),
                model: "test-model".to_owned(),
            },
        );
        let mut app = ui::App::new();
        app.set_chat_key_store(Arc::new(core::secrets::FakeKeyStore::empty()));
        app.load_chat_settings(&file);
        let _task = update(&mut app, Message::ChatSettings);
        let _task = update(
            &mut app,
            Message::ChatModelChanged {
                text: "draft".to_owned(),
            },
        );

        // Swap in a document: `load` resets the state and preserves
        // the chat's.
        let document =
            core::open::open_document(&fixture_path("sample.pdf")).expect("fixture opens");
        app.load(Arc::new(document), Path::new("sample.pdf"));

        assert!(app.chat().open(), "the dialog survives the swap");
        assert_eq!(app.chat().base_url_draft(), "http://example:9999/v1");
        assert_eq!(app.chat().model_draft(), "draft");
        let _ = std::fs::remove_file(&file);
    }

    /// The canned send seam's outcome (task 159): what the backend
    /// answers the next send with — a reply, or a failure.
    enum CannedOutcome {
        /// Answer with this text.
        Reply(String),
        /// Fail — the send answers with `LlmError::EmptyReply`, whose
        /// fixed message the error row shows; a stand-in for any seam
        /// failure (the `Wire` variant needs a real wire error).
        Fail,
    }

    /// A canned send seam (task 159): the `FakeKeyStore` pattern for
    /// the send side — the chat tests inject it via
    /// `App::set_chat_backend`, so no headless test touches a network.
    /// It answers with the prepared outcome and records the requests
    /// it received, so a test can assert what the send carried.
    struct CannedBackend {
        outcome: CannedOutcome,
        /// The requests received, oldest first: the history and the
        /// page snapshot, as sent.
        requests: Mutex<Vec<(Vec<core::llm::Message>, Option<String>)>>,
    }

    impl CannedBackend {
        fn new(outcome: CannedOutcome) -> Arc<Self> {
            Arc::new(Self {
                outcome,
                requests: Mutex::new(Vec::new()),
            })
        }

        fn requests(&self) -> Vec<(Vec<core::llm::Message>, Option<String>)> {
            self.requests
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        }
    }

    impl core::llm::Backend for CannedBackend {
        // The seam's return type is `llm::BoxFuture`, a private alias
        // of the public `Pin<Box<dyn Future<…> + Send + '_>>`; the
        // expansion is what the trait actually names (the same
        // spelling `ui::state`'s resolving backend carries).
        fn chat(
            &self,
            request: core::llm::Request,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<String, core::llm::LlmError>> + Send + '_>,
        > {
            self.requests
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((request.history, request.page_text));
            let outcome = match &self.outcome {
                CannedOutcome::Reply(text) => Ok(text.clone()),
                CannedOutcome::Fail => Err(core::llm::LlmError::EmptyReply),
            };
            Box::pin(async move { outcome })
        }
    }

    /// Drives a `Task` to its first output message (task 159): the
    /// send arm's `Task::perform` future runs to completion here —
    /// the canned backend's future resolves at once — and the produced
    /// message is returned; the callers feed it back through `update`,
    /// the way the runtime would deliver it.
    fn drive_task(task: Task<Message>) -> Message {
        use futures::stream::StreamExt;

        let mut stream =
            cosmic::iced::runtime::task::into_stream(task).expect("the arm produced a task");
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let cosmic::iced::runtime::Action::Output(message) = action {
                    return message;
                }
            }
            panic!("the task ended without producing a message");
        })
    }

    /// The panel opens from the header menu's row and renders (task
    /// 159): the title, the page-context toggle, and the send action.
    /// The × closes it; the history's survival across the close is
    /// its own test below.
    #[test]
    fn chat_panel_opens_and_renders() {
        use iced_test::simulator;

        let mut app = ui::App::new();
        let _task = update(&mut app, Message::ChatPanelToggled);
        assert!(app.chat_panel().open());

        {
            let mut ui = simulator(view(&app));
            for expected in ["Chat", "include current page", "Send"] {
                assert!(ui.find(expected).is_ok(), "the panel shows {expected:?}");
            }
        }

        let _task = update(&mut app, Message::ChatPanelClosed);
        assert!(!app.chat_panel().open());
    }

    /// The toggle's label tells the truth about what it attaches (task
    /// 204): "include current chapter" while a book is open — the
    /// page story is an emulation anyway — "include current page"
    /// otherwise (the empty-app pin above).
    #[test]
    fn the_include_label_reads_chapter_for_a_book() {
        use iced_test::simulator;

        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::ChatPanelToggled);
        let mut ui = simulator(view(&app));
        assert!(
            ui.find("include current chapter").is_ok(),
            "the book's label names the chapter"
        );
    }

    /// Closing the panel clears nothing (task 159's in-scope list):
    /// the history is the session's, not the panel's — a send's turns
    /// survive the ×, and the reopened panel shows them again.
    ///
    /// Updated for task 166: the reply renders as markdown, and iced's
    /// rich text reports no selector candidate — the reopened panel is
    /// pinned by the user's plain turn and the reply's caption, plus
    /// the history the state still holds.
    #[test]
    fn chat_history_survives_closing_the_panel() {
        use iced_test::simulator;

        let mut app = ui::App::new();
        let canned = CannedBackend::new(CannedOutcome::Reply("canned reply".to_owned()));
        let backend = Arc::clone(&canned);
        app.set_chat_backend(backend);
        let _task = update(&mut app, Message::ChatPanelToggled);
        app.chat_install_draft("hello");
        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);
        assert_eq!(app.chat_panel().history().len(), 2);

        let _task = update(&mut app, Message::ChatPanelClosed);
        assert!(!app.chat_panel().open());
        let _task = update(&mut app, Message::ChatPanelToggled);

        assert_eq!(
            app.chat_panel().history().len(),
            2,
            "the history survives the close and reopen"
        );
        {
            let mut ui = simulator(view(&app));
            // No "canned reply" here (task 166): the reply renders as
            // markdown, and the rich text reports no selector
            // candidate — the caption stands in for the reply's row.
            for expected in ["hello", "Assistant"] {
                assert!(
                    ui.find(expected).is_ok(),
                    "the reopened panel shows {expected:?}"
                );
            }
        }
    }

    /// An app with sample.pdf open and a one-glyph selection on page
    /// one (task 173's tests): the press anchors the fixture's first
    /// glyph — the same point the integration tests pin
    /// (tests/ui/selection.rs's `GLYPH_P`, at the default zoom 2.0) —
    /// so the quote is exactly `"> P"`. The hit test needs no rendered
    /// page: it builds the page's text from the document.
    fn app_with_one_glyph_selection() -> Result<ui::App, core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path)?;
        let mut app = ui::App::new();
        app.load(Arc::new(document), &path);
        app.selection_press(Some(0), Point::new(145.0, 132.0));
        assert_eq!(
            app.selection().expect("the press anchors").text,
            "P",
            "the one-glyph selection"
        );
        Ok(app)
    }

    /// The quote appends and never replaces (task 173): the draft the
    /// user had typed stays ahead of the quote, the two joined by a
    /// blank line — the `> `-prefixed selection joins the end, exactly
    /// as typed text would. The quote builds from the selection's
    /// per-page slices, not the copy's joined text.
    #[test]
    fn quote_appends_to_the_draft_after_a_blank_line() -> Result<(), core::open::OpenError> {
        let mut app = app_with_one_glyph_selection()?;
        app.chat_install_draft("hello");

        let _task = update(&mut app, Message::QuoteSelection);

        assert_eq!(
            app.chat_panel().input(),
            "hello\n\n> P",
            "the typed text stays, the quote joins after a blank line"
        );
        Ok(())
    }

    /// The empty draft takes the quote alone (task 173): no blank
    /// line — the quote is the draft, and the closed panel opened for
    /// it so the quote lands where the user sees it.
    #[test]
    fn quote_becomes_the_draft_when_it_is_empty() -> Result<(), core::open::OpenError> {
        let mut app = app_with_one_glyph_selection()?;

        let _task = update(&mut app, Message::QuoteSelection);

        assert!(app.chat_panel().open(), "the quote opens the closed panel");
        assert_eq!(
            app.chat_panel().input(),
            "> P",
            "the quote is the draft alone — no trailing blank"
        );
        Ok(())
    }

    /// The no-selection case (task 173): the action is a no-op — the
    /// panel stays closed and the draft untouched. The row disables to
    /// match; the menu tests pin that (task 173's menu assertions).
    #[test]
    fn quote_with_no_selection_is_a_no_op() {
        let mut app = ui::App::new();

        let task = update(&mut app, Message::QuoteSelection);

        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the no-op commands nothing"
        );
        assert!(
            !app.chat_panel().open(),
            "the no-op does not open the panel"
        );
        assert_eq!(app.chat_panel().input(), "", "the draft is untouched");
    }

    /// The quote's page join (task 173, on task 171's cross-page
    /// selection): each page's slice prefixed `> `, the pages joined
    /// by a blank quoted line — the quote's recorded join, not the
    /// copy's single newline. The selection: the anchor on page one's
    /// first glyph, the focus on page two's — the same drag
    /// tests/ui/selection.rs pins.
    #[test]
    fn quote_joins_pages_with_a_blank_quoted_line() -> Result<(), core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path)?;
        let mut app = ui::App::new();
        app.load(Arc::new(document), &path);
        app.selection_press(Some(0), Point::new(145.0, 132.0));
        app.selection_drag(Some(1), Point::new(145.0, 132.0));

        let _task = update(&mut app, Message::QuoteSelection);

        assert_eq!(
            app.chat_panel().input(),
            "> Provoli fixture: page one\n>\n> P",
            "each page's slice prefixed, the pages joined by a blank quoted line"
        );
        Ok(())
    }

    /// The wire (task 173): after the quote, the send carries the
    /// draft verbatim — the quote travels as the user's turn, no wire
    /// change; the user turn renders plain (task 166), so the quote
    /// reads as quoted lines in the history.
    #[test]
    fn quote_travels_verbatim_on_the_wire() -> Result<(), core::open::OpenError> {
        let mut app = app_with_one_glyph_selection()?;
        let canned = CannedBackend::new(CannedOutcome::Reply("canned reply".to_owned()));
        let backend = Arc::clone(&canned);
        app.set_chat_backend(backend);

        let _task = update(&mut app, Message::QuoteSelection);
        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);

        let requests = canned.requests();
        let [(history, _)] = requests.as_slice() else {
            panic!("the send reached the backend once, got {}", requests.len());
        };
        let [turn] = history.as_slice() else {
            panic!("the history carries the one turn, got {}", history.len());
        };
        assert_eq!(turn.role, core::llm::Role::User);
        assert_eq!(
            turn.text, "> P",
            "the draft travels verbatim — quote and all"
        );
        Ok(())
    }

    /// A second send while one is in flight is ignored (task 159):
    /// the pending send owns the turn — the arm produces no second
    /// task, so the first reply is the one that lands (the Send
    /// button disables to match).
    #[test]
    fn chat_send_while_pending_is_ignored() {
        let mut app = ui::App::new();
        app.set_chat_backend(CannedBackend::new(CannedOutcome::Reply("one".to_owned())));
        app.chat_install_draft("first");
        // Undriven: the send is in flight (`pending`), as the runtime
        // holds it between the arm and the reply.
        let _in_flight = update(&mut app, Message::ChatSend);
        assert!(app.chat_panel().pending());

        let second = update(&mut app, Message::ChatSend);
        assert!(cosmic::iced::runtime::task::into_stream(second).is_none());
        assert_eq!(
            app.chat_panel().history().len(),
            1,
            "the turn is not duplicated"
        );
    }

    /// The send runs through the seam as a background task (task
    /// 159): the typed turn joins the history, the seam's canned
    /// reply arrives as `ChatReplyArrived` and joins as the
    /// assistant's turn, the input clears — and the panel renders both
    /// turns under their role captions. No network: the canned
    /// backend stands in for the seam.
    ///
    /// Updated for task 166: the history holds turns — the role and
    /// the raw text plus the reply's parsed markdown — so the
    /// comparison reads the role and text pairs (a `Turn` has no
    /// `PartialEq`: `markdown::Content` has none). And the reply's
    /// text no longer shows through `ui.find`: the assistant's turn
    /// renders as markdown, and iced's rich text reports no selector
    /// candidate — the captions and the user's plain turn still do.
    #[test]
    fn chat_send_runs_the_seam_and_the_reply_joins_the_history() {
        use iced_test::simulator;

        let mut app = ui::App::new();
        let canned = CannedBackend::new(CannedOutcome::Reply("canned reply".to_owned()));
        let backend = Arc::clone(&canned);
        app.set_chat_backend(backend);
        let _task = update(&mut app, Message::ChatPanelToggled);
        app.chat_install_draft("hello");

        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);

        // The user's turn and the model's reply, in order (task 166:
        // the role and the raw text; the parsed markdown is pinned by
        // the markdown tests below).
        let history: Vec<(&core::llm::Role, &str)> = app
            .chat_panel()
            .history()
            .iter()
            .map(|turn| (&turn.role, turn.text.as_str()))
            .collect();
        assert_eq!(
            history,
            &[
                (&core::llm::Role::User, "hello"),
                (&core::llm::Role::Assistant, "canned reply"),
            ]
        );
        assert_eq!(app.chat_panel().input(), "");
        assert!(!app.chat_panel().pending());
        assert_eq!(app.chat_panel().error(), None);
        // What the seam received: the history as sent, no page context.
        let requests = canned.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].1, None);
        assert_eq!(requests[0].0.len(), 1);

        {
            let mut ui = simulator(view(&app));
            // No "canned reply" here (task 166): the reply renders as
            // markdown, and the rich text reports no selector
            // candidate — that the reply renders at all is pinned by
            // `the_panel_renders_a_markdown_reply` below.
            for expected in ["You", "Assistant", "hello"] {
                assert!(ui.find(expected).is_ok(), "the panel shows {expected:?}");
            }
        }
    }

    /// Sends one turn with the canned backend replying `reply`, and
    /// returns the app with the exchange in the history — the shared
    /// driver for task 166's markdown tests.
    fn send_canned_reply(reply: &str) -> ui::App {
        let mut app = ui::App::new();
        let canned = CannedBackend::new(CannedOutcome::Reply(reply.to_owned()));
        let backend = Arc::clone(&canned);
        app.set_chat_backend(backend);
        let _task = update(&mut app, Message::ChatPanelToggled);
        app.chat_install_draft("ask");
        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);
        app
    }

    /// The rendered spans of a parsed reply's first paragraph (task
    /// 166's tests): the markdown style is the dark palette's —
    /// deterministic, and independent of the global theme — and the
    /// span fields are public, so the asserts read them directly.
    fn paragraph_spans(
        content: &cosmic::iced::widget::markdown::Content,
    ) -> std::sync::Arc<[cosmic::iced::widget::text::Span<'static, String>]> {
        let style = cosmic::iced::widget::markdown::Style::from(cosmic::iced::theme::Palette::DARK);
        content
            .items()
            .iter()
            .find_map(|item| match item {
                cosmic::iced::widget::markdown::Item::Paragraph(text) => Some(text),
                _ => None,
            })
            .expect("the reply has a paragraph")
            .spans(style)
    }

    /// The reader's own turn stays plain text and the reply joins
    /// parsed (task 166): the user's turn carries no markdown —
    /// parsing what they typed would mangle it — and the assistant's
    /// carries the reply parsed once, when it arrived.
    #[test]
    fn the_readers_turn_stays_plain_and_the_reply_joins_parsed() {
        let app = send_canned_reply("**bold** reply");
        let history = app.chat_panel().history();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].role, core::llm::Role::User);
        assert!(
            history[0].markdown.is_none(),
            "the reader's turn stays plain"
        );
        assert_eq!(history[1].role, core::llm::Role::Assistant);
        assert_eq!(history[1].text, "**bold** reply");
        assert!(history[1].markdown.is_some(), "the reply joins parsed");
    }

    /// Markdown's inline marks reach the rendered spans (task 166):
    /// `**bold**` parses to a span carrying the bold font weight and
    /// `` `code` `` to the monospace font — the acceptance pins, read
    /// off the span fields.
    #[test]
    fn bold_and_code_parse_to_their_marked_spans() {
        let app = send_canned_reply("**bold** and `code`");
        let content = app.chat_panel().history()[1]
            .markdown
            .as_ref()
            .expect("the reply joins parsed");
        let spans = paragraph_spans(content);
        // The paragraph's three spans: bold, the plain connector, the
        // inline code.
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].text, "bold");
        assert_eq!(
            spans[0].font.as_ref().map(|font| font.weight),
            Some(cosmic::iced::font::Weight::Bold),
            "bold parses to the bold weight"
        );
        assert_eq!(spans[2].text, "code");
        assert_eq!(
            spans[2].font,
            Some(cosmic::iced::Font::MONOSPACE),
            "inline code parses to the monospace font"
        );
    }

    /// Block-level replies parse to their item kinds (task 166): a
    /// heading reply to `Item::Heading`, a list reply to `Item::List`
    /// — the markdown widget lays each kind out itself.
    #[test]
    fn headings_and_lists_parse_to_their_item_kinds() {
        let app = send_canned_reply("# Title\n\n- one\n- two");
        let content = app.chat_panel().history()[1]
            .markdown
            .as_ref()
            .expect("the reply joins parsed");
        let items = content.items();
        assert!(
            matches!(
                items.first(),
                Some(cosmic::iced::widget::markdown::Item::Heading(..))
            ),
            "the heading reply starts with a heading"
        );
        assert!(
            items
                .iter()
                .any(|item| matches!(item, cosmic::iced::widget::markdown::Item::List { .. })),
            "the list reply holds a list"
        );
    }

    /// A link in a reply carries its URL to the rendered span (task
    /// 166): the span's `link` field — what the click mechanism reads
    /// — holds the reply's link target.
    #[test]
    fn a_link_in_a_reply_carries_its_url() {
        let app = send_canned_reply("[the docs](https://example.com/docs)");
        let content = app.chat_panel().history()[1]
            .markdown
            .as_ref()
            .expect("the reply joins parsed");
        let spans = paragraph_spans(content);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].link.as_deref(), Some("https://example.com/docs"));
    }

    /// The panel renders a markdown reply headless (task 166): the
    /// simulator builds and lays out the whole view — the markdown
    /// widget included — without a panic. The reply's own text is not
    /// assertable through `ui.find`: iced's rich text reports no
    /// selector candidate; the caption does.
    #[test]
    fn the_panel_renders_a_markdown_reply() {
        use iced_test::simulator;

        let app = send_canned_reply("**bold**, `code`, [link](https://example.com)");
        let mut ui = simulator(view(&app));
        assert!(ui.find("Assistant").is_ok(), "the reply's caption shows");
    }

    /// A link click produces the app's link message (task 166): the
    /// simulator points the cursor at the reply's link — anchored
    /// below the "Assistant" caption, which sits directly above the
    /// paragraph — and clicks; the rich text's press/release emits the
    /// span's URL, and the row maps it to `Message::ChatLinkClicked`.
    /// The spawn itself (`xdg-open`) is verified visually, per the
    /// task's acceptance.
    #[test]
    fn a_link_click_produces_the_link_message() {
        use iced_test::simulator;
        use iced_test::simulator::click;

        let url = "https://example.com/docs";
        let app = send_canned_reply(&format!(
            "[this long link label spans most of the panel]({url})"
        ));
        let mut ui = simulator(view(&app));

        // The caption sits directly above the reply's paragraph (the
        // row column's spacing); the click lands a few pixels below
        // it — inside the paragraph's first rows, over the link span.
        let caption = ui.find("Assistant").expect("the caption shows");
        let bounds = caption.visible_bounds().expect("the caption is visible");
        let spacing = cosmic::theme::spacing().space_xxxs as f32;
        ui.point_at(cosmic::iced::Point::new(
            bounds.center_x(),
            bounds.y + bounds.height + spacing + 8.0,
        ));
        ui.simulate(click());

        let clicked = ui
            .into_messages()
            .any(|message| matches!(message, Message::ChatLinkClicked { ref uri } if uri == url));
        assert!(clicked, "the link click produced the link message");
    }

    /// A failed send shows the error row and keeps the user's turn
    /// (task 159): the seam's failure displays in the panel, the
    /// history keeps what was asked, and the input stays usable.
    #[test]
    fn chat_send_failure_shows_the_error_row() {
        let mut app = ui::App::new();
        app.set_chat_backend(CannedBackend::new(CannedOutcome::Fail));
        let _task = update(&mut app, Message::ChatPanelToggled);
        app.chat_install_draft("hello");
        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);

        assert!(!app.chat_panel().pending());
        assert_eq!(app.chat_panel().error(), Some("the model returned no text"));
        assert_eq!(app.chat_panel().history().len(), 1, "the user's turn stays");
        // The input stays usable: a new turn types and sends again.
        app.chat_install_draft("again");
        assert_eq!(app.chat_panel().input(), "again");
    }

    /// A blank turn sends nothing (task 159): the arm produces no
    /// task and the history stays empty — the send is the user's
    /// typed turn, nothing else.
    #[test]
    fn chat_send_with_blank_input_sends_nothing() {
        let mut app = ui::App::new();
        app.set_chat_backend(CannedBackend::new(CannedOutcome::Reply(
            "unused".to_owned(),
        )));
        app.chat_install_draft("   ");
        let task = update(&mut app, Message::ChatSend);
        assert!(cosmic::iced::runtime::task::into_stream(task).is_none());
        assert!(app.chat_panel().history().is_empty());
        assert!(!app.chat_panel().pending());
    }

    /// The typed draft (task 175): each keystroke arrives as an edit
    /// action and applies to the content the app owns — the field
    /// renders what `chat_edit` applies, so the draft reads back as
    /// typed.
    #[test]
    fn chat_edits_apply_to_the_draft() {
        let mut app = ui::App::new();
        for c in "hi".chars() {
            app.chat_edit(text_editor::Action::Edit(text_editor::Edit::Insert(c)));
        }
        assert_eq!(app.chat_panel().input(), "hi");
    }

    /// The newline edit (task 175): Shift+Enter's `Edit::Enter` breaks
    /// the line at the cursor — the draft holds the newline, as typed.
    #[test]
    fn chat_edit_enter_breaks_the_line() {
        let mut app = ui::App::new();
        app.chat_edit(text_editor::Action::Edit(text_editor::Edit::Insert('a')));
        app.chat_edit(text_editor::Action::Edit(text_editor::Edit::Enter));
        assert_eq!(
            app.chat_panel().input(),
            "a\n",
            "the line breaks at the cursor"
        );
    }

    /// The paste preservation (task 175): a multiline paste arrives as
    /// one `Edit::Paste` the content inserts whole — the newlines
    /// survive, the owner's report of the single-line field's fix.
    #[test]
    fn chat_edit_paste_keeps_the_newlines() {
        let mut app = ui::App::new();
        app.chat_edit(text_editor::Action::Edit(text_editor::Edit::Paste(
            Arc::new("one\ntwo".to_owned()),
        )));
        assert_eq!(
            app.chat_panel().input(),
            "one\ntwo",
            "the pasted lines stay"
        );
    }

    /// With the toggle on, the send snapshots the current page's text
    /// (task 159): the request carries what the user is looking at,
    /// extracted through the same path the search uses. The panel's
    /// open flag, the include-page toggle, and the seam survive the
    /// document load (task 158's preservation, task 165's split) —
    /// the conversation itself is cleared, and the send here starts
    /// the incoming document's fresh one.
    #[test]
    fn chat_send_with_the_toggle_on_carries_the_page_text() -> Result<(), core::open::OpenError> {
        let mut app = ui::App::new();
        let canned = CannedBackend::new(CannedOutcome::Reply("noted".to_owned()));
        let backend = Arc::clone(&canned);
        app.set_chat_backend(backend);
        let _task = update(&mut app, Message::ChatPanelToggled);
        let _task = update(&mut app, Message::ChatIncludePageToggled);

        // The document swaps in under the panel: `load` resets the
        // state and preserves the panel's open flag, the toggle, and
        // the seam's. A draft typed before the switch would drop with
        // the old document's conversation (task 165), so the question
        // is typed after, about the incoming document.
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        app.load(Arc::new(document), Path::new("sample.pdf"));
        assert!(app.chat_panel().open(), "the panel survives the swap");
        app.chat_install_draft("what is this?");

        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);

        let requests = canned.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].1.as_deref(),
            Some("Provoli fixture: page one"),
            "the send carries the current page's text"
        );
        Ok(())
    }

    /// With the toggle on, the send with a book open attaches the
    /// chapter under the scroll's prose (task 204) — a book has no PDF
    /// text layer, and the page story is an emulation, so the chapter
    /// is the honest unit. At boot the run's slot names the first
    /// chapter.
    #[test]
    fn chat_send_with_the_toggle_on_carries_the_chapter_for_a_book() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let book = core::epub::open_book(&fixture_path("book.epub")).expect("the fixture opens");
        let _task = update(&mut app, Message::ChatPanelToggled);
        let _task = update(&mut app, Message::ChatIncludePageToggled);
        app.chat_install_draft("what is this?");

        let request = app.chat_send_request().expect("the turn sends");
        assert_eq!(
            request.page_text.as_deref(),
            Some(book.chapters()[0].text()),
            "the send carries the chapter's prose"
        );
    }

    /// A document switch clears the conversation (task 165): the
    /// history, the draft, and the error row belong to the document
    /// being read — the outgoing document's turns, a fresh draft, and
    /// a failed send's error row all drop with it. The panel's open
    /// flag and the include-page toggle are the reader's and survive.
    #[test]
    fn chat_document_switch_clears_the_conversation() -> Result<(), core::open::OpenError> {
        let mut app = ui::App::new();
        app.set_chat_backend(CannedBackend::new(CannedOutcome::Fail));
        let _task = update(&mut app, Message::ChatPanelToggled);
        let _task = update(&mut app, Message::ChatIncludePageToggled);
        app.chat_install_draft("what is this?");
        // The send fails: the turn is in the history, the error row shows.
        let message = drive_task(update(&mut app, Message::ChatSend));
        let _task = update(&mut app, message);
        assert_eq!(app.chat_panel().history().len(), 1, "the turn joined");
        assert!(app.chat_panel().error().is_some(), "the error row shows");
        // A fresh draft typed after the failure — it drops too.
        app.chat_install_draft("and this?");

        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        app.load(Arc::new(document), Path::new("sample.pdf"));

        assert!(
            app.chat_panel().history().is_empty(),
            "the history is the document's"
        );
        assert_eq!(app.chat_panel().input(), "", "the draft drops");
        assert!(app.chat_panel().error().is_none(), "the error drops");
        assert!(app.chat_panel().open(), "the open flag is the reader's");
        assert!(
            app.chat_panel().include_page(),
            "the toggle is the reader's"
        );
        Ok(())
    }

    /// An in-flight send's reply is dropped after a document switch
    /// (task 165): the send captured the outgoing document's
    /// generation, so its reply arrives stale — the new document's
    /// history, error row, and pending flag stay untouched.
    #[test]
    fn chat_reply_after_a_document_switch_is_dropped() -> Result<(), core::open::OpenError> {
        let mut app = ui::App::new();
        app.set_chat_backend(CannedBackend::new(CannedOutcome::Reply("stale".to_owned())));
        let _task = update(&mut app, Message::ChatPanelToggled);
        app.chat_install_draft("hello");
        // Undriven: the send is in flight, as the runtime holds it
        // between the arm and the reply (task 159's pattern).
        let message = update(&mut app, Message::ChatSend);
        assert!(app.chat_panel().pending());

        // The document switches while the reply is still out.
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        app.load(Arc::new(document), Path::new("sample.pdf"));
        assert!(!app.chat_panel().pending(), "the send is abandoned");

        // The stale reply lands: dropped whole.
        let _task = update(&mut app, drive_task(message));
        assert!(
            app.chat_panel().history().is_empty(),
            "the stale reply does not join the new conversation"
        );
        assert!(app.chat_panel().error().is_none());
        Ok(())
    }

    #[test]
    fn boot_with_error_keeps_app_usable() {
        let (app, _task) = boot_with(Path::new("/nonexistent/provoli-test-missing.pdf"));
        assert!(!app.has_page());
        let _element = ui::panes_row(
            &app,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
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
        let (app, _task) = load_document(Arc::new(document), &fixture_path("render-error.pdf"));
        assert!(!app.has_page());
        let _element = ui::panes_row(
            &app,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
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
        assert!(task_messages(render_task(doc, ui::Pane::Main, 1.0, pages, 0)).is_empty());
        Ok(())
    }

    #[test]
    fn update_scrolled_requests_the_new_viewport() -> Result<(), core::open::OpenError> {
        // The fixture opens on page 1: the boot request covers it and
        // the render buffer on each side (0-based pages 0-2).
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
        );
        // A report naming a far page (its top is the 5th of the
        // 1594-px rows) requests that page's viewport plus buffer,
        // main pane only — the left pane's viewport did not move.
        let task = update(
            &mut app,
            Message::Scrolled {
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
        );
        fn report() -> Message {
            Message::Scrolled {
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

    /// The main pane's scroll offset survives the view's structural
    /// changes (task 167): toggling the search, opening and closing
    /// the chat panel, and opening and closing the About popup. Each
    /// of these changes the widget tree's shape — a layer appears over
    /// the pane, the body gains the chat panel, the popup wrapper
    /// gains its backdrop — and iced rebuilds the subtree below any
    /// widget whose tag changed, resetting the scrollable's state with
    /// it. The offset the wheel's `Scrolled` message reports is the
    /// observable: it continues from the previous one only if the
    /// state survived the rebuild.
    #[test]
    fn scroll_offset_survives_structural_view_changes() -> Result<(), core::open::OpenError> {
        use futures::executor::block_on;
        use iced_test::core::renderer::Headless;
        use iced_test::core::{Font, Pixels};
        use iced_test::runtime::user_interface::Cache;

        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
        );
        let mut renderer = block_on(<cosmic::Renderer as Headless>::new(
            Font::with_name("Fira Sans"),
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");

        // The first tick scrolls the pane down; every later tick must
        // continue from the previous offset — a reset would report the
        // first offset again.
        let (cache, offset) = wheel_frame(&app, Cache::new(), &mut renderer);
        assert_eq!(offset, Some(200.0), "the first wheel scrolls the pane");

        // The search counter's layer appears over the pane …
        let _task = update(&mut app, Message::SearchToggled);
        let (cache, offset) = wheel_frame(&app, cache, &mut renderer);
        assert_eq!(offset, Some(400.0), "opening the search kept the scroll");

        // … and leaves again.
        let _task = update(&mut app, Message::SearchToggled);
        let (cache, offset) = wheel_frame(&app, cache, &mut renderer);
        assert_eq!(offset, Some(600.0), "closing the search kept the scroll");

        // The chat panel docks over the panes.
        let _task = update(&mut app, Message::ChatPanelToggled);
        let (cache, offset) = wheel_frame(&app, cache, &mut renderer);
        assert_eq!(offset, Some(800.0), "opening the chat kept the scroll");

        let _task = update(&mut app, Message::ChatPanelToggled);
        let (cache, offset) = wheel_frame(&app, cache, &mut renderer);
        assert_eq!(offset, Some(1000.0), "closing the chat kept the scroll");

        // The About popup wraps the body; its backdrop joins the tree
        // while it is open. No wheel while it is open — the backdrop's
        // mouse area sits over the pane — so both popup frames are
        // rebuild-only.
        let _task = update(&mut app, Message::About);
        let cache = rebuild_frame(&app, cache, &mut renderer);
        let _task = update(&mut app, Message::AboutClosed);
        let (_cache, offset) = wheel_frame(&app, cache, &mut renderer);
        assert_eq!(offset, Some(1200.0), "the About popup kept the scroll");

        Ok(())
    }

    /// One frame of the app's loop: rebuild `app`'s view over the
    /// carried cache, deliver one wheel tick over the main pane, and
    /// report the pane's new scroll offset from the `Scrolled` message
    /// the scrollable produces.
    fn wheel_frame(
        app: &ui::App,
        cache: iced_test::runtime::user_interface::Cache,
        renderer: &mut cosmic::Renderer,
    ) -> (iced_test::runtime::user_interface::Cache, Option<f32>) {
        use iced_test::core::clipboard::Null;
        use iced_test::core::mouse::{Cursor, Event as MouseEvent, ScrollDelta};
        use iced_test::core::{Event, Point, Size};
        use iced_test::runtime::UserInterface;

        let mut ui = UserInterface::build(view(app), Size::new(1024.0, 768.0), cache, renderer);
        let mut messages = Vec::new();
        ui.update(
            // A negative y delta scrolls down: the scrollable flips the
            // sign, so a positive one hits the top's clamp at offset 0.
            // The cursor sits over the main pane — the outline pane
            // ends at x = 160, and the chat panel docks right.
            &[Event::Mouse(MouseEvent::WheelScrolled {
                delta: ScrollDelta::Pixels { x: 0.0, y: -200.0 },
            })],
            Cursor::Available(Point::new(250.0, 400.0)),
            renderer,
            &mut Null,
            &mut messages,
        );
        let offset = main_offset(&messages);
        (ui.into_cache(), offset)
    }

    /// A rebuild without a wheel tick: the tree changes shape (a layer
    /// appears or leaves), but nothing scrolls.
    fn rebuild_frame(
        app: &ui::App,
        cache: iced_test::runtime::user_interface::Cache,
        renderer: &mut cosmic::Renderer,
    ) -> iced_test::runtime::user_interface::Cache {
        use iced_test::core::Size;
        use iced_test::runtime::UserInterface;

        UserInterface::build(view(app), Size::new(1024.0, 768.0), cache, renderer).into_cache()
    }

    /// The main pane's offset from the `Scrolled` message a wheel tick
    /// produces, if any.
    fn main_offset(messages: &[Message]) -> Option<f32> {
        messages.iter().find_map(|message| match message {
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset,
                ..
            } => Some(*offset),
            _ => None,
        })
    }

    #[test]
    fn update_zoom_rerenders_the_viewport() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("many-pages.pdf"))?),
            &fixture_path("many-pages.pdf"),
        );
        // The viewport is the top of the document (nothing scrolled, the
        // height unknown): a zoom re-prepares the pages at the new scale
        // and re-requests the same range, plus a command that keeps the
        // current page's top in view.
        let task = update(
            &mut app,
            Message::Zoom {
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
        );
        let task = update(
            &mut app,
            Message::Zoom {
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
        );
        // Step to the top clamp: the steps that no longer move the scale
        // are no-ops, with no task.
        while app.set_zoom(ui::Zoom::In).is_some() {}
        assert_eq!(app.zoom(), ui::MAX_ZOOM);
        let task = update(
            &mut app,
            Message::Zoom {
                change: ui::Zoom::In,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "a step at the clamp asks for nothing"
        );
        Ok(())
    }

    /// Task 177: the `ScaleFactor` arm re-fires the renders at the new
    /// density — the fixture's viewport in both panes, at the factor
    /// times the logical scales (the main pane's zoom, the thumbnails'
    /// `THUMBNAIL_SCALE`).
    #[test]
    fn update_scale_factor_rerenders_both_panes() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = boot_with(&fixture_path("sample.pdf"));
        // The factor arrives with the window's first report — its
        // `Opened` query's answer, or the compositor's first
        // `Rescaled`: the viewport re-renders at 1.25× the logical
        // scales, the layout staying in logical space.
        let task = update(&mut app, Message::ScaleFactor(1.25));
        let messages = task_messages(task);
        assert_eq!(
            page_indices_of(&messages)
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from([0, 1]),
            "the main pane's pages re-render at the new density"
        );
        assert_eq!(
            thumbnail_indices_of(&messages)
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from([0, 1]),
            "the thumbnails re-render at the new density too"
        );
        assert_eq!(app.scale_factor(), 1.25);
        Ok(())
    }

    /// Task 177: an unchanged factor is a no-op — the window's `Opened`
    /// query and the compositor's first `Rescaled` can both name the
    /// factor already in place, and a repeat must not re-render.
    #[test]
    fn update_scale_factor_unchanged_is_a_noop() -> Result<(), core::open::OpenError> {
        let (mut app, _boot) = boot_with(&fixture_path("sample.pdf"));
        let task = update(&mut app, Message::ScaleFactor(1.0));
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the unchanged factor asks for nothing"
        );
        Ok(())
    }

    /// Task 177: the window's `Opened` report asks the runtime for the
    /// window's scale factor — the initial factor, which the compositor
    /// may never report as a `Rescaled` event (integer scaling, X11).
    /// The query's answer is the `ScaleFactor` message; headlessly the
    /// channel stays empty, so the task carries no message — and never
    /// hangs: the action's drop ends the oneshot's stream.
    #[test]
    fn update_window_opened_asks_for_the_scale_factor() {
        let mut app = ui::App::new();
        // The query task exists — not `Task::none()`.
        let probe = update(
            &mut app,
            Message::WindowOpened {
                id: cosmic::iced::window::Id::RESERVED,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(probe).is_some(),
            "the query task exists"
        );
        // Headlessly the channel stays empty: the task completes with
        // no message — the action's drop ends the oneshot's stream, so
        // nothing hangs.
        let task = update(
            &mut app,
            Message::WindowOpened {
                id: cosmic::iced::window::Id::RESERVED,
            },
        );
        assert!(task_messages(task).is_empty(), "no answer headlessly");
    }

    #[test]
    fn update_stores_rendered_page() {
        let mut app = ui::App::new();
        app.prepare_pages(&[(2, 2)]);
        let generation = app.render_generation();
        let _task = update(
            &mut app,
            Message::PageRendered {
                index: 0,
                generation,
                image: dummy_page(),
            },
        );
        assert!(app.has_page());
    }

    #[test]
    fn update_stores_rendered_thumbnail() {
        let mut app = ui::App::new();
        app.prepare_thumbnails(&[(2, 2)]);
        let generation = app.render_generation();
        let _task = update(
            &mut app,
            Message::ThumbnailRendered {
                index: 0,
                generation,
                image: dummy_page(),
            },
        );
        assert!(app.has_thumbnail());
    }

    /// Task 216: a render queued for the outgoing document can land
    /// after the reader opened another — the background task is never
    /// cancelled, and its messages carry the pre-swap generation. Fed
    /// through `update`, the mismatched stamp drops them before the
    /// write: the new document's slots stay pending.
    #[test]
    fn stale_pdf_render_drops_after_document_switch() -> Result<(), core::open::OpenError> {
        let (mut app, boot) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
        );
        // The boot task's messages: the fixture's pages and thumbnails,
        // stamped with the generation the boot captured.
        let stale = task_messages(boot);
        assert!(!stale.is_empty(), "the fixture renders");
        // The switch: a different document loads through the picker's
        // path, bumping the generation.
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("many-pages.pdf"),
            },
        );
        // The stale renders land after the switch: dropped — the stamp
        // no longer matches — and the new document's slots stay pending
        // (the new render task is not run here).
        for message in stale {
            let _task = update(&mut app, message);
        }
        assert!(!app.has_page(), "the stale pages dropped");
        assert!(!app.has_thumbnail(), "the stale thumbnails dropped");
        Ok(())
    }

    /// Task 216: the book-to-book collision — chapter 0's `(unit,
    /// page)` pairs are positionally identical across books, so task
    /// 194's pair guard cannot see the swap: the old book's renders
    /// would land in the new book's slots. The stamp drops them
    /// before the pair lookup even runs.
    #[test]
    fn stale_book_render_drops_after_book_switch() {
        let (mut app, boot) = boot_with(&fixture_path("book.epub"));
        // The boot renders chapter 0's pages at the pre-swap
        // generation.
        let stale = task_messages(boot);
        assert!(
            stale
                .iter()
                .any(|message| matches!(message, Message::BookPageRendered { .. })),
            "the boot renders the chapter"
        );
        // The switch: another book loads through the picker's path,
        // bumping the generation. Chapter 0's pairs collide with the
        // new run's — the collision the pair guard cannot see.
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("book3.epub"),
            },
        );
        // The stale renders land after the switch: dropped — the stamp
        // no longer matches — and the new book's slots stay pending.
        for message in stale {
            let _task = update(&mut app, message);
        }
        assert!(!app.has_page(), "the stale book pages dropped");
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
                path: fixture_path("sample.pdf"),
            },
        );
        // The fixture's two pages are prepared in both panes (the images
        // arrive with the background render task, which tests do not run)
        // and the document is usable for search.
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        assert_eq!(app.page_tops(ui::Pane::Left).len(), 2);
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168).
        settle(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 2)));
    }

    #[test]
    fn update_file_chosen_rejects_non_pdf() -> Result<(), core::open::OpenError> {
        // A non-PDF file is rejected gracefully: the error is logged,
        // the loaded document untouched.
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
        );
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168).
        settle(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 2)));

        let _task = update(
            &mut app,
            Message::FileChosen {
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
    fn boot_with_opens_an_epub_as_a_book() {
        // The format dispatch (tasks 179, 185): booting an `.epub`
        // goes through the book seam — the book is open with its first
        // chapter, the left pane opens in the Chapters mode, and the
        // shown chapter's pages are prepared and rendered like a
        // document's.
        let (app, task) = boot_with(&fixture_path("book.epub"));
        assert!(app.has_book());
        assert!(!app.has_document(), "a book loads no document");
        assert_eq!(app.book_chapter(), 0);
        assert_eq!(app.left_mode(), ui::LeftMode::Chapters);
        let chapter = app.current_chapter().expect("the first chapter shows");
        assert_eq!(chapter.title(), Some("Chapter 1"));
        // The chapter's slots are prepared: the scroll range exists
        // before any pixel does (the page machinery, task 185).
        assert!(
            !app.page_tops(ui::Pane::Main).is_empty(),
            "the chapter's pages are prepared"
        );
        // The boot task renders the chapter's top (task 185): page 0
        // of the shown chapter, nearest first.
        let messages = task_messages(task);
        let rendered: Vec<(usize, usize)> = messages
            .iter()
            .filter_map(|message| match message {
                Message::BookPageRendered { unit, page, .. } => Some((*unit, *page)),
                _ => None,
            })
            .collect();
        assert!(
            rendered.contains(&(0, 0)),
            "the boot renders the shown chapter's first page"
        );
        assert!(
            rendered.iter().all(|&(unit, _)| unit == 0),
            "the boot renders only the shown chapter"
        );
    }

    /// Task 185: a chapter switch re-prepares the slots — the shown
    /// chapter's page count and geometry replace the old chapter's, and
    /// the new chapter's top pages render from there.
    #[test]
    fn update_chapter_clicked_renders_the_new_chapter() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let task = update(&mut app, Message::ChapterClicked { chapter: 1 });
        assert_eq!(app.book_chapter(), 1);
        assert!(
            !app.page_tops(ui::Pane::Main).is_empty(),
            "the new chapter's pages are prepared"
        );
        let messages = task_messages(task);
        assert!(
            messages.iter().any(|message| matches!(
                message,
                Message::BookPageRendered {
                    unit: 1,
                    page: 0,
                    ..
                }
            )),
            "the new chapter's first page renders"
        );
    }

    /// Task 185: a stale render drops — an image whose `(unit, page)`
    /// pair the run no longer holds lands nowhere. A chapter switch
    /// mid-render leaves the old chapter's job in flight; when its
    /// image arrives under a pair the new run does not hold, the arm
    /// drops it and the new run's own task fills the slots. (Task 197:
    /// the re-origin keeps the clicked chapter's predecessor as buffer,
    /// so the dropped pair must be one the new run truly lacks —
    /// chapter 0, beyond the [chapter 1, chapter 2] run's head.)
    #[test]
    fn update_stale_book_render_drops() {
        let (mut app, _task) = boot_with(&fixture_path("book3.epub"));
        // Switch to chapter 2: the run re-origins to [chapter 1,
        // chapter 2] — the buffer chapter 1 leads it.
        let _task = update(&mut app, Message::ChapterClicked { chapter: 2 });
        let rendered_before = app.pages_rendered();
        // A stale image arrives under chapter 0's unit — the chapter
        // shown when the render started, now beyond the run's head.
        // The stamp is the current generation: the pair guard — not
        // the stamp guard (task 216) — is what drops this image.
        let image = Handle::from_rgba(2, 2, vec![0u8; 16]);
        let generation = app.render_generation();
        let task = update(
            &mut app,
            Message::BookPageRendered {
                unit: 0,
                page: 0,
                generation,
                image,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the stale image asks for nothing"
        );
        assert_eq!(
            app.pages_rendered(),
            rendered_before,
            "the stale image painted no page"
        );
    }

    /// Task 206: searching a book works like searching a PDF — the
    /// query settles on the settling tick, the book's search runs as
    /// per-chapter jobs on the render worker, and the results carry the
    /// chapter, the page slice, and the match's box (CSS px, the
    /// bottom-left page frame the highlight overlay maps).
    #[test]
    fn update_book_search_finds_matches_with_page_and_rect() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);

        // One hit: chapter 1's "dark and stormy night".
        assert_eq!(app.search().current_position(), Some((1, 1)));
        let matches = app.search().book_matches();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].unit, 0);
        assert_eq!(matches[0].page, 0);
        // The box is the matched text's own: past the left margin,
        // inside the page frame, and taller than nothing.
        let rect = &matches[0].rect;
        assert!(rect.x > 0.0, "the match starts past the margin: {}", rect.x);
        assert!(rect.width > 0.0 && rect.height > 0.0);
        assert!(
            rect.x + rect.width <= crate::core::pages::PAGE_WIDTH_CSS as f32 + 1.0,
            "the match fits the page width"
        );
        assert!(
            rect.y >= 0.0 && rect.y + rect.height <= crate::core::pages::PAGE_HEIGHT_CSS as f32,
            "the box sits inside the page frame: {:?}",
            rect
        );
    }

    /// Task 206: ‹/› steps through a book's matches and the scroll
    /// follows — landing beyond the lazy run re-origins it around the
    /// target (the chapter-click machinery), and the landed chapter's
    /// pages render from there.
    #[test]
    fn update_book_search_step_walks_matches_and_follows_the_scroll() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "The".to_string(),
            },
        );
        settle_book(&mut app);
        // Two hits: "The second paragraph" (chapter 1) and "The story
        // continues here." (chapter 2).
        assert_eq!(app.search().current_position(), Some((1, 2)));

        // The initial run holds chapter 1 only — stepping to the second
        // match re-origins the run around chapter 2 and lands on its
        // first slot.
        let task = update(
            &mut app,
            Message::SearchStep {
                step: ui::SearchStep::Next,
            },
        );
        assert_eq!(app.book_chapter(), 1);
        let slot = app
            .book_run()
            .iter()
            .position(|&(unit, page)| unit == 1 && page == 0)
            .expect("the run holds the landing");
        assert_eq!(app.current_page(), slot);
        let rendered: Vec<(usize, usize)> = task_messages(task)
            .iter()
            .filter_map(|message| match message {
                Message::BookPageRendered { unit, page, .. } => Some((*unit, *page)),
                _ => None,
            })
            .collect();
        assert!(
            rendered.contains(&(1, 0)),
            "the landed chapter's first page renders: {rendered:?}"
        );

        // Stepping back lands on chapter 1's first slot — inside the
        // (now longer) run, no re-origin.
        let _task = update(
            &mut app,
            Message::SearchStep {
                step: ui::SearchStep::Previous,
            },
        );
        assert_eq!(app.book_chapter(), 0);
        assert_eq!(app.current_page(), 0);
    }

    /// Task 206: a scale change leaves no stale highlight — the book's
    /// match boxes are CSS px (the overlay maps them by the zoom at draw
    /// time), so a zoom keeps the matches and their boxes intact, and
    /// the overlay's mapping still lands them inside the resized slot.
    #[test]
    fn update_book_search_survives_a_zoom_change() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        let snapshot = |app: &ui::App| {
            app.search()
                .book_matches()
                .iter()
                .map(|m| {
                    (
                        (m.unit, m.page),
                        (m.rect.x, m.rect.y, m.rect.width, m.rect.height),
                    )
                })
                .collect::<Vec<_>>()
        };
        let before = snapshot(&app);
        assert_eq!(before.len(), 1);

        let _task = update(
            &mut app,
            Message::Zoom {
                change: ui::Zoom::In,
            },
        );

        // The same matches, the same boxes — CSS px are scale-invariant.
        assert_eq!(snapshot(&app), before);
        // The overlay's mapping still lands: the match maps onto the
        // run's slot, and its box fits the resized page.
        let (mapped, _) = app.book_search_view();
        assert_eq!(mapped.len(), 1, "the match still maps onto a slot");
        let (width, _) = crate::core::pages::page_size(app.zoom());
        let right = (mapped[0].rect.x + mapped[0].rect.width) * app.zoom();
        assert!(
            right <= width as f32 + 1.0,
            "the highlight fits the resized slot: {right} vs {width}"
        );
    }

    /// Task 206, review round 1: the dispatch generation must not
    /// restart when a book opens — a search still in flight when the
    /// book opens carries the old state's stamp, and a counter that
    /// resets with the search state would let those results match the
    /// new book's fresh dispatch and duplicate its hits.
    #[test]
    fn update_book_search_generation_survives_a_reopen() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 1)));

        // Reopen the book and search the same query: the new dispatch
        // must not reuse the first's stamp.
        let path = fixture_path("book.epub");
        let book = Arc::new(crate::core::epub::open_book(&path).expect("fixture opens"));
        let source =
            Arc::new(crate::core::pages::BlitzPageSource::open(&path).expect("fixture opens"));
        app.load_book(book, &path, source);
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 1)));

        // The first search's in-flight results — stamped with the first
        // dispatch's generation — drop against the new one's.
        let _task = update(
            &mut app,
            Message::BookSearched {
                query: "stormy".to_string(),
                generation: 1,
                hits: vec![crate::core::search::BookMatch {
                    unit: 0,
                    page: 0,
                    rect: pdf_oxide::geometry::Rect::new(0.0, 0.0, 1.0, 1.0),
                }],
            },
        );
        assert_eq!(
            app.search().book_matches().len(),
            1,
            "the stale result dropped"
        );
    }

    /// Task 206, review round 1: the "Aa" toggle re-dispatches a
    /// book's search — the re-dispatch's results replace the list
    /// rather than append to it, and a result carrying a superseded
    /// generation drops (the stale-check branch the toggle exercises).
    #[test]
    fn update_book_search_case_toggle_redispatches_without_duplicates() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 1)));

        // The toggle re-dispatches: the new run's results replace the
        // old list, not append to it.
        let task = update(
            &mut app,
            Message::SearchCaseToggled {
                case_sensitive: false,
            },
        );
        for message in task_messages(task) {
            let _task = update(&mut app, message);
        }
        assert_eq!(
            app.search().book_matches().len(),
            1,
            "the re-dispatch replaced the results"
        );

        // A result carrying the superseded generation drops.
        let _task = update(
            &mut app,
            Message::BookSearched {
                query: "stormy".to_string(),
                generation: 1,
                hits: vec![crate::core::search::BookMatch {
                    unit: 0,
                    page: 0,
                    rect: pdf_oxide::geometry::Rect::new(0.0, 0.0, 1.0, 1.0),
                }],
            },
        );
        assert_eq!(app.search().book_matches().len(), 1);
    }

    /// Task 212: the book's results stream in chapter order and each
    /// landing rebases the counter — the reader sits on chapter 3
    /// (position `(2, 0)`), so the counter moves onto the reader's
    /// match when chapter 3's results land: not before (the chapters
    /// ahead hold nothing at or after the position yet), and not onto
    /// the list's first.
    #[test]
    fn book_search_rebases_to_the_first_match_at_the_readers_position() {
        let (mut app, _task) = boot_with(&fixture_path("book3.epub"));
        // The reader lands on chapter 3: the run holds chapters 2 and
        // 3, the current page the target's slot — position `(2, 0)`.
        let _task = update(&mut app, Message::ChapterClicked { chapter: 2 });
        assert_eq!(app.book_run(), &[(1, 0), (2, 0)]);

        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "story".to_string(),
            },
        );
        // Dispatch without draining: the task would run the real
        // per-chapter search; the pins land the results by hand.
        let _ = update(&mut app, Message::SearchSettle);
        let _task = update(&mut app, Message::SearchSettle);
        let Some((dispatched, generation)) = app.search().book_dispatch() else {
            panic!("the settle dispatched the search");
        };
        let dispatched = dispatched.to_string();
        let hit = |unit| crate::core::search::BookMatch {
            unit,
            page: 0,
            rect: pdf_oxide::geometry::Rect::new(0.0, 0.0, 1.0, 1.0),
        };
        let land = |app: &mut ui::App, hits| {
            let _ = update(
                app,
                Message::BookSearched {
                    query: dispatched.clone(),
                    generation,
                    hits,
                },
            );
        };

        // Chapter 1 holds no match: the counter has nothing to name.
        land(&mut app, vec![]);
        assert_eq!(app.search().current_position(), None);

        // Chapter 2's: behind the reader's `(2, 0)` — the counter
        // stays at the list's head.
        land(&mut app, vec![hit(1)]);
        assert_eq!(app.search().current_position(), Some((1, 1)));

        // Chapter 3's: the reader's own chapter — the counter rebases
        // onto it, the second match of the list.
        land(&mut app, vec![hit(2)]);
        assert_eq!(
            app.search().current_position(),
            Some((2, 2)),
            "the reader's match is current once it lands"
        );
    }

    /// Task 212: a step claims the counter — the reader steps to the
    /// second match of chapter 1's page, and chapter 2's later landing
    /// must not pull the counter back onto the page's first match (the
    /// rebase's target precedes the stepped match on the page).
    #[test]
    fn a_step_survives_a_later_append() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "n".to_string(),
            },
        );
        let _ = update(&mut app, Message::SearchSettle);
        let _task = update(&mut app, Message::SearchSettle);
        let Some((dispatched, generation)) = app.search().book_dispatch() else {
            panic!("the settle dispatched the search");
        };
        let dispatched = dispatched.to_string();
        let hit = |unit| crate::core::search::BookMatch {
            unit,
            page: 0,
            rect: pdf_oxide::geometry::Rect::new(0.0, 0.0, 1.0, 1.0),
        };

        // Chapter 1's two matches land on the reader's page: the first
        // is current (at or after the reader's `(0, 0)`).
        let _ = update(
            &mut app,
            Message::BookSearched {
                query: dispatched.clone(),
                generation,
                hits: vec![hit(0), hit(0)],
            },
        );
        assert_eq!(app.search().current_position(), Some((1, 2)));

        // The reader steps to the second match — the counter is theirs.
        let _task = update(
            &mut app,
            Message::SearchStep {
                step: ui::SearchStep::Next,
            },
        );
        assert_eq!(app.search().current_position(), Some((2, 2)));

        // Chapter 2's landing arrives after the step: the rebase is a
        // no-op, and the counter stays on the stepped-to match.
        let _ = update(
            &mut app,
            Message::BookSearched {
                query: dispatched,
                generation,
                hits: vec![hit(1)],
            },
        );
        assert_eq!(
            app.search().current_position(),
            Some((2, 3)),
            "the step survives the later append"
        );
    }

    /// Task 207: the drag selection over a book's page — the press
    /// anchors the drag, the drag dispatches the chapter's resolve on
    /// the worker, and the answer lands as the book's selection: the
    /// slice carries the selected text and the highlight boxes, the
    /// overlay's selection is built from them, and the quote action
    /// stages the text into the chat draft.
    #[test]
    fn update_book_selection_drags_and_quotes() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // The search's hit box gives the drag's points (the core
        // pin's shape): the box is CSS px in the bottom-left page
        // frame, the drag's points in the page's pixel space — the
        // CSS px times the zoom, top-left origin.
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        let hit = app.search().book_matches()[0].clone();
        let zoom = app.zoom();
        let mid_y =
            (crate::core::pages::PAGE_HEIGHT_CSS as f32 - hit.rect.y - hit.rect.height / 2.0)
                * zoom;
        let slot = app
            .book_run()
            .iter()
            .position(|&(unit, page)| (unit, page) == (hit.unit, hit.page))
            .expect("the run holds the hit");
        let anchor = Point::new((hit.rect.x + 1.0) * zoom, mid_y);
        let focus = Point::new((hit.rect.x + hit.rect.width - 1.0) * zoom, mid_y);

        // The press anchors the drag and selects nothing yet — the
        // selection comes with the drag's answer.
        let _task = update(
            &mut app,
            Message::SelectionPress {
                page: Some(slot),
                point: anchor,
            },
        );
        assert!(
            app.book_selection().is_empty(),
            "the press selects nothing yet"
        );

        // The drag dispatches the chapter's resolve; the answer lands
        // as a `BookSelected` like any other message.
        let task = update(
            &mut app,
            Message::SelectionDrag {
                page: Some(slot),
                point: focus,
            },
        );
        for message in task_messages(task) {
            let _task = update(&mut app, message);
        }

        // The selection landed: one slice on the hit's page, carrying
        // the word's text and its highlight boxes.
        let slices = app.book_selection();
        assert_eq!(slices.len(), 1, "the drag stays on one page");
        assert_eq!(
            (slices[0].unit, slices[0].page),
            (hit.unit, hit.page),
            "the slice names the hit's page"
        );
        assert!(
            slices[0].text.contains("stormy"),
            "the selected text: {:?}",
            slices[0].text
        );
        assert!(!slices[0].rects.is_empty(), "the selection highlights");

        // The overlay's selection is built from the slices: mapped
        // onto the run's slot, with the copy's joined text.
        let selection = app.book_selection_view().expect("the overlay's selection");
        let slice = selection.slice(slot).expect("the slice maps onto the slot");
        assert!(!slice.rects.is_empty(), "the overlay's rects");
        assert!(selection.text.contains("stormy"));

        // The quote stages the slice's text into the draft,
        // `> `-prefixed — the book's branch of the action.
        let _task = update(&mut app, Message::QuoteSelection);
        assert!(
            app.chat_panel().input().contains("> stormy"),
            "the quote: {:?}",
            app.chat_panel().input()
        );
    }

    /// Task 207: a stale selection answer drops — the press and the
    /// drag stamp the dispatch's generation, a newer press supersedes
    /// an in-flight answer, and the answer lands nowhere; the current
    /// generation's answer lands (the `BookSearched` stale-check's
    /// shape).
    #[test]
    fn update_book_selection_drops_a_stale_answer() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // The press and the drag stamp the dispatch — press 1, drag 2 —
        // and the drag's answer (never fed back here) would carry 2.
        let press = || Message::SelectionPress {
            page: Some(0),
            point: Point::new(10.0, 10.0),
        };
        let _task = update(&mut app, press());
        let _task = update(
            &mut app,
            Message::SelectionDrag {
                page: Some(0),
                point: Point::new(20.0, 20.0),
            },
        );

        // A newer press supersedes the in-flight dispatch: generation
        // 3, the selection cleared.
        let _task = update(&mut app, press());
        assert!(app.book_selection().is_empty(), "the press cleared it");

        // The superseded answer — stamped with the dispatch's
        // generation — drops against the newer one.
        let answer = || Message::BookSelected {
            generation: 2,
            slices: vec![crate::core::pages::SelectionSlice {
                unit: 0,
                page: 0,
                text: "stormy".to_string(),
                rects: vec![crate::core::pages::TextRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                }],
            }],
        };
        let _task = update(&mut app, answer());
        assert!(app.book_selection().is_empty(), "the stale answer dropped");
        assert!(app.book_selection_view().is_none());

        // The current generation's answer lands.
        let _task = update(
            &mut app,
            Message::BookSelected {
                generation: 3,
                slices: vec![crate::core::pages::SelectionSlice {
                    unit: 0,
                    page: 0,
                    text: "stormy".to_string(),
                    rects: vec![crate::core::pages::TextRect {
                        x: 0.0,
                        y: 0.0,
                        width: 1.0,
                        height: 1.0,
                    }],
                }],
            },
        );
        assert_eq!(app.book_selection().len(), 1, "the current answer lands");
        assert!(app.book_selection_view().is_some());
    }

    /// Task 208: a drag whose focus leaves the anchor's chapter selects
    /// across chapters — one slice per touched page in page order —
    /// instead of clamping to the anchor chapter's edge (207's clamp).
    /// The press anchors on chapter 1's "stormy", the drag's focus
    /// lands on chapter 2's "continues": both chapters' slices land.
    #[test]
    fn update_book_selection_drag_across_chapters_selects_both() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // The search's hit boxes give the drag's points: "stormy" in
        // chapter 1 (unit 0) first...
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        let stormy = app.search().book_matches()[0].clone();
        // ...the run grows into chapter 2 (the scroll report's shape,
        // task 194's), so the focus names a slot the run holds...
        let tops = app.page_tops(ui::Pane::Main);
        let n = tops.len();
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[n - 1],
                viewport_height: 4000.0,
            },
        );
        // ...and the second query's hits give the focus's point — the
        // press's anchor survives the query change (the search state's
        // own, untouched by it).
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "continues".to_string(),
            },
        );
        settle_book(&mut app);
        let continues = app.search().book_matches()[0].clone();
        assert_eq!(
            (stormy.unit, continues.unit),
            (0, 1),
            "the fixture's chapters hold the words"
        );

        // The hit boxes ride the overlay's bottom-left frame; the
        // drag's points are the page's pixel space, top-left — the
        // flip back and the zoom (207's pin's shape).
        let zoom = app.zoom();
        let center_y = |rect: &pdf_oxide::geometry::Rect| {
            (crate::core::pages::PAGE_HEIGHT_CSS as f32 - rect.y - rect.height / 2.0) * zoom
        };
        let slot_of = |hit: &crate::core::search::BookMatch| {
            app.book_run()
                .iter()
                .position(|&(unit, page)| (unit, page) == (hit.unit, hit.page))
                .expect("the run holds the hit")
        };
        let anchor_slot = slot_of(&stormy);
        let focus_slot = slot_of(&continues);
        let anchor = Point::new((stormy.rect.x + 1.0) * zoom, center_y(&stormy.rect));
        let focus = Point::new(
            (continues.rect.x + continues.rect.width - 1.0) * zoom,
            center_y(&continues.rect),
        );

        // The press anchors the drag on chapter 1's word...
        let _task = update(
            &mut app,
            Message::SelectionPress {
                page: Some(anchor_slot),
                point: anchor,
            },
        );
        // ...the drag into chapter 2 dispatches the resolve; the
        // answer lands as a `BookSelected` like any other message.
        let task = update(
            &mut app,
            Message::SelectionDrag {
                page: Some(focus_slot),
                point: focus,
            },
        );
        for message in task_messages(task) {
            let _task = update(&mut app, message);
        }

        // Both chapters' slices landed, in page order: chapter 1's
        // from "stormy" to the chapter's end, chapter 2's from the
        // chapter's start to the focus's word.
        let slices = app.book_selection();
        assert_eq!(slices.len(), 2, "one slice per touched page");
        assert_eq!((slices[0].unit, slices[0].page), (0, 0), "page order");
        assert_eq!((slices[1].unit, slices[1].page), (1, 0), "page order");
        assert!(
            slices[0].text.contains("stormy"),
            "chapter 1's slice: {:?}",
            slices[0].text
        );
        assert!(
            slices[0].text.contains("really"),
            "chapter 1's slice runs to the chapter's end: {:?}",
            slices[0].text
        );
        assert!(
            slices[1].text.contains("Chapter 2"),
            "chapter 2's slice starts at the chapter's start: {:?}",
            slices[1].text
        );
        assert!(
            slices[1].text.contains("story"),
            "chapter 2's slice reaches the focus: {:?}",
            slices[1].text
        );
        assert!(!slices[0].rects.is_empty(), "chapter 1 highlights");
        assert!(!slices[1].rects.is_empty(), "chapter 2 highlights");

        // The overlay's selection maps both slices onto the run's
        // slots, the copy's texts joined.
        let selection = app.book_selection_view().expect("the overlay's selection");
        assert!(selection.slice(anchor_slot).is_some(), "the anchor's slot");
        assert!(selection.slice(focus_slot).is_some(), "the focus's slot");
    }

    /// Task 209: a double-press over a book page selects the word under
    /// the pointer — the `SelectionWord` book branch dispatches the
    /// worker's hit-test and the answer lands as `BookSelected` like a
    /// drag's — and a double-press past the page's text clears the
    /// selection, no panic.
    #[test]
    fn update_book_selection_word_selects_the_word_under_the_pointer() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // The search's hit box gives the double-press's point: the
        // press's center of the word, in the page's pixel space.
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "stormy".to_string(),
            },
        );
        settle_book(&mut app);
        let hit = app.search().book_matches()[0].clone();
        let zoom = app.zoom();
        let slot = app
            .book_run()
            .iter()
            .position(|&(unit, page)| (unit, page) == (hit.unit, hit.page))
            .expect("the run holds the hit");
        let center = Point::new(
            (hit.rect.x + hit.rect.width / 2.0) * zoom,
            (crate::core::pages::PAGE_HEIGHT_CSS as f32 - hit.rect.y - hit.rect.height / 2.0)
                * zoom,
        );

        // The double-press on "stormy" dispatches the hit-test; the
        // answer lands as a `BookSelected` like a drag's.
        let task = update(
            &mut app,
            Message::SelectionWord {
                page: Some(slot),
                point: center,
            },
        );
        for message in task_messages(task) {
            let _task = update(&mut app, message);
        }
        let slices = app.book_selection();
        assert_eq!(slices.len(), 1, "exactly one word's slice");
        assert_eq!(slices[0].text, "stormy", "exactly the word");
        assert!(!slices[0].rects.is_empty(), "the word highlights");
        assert!(
            app.book_selection_view().is_some(),
            "the overlay carries it"
        );

        // A double-press past the page's text — below the content, on
        // no word — clears the selection: no panic, nothing selected.
        let past = Point::new(
            hit.rect.x * zoom,
            (crate::core::pages::PAGE_HEIGHT_CSS as f32 - 20.0) * zoom,
        );
        let task = update(
            &mut app,
            Message::SelectionWord {
                page: Some(slot),
                point: past,
            },
        );
        for message in task_messages(task) {
            let _task = update(&mut app, message);
        }
        assert!(app.book_selection().is_empty(), "past the text: cleared");
        assert!(app.book_selection_view().is_none());
    }

    #[test]
    fn boot_with_a_corrupt_epub_keeps_app_usable() {
        // A file that is not an EPUB (task 179): the boot's book branch
        // fails the open gracefully — the app stays empty but usable,
        // like the PDF path's error arm.
        let path =
            std::env::temp_dir().join(format!("provoli-corrupt-epub-{}.epub", std::process::id()));
        std::fs::write(&path, b"not an epub at all").expect("writes the corrupt fixture");
        let (app, task) = boot_with(&path);
        let _ = std::fs::remove_file(&path);

        assert!(!app.has_book());
        assert!(!app.has_document());
        assert!(task_messages(task).is_empty());
        // The app is usable: the panes build over the empty state.
        let _element = ui::panes_row(
            &app,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
            |_| (),
        );
    }

    #[test]
    fn update_chapter_clicked_switches_the_chapter() {
        // The book view's navigation (task 179): the chapter message
        // moves the selection to the clicked chapter; an out-of-range
        // index changes nothing, and a repeat on the shown chapter
        // re-lands on it (task 197: a click always lands on its
        // target — the run keeps its shape either way).
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        let _task = update(&mut app, Message::ChapterClicked { chapter: 1 });
        assert_eq!(app.book_chapter(), 1);
        let chapter = app.current_chapter().expect("chapter 2 shows");
        assert_eq!(chapter.title(), Some("Chapter 2"));

        let _task = update(&mut app, Message::ChapterClicked { chapter: 99 });
        assert_eq!(app.book_chapter(), 1, "an out-of-range chapter is ignored");
        let _task = update(&mut app, Message::ChapterClicked { chapter: 1 });
        assert_eq!(app.book_chapter(), 1, "a repeat re-lands on the chapter");
    }

    /// Task 194: the column runs across chapter boundaries — a scroll
    /// report near the run's tail appends the next chapter's pages:
    /// the slots span the boundary, the column's geometry grows with
    /// the run, and the render ask covers the appended pages.
    #[test]
    fn update_scrolling_near_a_chapter_end_appends_the_next_chapter() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // The origin chapter's pages: the run starts there.
        let tops = app.page_tops(ui::Pane::Main);
        let n = tops.len();
        assert!(n > 0, "the chapter's pages are prepared");
        // A report at the chapter's last page: the viewport sits
        // within a screenful of the column's end, so the run's tail
        // grows.
        let task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[n - 1],
                viewport_height: 4000.0,
            },
        );
        let run = app.book_run();
        assert!(run.len() > n, "the run grew past the chapter's end");
        assert_eq!(
            run.get(n),
            Some(&(1, 0)),
            "the next chapter's first page joins the column"
        );
        assert_eq!(
            app.page_tops(ui::Pane::Main).len(),
            run.len(),
            "the column's geometry grew with the run"
        );
        // The render ask covers the appended pages: chapter 2's first
        // page renders.
        let rendered: Vec<(usize, usize)> = task_messages(task)
            .iter()
            .filter_map(|message| match message {
                Message::BookPageRendered { unit, page, .. } => Some((*unit, *page)),
                _ => None,
            })
            .collect();
        assert!(
            rendered.contains(&(1, 0)),
            "the appended chapter's first page renders"
        );
    }

    /// Task 197: a table-of-contents click inside the run's span
    /// scrolls within it — the run keeps its shape (task 194's
    /// re-origin is gone), the reader lands on the clicked chapter's
    /// first slot, and the stale arm stays keyed on the run: a render
    /// of a pair the run does not hold drops while the run's own lands.
    #[test]
    fn update_chapter_clicked_inside_the_run_keeps_the_run() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // Extend the run into chapter 2: the report near chapter 1's
        // end appends it (the pin above).
        let tops = app.page_tops(ui::Pane::Main);
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[tops.len() - 1],
                viewport_height: 4000.0,
            },
        );
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0)],
            "the run spans into chapter 2 before the click"
        );
        // The click is inside the span: the run keeps its head and
        // tail, and the reader lands on the chapter's first slot.
        let _task = update(&mut app, Message::ChapterClicked { chapter: 1 });
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0)],
            "the in-span click keeps the run"
        );
        assert_eq!(
            app.book_chapter(),
            1,
            "the clicked chapter is the shown one"
        );
        assert_eq!(
            app.current_page(),
            1,
            "the landing is the chapter's first slot"
        );
        // The stale arm is keyed on the run: a render of a pair the run
        // does not hold drops, the run's own lands. The stamps are the
        // current generation — the pair guard (task 194), not the stamp
        // guard (task 216), is what decides here.
        let generation = app.render_generation();
        let stale = Handle::from_rgba(2, 2, vec![0u8; 16]);
        let _task = update(
            &mut app,
            Message::BookPageRendered {
                unit: 9,
                page: 0,
                generation,
                image: stale,
            },
        );
        assert_eq!(
            app.pages_rendered(),
            0,
            "a render of a pair the run does not hold drops"
        );
        let fresh = Handle::from_rgba(2, 2, vec![0u8; 16]);
        let _task = update(
            &mut app,
            Message::BookPageRendered {
                unit: 1,
                page: 0,
                generation,
                image: fresh,
            },
        );
        assert_eq!(app.pages_rendered(), 1, "the run's own render lands");
    }

    /// Task 197: a click beyond the run's end re-origins with the
    /// buffer chapter — the target's predecessor — so the landing sits
    /// above the run's floor: the materialized run holds the buffer's
    /// slots above the target's, and there is always something to
    /// scroll back to.
    #[test]
    fn update_chapter_clicked_beyond_the_run_re_origins_with_a_buffer_chapter() {
        let (mut app, _task) = boot_with(&fixture_path("book3.epub"));
        // The boot's run holds only the first chapter.
        assert_eq!(app.book_run(), &[(0, 0)], "the run starts at chapter 1");
        // The click is beyond the run's end: re-origin with chapter 2
        // as buffer...
        let task = update(&mut app, Message::ChapterClicked { chapter: 2 });
        assert_eq!(
            app.book_run(),
            &[(1, 0), (2, 0)],
            "the buffer chapter leads the run, the target's slots above the floor"
        );
        assert_eq!(
            app.book_chapter(),
            2,
            "the clicked chapter is the shown one"
        );
        assert_eq!(
            app.current_page(),
            1,
            "the landing is the target's first slot — above the run's floor"
        );
        // The landing and its buffer render: the target's first page
        // (and the buffer's, just above it).
        let rendered: Vec<(usize, usize)> = task_messages(task)
            .iter()
            .filter_map(|message| match message {
                Message::BookPageRendered { unit, page, .. } => Some((*unit, *page)),
                _ => None,
            })
            .collect();
        assert!(
            rendered.contains(&(2, 0)),
            "the landing chapter's first page renders"
        );
    }

    /// Task 197: scrolling toward the top prepends the previous
    /// chapter — the slots join above, `current_page` and the render
    /// requests shift with them, the correction command puts the
    /// reader's content back where it was, and the pending mark keeps
    /// the confirmation (and any report in flight) from re-triggering
    /// the growth.
    #[test]
    fn update_scrolling_toward_the_top_prepends_the_previous_chapter() {
        let (mut app, _task) = boot_with(&fixture_path("book3.epub"));
        // Re-origin to chapter 3: the run is [chapter 2, chapter 3],
        // the reader landed on chapter 3's top.
        let _task = update(&mut app, Message::ChapterClicked { chapter: 2 });
        assert_eq!(app.book_run(), &[(1, 0), (2, 0)]);
        // The reader scrolls toward the top: a report at the landing,
        // with a viewport the content overflows and the column's top
        // sits within two viewports above (the slots are 2272 px tall
        // at the default zoom).
        let tops = app.page_tops(ui::Pane::Main);
        let landing = tops[1];
        let task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: landing,
                viewport_height: 2000.0,
            },
        );
        // The previous chapter prepended: the run grew upward...
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0), (2, 0)],
            "the previous chapter's slots joined above"
        );
        // ...the current page shifted with the slots...
        assert_eq!(app.current_page(), 2, "the current page shifted with them");
        // ...and the prepended page renders (the growth report's ask).
        let rendered: Vec<(usize, usize)> = task_messages(task)
            .iter()
            .filter_map(|message| match message {
                Message::BookPageRendered { unit, page, .. } => Some((*unit, *page)),
                _ => None,
            })
            .collect();
        assert!(
            rendered.contains(&(0, 0)),
            "the prepended chapter's page renders"
        );
        // A moved report in flight (the correction command has not
        // landed): swallowed — the page never moved.
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: 500.0,
                viewport_height: 2000.0,
            },
        );
        assert_eq!(
            app.current_page(),
            2,
            "the in-flight report is swallowed, the mark kept"
        );
        // The correction's confirmation: swallowed — the mark dropped,
        // the page kept, no second growth. The pane settled where the
        // correction commanded: the reader's slot's new top.
        let tops = app.page_tops(ui::Pane::Main);
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[2],
                viewport_height: 2000.0,
            },
        );
        assert_eq!(
            app.current_page(),
            2,
            "the confirmation is swallowed, the reader's page kept"
        );
        // The mark is gone: a real user scroll is processed.
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: 0.0,
                viewport_height: 2000.0,
            },
        );
        assert_eq!(app.current_page(), 0, "a real scroll is processed again");
    }

    /// Task 197: a backward click beyond the run's head re-origins at
    /// the book's first chapter — no predecessor exists there — and
    /// the span outside the new run drops; scrolling forward
    /// re-materializes it (the tail's growth, task 194).
    #[test]
    fn update_chapter_clicked_backwards_drops_the_span() {
        let (mut app, _task) = boot_with(&fixture_path("book3.epub"));
        // Re-origin to chapter 3: the run is [chapter 2, chapter 3].
        let _task = update(&mut app, Message::ChapterClicked { chapter: 2 });
        assert_eq!(app.book_run(), &[(1, 0), (2, 0)]);
        // The click is beyond the run's head: re-origin at the book's
        // first chapter — the old span drops with it.
        let _task = update(&mut app, Message::ChapterClicked { chapter: 0 });
        assert_eq!(
            app.book_run(),
            &[(0, 0)],
            "the span outside the new run drops"
        );
        assert_eq!(app.book_chapter(), 0);
        assert_eq!(app.current_page(), 0);
        // Scrolling forward re-materializes the dropped span.
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: 0.0,
                viewport_height: 4000.0,
            },
        );
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0), (2, 0)],
            "forward scrolling re-materializes the span"
        );
    }

    /// Task 197: the head stalls at the book's first chapter — the
    /// spine's head, with nothing to prepend: a report near the top
    /// grows nothing, however close the viewport is.
    #[test]
    fn update_head_growth_stalls_at_the_first_chapter() {
        let (mut app, _task) = boot_with(&fixture_path("book3.epub"));
        // Extend the run across all three chapters.
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: 0.0,
                viewport_height: 4000.0,
            },
        );
        assert_eq!(app.book_run(), &[(0, 0), (1, 0), (2, 0)]);
        // A report at the top, within a screenful of the head: the
        // run's first chapter is the book's first — nothing prepends.
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: 0.0,
                viewport_height: 800.0,
            },
        );
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0), (2, 0)],
            "the head stalls at the first chapter"
        );
        assert_eq!(app.current_page(), 0);
    }

    /// Task 203: a book carries no page numbers in the header — the
    /// chapter-local reading reset at every chapter and the hotkeys'
    /// numbering disagreed with the landing, so the owner (2026-12-14)
    /// removed the field for books. The indicator and the total are
    /// `None` at boot and mid-run, and a jump declines a book.
    #[test]
    fn a_book_carries_no_page_numbers() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        assert!(app.has_book(), "the fixture opens a book");
        assert_eq!(app.page_indicator(), None, "no mirrored page at boot");
        assert_eq!(app.page_total(), None, "no total at boot");
        assert!(app.jump_to_page(1).is_none(), "the jump declines a book");
        assert!(
            app.navigation_target(ui::PageStep::Next).is_none(),
            "the hotkeys have no page to step through"
        );

        // Mid-run — the run spans into chapter 2 — the numbers stay
        // absent: the field never shows, however far the run grows.
        let tops = app.page_tops(ui::Pane::Main);
        let n = tops.len();
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[n - 1],
                viewport_height: 4000.0,
            },
        );
        assert!(app.book_run().len() > n, "the run spans into chapter 2");
        assert_eq!(app.page_indicator(), None, "still no mirror mid-run");
        assert_eq!(app.page_total(), None, "still no total mid-run");
    }

    /// Task 194, 197: a bookmark recorded mid-run carries its chapter —
    /// the stored page is the chapter's local page, and clicking the
    /// row lands on the page within the run: the chapter is in the
    /// run's span, so the run keeps its head and the landing is the
    /// bookmarked slot itself.
    #[test]
    fn update_book_bookmark_records_the_chapter_and_returns_to_it() {
        // A book's boot loads the shared bookmark store (task 198),
        // and the click below reads the list by index: the test
        // serializes on `BOOKMARK_STORE_LOCK` and owns the book's key,
        // so a stored entry cannot take the index from the one it
        // records. The test writes nothing — the add goes through the
        // state, not the persisting arm — so there is no file left to
        // clean.
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let path = fixture_path("book.epub");
        let key = document_key(&path);
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &key);
        let (mut app, _task) = boot_with(&path);
        let tops = app.page_tops(ui::Pane::Main);
        let n = tops.len();
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[n - 1],
                viewport_height: 4000.0,
            },
        );
        let chapter_2_pages = app.book_run().len() - n;
        assert!(chapter_2_pages > 0, "the run spans into chapter 2");
        // Settle on the tail chapter, then land on its last page with
        // a scroll report — the field's jump is gone (task 203) — and
        // record it.
        let tops = app.page_tops(ui::Pane::Main);
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[n],
                viewport_height: 4000.0,
            },
        );
        let run_len = app.book_run().len();
        let tops = app.page_tops(ui::Pane::Main);
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[run_len - 1],
                viewport_height: 2000.0,
            },
        );
        assert_eq!(
            app.current_page(),
            run_len - 1,
            "the scroll lands on the chapter's last page"
        );
        let bookmark = app.add_bookmark().expect("a page to bookmark");
        assert_eq!(
            bookmark.chapter,
            Some(1),
            "the bookmark carries its chapter"
        );
        assert_eq!(
            bookmark.page,
            chapter_2_pages - 1,
            "the stored page is the chapter's local page"
        );
        // The click lands on the bookmarked page within the kept run:
        // the chapter is in the span, so the run keeps its head and
        // the slot is the bookmarked pair's index in it.
        let _task = update(&mut app, Message::BookmarkClicked { index: 0 });
        assert_eq!(
            app.book_run().first(),
            Some(&(0, 0)),
            "the run keeps its head"
        );
        assert_eq!(
            app.current_page(),
            n + chapter_2_pages - 1,
            "the pane lands on the bookmarked page"
        );
    }

    /// Task 196: a book's bookmark is named by its chapter — the TOC's
    /// label — not the chapter-local "Page N" every chapter's top
    /// shared. The chapter stays the recorded anchor beside it.
    #[test]
    fn book_bookmarks_are_named_by_their_chapter() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // The book opens on chapter 1: the bookmark names it.
        let bookmark = app.add_bookmark().expect("a page to bookmark");
        assert_eq!(bookmark.title, "Chapter 1");
        assert_eq!(bookmark.chapter, Some(0));
        assert_eq!(bookmark.page, 0);
        // Chapter 2: named by its own chapter, not "Page 1" again.
        let _task = update(&mut app, Message::ChapterClicked { chapter: 1 });
        let bookmark = app.add_bookmark().expect("a page to bookmark");
        assert_eq!(bookmark.title, "Chapter 2");
        assert_eq!(bookmark.chapter, Some(1));
        assert_eq!(bookmark.page, 0);
    }

    /// Task 196, 197: a page is a rendering product — the seam
    /// paginates at a fixed CSS viewport, but a blitz build or a font
    /// change can shift a chapter's count, leaving a recorded page
    /// past the drifted count. Such a bookmark's click lands on the
    /// chapter's top instead of the silent no-op the drift used to hit
    /// — and the chapter is in the run's span, so the run keeps its
    /// head: the top is the chapter's first slot within it.
    #[test]
    fn book_bookmark_with_a_drifted_page_lands_on_the_chapter_top() {
        let (mut app, _task) = boot_with(&fixture_path("book.epub"));
        // Extend the run into chapter 2, so the click has a span to
        // land in (the task-194 pin above).
        let tops = app.page_tops(ui::Pane::Main);
        let _task = update(
            &mut app,
            Message::Scrolled {
                pane: ui::Pane::Main,
                offset: tops[tops.len() - 1],
                viewport_height: 4000.0,
            },
        );
        let chapter_2_pages = app.book_run().len() - tops.len();
        // A page past the chapter's count — the drift.
        let landing = app
            .on_book_bookmark_click(1, chapter_2_pages + 5)
            .expect("the click lands on the chapter's top");
        // The chapter's first slot: the run's tail chapter occupies
        // its last `chapter_2_pages` slots.
        let chapter_2_first = app.book_run().len() - chapter_2_pages;
        assert_eq!(
            app.book_run().first(),
            Some(&(0, 0)),
            "the in-span click keeps the run's head"
        );
        assert_eq!(
            app.current_page(),
            chapter_2_first,
            "the pane lands on the chapter's first slot"
        );
        let tops = app.page_tops(ui::Pane::Main);
        assert_eq!(
            landing,
            (ui::Pane::Main, tops[chapter_2_first]),
            "the command targets the chapter's first page"
        );
    }

    #[test]
    fn update_file_chosen_opens_an_epub_over_a_pdf() -> Result<(), core::open::OpenError> {
        // A book opened over a PDF (task 179): the picker's `.epub`
        // replaces the document — the book view loads, the PDF's pages
        // are gone.
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
        );
        assert!(app.has_document());

        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("book.epub"),
            },
        );

        assert!(app.has_book(), "the book replaced the document");
        assert!(!app.has_document());
        assert!(!app.has_page());
        assert_eq!(app.left_mode(), ui::LeftMode::Chapters);
        Ok(())
    }

    #[test]
    fn update_file_chosen_rejects_a_corrupt_epub() -> Result<(), core::open::OpenError> {
        // A corrupt `.epub` (task 179): the open fails gracefully — the
        // loaded document stays untouched, like the PDF path's error
        // arms.
        let path = std::env::temp_dir().join(format!(
            "provoli-corrupt-epub-chosen-{}.epub",
            std::process::id()
        ));
        std::fs::write(&path, b"not an epub at all").expect("writes the corrupt fixture");
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
        );

        let _task = update(&mut app, Message::FileChosen { path: path.clone() });
        let _ = std::fs::remove_file(&path);

        assert!(!app.has_book());
        assert!(app.has_document(), "the corrupt open leaves the document");
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        Ok(())
    }

    #[test]
    fn update_file_chosen_missing_recent_is_graceful() -> Result<(), core::open::OpenError> {
        // A recent entry whose file no longer exists: pressing it fails
        // gracefully — the error is logged, the loaded document untouched.
        let (mut app, _task) = load_document(
            Arc::new(core::open::open_document(&fixture_path("sample.pdf"))?),
            &fixture_path("sample.pdf"),
        );
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168).
        settle(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 2)));

        let _task = update(
            &mut app,
            Message::FileChosen {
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
    fn left_pane_toggle_id_is_stable() {
        // The tests find the toggle button by this exact id (task
        // 128, task 118's convention): repeated calls must return
        // the same id (the ui module's id-stability tests' shape,
        // task 129).
        assert_eq!(left_pane_toggle_id(), left_pane_toggle_id());
    }

    #[test]
    fn menu_bar_id_is_stable() {
        // The tests' frame compositor (task 118) finds the menu
        // bar's container by this exact id: repeated calls must
        // return the same id (the ui module's id-stability tests'
        // shape, task 129).
        assert_eq!(menu_bar_id(), menu_bar_id());
    }

    #[test]
    fn header_action_maps_to_the_app_messages() {
        use cosmic::widget::menu::Action;

        // The header menus' rows publish these actions (task 102):
        // each must translate to the app message its handler expects.
        assert!(matches!(
            HeaderAction::NewWindow.message(),
            Message::NewWindowRequested
        ));
        assert!(matches!(
            HeaderAction::OpenFile.message(),
            Message::OpenFile
        ));
        assert!(matches!(
            HeaderAction::Recent(2).message(),
            Message::RecentOpened { index: 2 }
        ));
        assert!(matches!(
            HeaderAction::DocumentProperties.message(),
            Message::DocumentProperties
        ));
        assert!(matches!(
            HeaderAction::Quote.message(),
            Message::QuoteSelection
        ));
        assert!(matches!(HeaderAction::About.message(), Message::About));
        assert!(matches!(
            HeaderAction::Zoom(ui::Zoom::In).message(),
            Message::Zoom {
                change: ui::Zoom::In
            }
        ));
        assert!(matches!(
            HeaderAction::Zoom(ui::Zoom::Out).message(),
            Message::Zoom {
                change: ui::Zoom::Out
            }
        ));
        assert!(matches!(
            HeaderAction::Zoom(ui::Zoom::Reset).message(),
            Message::Zoom {
                change: ui::Zoom::Reset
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
                Item::Button(zoom_in, _, HeaderAction::Zoom(ui::Zoom::In)),
                Item::Button(zoom_out, _, HeaderAction::Zoom(ui::Zoom::Out)),
                Item::Button(zoom_reset, _, HeaderAction::Zoom(ui::Zoom::Reset)),
            ] => {
                assert_eq!(zoom_in, ui::menu_bar::ZOOM_IN_TEXT);
                assert_eq!(zoom_out, ui::menu_bar::ZOOM_OUT_TEXT);
                assert_eq!(zoom_reset, ui::menu_bar::ZOOM_RESET_TEXT);
            }
            _ => panic!("the View menu: the zoom rows, in order"),
        }
    }

    /// The Help menu's row (task 153): exactly one — "About provoli…"
    /// — publishing the About action.
    fn assert_help_menu(items: &[cosmic::widget::menu::Item<HeaderAction, String>]) {
        use cosmic::widget::menu::Item;

        match items {
            [Item::Button(about, _, HeaderAction::About)] => {
                assert_eq!(about, ui::menu_bar::ABOUT_TEXT);
            }
            _ => panic!("the Help menu: the About row"),
        }
    }

    /// The File menu without a document and without recents (task
    /// 104's re-scope, the widget test's data-level successor):
    /// "Open file…", "New window" (task 144's order), then the "Chat
    /// panel" row (task 159), then the disabled "Quote selection" row
    /// (task 173 — no selection is open) — nothing else; the zoom
    /// rows sit in the View menu (task 134).
    #[test]
    fn file_menu_without_document_or_recents() {
        use cosmic::widget::menu::Item;

        let app = ui::App::new();
        let menu = header_menu_items(&app);
        let [(file_label, file), (view_label, view), (help_label, help)] = menu.as_slice() else {
            panic!("the File, View and Help menu roots");
        };
        assert_eq!(file_label, ui::menu_bar::FILE_MENU_LABEL);
        assert_eq!(view_label, ui::menu_bar::VIEW_MENU_LABEL);
        assert_eq!(help_label, ui::menu_bar::HELP_MENU_LABEL);
        match file.as_slice() {
            [
                Item::Button(open, _, HeaderAction::OpenFile),
                Item::Button(new, _, HeaderAction::NewWindow),
                Item::Divider,
                Item::Button(chat, _, HeaderAction::Chat),
                Item::ButtonDisabled(quote, _, HeaderAction::Quote),
            ] => {
                assert_eq!(open, ui::menu_bar::OPEN_FILE_TEXT);
                assert_eq!(new, ui::menu_bar::NEW_WINDOW_TEXT);
                assert_eq!(chat, ui::menu_bar::CHAT_PANEL_TEXT);
                assert_eq!(quote, ui::menu_bar::QUOTE_SELECTION_TEXT);
            }
            _ => {
                panic!(
                    "no document, no recents: the open, new-window, chat entries, and the disabled quote row"
                )
            }
        }
        assert_view_menu(view);
        assert_help_menu(help);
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
            app.record_recent(&file, Path::new(name), None);
        }

        let menu = header_menu_items(&app);
        let [(label, items), (_, view), (_, help)] = menu.as_slice() else {
            panic!("the File, View and Help menu roots");
        };
        assert_eq!(label, ui::menu_bar::FILE_MENU_LABEL);
        match items.as_slice() {
            [
                Item::Button(_, _, HeaderAction::OpenFile),
                Item::Button(_, _, HeaderAction::NewWindow),
                Item::Divider,
                Item::Folder(recents, children),
                Item::Divider,
                Item::Button(_, _, HeaderAction::Chat),
                Item::ButtonDisabled(_, _, HeaderAction::Quote),
            ] => {
                assert_eq!(recents, ui::menu_bar::RECENTS_TEXT);
                match children.as_slice() {
                    [
                        Item::Button(n0, _, HeaderAction::Recent(0)),
                        Item::Button(n1, _, HeaderAction::Recent(1)),
                        Item::Button(n2, _, HeaderAction::Recent(2)),
                        Item::Button(n3, _, HeaderAction::Recent(3)),
                        Item::Button(n4, _, HeaderAction::Recent(4)),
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
            _ => {
                panic!(
                    "with recents: the open and new-window entries, the Recents folder, the chat row, the disabled quote row"
                )
            }
        }
        assert_view_menu(view);
        assert_help_menu(help);
        let _ = std::fs::remove_file(&file);
    }

    /// The File menu with a document open (task 104's re-scope):
    /// the "Document properties…" row stands behind the (absent
    /// here) recents — it is the only entry conditioned on the
    /// document state; the quote row stays disabled while no
    /// selection is open (task 173); the zoom rows sit in the View
    /// menu (task 134).
    #[test]
    fn file_menu_lists_properties_with_a_document() -> Result<(), core::open::OpenError> {
        use cosmic::widget::menu::Item;

        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path)?;
        let mut app = ui::App::new();
        app.load(Arc::new(document), &path);

        let menu = header_menu_items(&app);
        let [(label, items), (_, view), (_, help)] = menu.as_slice() else {
            panic!("the File, View and Help menu roots");
        };
        assert_eq!(label, ui::menu_bar::FILE_MENU_LABEL);
        match items.as_slice() {
            [
                Item::Button(_, _, HeaderAction::OpenFile),
                Item::Button(_, _, HeaderAction::NewWindow),
                Item::Divider,
                Item::Button(properties, _, HeaderAction::DocumentProperties),
                Item::Divider,
                Item::Button(chat, _, HeaderAction::Chat),
                Item::ButtonDisabled(quote, _, HeaderAction::Quote),
            ] => {
                assert_eq!(properties, ui::menu_bar::PROPERTIES_TEXT);
                assert_eq!(chat, ui::menu_bar::CHAT_PANEL_TEXT);
                assert_eq!(quote, ui::menu_bar::QUOTE_SELECTION_TEXT);
            }
            _ => {
                panic!(
                    "with a document: the open and new-window entries, the properties row, the chat row, the disabled quote row"
                )
            }
        }
        assert_view_menu(view);
        assert_help_menu(help);
        Ok(())
    }

    /// The quote row with a selection (task 173): enabled — a plain
    /// Button again, its text and action unchanged. The row's whole
    /// state is the selection's presence; the menu builds from it.
    #[test]
    fn quote_row_enabled_with_a_selection() -> Result<(), core::open::OpenError> {
        use cosmic::widget::menu::Item;

        let path = fixture_path("sample.pdf");
        let document = core::open::open_document(&path)?;
        let mut app = ui::App::new();
        app.load(Arc::new(document), &path);
        // The press anchors the fixture's first glyph — the same point
        // the integration tests pin (tests/ui/selection.rs's GLYPH_P,
        // at the default zoom 2.0). The hit test needs no rendered
        // page: it builds the page's text from the document.
        app.selection_press(Some(0), Point::new(145.0, 132.0));
        assert_eq!(
            app.selection().expect("the press anchors").text,
            "P",
            "the one-glyph selection"
        );

        let menu = header_menu_items(&app);
        let [(_, items), (_, view), (_, help)] = menu.as_slice() else {
            panic!("the File, View and Help menu roots");
        };
        match items.as_slice() {
            [
                Item::Button(_, _, HeaderAction::OpenFile),
                Item::Button(_, _, HeaderAction::NewWindow),
                Item::Divider,
                Item::Button(_, _, HeaderAction::DocumentProperties),
                Item::Divider,
                Item::Button(_, _, HeaderAction::Chat),
                Item::Button(quote, _, HeaderAction::Quote),
            ] => {
                assert_eq!(quote, ui::menu_bar::QUOTE_SELECTION_TEXT);
            }
            _ => {
                panic!("with a selection: the quote row is an enabled Button")
            }
        }
        assert_view_menu(view);
        assert_help_menu(help);
        Ok(())
    }

    /// The header menus' key bindings (task 135): exactly the six
    /// hotkeys with a menu row — Ctrl+Shift+N (the New window row,
    /// task 137), Ctrl+Shift+Q (the Quote selection row, task 173),
    /// Ctrl+O, Ctrl+=, Ctrl+-, Ctrl+0 — each mapping to its row's
    /// action (the row's own action equality is what the widget
    /// matches on). Ctrl+F / Ctrl+L / F9 have no menu row, so no
    /// entry.
    #[test]
    fn header_key_binds_maps_the_menu_hotkeys() {
        use cosmic::iced::keyboard::Key;
        use cosmic::widget::menu::key_bind::Modifier;

        let ctrl = |key: Key| cosmic::widget::menu::KeyBind {
            modifiers: vec![Modifier::Ctrl],
            key,
        };
        let binds = header_key_binds();
        assert_eq!(binds.len(), 6);
        assert_eq!(
            binds.get(&cosmic::widget::menu::KeyBind {
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
                key: Key::Character("n".into()),
            }),
            Some(&HeaderAction::NewWindow),
            "the New window row's binding is exactly Ctrl+Shift+N"
        );
        assert_eq!(
            binds.get(&cosmic::widget::menu::KeyBind {
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
                key: Key::Character("q".into()),
            }),
            Some(&HeaderAction::Quote),
            "the Quote selection row's binding is exactly Ctrl+Shift+Q"
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("o".into()))),
            Some(&HeaderAction::OpenFile)
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("=".into()))),
            Some(&HeaderAction::Zoom(ui::Zoom::In))
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("-".into()))),
            Some(&HeaderAction::Zoom(ui::Zoom::Out))
        );
        assert_eq!(
            binds.get(&ctrl(Key::Character("0".into()))),
            Some(&HeaderAction::Zoom(ui::Zoom::Reset))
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
        core::recents::add(&file, &document_key(&fixture_path("sample.pdf")), None);
        core::recents::add(&file, &document_key(&fixture_path("with-info.pdf")), None);

        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"));
        app.load_recents(&file);
        let expected = app.recents()[0].clone();
        assert_eq!(ui::menu_bar::file_name(&expected), "with-info.pdf");

        let _task = update(&mut app, Message::RecentOpened { index: 0 });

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
        );

        let _task = update(&mut app, Message::RecentOpened { index: 99 });

        // Same document: the title and the loaded pages are untouched.
        assert_eq!(app.window_title(), "sample.pdf — Provoli");
        assert_eq!(app.page_tops(ui::Pane::Main).len(), 2);
        Ok(())
    }

    /// Task 188: clicking a recents entry whose path is gone shows
    /// feedback naming the failure — the owner's report of 2026-12-13
    /// (a moved file's recents entry, nothing happening). The open
    /// fails the way it always did — the document stays — and the
    /// banner's message names the gone path.
    #[test]
    fn update_recent_opened_with_a_gone_path_reports_the_failure() {
        let file = std::env::temp_dir().join(format!(
            "provoli-app-recent-gone-{}.yaml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&file);
        // The gone path: the open fails the way a moved file's entry
        // does.
        let gone = fixture_path("gone.pdf");
        core::recents::add(&file, &gone, None);

        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"));
        app.load_recents(&file);
        let _task = update(&mut app, Message::RecentOpened { index: 0 });

        let failure = app
            .open_failure()
            .expect("the gone path's failed open reports");
        assert!(
            failure.starts_with("Could not open"),
            "the message reads as the open's failure: {failure}"
        );
        assert!(
            failure.contains("gone.pdf"),
            "the message names the path: {failure}"
        );
        assert!(
            !failure.contains("failed to open document"),
            "the notice does not repeat the error's wrapper (task 201): {failure}"
        );
        // The open's shape stays: the loaded document is untouched.
        assert_eq!(app.window_title(), "sample.pdf — Provoli");
        let _ = std::fs::remove_file(&file);
    }

    /// Task 188: a failed open from the picker shows the same feedback
    /// over the document that stays open — the mislabeled file (task
    /// 179's `.txt` opened as a document) fails the open and raises
    /// the banner beside the document that was.
    #[test]
    fn update_file_chosen_with_a_corrupt_file_reports_the_failure() {
        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"));
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("not-a-pdf.txt"),
            },
        );

        let failure = app
            .open_failure()
            .expect("the corrupt file's failed open reports");
        assert!(
            failure.contains("not-a-pdf.txt"),
            "the message names the path: {failure}"
        );
        // The open's shape stays: the document that was open stays.
        assert_eq!(app.window_title(), "sample.pdf — Provoli");
    }

    /// Task 188: the book's picker path reports too — a corrupt EPUB
    /// through `FileChosen` fails like a document's does, and the
    /// banner names the path.
    #[test]
    fn update_file_chosen_with_a_corrupt_epub_reports_the_failure() {
        let path = std::env::temp_dir().join(format!(
            "provoli-corrupt-chosen-{}.epub",
            std::process::id()
        ));
        std::fs::write(&path, b"not an epub at all").expect("writes the corrupt fixture");
        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"));
        let _task = update(&mut app, Message::FileChosen { path: path.clone() });

        let failure = app
            .open_failure()
            .expect("the corrupt EPUB's failed open reports");
        assert!(
            failure.contains(&path.display().to_string()),
            "the message names the path: {failure}"
        );
        assert!(
            !failure.contains("failed to open EPUB"),
            "the notice does not repeat the error's wrapper (task 202): {failure}"
        );
        assert_eq!(app.window_title(), "sample.pdf — Provoli");
        let _ = std::fs::remove_file(&path);
    }

    /// Task 188: the boot's failure arms report too — a corrupt EPUB
    /// at the command line leaves the app empty but usable, and the
    /// banner names the failure over the empty state.
    #[test]
    fn boot_with_a_corrupt_epub_reports_the_failure() {
        let path =
            std::env::temp_dir().join(format!("provoli-corrupt-boot-{}.epub", std::process::id()));
        std::fs::write(&path, b"not an epub at all").expect("writes the corrupt fixture");
        let (app, _task) = boot_with(&path);
        let _ = std::fs::remove_file(&path);

        assert!(!app.has_book());
        let failure = app.open_failure().expect("the boot's failed open reports");
        assert!(
            failure.contains(&path.display().to_string()),
            "the message names the path: {failure}"
        );
        assert!(
            !failure.contains("failed to open EPUB"),
            "the notice does not repeat the error's wrapper (task 202): {failure}"
        );
    }

    /// Task 188: the feedback is dismissible and the app stays usable —
    /// the × clears the banner, and the app goes on opening files.
    #[test]
    fn update_open_failure_dismissed_clears_the_banner_and_keeps_the_app_usable() {
        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"));
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("not-a-pdf.txt"),
            },
        );
        assert!(app.open_failure().is_some());

        let _task = update(&mut app, Message::OpenFailureDismissed);
        assert_eq!(app.open_failure(), None, "the × clears the banner");

        // The app stays usable: a good file opens over the app the
        // dismissed banner left.
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("with-info.pdf"),
            },
        );
        assert_eq!(app.window_title(), "with-info.pdf — Provoli");
    }

    /// Task 188: a successful open clears a reported failure — the
    /// banner speaks of the last open; a new open that succeeded
    /// retires the notice.
    #[test]
    fn a_successful_open_clears_a_reported_failure() {
        let (mut app, _task) = boot_with(&fixture_path("sample.pdf"));
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("not-a-pdf.txt"),
            },
        );
        assert!(app.open_failure().is_some());

        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("with-info.pdf"),
            },
        );
        assert_eq!(app.open_failure(), None, "the good open retires the notice");
    }

    #[test]
    fn update_sets_the_header_title_without_a_document() {
        use cosmic::Application;

        // The runtime draws the header's centered title from
        // `core.window.header_title` — separate from the OS window
        // title, and the runtime does not sync the two (task 109).
        let mut app = App::init(cosmic::Core::default(), Flags { path: None }).0;

        let _task = app.update(Message::SearchToggled);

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

        let _task = app.update(Message::SearchToggled);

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
                path: fixture_path("sample.pdf"),
            },
        );
        let page_two = app.page_tops(ui::Pane::Left)[1];
        let _task = update(
            &mut app,
            Message::Scrolled {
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
                path: fixture_path("bookmarks.pdf"),
            },
        );
        let _task = update(
            &mut app,
            Message::Scrolled {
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
        let (mut app, _task) = load_document(Arc::new(document), &fixture_path("sample.pdf"));

        let _task = update(&mut app, Message::SearchToggled);
        assert!(app.search().is_open());
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168).
        settle(&mut app);
        assert_eq!(app.search().current_position(), Some((1, 2)));
        Ok(())
    }

    /// The settling arm wires the tick to the search (task 168): the
    /// typed query sits pending, the first tick runs nothing, the
    /// second lands the matches — the debounce the typing gets.
    #[test]
    fn the_settle_arm_runs_the_pending_query() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) = load_document(Arc::new(document), &fixture_path("sample.pdf"));

        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        assert!(app.search().matches().is_empty(), "typing runs no search");

        let _task = update(&mut app, Message::SearchSettle);
        assert!(
            app.search().matches().is_empty(),
            "the tick that follows a change runs nothing"
        );

        let _task = update(&mut app, Message::SearchSettle);
        assert_eq!(
            app.search().current_position(),
            Some((1, 2)),
            "the next tick lands the matches"
        );
        Ok(())
    }

    /// The "Aa" toggle re-runs the open query with the new case
    /// sensitivity (task 071): an uppercase query goes from no match to
    /// two, and back.
    #[test]
    fn update_search_case_toggle_re_runs_the_query() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) = load_document(Arc::new(document), &fixture_path("sample.pdf"));

        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "PROVOLI".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168), so
        // the case-sensitive run the first assert pins has happened.
        settle(&mut app);
        assert!(
            app.search().matches().is_empty(),
            "case-sensitive by default: no match"
        );

        let _task = update(
            &mut app,
            Message::SearchCaseToggled {
                case_sensitive: false,
            },
        );
        assert!(!app.search().case_sensitive());
        assert_eq!(app.search().matches().len(), 2);
        assert_eq!(app.search().current_position(), Some((1, 2)));

        let _task = update(
            &mut app,
            Message::SearchCaseToggled {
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
        let (mut app, _task) = load_document(Arc::new(document), &fixture_path("sample.pdf"));

        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168).
        settle(&mut app);
        let _task = update(
            &mut app,
            Message::SearchStep {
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
                mode: ui::LeftMode::Outline,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Outline);

        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                mode: ui::LeftMode::Bookmarks,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Bookmarks);

        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                mode: ui::LeftMode::Pages,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);

        // Pressing the tab of the mode already shown is a no-op.
        let _task = update(
            &mut app,
            Message::LeftModeChanged {
                mode: ui::LeftMode::Pages,
            },
        );
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);
    }

    #[test]
    fn update_bookmark_added_without_a_document_is_a_noop() {
        let mut app = ui::App::new();
        let _task = update(&mut app, Message::BookmarkAdded);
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
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &ka);

        let mut app = ui::App::new();
        let _task = update(&mut app, Message::FileChosen { path: a.clone() });
        let _task = update(&mut app, Message::BookmarkAdded);
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");
        let file_before = std::fs::read(&file).expect("the file reads");

        // The double press starts the edit (the first press navigates),
        // and the draft follows the whitespace typing.
        let _task = update(&mut app, Message::BookmarkClicked { index: 0 });
        assert_eq!(app.editing_bookmark(), None, "the first press navigates");
        let _task = update(&mut app, Message::BookmarkDoubleClicked { index: 0 });
        assert_eq!(
            app.editing_bookmark(),
            Some(0),
            "the double press starts the edit"
        );
        let _task = update(
            &mut app,
            Message::BookmarkEditInput {
                title: "   ".into(),
            },
        );

        // The blank submission: the edit ends, the title — and the
        // store — kept.
        let _task = update(&mut app, Message::BookmarkEditSubmitted);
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
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &ka);
        core::user_bookmarks::clear(&file, &kb);

        let mut app = ui::App::new();
        let _task = update(&mut app, Message::FileChosen { path: a.clone() });
        assert!(app.user_bookmarks().is_empty());

        // The add arm records the current page (page one at boot) with
        // the default title, in state and in the file.
        let _task = update(&mut app, Message::BookmarkAdded);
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
        let _task = update(&mut app, Message::BookmarkRemoved { index: 0 });
        assert!(app.user_bookmarks().is_empty());
        assert!(
            !core::user_bookmarks::load(&file)
                .contains_key(ka.to_str().expect("the path is UTF-8")),
            "the key is dropped with its last entry"
        );
        // An out-of-range removal is a no-op.
        let _task = update(&mut app, Message::BookmarkRemoved { index: 0 });
        assert!(app.user_bookmarks().is_empty());

        // A bookmark that survives a document swap: add, swap away,
        // reopen — the list comes back from the file.
        let _task = update(&mut app, Message::BookmarkAdded);
        let _task = update(&mut app, Message::FileChosen { path: b.clone() });
        assert!(
            app.user_bookmarks().is_empty(),
            "the second document opens empty"
        );
        let _task = update(&mut app, Message::FileChosen { path: a.clone() });
        assert_eq!(app.user_bookmarks().len(), 1);
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");

        core::user_bookmarks::clear(&file, &ka);
    }

    #[test]
    fn update_bookmark_added_persists_the_chapter_name() {
        // Task 196: the add arm persists the title the state gave —
        // the chapter's name — so a reload keeps it instead of the
        // core's "Page {n}" fallback. Like the other bookmark tests
        // it serializes on `BOOKMARK_STORE_LOCK`, owns a fixture key,
        // and leaves the file empty again.
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let path = fixture_path("book.epub");
        let key = document_key(&path);
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &key);

        let (mut app, _task) = boot_with(&path);
        let _task = update(&mut app, Message::BookmarkAdded);
        assert_eq!(app.user_bookmarks().len(), 1);
        assert_eq!(app.user_bookmarks()[0].title, "Chapter 1");
        let stored = core::user_bookmarks::load(&file)
            .get(key.to_str().expect("the path is UTF-8"))
            .cloned()
            .expect("the file holds the entry");
        assert_eq!(stored, app.user_bookmarks());

        core::user_bookmarks::clear(&file, &key);
    }

    /// Task 198: a book's bookmarks come back on open. The first
    /// session adds one (the add arm persists, task 196); the second
    /// session's boot loads the list back — the book's open paths run
    /// the same bookmarks load the document's do. Like the other
    /// bookmark tests it serializes on `BOOKMARK_STORE_LOCK`, owns a
    /// fixture key, and leaves the file empty again.
    #[test]
    fn a_book_boots_with_its_stored_bookmarks_loaded() {
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let path = fixture_path("book.epub");
        let key = document_key(&path);
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &key);

        // The first session: the boot opens the book empty, the add
        // persists one row.
        let (mut app, _task) = boot_with(&path);
        assert!(app.user_bookmarks().is_empty());
        let _task = update(&mut app, Message::BookmarkAdded);
        assert_eq!(app.user_bookmarks().len(), 1);

        // The second session: the stored row is there at the boot.
        let (app, _task) = boot_with(&path);
        assert_eq!(
            app.user_bookmarks().len(),
            1,
            "the stored bookmark loads into the list at the boot"
        );
        assert_eq!(app.user_bookmarks()[0].title, "Chapter 1");

        core::user_bookmarks::clear(&file, &key);
    }

    /// Task 198: the picker path restores too — a book reopened
    /// through `FileChosen` loads its stored list like a document's
    /// reopen does (task 070).
    #[test]
    fn a_book_chosen_restores_its_stored_bookmarks() {
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let path = fixture_path("book.epub");
        let key = document_key(&path);
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &key);

        let mut app = ui::App::new();
        let _task = update(&mut app, Message::FileChosen { path: path.clone() });
        let _task = update(&mut app, Message::BookmarkAdded);
        assert_eq!(app.user_bookmarks().len(), 1);

        // The reopen through the picker: the stored row comes back.
        let _task = update(&mut app, Message::FileChosen { path: path.clone() });
        assert_eq!(
            app.user_bookmarks().len(),
            1,
            "the stored bookmark loads on the picker's reopen"
        );
        assert_eq!(app.user_bookmarks()[0].title, "Chapter 1");

        core::user_bookmarks::clear(&file, &key);
    }

    /// Task 198: the book open leaves the book's fingerprint in the
    /// state — not `None` (a fresh boot), and not a previous
    /// document's stale one (a swap) — the identity the bookmark
    /// store's writes carry (tasks 155, 196).
    #[test]
    fn a_book_open_sets_its_own_document_fingerprint() {
        let _guard = BOOKMARK_STORE_LOCK
            .lock()
            .expect("the bookmark store lock is not poisoned");
        let path = fixture_path("book.epub");
        let key = document_key(&path);
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        core::user_bookmarks::clear(&file, &key);

        // The book's fingerprint: the chapter count stands in for the
        // page count (the recents record's identity, task 182).
        let book = core::epub::open_book(&path).expect("the fixture opens");
        let expected = core::fingerprint::fingerprint(&path, book.chapters().len())
            .expect("the fixture fingerprints");

        // A fresh boot carries it, not `None`.
        let (app, _task) = boot_with(&path);
        assert_eq!(
            app.document_fingerprint(),
            Some(expected.as_str()),
            "the boot carries the book's fingerprint"
        );

        // A swap from a document: the book's open replaces the
        // document's fingerprint, it does not keep it.
        let mut app = ui::App::new();
        let _task = update(
            &mut app,
            Message::FileChosen {
                path: fixture_path("sample.pdf"),
            },
        );
        assert!(
            app.document_fingerprint().is_some(),
            "the document open carries a fingerprint"
        );
        let _task = update(&mut app, Message::FileChosen { path: path.clone() });
        assert_eq!(
            app.document_fingerprint(),
            Some(expected.as_str()),
            "the book open carries the book's fingerprint, not the document's"
        );

        core::user_bookmarks::clear(&file, &key);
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
        let file = store_file("bookmarks", core::user_bookmarks::default_file());
        let key = document_key(&real);
        core::user_bookmarks::clear(&file, &key);

        // Open via the symlink: `document_path` is the raw link, the
        // store entry goes under the canonical key.
        let mut app = ui::App::new();
        let _task = update(&mut app, Message::FileChosen { path: link.clone() });
        assert_eq!(
            app.document_path().map(Path::to_path_buf),
            Some(link.clone())
        );
        assert!(app.user_bookmarks().is_empty());
        let _task = update(&mut app, Message::BookmarkAdded);
        assert_eq!(app.user_bookmarks().len(), 1);

        // Reopen the same file via its real path: the bookmark comes
        // back from the file, under the shared canonical key.
        let _task = update(&mut app, Message::FileChosen { path: real.clone() });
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
        let (mut app, _task) = load_document(Arc::new(document), &fixture_path("sample.pdf"));

        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "no such string".to_string(),
            },
        );
        let _task = update(
            &mut app,
            Message::SearchStep {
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
        let (mut app, _task) = load_document(Arc::new(document), &fixture_path("sample.pdf"));
        let _task = update(&mut app, Message::SearchToggled);
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "Provoli fixture".to_string(),
            },
        );
        // The typed query lands on the settling tick (task 168).
        settle(&mut app);

        // The counter shows the current result, placed on the main
        // pane — not in the left pane's territory (task 102: the top
        // row is the header, outside the content's view).
        counter_on_main_pane(&app, "1 of 2 results");

        // An open search with zero matches: "no results", in the same
        // spot.
        let _task = update(
            &mut app,
            Message::QueryChanged {
                query: "no such string".to_string(),
            },
        );
        settle(&mut app);
        counter_on_main_pane(&app, "no results");

        // Closing the search removes the counter.
        let _task = update(&mut app, Message::SearchToggled);
        let mut sim = simulator(view(&app));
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

        let mut sim = simulator(view(app));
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
        // A stored window layout in the (test) state file boot reads.
        let file = store_file("state", core::state::default_file());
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
                size: Size::new(900.0, 700.0),
            },
        );
        let _task = update(
            &mut app,
            Message::WindowMoved {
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
        let (mut app, _boot) = load_document(Arc::new(core::open::open_document(&path)?), &path);
        // A submitted jump settles the panes on the named page.
        let _task = update(&mut app, Message::JumpSubmitted { text: "3".into() });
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
        let (mut app, _boot) = load_document(Arc::new(core::open::open_document(&path)?), &path);

        // Page Up on the first page (the document opens there): the
        // press does nothing.
        assert_eq!(app.current_page(), 0);
        let task = update(
            &mut app,
            Message::Key {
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
        let _task = update(&mut app, Message::JumpSubmitted { text: "10".into() });
        assert_eq!(app.current_page(), 9);
        let task = update(
            &mut app,
            Message::Key {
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
            let task = update(&mut app, Message::Key { key, modifiers });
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
        let _task = update(&mut app, Message::JumpField { text: "7".into() });
        assert_eq!(app.jump_field_text(), "7");
        // …and Page Down moves the panes: the typed text is dropped and
        // the field mirrors the new page.
        let _task = update(
            &mut app,
            Message::Key {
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
            key: cosmic::iced::keyboard::Key::Character(c.into()),
            modifiers: cosmic::iced::keyboard::Modifiers::CTRL,
        }
    }

    /// A Ctrl+Shift+character key message (task 137's tests): the new
    /// window hotkey's press.
    fn ctrl_shift_char(c: char) -> Message {
        Message::Key {
            key: cosmic::iced::keyboard::Key::Character(c.into()),
            modifiers: cosmic::iced::keyboard::Modifiers::CTRL
                | cosmic::iced::keyboard::Modifiers::SHIFT,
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
            key: cosmic::iced::keyboard::Key::Character(c.into()),
            modifiers: cosmic::iced::keyboard::Modifiers::empty(),
        }
    }

    /// An unmodified named-key press (task 133's tests): F9.
    fn named_key(n: cosmic::iced::keyboard::key::Named) -> Message {
        Message::Key {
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
        let _task = update(&mut app, Message::SearchToggled);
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
        );
        assert!(app.left_visible());
        // The main pane settles in: its remembered offset is what the
        // show commands back.
        let _task = update(
            &mut app,
            Message::Scrolled {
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

    /// The Ctrl+Shift+N hotkey (task 137): dispatches the menu row's
    /// own `NewWindowRequested` message — the spawn is that message's
    /// arm's work, and never runs in this test (the test binary is
    /// the would-be child; a real spawn here would run the suite
    /// again).
    #[test]
    fn update_key_ctrl_shift_n_requests_the_new_window() {
        let mut app = ui::App::new();

        let task = update(&mut app, ctrl_shift_char('n'));
        let messages = task_messages(task);
        assert_eq!(messages.len(), 1, "the dispatch produces one message");
        assert!(
            matches!(messages[0], Message::NewWindowRequested),
            "the dispatched message is the new-window request"
        );
        assert_eq!(
            app.page_tops(ui::Pane::Main).len(),
            0,
            "the press itself changed nothing in this window"
        );
    }

    /// The Ctrl+Shift+Q hotkey (task 173): dispatches the menu row's
    /// own `QuoteSelection` message — the quote is that arm's work.
    /// With no selection the arm is a no-op, so the press changes
    /// nothing in this app.
    #[test]
    fn update_key_ctrl_shift_q_quotes_the_selection() {
        let mut app = ui::App::new();

        let task = update(&mut app, ctrl_shift_char('q'));
        let messages = task_messages(task);
        assert_eq!(messages.len(), 1, "the dispatch produces one message");
        assert!(
            matches!(messages[0], Message::QuoteSelection),
            "the dispatched message is the quote action"
        );
        assert!(
            !app.chat_panel().open(),
            "the no-selection press changed nothing"
        );
    }

    /// The new window's process command (task 137): the current
    /// executable, no arguments — the child boots exactly as a shell
    /// launch does.
    #[test]
    fn new_window_command_targets_the_current_executable_with_no_arguments() {
        let command = new_window_command();
        assert_eq!(
            command.get_program().to_string_lossy().as_ref(),
            std::env::args().next().as_deref().unwrap_or_default(),
            "the child is the current executable"
        );
        assert_eq!(
            command.get_args().next(),
            None,
            "no arguments — the child boots empty"
        );
    }

    /// The new window spawn (task 137): a missing binary fails the
    /// spawn, which is logged — the press never panics, the app
    /// commands nothing.
    #[test]
    fn new_window_spawn_failure_is_never_fatal() {
        let command = std::process::Command::new("/nonexistent/provoli-new-window-test");
        let task = spawn_new_window(command);
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the failed press does nothing to the app"
        );
    }

    /// The action hotkeys' exact modifiers (tasks 133, 137, 173): the
    /// letters without Ctrl, the 'n' and 'q' without either of their
    /// binding's two modifiers (the exactly-Ctrl+Shift of tasks 137
    /// and 173), and F9 with a modifier held are unbound — they do
    /// nothing.
    #[test]
    fn update_key_unbound_action_presses_do_nothing() {
        let mut app = ui::App::new();

        for message in [
            plain_char('f'),
            plain_char('l'),
            plain_char('o'),
            plain_char('n'),
            plain_char('q'),
        ] {
            let task = update(&mut app, message);
            assert!(
                iced_test::runtime::task::into_stream(task).is_none(),
                "the unmodified letter is unbound"
            );
        }
        // The 'n' with exactly one of the binding's two modifiers:
        // the binding is exactly Ctrl+Shift (task 137) — the
        // alternation bug the first version of the arm had.
        let task = update(&mut app, ctrl_char('n'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the unshifted Ctrl+N is unbound"
        );
        // The 'q' the same (task 173): Ctrl alone is unbound — the
        // quote binding is exactly Ctrl+Shift+Q.
        let task = update(&mut app, ctrl_char('q'));
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the unshifted Ctrl+Q is unbound"
        );
        let task = update(
            &mut app,
            Message::Key {
                key: cosmic::iced::keyboard::Key::Character("n".into()),
                modifiers: cosmic::iced::keyboard::Modifiers::SHIFT,
            },
        );
        assert!(
            iced_test::runtime::task::into_stream(task).is_none(),
            "the uncontrolled Shift+N is unbound"
        );
        assert!(!app.search().is_open(), "the search never opened");
        let task = update(
            &mut app,
            Message::Key {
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
        let Message::Key { key, modifiers } = message else {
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
