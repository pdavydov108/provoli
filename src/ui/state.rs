//! The application state: `App` and `SearchState` with their
//! methods, the state's enums and structs, and the constants
//! and helpers the state reads. The border with `view` is the
//! layout's free helpers — `view::panes_row` reads an `App`'s view
//! data and builds the layout; this half defines none of them (task
//! 124; task 150 folded the `App::view` pass-through into `view`).

use std::clone::Clone;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cosmic::iced::widget::image::Handle;
use cosmic::iced::widget::pane_grid;
use cosmic::widget::text_editor::{self, Content};

use super::menu_bar;

/// Application state.
pub struct App {
    /// The pages shown in the main pane, in document order.
    pages: Vec<PageState>,
    /// The page thumbnails shown in the left pane, in document order.
    thumbnails: Vec<ThumbnailState>,
    /// The page at the top of the panes' viewports. Scrolling either pane
    /// updates it and scrolls the other pane to keep this page in view.
    current_page: usize,
    /// What the left pane shows: page previews, the user's bookmarks
    /// (task 070), or the document's outline.
    left_mode: LeftMode,
    /// The main pane's scrollable viewport height, from its last
    /// `on_scroll` report; `None` until the main pane reports. The panes'
    /// viewports are no longer equal (task 069): the left pane's tab row
    /// (above its scrollable) shortens it, so each pane's height is
    /// tracked from its own reports.
    main_viewport: Option<f32>,
    /// The left pane's scrollable viewport height, from its active
    /// mode's scrollable's last report; `None` until the left pane
    /// reports. Re-centering (task 019) needs it to place the current
    /// page in the middle of the left viewport.
    left_viewport: Option<f32>,
    /// The main pane's render scale (task 059, 1.0 = 72 dpi): the user's
    /// zoom, clamped to `[MIN_ZOOM, MAX_ZOOM]` by `set_zoom`. The left
    /// pane never zooms — its thumbnails stay at `THUMBNAIL_SCALE`. Reset to
    /// `DEFAULT_ZOOM` by `load`, unless the document has a stored zoom, which
    /// `load` restores first (task 063).
    zoom: f32,
    /// The window's scale factor (task 177): the display density the
    /// rasters are multiplied by, so one raster pixel maps to one
    /// physical pixel. 1.0 until the window reports its factor (its
    /// `Opened` query's answer, or a `Rescaled`); the layout stays in
    /// logical space — only the raster density changes.
    scale_factor: f32,
    /// The open document, kept for text search and bookmarks. `None`
    /// while none is loaded; the background render task holds the other
    /// `Arc`.
    document: Option<Arc<crate::core::open::Document>>,
    /// The open EPUB (task 179), kept for the book view: the left pane's
    /// Chapters mode lists its table of contents, the main pane shows the
    /// run of chapters' rendered pages (tasks 185, 194 — via
    /// [`book_source`](Self::book_source)). `None` while a PDF (or
    /// nothing) is loaded — a book and a document never load together;
    /// `load_book`'s wipe and `load`'s reset keep the pair exclusive.
    book: Option<Arc<crate::core::epub::Book>>,
    /// The chapter the main pane last landed on (tasks 179, 194, 197) —
    /// the chapter a click selected; `0` while no book is loaded.
    /// `select_chapter` moves it to the clicked chapter, and
    /// `load`/`load_book`'s resets restart it at the book's first
    /// chapter. The run may span chapters around it — its tail grows
    /// as the reader scrolls on, its head grows as the reader scrolls
    /// back (task 197) — so this is the reader's chapter, not
    /// necessarily the run's head.
    book_chapter: usize,
    /// The run of chapters the main pane's slots span (task 194):
    /// `(unit, page)` pairs in slot order, from the origin chapter
    /// onward — the column reads across chapter boundaries, so a slot
    /// is a chapter's page rather than the pane's page index. The run
    /// grows at its tail as the reader nears its end
    /// ([`extend_book_run`](Self::extend_book_run)); empty while no
    /// book is loaded — the PDF path never touches it.
    book_run: Vec<(usize, usize)>,
    /// Whether the run's tail append has stopped trying (task 194): the
    /// spine ran out, or a chapter would not paginate. Set once, cleared
    /// when a new run is prepared, so a failed or finished ask is not
    /// repeated on every scroll report.
    book_run_stalled: bool,
    /// Whether the run's head prepend has stopped trying (task 197):
    /// the spine began at the book's first chapter, or a chapter would
    /// not paginate. Set once, cleared when a new run is prepared, like
    /// [`book_run_stalled`](Self::book_run_stalled) — the head's
    /// counterpart of the tail's stall.
    book_run_head_stalled: bool,
    /// The open book's rendered-page seam (task 185): the format-agnostic
    /// [`PageSource`](crate::core::pages::PageSource) the main pane's
    /// pages come from — chapters resolve and pages rasterize behind it,
    /// on the seam's worker thread. `None` while no book is loaded; the
    /// background render tasks hold the other `Arc`s. Its worker lives
    /// and dies with the book: the last clone dropping ends it.
    book_source: Option<Arc<dyn crate::core::pages::PageSource>>,
    /// The open document's properties, while the properties popup is
    /// open (task 066); `None` while the popup is closed. `load` wipes
    /// it with the rest of the state.
    properties: Option<crate::core::properties::Properties>,
    /// The About panel's open flag (task 153): `true` while the
    /// build-info panel is shown. `load` wipes it with the rest of the
    /// state.
    about_open: bool,
    /// The chat settings dialog's state (task 158): the open flag, the
    /// drafts, and the key store. The settings are global, not
    /// per-document — `load` preserves the state across the document
    /// swap, like the window layout and the per-document layouts.
    chat: ChatState,
    /// The chat panel's session state (task 159): the history, the
    /// input draft, the toggle, the pending send, the error row.
    /// Session-only; `load` preserves the open flag and the
    /// include-page toggle, and clears the conversation — it belongs
    /// to the document being read (task 165).
    chat_panel: ChatPanelState,
    /// The chat's send seam (task 157): the app's one `Arc<dyn
    /// Backend>`, rebuilt when the settings save changes them, and
    /// substituted by a canned double under test — no headless test
    /// touches the network.
    chat_backend: Arc<dyn crate::core::llm::Backend>,
    /// The document's bookmarks, sorted by page; empty while no document
    /// is loaded or extraction failed.
    bookmarks: Vec<crate::core::bookmarks::Bookmark>,
    /// The open document's user bookmarks (task 070), in the storage
    /// file's order: `add_bookmark` and `core::user_bookmarks::add` both
    /// append, and `remove_bookmark` and `core::user_bookmarks::remove`
    /// take the same index, so state and file can never desync. The
    /// `*self = Self::new()` wipe in `load` empties it; the app reloads
    /// the incoming document's list after the load.
    user_bookmarks: Vec<crate::core::user_bookmarks::UserBookmark>,
    /// The open document's content fingerprint (task 155): the
    /// bookmark store's identity for it, so a relocated document's
    /// entries follow the file. `None` while no document is loaded or
    /// its fingerprint could not be computed; `load`'s wipe empties
    /// it and every open sets it again.
    document_fingerprint: Option<String>,
    /// The open-failure banner's message (task 188): the last open
    /// that failed and why, naming the path — `None` while no open
    /// has failed. A successful open's wipe (`load`'s and
    /// `load_book`'s) empties it: the banner speaks of the last open.
    open_failure: Option<String>,
    /// The user bookmark being renamed (task 094): its row's index in
    /// `user_bookmarks` (the storage file's order), while `None` no row
    /// is in edit mode. `load`'s wipe empties it with the rest.
    editing_bookmark: Option<usize>,
    /// The title the user is typing into the editing row's field
    /// (task 094): the field renders this value and each keystroke
    /// updates it. Empty while no row is being edited.
    bookmark_draft: String,
    /// The recent files, newest first; the header's File menu lists them
    /// and a press opens one (task 102). Loaded at startup and recorded
    /// on every open (task 022); capped at the core's maximum (5).
    recents: Vec<PathBuf>,
    /// The search field's state.
    search: SearchState,
    /// The text the user is typing into the jump-to-page field (task
    /// 060); `None` while the field mirrors the scroll state
    /// (`"current / total"`). A scroll report and a submit both clear it,
    /// so the field returns to mirroring the (new) current page.
    jump_field: Option<String>,
    /// The text selection on the main pane (tasks 169 and 171): `None`
    /// while nothing is selected. A press-and-drag over the pages sets
    /// it — a drag that runs past a page's edge extends it into the
    /// next — as one slice per page it covers; a press off the text
    /// clears it; the document swap wipes it — a selection belongs to
    /// one document.
    selection: Option<crate::core::selection::Selection>,
    /// The press a selection drag extends (task 169): `(the page the
    /// drag started on, the anchor glyph's byte)`, while a drag is in
    /// progress, `None` otherwise. The drag's focus follows it across
    /// pages (task 171): onto another page's text or margin the
    /// selection extends there; off every page it keeps the last
    /// focus.
    selection_drag: Option<(usize, usize)>,
    /// The book's drag selection (task 207): the slices the worker's
    /// selection job answered — one per page the selection touches,
    /// keyed by their `(unit, page)` so a run re-origin re-maps them
    /// (the search's matches' pattern). The overlay's input is the
    /// mapping rebuilt from them ([`book_selection_view`](Self::
    /// book_selection_view)); the quote reads the slices' texts here.
    /// Empty while nothing is selected; a book swap's reset clears it.
    book_selection: Vec<crate::core::pages::SelectionSlice>,
    /// The book's selection as the overlay's input (task 207): the
    /// slices mapped onto the run's slots, rebuilt into the state at
    /// every site that moves them — the slices' own mutations and the
    /// run's slot-order shifts (`rebuild_book_selection_view`). The
    /// view reads it per frame: the built selection's copy text rides
    /// the overlay's `selection_text` seam, which borrows into the
    /// widgets, so the mapping cannot live only in the view. `None`
    /// while nothing is selected.
    book_selection_view: Option<crate::core::selection::Selection>,
    /// The book selection drag's anchor (task 207): the press's slot
    /// and the point in the page's pixel space, while a drag is in
    /// progress, `None` otherwise — a press off every page anchors
    /// nothing. The drag's dispatch resolves the slot against the run
    /// at movement time, so a re-origin mid-drag needs no bookkeeping.
    book_drag_anchor: Option<(usize, cosmic::iced::Point)>,
    /// The book selection dispatch's generation (task 207): bumped at
    /// every press — so an in-flight answer cannot land into the
    /// cleared selection — and at every dispatch — so an out-of-order
    /// answer from an earlier dispatch drops. Preserved across the
    /// document and book swaps like the search's dispatch counter
    /// (task 206's review): a counter that restarts would let an old
    /// answer match a new dispatch's stamp.
    book_select_generation: u64,
    /// The render generation (task 216): the stamp every render task's
    /// messages carry, captured at task creation. Bumped at every
    /// document or book swap ([`load`](Self::load),
    /// [`load_book`](Self::load_book)) — a render queued for the
    /// outgoing file carries the pre-swap stamp, and the landing arms
    /// drop a stamp that no longer matches. Preserved across the swaps'
    /// resets like the two generations above: a counter that restarts
    /// would let an old render match the incoming file's tasks.
    render_generation: u64,
    /// The selection's context menu (task 172): `Some` — the
    /// content-space point the menu opened at — while it is open,
    /// `None` while closed. A right-press over the selection's rects
    /// opens it there; a right-press anywhere else, the Copy item's
    /// pick, or the document swap closes it.
    context_menu: Option<cosmic::iced::Point>,
    /// The per-page text the selection reads (task 169), built lazily
    /// on a page's first pointer event: `None` while a page's text is
    /// unbuilt, `Some` once built — a failed extraction's empty page
    /// text is cached too, so a failing page is extracted once, not on
    /// every event. Wiped with the document.
    page_texts: Vec<Option<crate::core::selection::PageText>>,
    /// The left pane's in-flight scroll command, as `(the offset the pane
    /// will settle on, the viewport height it was clamped with)` (task
    /// 019): `Some` from when a scroll is commanded until its
    /// confirmation report — the `on_scroll` iced fires when the pane
    /// settles there — is seen. The settle offset is the command clamped
    /// to the scrollable's range with iced's own formula, since the
    /// command may fall outside it (a recenter of the first or last
    /// page, a sync to a last page shorter than the viewport). A
    /// recenter's centered offset names the page above the centered one,
    /// so the confirmation must not be mistaken for a user scroll, or it
    /// would desync the panes.
    /// While it is set, a moved left report at any other offset is the
    /// user scrolling within the sub-frame window before the command
    /// lands (an accepted race): it is ignored, too. The mark is dropped
    /// when the viewport it was computed with is gone — the geometry
    /// changed mid-flight, so the confirmation settles against a
    /// different clamp — and replaced by every new left command, so a
    /// superseded command, whose confirmation settles elsewhere, can
    /// never confirm a stale mark.
    pending_left_scroll: Option<(f32, f32)>,
    /// The main pane's in-flight correction command, as `(the offset
    /// the pane will settle on, the viewport height it was clamped
    /// with)` (task 197): `Some` from when the run's head growth
    /// commands the pane — the prepended chapter's slots push the
    /// reader's content down, and the correction puts it back — until
    /// its confirmation report is seen. While it is set, the moved
    /// main reports are the pane's own, not the user's: the one at the
    /// commanded offset is the correction's confirmation (drop the
    /// mark, swallow it), any other one the user scrolling within the
    /// sub-frame window before the command lands (swallow it, keep the
    /// mark) — so neither re-triggers the growth. The main pane's
    /// counterpart of [`pending_left_scroll`](Self::pending_left_scroll),
    /// with the same lifecycle: dropped when the geometry changes
    /// mid-flight, replaced by every new correction.
    pending_main_scroll: Option<(f32, f32)>,
    /// Each left-pane mode's offset in its last report, or 0 while that
    /// mode's scrollable has not reported (a scrollable starts at the
    /// top of its content) (task 069): each mode keeps its own position
    /// in its own content's space, and a switch to a mode commands that
    /// mode's scrollable to its remembered offset. The `Pages` entry
    /// additionally says whether a commanded scroll will move the pane
    /// at all (iced reports nothing while it does not, and a mark left
    /// behind would swallow the user's next scroll), tells a report that
    /// does not move the pane — the scrollable's content or bounds
    /// changing under a static pane: a mode switch, a document change, a
    /// window resize — from a user scroll, which always moves the offset
    /// (or is clamped at the range's end and reported nowhere), and
    /// anchors the left pane's eviction keep-window (task 057).
    left_offsets: BTreeMap<LeftMode, f32>,
    /// The main pane's offset in its last report, or 0 while it has not
    /// reported (the scrollable starts at the top of its content); it
    /// anchors the main pane's eviction keep-window (task 057).
    last_main_offset: f32,
    /// The main pane's pages that are rendered or rendering (task 056):
    /// a page is never requested twice, so a report or scroll naming an
    /// already-requested page asks for nothing. Off-screen eviction
    /// (task 057) removes entries — with their image, so a scroll back
    /// there requests the page again.
    requested_pages: BTreeSet<usize>,
    /// The left pane's thumbnails that are rendered or rendering.
    requested_thumbnails: BTreeSet<usize>,
    /// The open document's path (task 063): the key of its persisted
    /// layout. `None` while no document is loaded.
    document_path: Option<PathBuf>,
    /// The persisted per-document layouts, keyed by the document's path as a
    /// UTF-8 string (task 063): each document's left-pane width and main-pane
    /// zoom. The current document's live layout is kept in step here, and the
    /// debounced save persists the whole map.
    documents: BTreeMap<String, crate::core::state::DocLayout>,
    /// The persisted window layout (task 063): the size and position the
    /// window opens at (set in the initial window settings) and the window's
    /// resize and move events update.
    window_layout: crate::core::state::WindowLayout,
    /// Whether the persisted layout changed since the last save (task 063):
    /// the debounced save writes it only when this is set.
    dirty: bool,
    /// The left pane's width in pixels (task 063): persisted with each
    /// document's layout and restored on open; the view applies it as the
    /// pane split's ratio (task 064).
    left_width: f32,
    /// Whether the left pane is visible (task 128): persisted with each
    /// document's layout and restored on open; while `false` the pane
    /// split holds the main pane alone, and the header's toggle shows
    /// the pane-hidden icon. `left_width`, the active mode, and the
    /// per-mode offsets are untouched by the toggle, so the pane comes
    /// back unchanged.
    left_visible: bool,
    /// The pane split the two panes are laid out with (task 064): a single
    /// vertical split, whose ratio `left_width` is converted to. Owned here
    /// (not rebuilt per frame) so iced keeps its state — the divider drag,
    /// the scrollables' positions — across re-renders.
    pane_state: pane_grid::State<Pane>,
}

/// One book selection drag's dispatch (tasks 207, 208): the anchor and
/// the focus points — each naming its own chapter — in the slice's
/// CSS-px frame, and the generation the answer carries — the state
/// stamps the generation at the dispatch, and a stale answer drops at
/// the arm.
#[derive(Debug, Clone, Copy)]
pub struct BookSelectDrag {
    /// The drag's anchor point.
    pub anchor: crate::core::pages::SelectPoint,
    /// The drag's focus point.
    pub focus: crate::core::pages::SelectPoint,
    /// The dispatch's generation.
    pub generation: u64,
}

/// One book's word hit-test dispatch (task 209): the double-press's
/// point — the slot's chapter and the point in the slice's CSS-px
/// frame — and the generation the answer carries — the state stamps
/// the generation at the dispatch, and a stale answer drops at the arm.
#[derive(Debug, Clone, Copy)]
pub struct BookSelectWord {
    /// The double-press's point.
    pub point: crate::core::pages::SelectPoint,
    /// The dispatch's generation.
    pub generation: u64,
}

/// A change to the main pane's render scale (task 059), from the menu
/// bar's zoom buttons or Ctrl+wheel over the main pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    /// Grow the scale by `ZOOM_STEP`.
    In,
    /// Shrink the scale by `ZOOM_STEP`.
    Out,
    /// Reset to 100% (`ZOOM_RESET`).
    Reset,
}

/// Which direction to step through the search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchStep {
    /// The previous match (wraps to the last from the first).
    Previous,
    /// The next match (wraps to the first from the last).
    Next,
}

/// Which page a navigation hotkey steps to (task 131): the previous or
/// next page (Page Up / Page Down), or the first / last
/// (Ctrl+Home / Ctrl+End).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageStep {
    /// The previous page (Page Up).
    Previous,
    /// The next page (Page Down).
    Next,
    /// The first page (Ctrl+Home).
    First,
    /// The last page (Ctrl+End).
    Last,
}

/// The search field's state: open or closed, the query, and its matches.
///
/// The default is the field closed, with no query and no matches, and
/// case-sensitive matching (task 071).
///
/// A document's and a book's matches live in separate lists
/// ([`matches`][Self::matches] and [`book_matches`][Self::book_matches],
/// task 206) — at most one is ever live: every open resets the state,
/// and a search run clears the other's list. The current index and the
/// counter read whichever list the open search holds.
pub struct SearchState {
    /// Whether the search field is open.
    open: bool,
    /// The text in the search field.
    query: String,
    /// Matches for `query`, in document order.
    matches: Vec<crate::core::search::Match>,
    /// A book's matches for `query` (task 206): the chapters' results
    /// as they land, in chapter order — at most one of the two match
    /// lists is ever live.
    book_matches: Vec<crate::core::search::BookMatch>,
    /// Index into the live match list of the result the user is on.
    current: usize,
    /// Whether the user has stepped through the results (task 212):
    /// the counter is theirs until the next results landing — a fresh
    /// search's rebase ([`rebase_current_to_page`](Self::rebase_current_to_page))
    /// is a no-op while it holds. Every site that resets the match
    /// lists clears it.
    stepped: bool,
    /// Whether matching distinguishes case (the default: it does, task
    /// 071).
    case_sensitive: bool,
    /// A query is stored but the search has not run yet (task 168):
    /// typing marks the query pending; the settle tick runs it.
    pending: bool,
    /// The field changed since the previous settle tick (task 168): a
    /// tick that finds this set clears it and runs nothing — the
    /// debounce that keeps the search off the typing.
    changed_since_tick: bool,
    /// The book search a dispatch ran for (task 206): its query and the
    /// generation the dispatch stamped itself with. The book's search
    /// runs as per-chapter jobs off the UI thread, and a result whose
    /// query or generation is not this — the field moved on, the search
    /// closed, or a newer dispatch superseded it — is stale and drops.
    /// `None` while no book search is in flight.
    book_pending: Option<(String, u64)>,
    /// How many book searches have been dispatched (task 206): each
    /// dispatch stamps itself with the next count, so the same query
    /// re-dispatched — a case toggle, a retyped query — while an older
    /// search is still in flight drops the older's results instead of
    /// duplicating them.
    book_dispatches: u64,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            matches: Vec::new(),
            book_matches: Vec::new(),
            current: 0,
            // No stepping yet (task 212).
            stepped: false,
            // The default search is case-sensitive, as before the toggle.
            case_sensitive: true,
            // Nothing typed, nothing pending (task 168).
            pending: false,
            changed_since_tick: false,
            // No book search in flight (task 206).
            book_pending: None,
            book_dispatches: 0,
        }
    }
}

impl SearchState {
    /// Open the field, or close it. Closing discards the query and the
    /// matches: a closed search holds no results.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.matches.clear();
        self.book_matches.clear();
        self.current = 0;
        self.stepped = false;
        // Nothing is pending on a closed field (task 168) — nor in
        // flight: a book search's results drop as stale (task 206).
        self.pending = false;
        self.changed_since_tick = false;
        self.book_pending = None;
    }

    /// Replace the query and mark it pending (task 168): the search
    /// runs on the settle tick, not here — typing in the field must
    /// not run the whole document's search per keystroke. A closed
    /// field is a no-op: it holds no query and no matches.
    pub fn set_query(&mut self, query: &str) {
        // A closed field holds no query. The field is only rendered while
        // open, so this guard keeps the invariant airtight for any future
        // caller.
        if !self.open {
            return;
        }
        self.query = query.to_string();
        self.pending = true;
        self.changed_since_tick = true;
    }

    /// The settle gate (tasks 168, 206): whether the stored query
    /// should run now — the field is open, went quiet since the previous
    /// tick (a tick that follows a change clears the change and runs
    /// nothing — a fast typist keeps the flag set at every tick, so no
    /// search lands mid-typing), and a query is pending. A gate that
    /// says yes clears the pending flag. A closed field runs nothing:
    /// its tick is not subscribed while closed, and this guard covers a
    /// tick already in flight when the field closes.
    fn take_pending(&mut self) -> bool {
        if !self.open {
            return false;
        }
        if self.changed_since_tick {
            self.changed_since_tick = false;
            return false;
        }
        if self.pending {
            self.pending = false;
            true
        } else {
            false
        }
    }

    /// The settling tick (task 168): run the pending query when the
    /// field went quiet between ticks — the gate ([`take_pending`])
    /// then the run. An empty query or a missing document holds no
    /// results, as `run` holds them. Returns whether the query ran:
    /// the tick is a periodic timer, so the quiet ticks run nothing —
    /// and the results landing's rebase (task 212) rides the run alone.
    pub fn settle_search(&mut self, document: Option<&crate::core::open::Document>) -> bool {
        if !self.take_pending() {
            return false;
        }
        self.run(document);
        true
    }

    /// The book's settling tick (task 206): the same debounce as
    /// [`settle_search`](Self::settle_search), except the book's search
    /// runs off the UI thread — a quiet tick stamps the query dispatched
    /// ([`book_pending`](Self::book_pending), with the next generation)
    /// and clears both match lists, and the app dispatches the
    /// per-chapter searches; their results land through
    /// [`append_book_matches`](Self::append_book_matches). Returns
    /// whether the app must dispatch them: an empty query holds no
    /// results, as `run` holds them.
    pub fn settle_book(&mut self) -> bool {
        if !self.take_pending() {
            return false;
        }
        self.matches.clear();
        self.book_matches.clear();
        self.current = 0;
        self.stepped = false;
        if self.query.is_empty() {
            self.book_pending = None;
            return false;
        }
        self.book_pending = Some((self.query.clone(), self.next_dispatch()));
        true
    }

    /// Stamps the next book-search dispatch (task 206): the count is the
    /// generation a dispatch's results carry, and a superseded
    /// generation's results drop.
    fn next_dispatch(&mut self) -> u64 {
        self.book_dispatches += 1;
        self.book_dispatches
    }

    /// Set the case-sensitivity flag (task 071) and re-run the current
    /// query with it. The immediate run consumes a pending settle
    /// (task 168), so the next quiet tick runs nothing. A closed field
    /// is a no-op on the matches — it holds no query — but the flag is
    /// set either way; an empty query or a missing document holds no
    /// results, as `set_query` does. Returns whether the search ran
    /// (the field open), as [`settle_search`](Self::settle_search)
    /// reports its run.
    pub fn set_case_sensitive(
        &mut self,
        case_sensitive: bool,
        document: Option<&crate::core::open::Document>,
    ) -> bool {
        self.case_sensitive = case_sensitive;
        // A closed field holds no query. The field is only rendered while
        // open, so this guard keeps the invariant airtight for any future
        // caller.
        if !self.open {
            return false;
        }
        self.run(document);
        // The immediate run consumed whatever typing left pending
        // (task 168): clear the settle flags so the next quiet tick
        // does not re-run the identical query — and reset the match
        // index the user may have stepped to.
        self.pending = false;
        self.changed_since_tick = false;
        true
    }

    /// The book's case toggle (task 206): set the flag and re-run the
    /// open query with the new case sensitivity — like
    /// [`set_case_sensitive`](Self::set_case_sensitive)'s immediate
    /// run, except the book's search is async: the query is stamped
    /// dispatched ([`book_pending`](Self::book_pending), with the next
    /// generation — an older dispatch's in-flight results drop) and the
    /// app re-dispatches the per-chapter searches. Returns whether the
    /// app must dispatch. A closed field or an empty query holds nothing
    /// to run; the immediate re-run consumes a pending settle, the
    /// toggle's other half doing the same.
    pub fn set_case_sensitive_book(&mut self, case_sensitive: bool) -> bool {
        self.case_sensitive = case_sensitive;
        if !self.open || self.query.is_empty() {
            return false;
        }
        self.matches.clear();
        self.book_matches.clear();
        self.current = 0;
        self.stepped = false;
        self.pending = false;
        self.changed_since_tick = false;
        self.book_pending = Some((self.query.clone(), self.next_dispatch()));
        true
    }

    /// Appends one chapter's search results as they land (task 206). A
    /// result whose query or generation is not the dispatched one is
    /// stale — the field moved on, a newer dispatch superseded it, or
    /// the search closed — and drops.
    pub fn append_book_matches(
        &mut self,
        query: &str,
        generation: u64,
        hits: Vec<crate::core::search::BookMatch>,
    ) {
        let stale = self
            .book_pending
            .as_ref()
            .is_none_or(|(pending, pending_generation)| {
                pending.as_str() != query || *pending_generation != generation
            });
        if stale {
            return;
        }
        self.book_matches.extend(hits);
    }

    /// The dispatched book search (task 206): its query and the
    /// generation its results carry — the dispatch task stamps each
    /// chapter's results with it, and the state drops a result whose
    /// stamp it does not hold. `None` while no book search is
    /// dispatched.
    pub fn book_dispatch(&self) -> Option<(&str, u64)> {
        self.book_pending
            .as_ref()
            .map(|(query, generation)| (query.as_str(), *generation))
    }

    /// Re-run the core search over `document` with the stored `query`
    /// and case-sensitivity flag: `settle_search`'s and
    /// `set_case_sensitive`'s shared tail. A missing document or an empty
    /// query holds no results; a search error is logged and holds no
    /// results.
    fn run(&mut self, document: Option<&crate::core::open::Document>) {
        self.matches.clear();
        self.current = 0;
        self.stepped = false;
        let Some(document) = document else {
            return;
        };
        if self.query.is_empty() {
            return;
        }
        match crate::core::search::search(document, &self.query, self.case_sensitive) {
            Ok(matches) => self.matches = matches,
            Err(e) => tracing::error!(%e, "text search failed"),
        }
    }

    /// Whether the field is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether matching distinguishes case (the default: it does).
    pub fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }

    /// The field's text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// All matches for the query, in document order. Empty while the field
    /// is closed or the query has no results — and for a book's search,
    /// which fills [`book_matches`](Self::book_matches) instead (task
    /// 206).
    pub fn matches(&self) -> &[crate::core::search::Match] {
        &self.matches
    }

    /// A book's matches for the query (task 206): the chapters' results
    /// as they land, in chapter order. Empty for a document's search —
    /// at most one of the two lists is ever live.
    pub fn book_matches(&self) -> &[crate::core::search::BookMatch] {
        &self.book_matches
    }

    /// The live match list's count: at most one of the two lists is
    /// ever live (the invariant above), so the max is the live one's
    /// length — and the count the counter and the stepping read.
    fn match_count(&self) -> usize {
        self.matches.len().max(self.book_matches.len())
    }

    /// Step `current` to the next or previous match, wrapping around at
    /// the ends. A no-op while there are no matches. The step claims
    /// the counter (task 212): a later results landing does not rebase
    /// past it — until the next run clears the claim.
    pub fn step(&mut self, next: bool) {
        let count = self.match_count();
        if count == 0 {
            return;
        }
        self.stepped = true;
        self.current = if next {
            (self.current + 1) % count
        } else if self.current == 0 {
            count - 1
        } else {
            self.current - 1
        };
    }

    /// The current match rebases onto the first match at or after the
    /// reader's page (task 212): a fresh search's results land ahead of
    /// the reader, so the counter starts on the first match they can
    /// see — stepping next then moves forward from where they look
    /// instead of back to the earlier matches. With no match at or
    /// after the page the list's first stays current. A no-op once the
    /// user has stepped (the counter is theirs, task 212) or while the
    /// list is empty.
    fn rebase_current_to_page(&mut self, page: usize) {
        if self.stepped || self.matches.is_empty() {
            return;
        }
        self.current = self
            .matches
            .iter()
            .position(|match_| match_.page >= page)
            .unwrap_or(0);
    }

    /// The book's rebase (task 212): the first match at or after the
    /// reader's `(unit, page)` — the results stream in chapter order,
    /// so each chapter's landing rebases, and the reader's match takes
    /// the counter when its chapter's results arrive. Same guards as
    /// [`rebase_current_to_page`](Self::rebase_current_to_page).
    fn rebase_current_to_book_page(&mut self, unit: usize, page: usize) {
        if self.stepped || self.book_matches.is_empty() {
            return;
        }
        self.current = self
            .book_matches
            .iter()
            .position(|match_| (match_.unit, match_.page) >= (unit, page))
            .unwrap_or(0);
    }

    /// The match the user is on. `None` for a book's search, whose
    /// current match is a [`BookMatch`][crate::core::search::BookMatch]
    /// ([`current_book_match`](Self::current_book_match), task 206).
    pub fn current_match(&self) -> Option<&crate::core::search::Match> {
        if !self.open || self.matches.is_empty() {
            return None;
        }
        self.matches.get(self.current)
    }

    /// The book match the user is on (task 206). `None` while the field
    /// is closed or the book's search has no matches yet.
    pub fn current_book_match(&self) -> Option<&crate::core::search::BookMatch> {
        if !self.open || self.book_matches.is_empty() {
            return None;
        }
        self.book_matches.get(self.current)
    }

    /// The index of the current match in the live list (task 211): the
    /// one the counter and the stepping read; `None` while the field is
    /// closed or has no matches.
    pub fn current_index(&self) -> Option<usize> {
        if !self.open || self.match_count() == 0 {
            return None;
        }
        Some(self.current)
    }

    /// The (1-based) position of the current match and the total number
    /// of matches; `None` while the field is closed or has no matches.
    /// Reads the live match list, a book's included (task 206) — while
    /// its chapters' results are still landing, the count is what has
    /// landed so far and counts up as they arrive.
    pub fn current_position(&self) -> Option<(usize, usize)> {
        if !self.open {
            return None;
        }
        let count = self.match_count();
        (count > 0).then_some((self.current + 1, count))
    }
}

/// The chat settings dialog's state (task 158): the open flag, the
/// typed drafts, and the key store's facts as probed when the dialog
/// opened. The key store travels with the state — the app's one
/// `Arc<dyn KeyStore>`; tests swap in a fake, so no headless test
/// touches D-Bus.
///
/// The default is the dialog closed, the drafts empty, and the real
/// keyring store — constructing it touches nothing (the platform
/// store initializes lazily, on first use).
pub struct ChatState {
    /// The API key's store: the real keyring in production, a fake
    /// under test (`core::secrets::FakeKeyStore`).
    store: Arc<dyn crate::core::secrets::KeyStore>,
    /// Whether the dialog is open.
    open: bool,
    /// The saved settings — the dialog's pre-fill source, and what the
    /// chat asks with (task 159).
    settings: crate::core::chat::Settings,
    /// The base URL field's draft.
    base_url_draft: String,
    /// The model field's draft.
    model_draft: String,
    /// The key field's draft — blank keeps the stored key; the field
    /// never pre-fills it (the key stays in its zeroizing home).
    key_draft: String,
    /// Whether the key store holds a key (probed when the dialog
    /// opened).
    key_stored: bool,
    /// Whether the platform keyring is reachable at all (probed when
    /// the dialog opened): `false` disables the key fields and the
    /// dialog says so (task 158's graceful state).
    keyring_available: bool,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            store: Arc::new(crate::core::secrets::KeyringStore::new()),
            open: false,
            settings: crate::core::chat::Settings::default(),
            base_url_draft: String::new(),
            model_draft: String::new(),
            key_draft: String::new(),
            key_stored: false,
            keyring_available: false,
        }
    }
}

impl ChatState {
    /// Whether the dialog is open.
    pub fn open(&self) -> bool {
        self.open
    }

    /// The saved settings (task 158).
    pub fn settings(&self) -> &crate::core::chat::Settings {
        &self.settings
    }

    /// The base URL field's draft.
    pub fn base_url_draft(&self) -> &str {
        &self.base_url_draft
    }

    /// The model field's draft.
    pub fn model_draft(&self) -> &str {
        &self.model_draft
    }

    /// The key field's draft.
    pub fn key_draft(&self) -> &str {
        &self.key_draft
    }

    /// Whether the key store holds a key (probed when the dialog
    /// opened).
    pub fn key_stored(&self) -> bool {
        self.key_stored
    }

    /// Whether the platform keyring is reachable at all (probed when
    /// the dialog opened).
    pub fn keyring_available(&self) -> bool {
        self.keyring_available
    }
}

/// One turn of the chat panel's history (task 166): who wrote it and
/// the raw text, plus — for the model's turns — the reply parsed as
/// markdown, parsed once when it arrives: the view rebuilds every
/// frame, so parsing per frame would re-parse every reply on every
/// unrelated rebuild. The raw text is what the next request carries,
/// markdown and all; the reader's own turns carry no parsed content —
/// parsing what they typed would mangle it.
pub struct Turn {
    /// Who wrote it.
    pub role: crate::core::llm::Role,
    /// Its text, as typed or as the model wrote it.
    pub text: String,
    /// The reply parsed as markdown (task 166), for the assistant's
    /// turns only.
    pub markdown: Option<cosmic::iced::widget::markdown::Content>,
}

/// The chat panel's state (task 159): the message history, the input
/// draft, the page-context toggle, the pending send, and the last
/// failed request's message. Session-only — nothing here is
/// persisted. The conversation belongs to the document being read
/// (task 165): a document switch clears the history, the draft, and
/// the error row, and abandons any in-flight send — `generation`
/// marks the sends, and a reply from a swapped-out document is
/// dropped. The open flag and the include-page toggle are the
/// reader's, not the document's, and survive `load`.
#[derive(Default)]
pub struct ChatPanelState {
    /// Whether the panel is shown.
    open: bool,
    /// The session's turns, oldest first — the user's turns and the
    /// model's replies (task 166): the raw text plus, for the model's,
    /// the reply parsed as markdown.
    history: Vec<Turn>,
    /// The input field's draft (task 175): the editor's content — the
    /// app owns it, the field renders it, and its edits apply as
    /// actions through [`App::chat_edit`].
    content: Content<cosmic::Renderer>,
    /// Whether sends attach the current page's extracted text (the
    /// toggle in the panel).
    include_page: bool,
    /// Whether a send is in flight (the seam's future unresolved).
    pending: bool,
    /// The last failed request's message, shown as an error row; `None`
    /// while the last send succeeded or none ran.
    error: Option<String>,
    /// The send generation (task 165): bumped on every document
    /// switch; a send captures the value, and a reply whose generation
    /// no longer matches belongs to a swapped-out document and is
    /// dropped.
    generation: u64,
}

impl ChatPanelState {
    /// Whether the panel is shown.
    pub fn open(&self) -> bool {
        self.open
    }

    /// The session's turns, oldest first.
    pub fn history(&self) -> &[Turn] {
        &self.history
    }

    /// The editor's content (task 175): the field renders this; its
    /// edits apply through [`App::chat_edit`].
    pub fn content(&self) -> &Content<cosmic::Renderer> {
        &self.content
    }

    /// The input field's draft (task 175): the content's text — the
    /// lines joined with newlines, as the field holds them.
    pub fn input(&self) -> String {
        self.content.text()
    }

    /// Whether sends attach the current page's text.
    pub fn include_page(&self) -> bool {
        self.include_page
    }

    /// Whether a send is in flight.
    pub fn pending(&self) -> bool {
        self.pending
    }

    /// The last failed request's message, for the error row.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The current send generation (task 165): the value a send
    /// carries so its reply can be recognized as belonging to the
    /// conversation now open.
    pub fn send_generation(&self) -> u64 {
        self.generation
    }

    /// The open document changed (task 165): the conversation belongs
    /// to the document being read — the history, the draft, and the
    /// error row drop, an in-flight send is abandoned (its reply
    /// fails the generation check), and the generation bumps so no
    /// stale reply can land. The open flag and the include-page toggle
    /// are the reader's and survive.
    fn document_changed(&mut self) {
        self.history.clear();
        self.content = Content::new();
        self.error = None;
        self.pending = false;
        self.generation = self.generation.wrapping_add(1);
    }
}

/// The production send backend (task 159): holds the chat's settings
/// and the app's key store, and resolves the API key **per send** —
/// so a key saved after boot is picked up without a restart, and no
/// boot or test setup resolves a key (no D-Bus outside a send, which
/// is a user action). The `Live` client is built per send too: config
/// construction, no I/O. Tests substitute the seam's canned double
/// (`App::set_chat_backend`) instead, so no headless test resolves a
/// key or touches the network.
struct ResolvingBackend {
    store: Arc<dyn crate::core::secrets::KeyStore>,
    settings: crate::core::chat::Settings,
}

impl ResolvingBackend {
    fn new(
        store: Arc<dyn crate::core::secrets::KeyStore>,
        settings: crate::core::chat::Settings,
    ) -> Self {
        Self { store, settings }
    }

    /// The `Live` settings for one send: the held base URL and model,
    /// the key resolved from the store (env override first — task
    /// 158's order).
    fn llm_settings(&self) -> crate::core::llm::Settings {
        crate::core::llm::Settings {
            base_url: self.settings.base_url.clone(),
            model: self.settings.model.clone(),
            api_key: crate::core::secrets::resolve(self.store.as_ref()),
        }
    }
}

impl crate::core::llm::Backend for ResolvingBackend {
    // The seam's return type is `llm::BoxFuture`, a private alias of
    // the public `Pin<Box<dyn Future<…> + Send + '_>>`; the expansion
    // is what the trait actually names, so this matches it.
    fn chat(
        &self,
        request: crate::core::llm::Request,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<String, crate::core::llm::LlmError>>
                + Send
                + '_,
        >,
    > {
        let live = crate::core::llm::Live::new(&self.llm_settings());
        Box::pin(async move { live.chat(request).await })
    }
}

/// What the left pane shows (task 069).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum LeftMode {
    /// Page previews (the default on startup).
    #[default]
    Pages,
    /// The user's own bookmarks (task 070; a placeholder hint for now).
    Bookmarks,
    /// The PDF's outline.
    Outline,
    /// An open EPUB's table of contents (task 179): the book's chapters,
    /// the mode a book opens in. Its tab shows only while a book is
    /// loaded, so the PDF pane keeps its three tabs.
    Chapters,
}

impl LeftMode {
    /// The [`Id`](cosmic::iced::widget::Id) of this mode's scrollable in the
    /// left pane, used to command its programmatic scrolls: a mode
    /// switch's restore (task 069) and, for `Pages`, the recenter and
    /// the sync commands.
    pub fn id(self) -> cosmic::iced::widget::Id {
        match self {
            LeftMode::Pages => cosmic::iced::widget::Id::new("left-pages"),
            LeftMode::Bookmarks => cosmic::iced::widget::Id::new("left-bookmarks"),
            LeftMode::Outline => cosmic::iced::widget::Id::new("left-outline"),
            LeftMode::Chapters => cosmic::iced::widget::Id::new("left-chapters"),
        }
    }
}

/// Which pane the user scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The left pane (page thumbnails).
    Left,
    /// The main pane (document pages).
    Main,
}

impl Pane {
    /// The other pane.
    pub fn other(self) -> Pane {
        match self {
            Pane::Left => Pane::Main,
            Pane::Main => Pane::Left,
        }
    }

    /// The [`Id`](cosmic::iced::widget::Id) of this pane's scrollable, used to
    /// command a programmatic scroll. The left pane's is its `Pages`
    /// mode's scrollable: a scroll command ever targets the left pane
    /// only while it shows the previews (task 069).
    pub fn id(self) -> cosmic::iced::widget::Id {
        match self {
            Pane::Left => LeftMode::Pages.id(),
            Pane::Main => cosmic::iced::widget::Id::new("main-pane"),
        }
    }
}

/// What a scroll report means for the app (task 056): the sync command
/// it may imply (the other pane to the same page's top), and the pages
/// the reporting pane newly needs rendered.
pub(crate) struct ScrollOutcome {
    /// The other pane to command to the new page's top, or `None` while
    /// the report names the page the panes are already synced on.
    sync: Option<(Pane, f32)>,
    /// The pages the reporting pane newly requested for rendering,
    /// nearest first; empty while nothing in its viewport is still
    /// unrequested.
    render: Vec<usize>,
    /// The main pane's correction command, or `None` while no
    /// correction is due (task 197): the run's head growth prepends
    /// chapters above the reader, shifting their content down, and the
    /// correction — the reader's offset plus the prepended height —
    /// commands the pane back to where its content was. The command is
    /// raw; iced clamps it to the scrollable's range, and the mark in
    /// `pending_main_scroll` swallows the confirmation.
    correction: Option<f32>,
}

impl ScrollOutcome {
    /// The sync command, if any.
    #[cfg(test)]
    pub(crate) fn sync(&self) -> Option<(Pane, f32)> {
        self.sync
    }

    /// The sync command, if any, the reporting pane's requested pages,
    /// nearest first (empty while nothing new was requested), and the
    /// main pane's correction command, if any (task 197).
    pub(crate) fn into_parts(self) -> (Option<(Pane, f32)>, Vec<usize>, Option<f32>) {
        (self.sync, self.render, self.correction)
    }
}

/// What a window-density change refreshes (task 177, 185): the
/// document's two panes, or — with no document open — the book's main
/// pane. Each variant carries the pages the viewports newly need,
/// nearest first; the render inputs beyond them come from the state in
/// one lookup — [`document`](App::document) for the document's,
/// [`book_render_context`](App::book_render_context) for the book's.
pub enum DensityRefresh {
    /// The document's main and left panes ([`set_scale_factor`]
    /// refreshed both): the document the renders read through, and the
    /// pages each pane's viewport newly needs — the left's empty while
    /// it does not show previews.
    ///
    /// [`set_scale_factor`]: App::set_scale_factor
    Document {
        /// The document the renders read through.
        doc: Arc<crate::core::open::Document>,
        /// The main pane's newly requested pages, nearest first.
        main: Vec<usize>,
        /// The left pane's newly requested pages, nearest first.
        left: Vec<usize>,
    },
    /// The book's main pane (task 185): the pages its viewport newly
    /// needs. The chapter shown is the state's at arm time (the render
    /// inputs' one lookup); the book's left pane is the Chapters TOC —
    /// text, nothing to refresh.
    Book {
        /// The main pane's newly requested pages, nearest first.
        main: Vec<usize>,
    },
}

/// What a zoom change refreshes (task 059, 185): the document's main
/// pane, or — with no document open — the book's. Each carries the
/// pages the main pane's viewport newly needs at the new scale, and
/// the offset that puts the kept current page's top in view. The
/// render inputs beyond them come from the state in one lookup —
/// [`document`](App::document) for the document's,
/// [`book_render_context`](App::book_render_context) for the book's.
pub enum ZoomRefresh {
    /// The document's main pane: the document the renders read through.
    Document {
        /// The document the renders read through.
        doc: Arc<crate::core::open::Document>,
        /// The main pane's newly requested pages, nearest first.
        pages: Vec<usize>,
        /// The offset that puts the kept current page's top in view.
        offset: f32,
    },
    /// The book's main pane (task 185): the pages it newly needs at
    /// the new scale — the seam rebuilds the chapter's document there,
    /// its page count being scale-invariant. The chapter shown is the
    /// state's at arm time (the render inputs' one lookup).
    Book {
        /// The main pane's newly requested pages, nearest first.
        pages: Vec<usize>,
        /// The offset that puts the kept current page's top in view.
        offset: f32,
    },
}

/// A page in the main pane: its pixel size for the layout and the search
/// highlights, and its rendered image once the background render finishes.
pub struct PageState {
    /// The page's width in pixels at the render scale.
    pub(in crate::ui) width: u32,
    /// The page's height in pixels at the render scale.
    pub(in crate::ui) height: u32,
    /// The rendered image; `None` while the background render is running.
    pub(in crate::ui) image: Option<Handle>,
}

/// A page thumbnail in the left pane: its pixel size at the thumbnail
/// render scale, and its rendered image once the background render finishes.
pub struct ThumbnailState {
    /// The thumbnail's width in pixels at the thumbnail render scale.
    pub(in crate::ui) width: u32,
    /// The thumbnail's height in pixels at the thumbnail render scale.
    pub(in crate::ui) height: u32,
    /// The rendered image; `None` while the background render is running.
    pub(in crate::ui) image: Option<Handle>,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// Create the app with no pages loaded and no document.
    pub fn new() -> Self {
        // The app's one key store (task 158): the dialog's state and
        // the send backend share it (task 159), so the key the dialog
        // stores is the key the next send resolves.
        let key_store: Arc<dyn crate::core::secrets::KeyStore> =
            Arc::new(crate::core::secrets::KeyringStore::new());
        let mut app = Self {
            pages: Vec::new(),
            thumbnails: Vec::new(),
            current_page: 0,
            left_mode: LeftMode::default(),
            main_viewport: None,
            left_viewport: None,
            document: None,
            book: None,
            book_chapter: 0,
            book_run: Vec::new(),
            book_run_stalled: false,
            book_run_head_stalled: false,
            book_source: None,
            properties: None,
            about_open: false,
            chat: ChatState::default(),
            chat_panel: ChatPanelState::default(),
            chat_backend: Arc::new(ResolvingBackend::new(
                Arc::clone(&key_store),
                crate::core::chat::Settings::default(),
            )),
            bookmarks: Vec::new(),
            user_bookmarks: Vec::new(),
            document_fingerprint: None,
            open_failure: None,
            editing_bookmark: None,
            bookmark_draft: String::new(),
            recents: Vec::new(),
            search: SearchState::default(),
            jump_field: None,
            selection: None,
            selection_drag: None,
            book_selection: Vec::new(),
            book_selection_view: None,
            book_drag_anchor: None,
            book_select_generation: 0,
            render_generation: 0,
            context_menu: None,
            page_texts: Vec::new(),
            pending_left_scroll: None,
            pending_main_scroll: None,
            left_offsets: BTreeMap::new(),
            last_main_offset: 0.0,
            zoom: DEFAULT_ZOOM,
            scale_factor: 1.0,
            requested_pages: BTreeSet::new(),
            requested_thumbnails: BTreeSet::new(),
            document_path: None,
            documents: BTreeMap::new(),
            window_layout: crate::core::state::WindowLayout::default(),
            dirty: false,
            left_width: DEFAULT_LEFT_PANE_WIDTH,
            left_visible: true,
            pane_state: build_pane_state(left_width_ratio(DEFAULT_LEFT_PANE_WIDTH)),
        };
        app.chat.store = key_store;
        app
    }

    /// Store the open document, for text search and bookmarks. A new
    /// document invalidates any previous results, so the search state is
    /// reset to its default, the selection and its page texts are
    /// dropped (task 169), and the bookmarks are re-extracted: no result
    /// state can span two documents. An extraction error is logged and
    /// holds no bookmarks.
    pub fn set_document(&mut self, document: Arc<crate::core::open::Document>) {
        self.bookmarks = match crate::core::bookmarks::bookmarks(&document) {
            Ok(bookmarks) => bookmarks,
            Err(e) => {
                tracing::error!(%e, "bookmark extraction failed");
                Vec::new()
            }
        };
        self.document = Some(document);
        // The generation source outlives the reset (task 206's review):
        // a book search still in flight carries the old state's stamp,
        // and a counter that restarts with the search state would let
        // those results match the next dispatch's and duplicate them.
        let book_dispatches = self.search.book_dispatches;
        self.search = SearchState::default();
        self.search.book_dispatches = book_dispatches;
        // The selection and its page texts belong to the outgoing
        // document (task 169): the new document's pages start with no
        // selection and unbuilt page texts. The book's selection and
        // its drag's anchor belong to the outgoing book (task 207),
        // and clear the same way.
        self.selection = None;
        self.selection_drag = None;
        self.page_texts = Vec::new();
        self.book_selection = Vec::new();
        self.book_drag_anchor = None;
        self.rebuild_book_selection_view();
    }

    /// Load `document` (opened from `path`), replacing whatever is loaded
    /// now: the state is reset to fresh (no pages, thumbnails, scroll,
    /// search, bookmarks, in-flight scroll command, chat conversation —
    /// nothing may span two documents), the panes are prepared for the
    /// document's pages, and it is stored for text search and bookmarks.
    /// Shared by startup (main.rs opens the CLI argument) and the file
    /// menu (task 065).
    ///
    /// The persisted layout spans document swaps (task 063): the window
    /// layout and the per-document layouts survive the reset, the outgoing
    /// document's live layout is recorded under its path, and the incoming
    /// document's stored zoom, left-width, and left-pane visibility
    /// (tasks 064, 128) are restored before the panes are prepared — the
    /// pane split is rebuilt to the restored width and visibility, so
    /// each document opens with its own left pane.
    pub fn load(&mut self, document: Arc<crate::core::open::Document>, path: &Path) {
        // The persisted layout must survive the reset below (task 063);
        // `dirty` need not — a new document is always recorded, so it is set
        // unconditionally at the end of the load.
        let window_layout = self.window_layout;
        let documents = std::mem::take(&mut self.documents);
        // The chat settings are global, not per-document (task 158):
        // the dialog's state — its store, drafts, and open flag —
        // survives the document swap like the layouts do, and so does
        // the send seam (task 159) — a test's canned double must
        // survive `open_chosen`'s load like the fake key store does.
        // The panel's open flag and include-page toggle are the
        // reader's and survive too; the conversation is the document's
        // (task 165): `document_changed` clears the history, the
        // draft, and the error row, and bumps the generation so an
        // in-flight send's reply is dropped. The clone is the
        // preservation, not a borrow-checker crutch: the reset below
        // drops the field, this holds the one seam across it.
        let chat = std::mem::take(&mut self.chat);
        let mut chat_panel = std::mem::take(&mut self.chat_panel);
        chat_panel.document_changed();
        let chat_backend = Arc::clone(&self.chat_backend);
        // The search's generation source joins the preserved set (task
        // 206's review): a book search still in flight carries the old
        // state's stamp, and this reset — which the `set_document` call
        // below then reads — would otherwise restart the counter and let
        // those results match a later dispatch's stamp. The book
        // selection's generation joins it (task 207) for the same
        // reason — an answer still in flight carries the old stamp.
        // The render generation joins the preserved set (task 216) —
        // and bumps here rather than merely surviving: a render queued
        // for the outgoing document carries the pre-swap stamp, and the
        // incoming document's tasks must stamp a generation none of the
        // old renders match.
        let book_dispatches = self.search.book_dispatches;
        let book_select_generation = self.book_select_generation;
        let render_generation = self.render_generation;
        *self = Self::new();
        self.window_layout = window_layout;
        self.documents = documents;
        self.chat = chat;
        self.chat_panel = chat_panel;
        self.chat_backend = chat_backend;
        self.search.book_dispatches = book_dispatches;
        self.book_select_generation = book_select_generation;
        self.render_generation = render_generation + 1;

        self.document_path = Some(path.to_path_buf());
        // Restore the incoming document's stored layout, then record its live
        // layout under its path: the debounced save persists it.
        self.apply_stored_layout(path);
        // The pane split is rebuilt to the restored layout (task 064,
        // 128); the reset above had defaulted it.
        self.pane_state = pane_state_for(self.left_visible, self.left_width);
        self.store_current_layout();
        // The map changed (a new entry at least): persist on the next tick.
        self.dirty = true;

        self.prepare_pages(&page_sizes(&document, self.zoom));
        self.prepare_thumbnails(&page_sizes(&document, THUMBNAIL_SCALE));
        self.set_document(document);
    }

    /// Load `book` (opened from `path`), replacing whatever is loaded
    /// now — the book view's counterpart of [`load`](Self::load), with
    /// the same preservation across the swap: the window layout, the
    /// per-document layouts, and the chat's state survive the reset, the
    /// outgoing file's live layout is recorded under its path, and the
    /// incoming file's stored layout is restored. The book becomes the
    /// open one, its first chapter's pages are prepared from `source`
    /// (task 185 — the seam the main pane renders through), and the left
    /// pane opens in the Chapters mode (task 179). No thumbnails: the
    /// book's left pane is the text TOC.
    pub fn load_book(
        &mut self,
        book: Arc<crate::core::epub::Book>,
        path: &Path,
        source: Arc<dyn crate::core::pages::PageSource>,
    ) {
        // The same preservation `load` carries across its reset (task
        // 063, 158, 165): the layouts, the chat settings, the send seam,
        // and the panel's reader-side state; the conversation belongs to
        // the outgoing file and is cleared.
        let window_layout = self.window_layout;
        let documents = std::mem::take(&mut self.documents);
        let chat = std::mem::take(&mut self.chat);
        let mut chat_panel = std::mem::take(&mut self.chat_panel);
        chat_panel.document_changed();
        let chat_backend = Arc::clone(&self.chat_backend);
        // The search's generation source joins the preserved set (task
        // 206's review): a book search still in flight carries the old
        // state's stamp, and a counter that restarts with the reset
        // would let those results match the new book's first dispatch.
        // The book selection's generation joins it (task 207) for the
        // same reason — an answer still in flight carries the old stamp.
        // The render generation joins the preserved set (task 216) —
        // and bumps here rather than merely surviving: a render queued
        // for the outgoing book carries the pre-swap stamp, and the
        // incoming book's tasks must stamp a generation none of the old
        // renders match — chapter 0's pairs are positionally identical
        // across books, so the pair guard cannot see the swap.
        let book_dispatches = self.search.book_dispatches;
        let book_select_generation = self.book_select_generation;
        let render_generation = self.render_generation;
        *self = Self::new();
        self.window_layout = window_layout;
        self.documents = documents;
        self.chat = chat;
        self.chat_panel = chat_panel;
        self.chat_backend = chat_backend;
        self.search.book_dispatches = book_dispatches;
        self.book_select_generation = book_select_generation;
        self.render_generation = render_generation + 1;

        self.document_path = Some(path.to_path_buf());
        // The stored layout restores like a document's (task 063): the
        // left pane's width and visibility apply to the book view too.
        self.apply_stored_layout(path);
        self.pane_state = pane_state_for(self.left_visible, self.left_width);
        self.store_current_layout();
        // The map changed (a new entry at least): persist on the next tick.
        self.dirty = true;

        self.book = Some(book);
        self.book_chapter = 0;
        self.book_source = Some(source);
        self.left_mode = LeftMode::Chapters;
        // The first chapter's pages (task 185): one slot per blitz page
        // at the viewer's zoom, so the scroll range — and the
        // placeholder heights — are settled before any render lands.
        self.prepare_book_pages();
    }

    /// Prepare the main pane's slots for a run of chapters starting at
    /// the origin chapter (tasks 185, 194): the run's first slots are
    /// the origin chapter's blitz pages — a fixed [`page_size`][1] each,
    /// the chapter's count from the seam's lazily-resolved layout (the
    /// first ask for a chapter is the expensive one; the count is cached
    /// from then on) — and the tail grows as the reader nears its end
    /// ([`extend_book_run`](Self::extend_book_run)). A chapter that
    /// will not resolve prepares no slots: the pane stays empty and the
    /// error is logged, like every other failed open.
    ///
    /// A re-prepare that keeps the origin (a zoom, a density change)
    /// resizes the slots through [`prepare_book_slots`](Self::
    /// prepare_book_slots) instead: the run's pairs are layout-derived
    /// and scale-invariant, so the run — tail included — survives.
    ///
    /// [1]: crate::core::pages::page_size
    fn prepare_book_pages(&mut self) {
        // Cloned, not borrowed: the resolve below runs while the slots
        // are rebuilt, and both touch the state.
        let Some(source) = self.book_source.clone() else {
            return;
        };
        let origin = self.book_chapter;
        let pages = match source.unit_pages(origin) {
            Ok(pages) => pages,
            Err(e) => {
                tracing::error!(chapter = origin, %e, "failed to paginate the chapter");
                self.book_run.clear();
                self.prepare_pages(&[]);
                // The run is gone: the selection's slices map to no
                // slot now (task 207).
                self.rebuild_book_selection_view();
                return;
            }
        };
        // The run starts at the origin chapter (task 194): one slot per
        // page, in column order; the tail appends the chapters that
        // follow as the reader scrolls towards their ends, and the head
        // prepends the ones before (task 197).
        self.book_run = (0..pages).map(|page| (origin, page)).collect();
        self.book_run_stalled = false;
        self.book_run_head_stalled = false;
        self.prepare_book_slots();
        // The run's slots are new: the selection's slices re-map onto
        // them, the ones the new run holds dropping the rest (task
        // 207) — a re-origin mid-read keeps what survived.
        self.rebuild_book_selection_view();
    }

    /// The run's slots at the viewer's current geometry (tasks 185,
    /// 194): one slot per run pair, the CSS page geometry times the
    /// zoom — density-independent, like a document's slots
    /// (`page_sizes`), so a scale-factor change re-rasters without
    /// moving the layout. The run itself is untouched: its pairs are
    /// layout-derived and scale-invariant.
    fn prepare_book_slots(&mut self) {
        let size = crate::core::pages::page_size(self.zoom);
        self.prepare_pages(&vec![size; self.book_run.len()]);
    }

    /// Grow the run's tail (task 194): while the main pane's content
    /// ends within a screenful of the viewport's bottom, the next
    /// chapter's pages append — the seam resolves the chapter's count
    /// lazily, like the origin's did, and the slots join the column
    /// contiguously. A scroll report calls it before the render ask, so
    /// the appended pages join the same report's request when the
    /// viewport reaches them.
    ///
    /// The spine ran out, or a chapter would not paginate: the run
    /// stalls — no more asks until a new origin re-prepares it
    /// (`book_run_stalled`). The first ask for a chapter resolves its
    /// layout on the spot (the seam's synchronous contract), the same
    /// hitch the origin's first prepare carries.
    fn extend_book_run(&mut self, offset: f32, viewport_height: f32) {
        let Some(last_unit) = self.book_run.last().map(|&(unit, _)| unit) else {
            return;
        };
        let chapter_count = self.book.as_ref().map_or(0, |book| book.chapters().len());
        let mut next = last_unit + 1;
        while !self.book_run_stalled && next < chapter_count {
            // The content's bottom: the run's last slot's foot. Past a
            // screenful below the viewport's bottom, the reader has not
            // reached the end that asks for more.
            let bottom = match self.pane_geometry(Pane::Main).last() {
                Some((top, height)) => top + height,
                None => return,
            };
            if bottom > offset + 2.0 * viewport_height {
                return;
            }
            let Some(source) = self.book_source.clone() else {
                return;
            };
            let count = match source.unit_pages(next) {
                Ok(count) => count,
                Err(e) => {
                    tracing::error!(chapter = next, %e, "failed to paginate the chapter");
                    self.book_run_stalled = true;
                    return;
                }
            };
            // The chapter's slots join the column — and the run with
            // them — in page order, at the viewer's zoom like the
            // origin's.
            self.append_chapter_slots(next, count);
            next += 1;
        }
        if next >= chapter_count {
            // The spine ran out: the column ends here for good — until
            // a new origin re-prepares the run.
            self.book_run_stalled = true;
        }
    }

    /// Grow the run's head (task 197): while the reader is within two
    /// viewports of the column's top, the previous chapter's pages
    /// prepend — the seam resolves the chapter's count lazily, like
    /// the tail's, and the slots join the column contiguously above
    /// the run's head. A scroll report calls it after the tail's
    /// growth, so the prepended pages join the same report's request
    /// when the viewport reaches them.
    ///
    /// The prepend pushes every slot below it down, so the report that
    /// triggered it is answered with a correction: the reader's offset
    /// plus the prepended height — the offset the pane settles on with
    /// the same content under it. The mark (`pending_main_scroll`)
    /// keeps the pane's own confirmation — and any report in flight —
    /// from re-triggering the growth, exactly the left pane's recenter
    /// mark (`mark_left_command`).
    ///
    /// The spine began, or a chapter would not paginate: the head
    /// stalls — no more asks until a new origin re-prepares the run
    /// (`book_run_head_stalled`), the head's counterpart of the tail's
    /// `book_run_stalled`.
    fn extend_book_run_head(&mut self, offset: f32, viewport_height: f32) -> Option<f32> {
        let head = self.book_run.first().map(|&(unit, _)| unit)?;
        if head == 0 || self.book_run_head_stalled {
            // The spine began at the book's first chapter: the column
            // has no head above it — the structural stop, however
            // close the viewport is. Latched like the tail's spine-out
            // (task 200), so the field's doc holds on every stop.
            self.book_run_head_stalled = true;
            return None;
        }
        // Borrowed, not cloned: the ask is the only thing the seam
        // gives, and the loop's mutations touch the run's fields, not
        // the source's (task 200).
        let source = self.book_source.as_ref()?;
        // One slot's share of the content height: the page plus the
        // spacing below it (`pane_geometry` stacks them so).
        let pitch = crate::core::pages::page_size(self.zoom).1 as f32 + PAGE_SPACING as f32;
        let mut prev = head - 1;
        let mut delta = 0.0;
        while !self.book_run_head_stalled {
            // The reader's distance to the column's top, grown by what
            // this loop prepends: past two viewports, the reader has
            // not reached the top that asks for more — the head's
            // counterpart of the tail's `bottom <= offset + 2 *
            // viewport_height`.
            if offset + delta > 2.0 * viewport_height {
                break;
            }
            let count = match source.unit_pages(prev) {
                Ok(count) => count,
                Err(e) => {
                    tracing::error!(chapter = prev, %e, "failed to paginate the chapter");
                    self.book_run_head_stalled = true;
                    break;
                }
            };
            // The chapter's slots join the column — and the run with
            // them — above the head, in page order, at the viewer's
            // zoom like the origin's. The prepend pushes every slot
            // below it down: the reader's slot, and every render
            // request, shift with the content (the slots are the run's
            // indices, task 194).
            let slots: Vec<(usize, usize)> = (0..count).map(|page| (prev, page)).collect();
            self.book_run.splice(0..0, slots);
            let size = crate::core::pages::page_size(self.zoom);
            self.pages.splice(
                0..0,
                (0..count).map(|_| PageState {
                    width: size.0,
                    height: size.1,
                    image: None,
                }),
            );
            self.current_page += count;
            let requested = std::mem::take(&mut self.requested_pages);
            self.requested_pages = requested.into_iter().map(|index| index + count).collect();
            delta += count as f32 * pitch;
            if prev == 0 {
                // The spine began: chapter 0 is the column's top —
                // the structural stop, latched like the tail's
                // spine-out (task 200).
                self.book_run_head_stalled = true;
                break;
            }
            prev -= 1;
        }
        if delta == 0.0 {
            // Nothing prepended: no correction, no mark.
            return None;
        }
        // The prepend shifted every slot below it: the selection's
        // slices re-map onto their new slot indices (task 207).
        self.rebuild_book_selection_view();
        // The correction — raw; iced clamps it to the scrollable's
        // range, and the mark stores the settle it clamps to, so the
        // confirmation matches (the `mark_left_command` convention).
        self.mark_main_command(offset + delta);
        Some(offset + delta)
    }

    /// Record that the main pane has been commanded to `offset` by the
    /// head growth's correction (task 197), so the report iced fires
    /// when it settles there is not mistaken for a user scroll that
    /// would re-trigger the growth.
    ///
    /// The mirror of [`mark_left_command`](Self::mark_left_command),
    /// with the same lifecycle: the mark stores the offset the pane
    /// will actually settle on — the command clamped with iced's own
    /// formula — and is set only while the command will actually move
    /// the pane: iced reports nothing for a scrollable whose content
    /// fits its viewport, nor for a move within its own `f32::EPSILON`
    /// "unchanged" tolerance — so a mark without a coming confirmation
    /// cannot be left behind.
    fn mark_main_command(&mut self, offset: f32) {
        self.pending_main_scroll = None;
        let Some(viewport) = self.viewport(Pane::Main) else {
            // The clamp needs the viewport: while it is unknown, the
            // confirmation passes through the normal report handling.
            return;
        };
        if self.content_height(Pane::Main) <= viewport {
            // The content fits the viewport: iced reports nothing for
            // a scrollable that does not overflow, so no confirmation
            // will ever arrive — a mark would sit inert.
            return;
        }
        let settled = self.settled_offset(Pane::Main, offset, viewport);
        if (settled - self.last_main_offset).abs() > f32::EPSILON {
            self.pending_main_scroll = Some((settled, viewport));
        }
    }

    /// The run of `(unit, page)` pairs the main pane's slots span (task
    /// 194): the column's read path — the app maps its slot indices to
    /// pairs through it, and the tests read the run's shape. Empty while
    /// no book is loaded; a PDF's column never touches it.
    pub fn book_run(&self) -> &[(usize, usize)] {
        &self.book_run
    }

    /// The book's main-pane render inputs (task 185): the seam and the
    /// render scale — one lookup so the app's book render tasks need no
    /// second trip into the state. The pages' `(unit, page)` pairs ride
    /// the run (task 194), not the context. `None` while no book is
    /// open.
    pub(crate) fn book_render_context(
        &self,
    ) -> Option<(Arc<dyn crate::core::pages::PageSource>, f32)> {
        let source = Arc::clone(self.book_source.as_ref()?);
        Some((source, self.render_scale(Pane::Main)))
    }

    /// The book's search as the highlight overlay's input (task 206,
    /// task 211): the matches mapped onto the run's slots — one
    /// [`Match`][crate::core::search::Match] per book match the run
    /// holds, its `page` the run slot to highlight on and its `rect`
    /// the match's own box — and the current match's index in that
    /// mapped list. A match beyond the lazy run highlights nothing
    /// until the reader lands on it, and the current index follows the
    /// mapping: `None` when the current match's chapter is beyond the
    /// run, else the mapped list's position — never the raw list's
    /// index, which the mapping's drops shift.
    pub fn book_search_view(&self) -> (Vec<crate::core::search::Match>, Option<usize>) {
        let current = self.search.current_index();
        let mut mapped = Vec::new();
        let mut mapped_current = None;
        for (index, match_) in self.search.book_matches().iter().enumerate() {
            let Some(slot) = self
                .book_run
                .iter()
                .position(|&(unit, page)| (unit, page) == (match_.unit, match_.page))
            else {
                continue;
            };
            if current == Some(index) {
                mapped_current = Some(mapped.len());
            }
            mapped.push(crate::core::search::Match {
                page: slot,
                rect: match_.rect,
            });
        }
        (mapped, mapped_current)
    }

    /// One chapter's book search results landed (task 206): appended to
    /// the book's matches when the query and the dispatch's generation
    /// are still the dispatched ones — a stale result (the field moved
    /// on, a newer dispatch superseded it, or the search closed) drops.
    /// Each landing rebases the counter onto the first match at or
    /// after the reader's `(unit, page)` (task 212): the results stream
    /// in chapter order, so the reader's match takes the counter when
    /// its chapter's results arrive — a no-op once they've stepped.
    pub fn on_book_searched(
        &mut self,
        query: String,
        generation: u64,
        hits: Vec<crate::core::search::BookMatch>,
    ) {
        self.search.append_book_matches(&query, generation, hits);
        if let Some(&(unit, page)) = self.book_run.get(self.current_page) {
            self.search.rebase_current_to_book_page(unit, page);
        }
    }

    /// The book's drag selection's slices (task 207): one per page the
    /// selection touches, in page order; empty while nothing is
    /// selected. The quote reads the slices' texts from here — they
    /// are the selection, no page text to re-extract.
    pub fn book_selection(&self) -> &[crate::core::pages::SelectionSlice] {
        &self.book_selection
    }

    /// The book's selection as the overlay's input (task 207): the
    /// stored slices mapped onto the run's slots — the highlight
    /// overlay's seam — `None` while nothing is selected. The mapping
    /// is rebuilt into the state at every site that moves the slices
    /// or the run's slot order ([`rebuild_book_selection_view`]), so
    /// the view reads it per frame without rebuilding: the built
    /// selection's copy text rides the overlay's `selection_text`
    /// seam like a document's.
    ///
    /// The copy text joins the slices with a single newline — the
    /// copy's recorded rule (task 171); the quote's join is its own.
    pub fn book_selection_view(&self) -> Option<&crate::core::selection::Selection> {
        self.book_selection_view.as_ref()
    }

    /// Rebuild the overlay's book selection from the stored slices and
    /// the run (task 207): one [`PageSelection`][1] per slice the run
    /// holds — a slice beyond the lazy run highlights nothing until the
    /// reader lands on it, the matches' per-slice rule — with the rects
    /// flipped into the bottom-left CSS frame the overlay's mapping
    /// draws in (the search's matches' flip). Called at every site that
    /// moves the slices or shifts the run's slot order: the press's
    /// clear, the answer's landing, a new origin's prepare, and the
    /// head's prepend. The tail's append shifts no slot, and the
    /// slots' resize (a zoom, a density) moves no pair — neither needs
    /// a rebuild.
    ///
    /// [1]: crate::core::selection::PageSelection
    fn rebuild_book_selection_view(&mut self) {
        let mut pages = Vec::with_capacity(self.book_selection.len());
        let mut texts = Vec::with_capacity(self.book_selection.len());
        for slice in &self.book_selection {
            let Some(slot) = self
                .book_run
                .iter()
                .position(|&(unit, page)| (unit, page) == (slice.unit, slice.page))
            else {
                // Beyond the lazy run: nothing to highlight yet.
                continue;
            };
            let rects = slice
                .rects
                .iter()
                .map(|rect| {
                    pdf_oxide::geometry::Rect::new(
                        rect.x,
                        crate::core::pages::PAGE_HEIGHT_CSS as f32 - (rect.y + rect.height),
                        rect.width,
                        rect.height,
                    )
                })
                .collect();
            pages.push(crate::core::selection::PageSelection {
                page: slot,
                // The book's copy slices the slices' texts, not a page
                // text — the range names nothing here.
                range: 0..0,
                rects,
            });
            texts.push(slice.text.clone());
        }
        self.book_selection_view = (!pages.is_empty()).then(|| crate::core::selection::Selection {
            pages,
            text: texts.join("\n"),
        });
    }

    /// The book's selection press (task 207): the wrapper's report of a
    /// press over the main pane's pages — the slot under the cursor
    /// (`None` off every page) and the point in the page's pixel space.
    ///
    /// A press on a page anchors the drag there — the slot and the
    /// point, resolved against the run at movement time — and clears
    /// any stale selection (the press's parity with the PDF's: a press
    /// ends the previous selection). A press off every page anchors
    /// nothing and clears. Either way the generation bumps, so an
    /// answer still in flight from a previous drag cannot land into
    /// the cleared selection.
    pub fn book_selection_press(&mut self, slot: Option<usize>, point: cosmic::iced::Point) {
        self.book_select_generation += 1;
        self.book_selection.clear();
        // The press ends the selection: the overlay's built selection
        // goes with it, not waiting for a drag's answer.
        self.book_drag_anchor = slot.map(|slot| (slot, point));
        self.rebuild_book_selection_view();
    }

    /// The book's selection drag (tasks 207, 208): the wrapper's report
    /// of a drag's movement — the slot under the cursor (`None` off
    /// every page) and the point in the page's pixel space. Returns the
    /// dispatch to run, stamped with the generation the answer must
    /// carry, or `None` when there is nothing to dispatch: no anchor
    /// (no press on a page), a slot off the run (the run re-origined
    /// past it), or a focus off every page (the focus keeps its last
    /// position, the PDF's parity).
    ///
    /// The anchor and the focus resolve against the run here — the
    /// slot the press stored names the `(unit, page)` pair at movement
    /// time — and convert into the slice's CSS-px frame: the page's
    /// pixel space is the CSS geometry times the zoom, so the point
    /// divides by it (both frames are top-left origin; no flip). Each
    /// point carries its slot's chapter: a drag whose focus leaves the
    /// anchor's chapter selects across chapters (task 208).
    pub fn book_select_drag(
        &mut self,
        slot: Option<usize>,
        point: cosmic::iced::Point,
    ) -> Option<BookSelectDrag> {
        let (anchor_slot, anchor_point) = self.book_drag_anchor?;
        let Some(focus_slot) = slot else {
            // Off every page: the focus keeps its last resolved
            // position — no dispatch.
            return None;
        };
        let Some(&(anchor_unit, anchor_page)) = self.book_run.get(anchor_slot) else {
            // The run re-origined past the anchor's slot: the drag's
            // anchor names nothing now.
            return None;
        };
        let zoom = self.zoom;
        let anchor = crate::core::pages::SelectPoint {
            unit: anchor_unit,
            page: anchor_page,
            x: anchor_point.x / zoom,
            y: anchor_point.y / zoom,
        };
        let focus = self.focus_point(focus_slot, point, zoom)?;
        self.book_select_generation += 1;
        Some(BookSelectDrag {
            anchor,
            focus,
            generation: self.book_select_generation,
        })
    }

    /// The book's selection word (task 209): the wrapper's report of a
    /// double-press over the main pane's pages — the slot under the
    /// cursor (`None` off every page) and the point in the page's pixel
    /// space. Returns the dispatch to run, stamped with the generation
    /// the answer must carry, or `None` when there is nothing to
    /// dispatch: no slot (off every page) or a slot off the run (the
    /// run re-origined past it). The dispatch bumps the generation and
    /// clears the selection — the press's parity: a double-press ends
    /// the previous selection, and a stale answer cannot land into it.
    pub fn book_select_word(
        &mut self,
        slot: Option<usize>,
        point: cosmic::iced::Point,
    ) -> Option<BookSelectWord> {
        let slot = slot?;
        let point = self.focus_point(slot, point, self.zoom)?;
        self.book_select_generation += 1;
        self.book_selection.clear();
        self.rebuild_book_selection_view();
        Some(BookSelectWord {
            point,
            generation: self.book_select_generation,
        })
    }

    /// One chapter's selection answer landed (task 207): the slices
    /// become the book's selection when the answer's generation is
    /// still the dispatched one — a stale answer (a newer press or
    /// dispatch superseded it) drops, like a stale search's hits.
    pub fn on_book_selected(
        &mut self,
        generation: u64,
        slices: Vec<crate::core::pages::SelectionSlice>,
    ) {
        if generation != self.book_select_generation {
            return;
        }
        self.book_selection = slices;
        self.rebuild_book_selection_view();
    }

    /// The slot's point converted into the slice's CSS-px frame (tasks
    /// 207–209): the reported slot's point divided by the zoom, naming
    /// the slot's chapter — the drag's focus and the word's double-
    /// press alike. `None` when the slot is off the run. A focus in
    /// another chapter than the anchor's is no longer clamped to the
    /// anchor chapter's edge (task 208): the point rides its own
    /// chapter, and the worker's resolve selects across chapters.
    fn focus_point(
        &self,
        focus_slot: usize,
        point: cosmic::iced::Point,
        zoom: f32,
    ) -> Option<crate::core::pages::SelectPoint> {
        let &(focus_unit, focus_page) = self.book_run.get(focus_slot)?;
        Some(crate::core::pages::SelectPoint {
            unit: focus_unit,
            page: focus_page,
            x: point.x / zoom,
            y: point.y / zoom,
        })
    }

    /// Show the book's `chapter` in the main pane (tasks 179, 197):
    /// the offset the pane should command to — the clicked chapter's
    /// first slot's top — and `None` while no book is open, the index
    /// is out of range, or the landing would prepare no pages.
    ///
    /// A click inside the run's span lands within it: the run keeps
    /// its shape — it was built for reading across this span, and
    /// rebuilding it would drop pages the reader may scroll back to —
    /// and the landing is the chapter's first slot. A click beyond
    /// either end re-origins the run with the buffer chapter — the
    /// target's predecessor when there is one, the target itself at
    /// the book's start — so the landing sits above the run's floor
    /// and there is always something to scroll back to; the span
    /// outside the new run drops, and the tail grows from the new
    /// origin as the reader scrolls on.
    ///
    /// The recorded offset resets with the landing — the commanded
    /// scroll to it is where the pane is heading, and an eviction
    /// keyed to the old position would drop the pages just rendered.
    pub fn select_chapter(&mut self, chapter: usize) -> Option<f32> {
        let chapter_count = self.book.as_ref().map_or(0, |book| book.chapters().len());
        if chapter >= chapter_count {
            return None;
        }
        // Inside the run's span: land on the chapter's first slot, the
        // run keeps its shape (task 197).
        let (slot, top) = match self.book_chapter_first_slot(chapter) {
            Some(landing) => landing,
            // Beyond either end: re-origin with the buffer chapter —
            // the target's predecessor when there is one, the target
            // itself at the book's start — so the landing sits above
            // the run's floor. The span outside the new run drops.
            None => {
                let buffer = chapter.saturating_sub(1);
                self.book_chapter = buffer;
                self.prepare_book_pages();
                // The target's slots join after the buffer's — forced,
                // like the tail growth's append, never through a new
                // prepare: the buffer's pages stay below the landing,
                // the materialized span the click asked for.
                if buffer != chapter {
                    // Borrowed, not cloned: the count is the only
                    // thing the seam gives, and the borrow ends with
                    // the ask — the append below takes `&mut self`
                    // (task 200).
                    let source = self.book_source.as_ref()?;
                    let count = match source.unit_pages(chapter) {
                        Ok(count) => count,
                        Err(e) => {
                            tracing::error!(chapter, %e, "failed to paginate the chapter");
                            return None;
                        }
                    };
                    self.append_chapter_slots(chapter, count);
                }
                self.book_chapter_first_slot(chapter)?
            }
        };
        self.book_chapter = chapter;
        self.current_page = slot;
        self.last_main_offset = top;
        Some(top)
    }

    /// The chapter's first slot in the run, and its top offset (task
    /// 197): `None` while the chapter is beyond the run's span — the
    /// run is lazy, and a click may name a chapter it has not
    /// materialized yet.
    fn book_chapter_first_slot(&self, chapter: usize) -> Option<(usize, f32)> {
        let slot = self
            .book_run
            .iter()
            .position(|&(unit, _)| unit == chapter)?;
        let top = *self.page_tops(Pane::Main).get(slot)?;
        Some((slot, top))
    }

    /// The chapter's `count` slots join the run's tail, in page order,
    /// at the viewer's zoom like the origin's (tasks 185, 194): one
    /// slot per blitz page. The tail growth's append and the
    /// re-origin's forced target join share it.
    fn append_chapter_slots(&mut self, chapter: usize, count: usize) {
        let size = crate::core::pages::page_size(self.zoom);
        self.book_run.extend((0..count).map(|page| (chapter, page)));
        self.pages.extend((0..count).map(|_| PageState {
            width: size.0,
            height: size.1,
            image: None,
        }));
    }

    /// Restore the stored layout of the document at `path` (task 063): its
    /// zoom is applied to the main pane (clamped to the zoom range, so a
    /// hand-edited file cannot name an out-of-range scale), its
    /// left-width is applied to the pane split (task 064, clamped to the
    /// pane's range the same way, so a hand-edited file cannot collapse the
    /// pane or consume the window), and its left-pane visibility (task
    /// 128) is applied as is. A path that is not valid UTF-8, or a
    /// document with no stored entry, leaves the defaults in place.
    fn apply_stored_layout(&mut self, path: &Path) {
        let Some(key) = path.to_str() else {
            return;
        };
        let Some(layout) = self.documents.get(key) else {
            return;
        };
        self.zoom = layout.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.left_width = layout.left_width.clamp(
            MIN_LEFT_PANE_WIDTH,
            LEFT_WIDTH_REFERENCE - MIN_LEFT_PANE_WIDTH,
        );
        self.left_visible = layout.left_visible;
    }

    /// The current document's live layout (task 063): the main pane's zoom
    /// and the left pane's width and visibility (task 128).
    fn current_doc_layout(&self) -> crate::core::state::DocLayout {
        crate::core::state::DocLayout {
            left_width: self.left_width,
            zoom: self.zoom,
            left_visible: self.left_visible,
        }
    }

    /// Record the current document's live layout under its path in the
    /// in-memory map (task 063). A no-op while no document is loaded, or its
    /// path is not valid UTF-8 (it cannot be a yaml key).
    fn store_current_layout(&mut self) {
        let Some(path) = self.document_path.as_ref() else {
            return;
        };
        let Some(key) = path.to_str() else {
            return;
        };
        self.documents
            .insert(key.to_owned(), self.current_doc_layout());
    }

    /// The loaded document, shared with the background render tasks, or
    /// `None` while none is loaded.
    pub(crate) fn document(&self) -> Option<Arc<crate::core::open::Document>> {
        self.document.clone()
    }

    /// Whether a document is open (task 179): the book view's counterpart
    /// of [`has_book`](Self::has_book) — the main pane's hint and the
    /// empty state hang off the pair.
    pub fn has_document(&self) -> bool {
        self.document.is_some()
    }

    /// The open EPUB (task 179), or `None` while a PDF (or nothing) is
    /// loaded.
    pub fn book(&self) -> Option<&crate::core::epub::Book> {
        self.book.as_deref()
    }

    /// Whether a book is open (task 179): the left pane's Chapters tab
    /// and the main pane's text view hang off it.
    pub fn has_book(&self) -> bool {
        self.book.is_some()
    }

    /// The index of the chapter the main pane shows (task 179); `0`
    /// while no book is loaded.
    pub fn book_chapter(&self) -> usize {
        self.book_chapter
    }

    /// The chapter the main pane shows (task 179): the book's chapter at
    /// [`book_chapter`](Self::book_chapter), or `None` while no book is
    /// loaded.
    pub fn current_chapter(&self) -> Option<&crate::core::epub::Chapter> {
        let book = self.book.as_ref()?;
        book.chapters().get(self.book_chapter)
    }

    /// The open document's properties, while the properties popup is
    /// open (task 066).
    pub fn properties(&self) -> Option<&crate::core::properties::Properties> {
        self.properties.as_ref()
    }

    /// Compute the open document's properties for the popup (task 066).
    /// A no-op while no document is loaded.
    pub fn open_properties(&mut self) {
        let Some(document) = self.document.as_ref() else {
            return;
        };
        self.properties = Some(crate::core::properties::document_properties(
            document,
            self.document_path.as_deref(),
        ));
    }

    /// Close the properties popup (task 066).
    pub fn close_properties(&mut self) {
        self.properties = None;
    }

    /// The About panel's open flag (task 153): whether the build-info
    /// panel is shown.
    pub fn about_open(&self) -> bool {
        self.about_open
    }

    /// Open the About panel (task 153).
    pub fn open_about(&mut self) {
        self.about_open = true;
    }

    /// Close the About panel (task 153).
    pub fn close_about(&mut self) {
        self.about_open = false;
    }

    /// The chat settings dialog's state (task 158).
    pub fn chat(&self) -> &ChatState {
        &self.chat
    }

    /// Load the chat settings from `file` (task 158): the store's read
    /// policy (task 149) — a missing or corrupt file loads the default.
    /// The send backend picks the loaded settings up (task 159).
    pub fn load_chat_settings(&mut self, file: &Path) {
        self.chat.settings = crate::core::chat::load(file);
        self.refresh_chat_backend();
    }

    /// Swap the chat's key store (task 158): the tests inject a fake
    /// (`core::secrets::FakeKeyStore`) so no headless test touches
    /// D-Bus. Production never calls this — `App::new`'s real
    /// keyring store is the only one.
    #[cfg(test)]
    pub fn set_chat_key_store(&mut self, store: Arc<dyn crate::core::secrets::KeyStore>) {
        self.chat.store = store;
    }

    /// Open the chat settings dialog (task 158): pre-fill the drafts
    /// from the saved settings, probe the key store's facts, and show
    /// the panel. The key field stays blank — the stored key never
    /// leaves its zeroizing home; blank-on-save keeps it.
    ///
    /// The probe is a synchronous keyring call — a local D-Bus
    /// round-trip, milliseconds; opening a document does far more
    /// work on this thread (the file read and parse), so the dialog's
    /// probe follows the app's established shape.
    pub fn open_chat_settings(&mut self) {
        self.chat.base_url_draft = self.chat.settings.base_url.clone();
        self.chat.model_draft = self.chat.settings.model.clone();
        self.chat.key_draft.clear();
        self.chat.keyring_available = self.chat.store.available();
        // The stored key's presence — never its value: the fact drives
        // the status line and the Forget button, the key stays put.
        self.chat.key_stored = matches!(self.chat.store.get(), Ok(Some(_)));
        self.chat.open = true;
    }

    /// Close the chat settings dialog (task 158), clearing the drafts:
    /// the next open pre-fills from the saved settings.
    pub fn close_chat_settings(&mut self) {
        self.chat.open = false;
        self.chat.base_url_draft.clear();
        self.chat.model_draft.clear();
        self.chat.key_draft.clear();
    }

    /// The base URL field's draft (task 158): the app keeps it, the
    /// field renders it.
    pub fn chat_base_url_changed(&mut self, text: String) {
        self.chat.base_url_draft = text;
    }

    /// The model field's draft (task 158).
    pub fn chat_model_changed(&mut self, text: String) {
        self.chat.model_draft = text;
    }

    /// The key field's draft (task 158): blank keeps the stored key.
    pub fn chat_key_changed(&mut self, text: String) {
        self.chat.key_draft = text;
    }

    /// Save the chat settings (task 158): commit the drafts (trimmed)
    /// as the settings and persist them to `file` — the yaml never
    /// carries the key. A typed key goes to the key store, replacing
    /// the stored one; a blank key keeps it. The dialog closes either
    /// way: a key-store failure is logged (the settings themselves
    /// are saved), and the chat re-resolves the key at send time
    /// (task 159), so a failed store surfaces as the chat's own error
    /// state, not a stuck dialog.
    pub fn save_chat_settings(&mut self, file: &Path) {
        let settings = crate::core::chat::Settings {
            base_url: self.chat.base_url_draft.trim().to_owned(),
            model: self.chat.model_draft.trim().to_owned(),
        };
        crate::core::chat::save(file, &settings);
        let key = self.chat.key_draft.trim();
        if !key.is_empty() {
            if self.chat.store.available() {
                if let Err(e) = self.chat.store.set(key) {
                    tracing::warn!(%e, "failed to store the chat API key");
                }
            } else {
                tracing::warn!("the key store is unavailable; the typed key was not stored");
            }
        }
        self.chat.settings = settings;
        self.refresh_chat_backend();
        self.close_chat_settings();
    }

    /// Forget the stored API key (task 158): remove it from the key
    /// store and refresh the dialog's fact; the dialog stays open —
    /// the user may still save the URL and the model. A store failure
    /// is logged and leaves the fact as it was.
    pub fn forget_chat_key(&mut self) {
        if !self.chat.keyring_available {
            return;
        }
        match self.chat.store.delete() {
            Ok(()) => {
                self.chat.key_stored = false;
                self.chat.key_draft.clear();
            }
            Err(e) => tracing::warn!(%e, "failed to forget the chat API key"),
        }
    }

    /// The chat panel's session state (task 159).
    pub fn chat_panel(&self) -> &ChatPanelState {
        &self.chat_panel
    }

    /// Show or hide the chat panel (task 159): the header menu's row.
    /// Closing keeps the history — the session's, not the panel's.
    pub fn chat_panel_toggled(&mut self) {
        self.chat_panel.open = !self.chat_panel.open;
    }

    /// Hide the chat panel (task 159): the panel's × button.
    pub fn chat_panel_closed(&mut self) {
        self.chat_panel.open = false;
    }

    /// The chat editor's edits (task 175): the field reports every
    /// edit as an action, and the app applies it to the content it
    /// owns — the single source of truth the field renders.
    pub fn chat_edit(&mut self, action: text_editor::Action) {
        self.chat_panel.content.perform(action);
    }

    /// Installs the whole draft (task 175): the quote action stages
    /// text wholesale — the editor's own edits arrive as actions
    /// through [`App::chat_edit`], a wholesale install replaces the
    /// content the field renders.
    pub fn chat_install_draft(&mut self, text: &str) {
        self.chat_panel.content = Content::with_text(text);
    }

    /// Flip the "include current page" toggle (task 159).
    pub fn chat_include_page_toggled(&mut self) {
        self.chat_panel.include_page = !self.chat_panel.include_page;
    }

    /// The request for the user's typed turn (task 159): the history
    /// plus the turn, and — with the toggle on and a file open — the
    /// context text (task 204: the page's for a document, the chapter
    /// under the scroll's for a book), snapshotted now so the model
    /// comments on what the user is looking at. A blank turn sends
    /// nothing: the return is `None` and no message enters the history.
    pub fn chat_send_request(&mut self) -> Option<crate::core::llm::Request> {
        // A send in flight owns the turn: a second send while the
        // seam's future is unresolved would queue behind it and the
        // first reply would clear `pending` early — the input stays
        // usable, the send waits (the Send button disables to match).
        if self.chat_panel.pending {
            return None;
        }
        let text = self.chat_panel.content.text().trim().to_owned();
        if text.is_empty() {
            return None;
        }
        let page_text = if self.chat_panel.include_page {
            self.chat_context_text()
        } else {
            None
        };
        self.chat_panel.history.push(Turn {
            role: crate::core::llm::Role::User,
            text,
            markdown: None,
        });
        self.chat_panel.content = Content::new();
        self.chat_panel.error = None;
        self.chat_panel.pending = true;
        Some(crate::core::llm::Request {
            // The wire carries the raw text, markdown and all (task
            // 166): the model sees what the reader and it typed, not
            // the parsed rendering.
            history: self
                .chat_panel
                .history
                .iter()
                .map(|turn| crate::core::llm::Message {
                    role: turn.role,
                    text: turn.text.clone(),
                })
                .collect(),
            page_text,
        })
    }

    /// The context the include-page toggle attaches (task 159; task
    /// 204 extends it to books): the current page's extracted text for
    /// a document — through the same path the search uses — and for a
    /// book, the chapter under the scroll's prose: the run slot at the
    /// current page names it, falling back to the selected chapter
    /// while the run holds no slot (unprepared). `None` when neither
    /// file is open, or a page's text will not extract.
    fn chat_context_text(&self) -> Option<String> {
        if let Some(book) = self.book.as_ref() {
            let unit = self
                .book_run
                .get(self.current_page)
                .map(|&(unit, _)| unit)
                .unwrap_or(self.book_chapter);
            return book
                .chapters()
                .get(unit)
                .map(|chapter| chapter.text().to_owned());
        }
        let document = self.document()?;
        match crate::core::search::page_text(&document, self.current_page) {
            Ok(text) => Some(text),
            Err(e) => {
                tracing::warn!(%e, "page text extraction failed; asking without context");
                None
            }
        }
    }

    /// The current send generation (task 165): the value the next
    /// send's reply must carry to land — `chat_send` captures it
    /// alongside the request.
    pub fn chat_send_generation(&self) -> u64 {
        self.chat_panel.send_generation()
    }

    /// The seam's reply (tasks 159, 165): the assistant's turn joins
    /// the history, or the error row shows the failure — the input
    /// stays usable either way. A reply whose generation no longer
    /// matches belongs to a send from a swapped-out document: dropped
    /// whole, history, error, and pending untouched.
    pub fn chat_reply_arrived(&mut self, generation: u64, result: Result<String, String>) {
        if generation != self.chat_panel.generation {
            tracing::debug!("a chat reply from a swapped-out document arrived; dropped");
            return;
        }
        self.chat_panel.pending = false;
        match result {
            // The reply joins the history parsed (task 166): once,
            // here, not per frame.
            Ok(reply) => self.chat_panel.history.push(Turn {
                role: crate::core::llm::Role::Assistant,
                markdown: Some(cosmic::iced::widget::markdown::Content::parse(&reply)),
                text: reply,
            }),
            Err(error) => self.chat_panel.error = Some(error),
        }
    }

    /// The app's send seam (task 159): the one `Arc<dyn Backend>` the
    /// send runs on.
    pub fn chat_backend(&self) -> Arc<dyn crate::core::llm::Backend> {
        Arc::clone(&self.chat_backend)
    }

    /// Swap the send seam (task 159): the tests inject a canned double
    /// so no headless test touches the network. Call it after
    /// `load_chat_settings` — the load refreshes the backend from the
    /// loaded settings and would otherwise overwrite the injection.
    #[cfg(test)]
    pub fn set_chat_backend(&mut self, backend: Arc<dyn crate::core::llm::Backend>) {
        self.chat_backend = backend;
    }

    /// Point the send backend at the current settings (task 159): the
    /// production backend resolves the key per send, so this is pure
    /// bookkeeping — no I/O, safe at boot and in tests.
    fn refresh_chat_backend(&mut self) {
        self.chat_backend = Arc::new(ResolvingBackend::new(
            Arc::clone(&self.chat.store),
            self.chat.settings.clone(),
        ));
    }

    /// Open or close the search field.
    pub fn toggle_search(&mut self) {
        self.search.toggle();
    }

    /// The text the user typed into the search field: stored and
    /// marked pending — the search runs on the settle tick (task 168),
    /// not per keystroke.
    pub fn on_query(&mut self, query: &str) {
        self.search.set_query(query);
    }

    /// The settling tick (tasks 168, 206): run the search if the field
    /// went quiet since the previous tick. A document's search runs
    /// inline; a book's is dispatched by the app — the return value
    /// says when, the book's query marked dispatched here. The
    /// subscription drives it while the field is open; tests drive it
    /// by hand.
    pub fn settle_search(&mut self) -> bool {
        if self.has_book() {
            self.search.settle_book()
        } else {
            // Task 212: the run's results land on the reader's
            // position — the current match rebases onto the first they
            // see. The tick is a periodic timer, so only the run's yes
            // rebases.
            let ran = self.search.settle_search(self.document.as_deref());
            if ran {
                self.search.rebase_current_to_page(self.current_page);
            }
            false
        }
    }

    /// The user toggled the search's "Aa" match-case flag (tasks 071,
    /// 206); re-runs the current query with the new case sensitivity.
    /// The return value says when the app must dispatch: a book's
    /// search runs off the UI thread, a document's ran inline.
    pub fn set_search_case_sensitivity(&mut self, case_sensitive: bool) -> bool {
        if self.has_book() {
            self.search.set_case_sensitive_book(case_sensitive)
        } else {
            // Task 212: the re-run's results land like the settle's —
            // the counter rebases onto the reader's position.
            let ran = self
                .search
                .set_case_sensitive(case_sensitive, self.document.as_deref());
            if ran {
                self.search.rebase_current_to_page(self.current_page);
            }
            false
        }
    }

    /// The user stepped through the search results.
    ///
    /// Moves the current result with wrap-around and returns the offsets
    /// that put the containing page's top in view in the main pane and,
    /// while the left pane shows previews, in the left pane, so both panes
    /// land on that page. The left offset is `None` while the left pane
    /// shows bookmarks or the outline — a page names no offset in that
    /// content's space (task 069), and commanding those scrollables would
    /// clobber the mode's remembered position. The page is remembered, so
    /// 008's scroll-sync dedupe continues from it. `None` while the search
    /// is closed or holds no matches, and while the result's page has no
    /// prepared top in the main pane (no `page_tops` entry for it).
    pub fn on_search_step(&mut self, next: bool) -> Option<(f32, Option<f32>)> {
        if !self.search.is_open() {
            return None;
        }
        if self.has_book() {
            return self.on_book_search_step(next);
        }
        self.search.step(next);
        let match_ = self.search.current_match()?;
        let page = match_.page;
        let main_tops = self.page_tops(Pane::Main);
        let main_top = main_tops.get(page)?;
        let left_top = self.left_top_for_page(page);
        self.current_page = page;
        if let Some(left_top) = left_top {
            // The step commands the left pane too: it supersedes any
            // in-flight recenter (see `mark_left_command`).
            self.mark_left_command(left_top);
        }
        Some((*main_top, left_top))
    }

    /// The book's step (task 206): moves the current match with
    /// wrap-around and lands the pane on its page slice — within the
    /// run when the run holds the chapter (the landing is the match's
    /// own slot), re-origining around it with the buffer chapter when
    /// it does not ([`select_chapter`]'s machinery, landing on the
    /// match's own page instead of the chapter's first). Returns the
    /// offsets that put the landing's top in view, like
    /// [`on_search_step`]'s document path.
    fn on_book_search_step(&mut self, next: bool) -> Option<(f32, Option<f32>)> {
        self.search.step(next);
        let match_ = self.search.current_book_match()?;
        let (slot, top) = self.land_on_book_page(match_.unit, match_.page)?;
        self.current_page = slot;
        let left_top = self.left_top_for_page(slot);
        if let Some(left_top) = left_top {
            // The step commands the left pane too: it supersedes any
            // in-flight recenter (see `mark_left_command`).
            self.mark_left_command(left_top);
        }
        Some((top, left_top))
    }

    /// Lands the pane on `(unit, page)`'s slot (task 206): the pair's
    /// slot when the run holds it; beyond the run's span, a re-origin
    /// with the buffer chapter and the target's slots force-joined —
    /// [`select_chapter`]'s machinery, landing on the match's own page
    /// instead of the chapter's first, so the landing sits above the
    /// run's floor and there is always something to scroll back to.
    /// The landing becomes the current page and the recorded offset,
    /// and the chapter the run's origin. Returns the slot and its top
    /// offset; `None` while the chapter would not paginate.
    fn land_on_book_page(&mut self, unit: usize, page: usize) -> Option<(usize, f32)> {
        // Inside the run: the pair's own slot, the run keeps its shape
        // (task 197).
        if let Some(slot) = self
            .book_run
            .iter()
            .position(|&(u, p)| u == unit && p == page)
        {
            let top = *self.page_tops(Pane::Main).get(slot)?;
            self.book_chapter = unit;
            self.last_main_offset = top;
            return Some((slot, top));
        }
        // Beyond either end: re-origin with the buffer chapter — the
        // target's predecessor when there is one, the target itself at
        // the book's start — and the target's slots join after the
        // buffer's, forced, the span outside the new run dropping.
        let buffer = unit.saturating_sub(1);
        self.book_chapter = buffer;
        self.prepare_book_pages();
        if buffer != unit {
            // Borrowed, not cloned: the count is the only thing the
            // seam gives, and the borrow ends with the ask — the append
            // below takes `&mut self` (task 200).
            let source = self.book_source.as_ref()?;
            let count = match source.unit_pages(unit) {
                Ok(count) => count,
                Err(e) => {
                    tracing::error!(unit, %e, "failed to paginate the chapter");
                    return None;
                }
            };
            self.append_chapter_slots(unit, count);
        }
        let slot = self
            .book_run
            .iter()
            .position(|&(u, p)| u == unit && p == page)?;
        let top = *self.page_tops(Pane::Main).get(slot)?;
        self.book_chapter = unit;
        self.last_main_offset = top;
        Some((slot, top))
    }

    /// The offset that puts the top of `page` in view in the left pane —
    /// while it shows previews (task 069). `None` while the left pane
    /// shows another mode, or while the page has no prepared top in the
    /// previews.
    fn left_top_for_page(&self, page: usize) -> Option<f32> {
        (self.left_mode == LeftMode::Pages)
            .then(|| self.page_tops(Pane::Left).get(page).copied())
            .flatten()
    }

    /// The user submitted a page number to jump to (task 060).
    ///
    /// Clamps the 1-based `page` to `1..=total` (0 lands on the first
    /// page, above-total on the last) and returns the offsets that put
    /// that page's top in view in the main pane and, while the left pane
    /// shows previews, in the left pane, so both panes land on it — the
    /// same top-aligned, deduped scroll-command pattern as
    /// `on_search_step`. Remembers the page, so 008's scroll-sync dedupe
    /// continues from it. `None` while no pages are prepared (no
    /// document): there is nothing to land on — and for a book (task
    /// 203): its page field is gone, chapters navigate from the left
    /// pane, and the old chapter-local landing disagreed with the
    /// field's own numbering.
    pub fn jump_to_page(&mut self, page: usize) -> Option<(f32, Option<f32>)> {
        if self.has_book() {
            return None;
        }
        let total = self.pages.len();
        if total == 0 {
            return None;
        }
        let index = page.clamp(1, total) - 1;
        let main_top = self.page_tops(Pane::Main)[index];
        let left_top = self.left_top_for_page(index);
        self.current_page = index;
        if let Some(left_top) = left_top {
            // The jump commands the left pane too: it supersedes any
            // in-flight recenter (see `mark_left_command`).
            self.mark_left_command(left_top);
        }
        Some((main_top, left_top))
    }

    /// The 1-based page a navigation hotkey lands on (task 131), or
    /// `None` when the press would not move the panes: no document is
    /// loaded, a book is open (task 203 — no page total to step
    /// through; chapters navigate from the left pane), or the step is
    /// a no-op — the first page already current (Page Up), the last
    /// (Page Down), the page the jump names (Ctrl+Home / Ctrl+End).
    /// The callers treat `None` as "do nothing": no scroll command,
    /// and the jump field keeps whatever it shows.
    pub fn navigation_target(&self, step: PageStep) -> Option<usize> {
        let total = self.page_total()?;
        let current = self.current_page() + 1;
        let target = match step {
            PageStep::First => 1,
            PageStep::Last => total,
            PageStep::Previous => current.saturating_sub(1),
            PageStep::Next => current + 1,
        };
        // Clamp the step to the document (Page Down past the last lands
        // on the last, Page Up before the first on the first), then
        // report `None` when the target is the current page: no wrap,
        // no re-scroll.
        let target = target.clamp(1, total);
        (target != current).then_some(target)
    }

    /// The search state, for the header's view and tests (task 102).
    pub fn search(&self) -> &SearchState {
        &self.search
    }

    /// The document's bookmarks, sorted by page.
    pub fn bookmarks(&self) -> &[crate::core::bookmarks::Bookmark] {
        &self.bookmarks
    }

    /// The open document's user bookmarks (task 070), in the storage
    /// file's order; the left pane's Bookmarks mode lists them sorted by
    /// page. Empty while no document is loaded or it has none.
    pub fn user_bookmarks(&self) -> &[crate::core::user_bookmarks::UserBookmark] {
        &self.user_bookmarks
    }

    /// The open document's path (task 063), for the app's persistence of
    /// the user bookmarks (task 070). `None` while no document is
    /// loaded.
    pub fn document_path(&self) -> Option<&Path> {
        self.document_path.as_deref()
    }

    /// The window's title (task 084): `Provoli` while no document is
    /// loaded, else `<file name> — Provoli` — the name only, never the
    /// full path (the file-menu and the title share
    /// `menu_bar::file_name`).
    pub fn window_title(&self) -> String {
        match self.document_path() {
            Some(path) => format!("{} — Provoli", menu_bar::file_name(path)),
            None => "Provoli".to_string(),
        }
    }

    /// Record the current page as the document's new user bookmark
    /// (task 070): the 0-based current page. A document's bookmark
    /// takes the default title "Page {n}" (1-based); a book's takes
    /// its chapter's display name (task 196). Appends, mirroring
    /// `core::user_bookmarks::add`, so state and file keep the same
    /// order. `None` while no document is loaded — there is no page to
    /// bookmark.
    ///
    /// A book's run records the chapter too (task 194): the stored page
    /// is the chapter's local page — the numbering the row displays —
    /// and `chapter` names the chapter it belongs to, so the bookmark
    /// survives the run's origin moving. The chapter is the stable
    /// anchor — the page number is a rendering product that can drift
    /// across builds (task 196) — so the chapter's name leads.
    pub fn add_bookmark(&mut self) -> Option<crate::core::user_bookmarks::UserBookmark> {
        if self.pages.is_empty() {
            return None;
        }
        let bookmark = match self.book_run.get(self.current_page).copied() {
            // A book's page (task 194): the chapter's local page, with
            // the chapter recorded beside it.
            Some((unit, page)) => {
                // The default title is the chapter's display name
                // (task 196): the TOC's label, else the chapter's
                // `<title>`, else its spine number.
                let title = self.book.as_ref().map_or_else(
                    || format!("Page {}", page + 1),
                    |book| book.chapter_name(unit),
                );
                crate::core::user_bookmarks::UserBookmark {
                    title,
                    page,
                    chapter: Some(unit),
                }
            }
            // A document's page: the bare 0-based slot index.
            None => {
                let page = self.current_page;
                crate::core::user_bookmarks::UserBookmark {
                    title: format!("Page {}", page + 1),
                    page,
                    chapter: None,
                }
            }
        };
        // Cloned to store the entry and return it.
        self.user_bookmarks.push(bookmark.clone());
        Some(bookmark)
    }

    /// The user clicked a bookmark of the book (tasks 194, 197): the
    /// bookmark names a chapter and the chapter-local page, and the
    /// main pane lands on that page's top, remembering it like any slot
    /// click. The run keeps its shape when it still holds the
    /// bookmarked slot — the reader may not have left it — and
    /// re-origins with the buffer chapter (as `select_chapter` does)
    /// when the bookmark names a chapter beyond the run's span. The
    /// caller commands the pane and renders from there, as
    /// `chapter_clicked` does. `None` while no book is open, the
    /// chapter is out of range, or the landing would prepare no pages.
    ///
    /// A page past the chapter's count lands on the chapter's top
    /// (task 196): the page number is a rendering product — a blitz
    /// build or a font change can shift a chapter's count — so the
    /// drifted page falls back to the chapter's first slot instead of
    /// doing nothing.
    pub fn on_book_bookmark_click(&mut self, chapter: usize, page: usize) -> Option<(Pane, f32)> {
        let chapter_count = self.book.as_ref()?.chapters().len();
        if chapter >= chapter_count {
            return None;
        }
        // The bookmarked slot, if the run still holds it: the reader
        // may not have left it, and the click lands within the run
        // (task 197 — no rebuild).
        let held = self
            .book_run
            .iter()
            .any(|&(unit, local)| unit == chapter && local == page);
        if held {
            self.book_chapter = chapter;
        } else {
            // The bookmark names a page the run does not hold — a
            // chapter beyond its span, or a drifted page: re-origin
            // with the buffer chapter, and the scan below lands on the
            // page within the new run (or falls back to the chapter's
            // top).
            self.select_chapter(chapter)?;
        }
        let slot = self
            .book_run
            .iter()
            .position(|&(unit, local)| unit == chapter && local == page)
            // The drift (task 196): past the chapter's (possibly
            // shifted) count, the click lands on the chapter's first
            // slot.
            .or_else(|| self.book_run.iter().position(|&(unit, _)| unit == chapter))?;
        let top = *self.page_tops(Pane::Main).get(slot)?;
        self.current_page = slot;
        // The landing anchors the eviction keep-window, like every
        // slot click (task 197).
        self.last_main_offset = top;
        Some((Pane::Main, top))
    }

    /// Drop the user bookmark at `index` from the open document's list
    /// (task 070), returning it. The index is the storage file's, which
    /// the state mirrors, so the caller can pass it straight to
    /// `core::user_bookmarks::remove`. `None` while the index is out of
    /// range.
    ///
    /// A removal shifts the rows after it, so the row being renamed
    /// (task 094) keeps its index pointing at the same entry: the same
    /// index, one lower when an earlier row is removed, gone when the
    /// editing row itself is removed (its draft goes with it).
    pub fn remove_bookmark(
        &mut self,
        index: usize,
    ) -> Option<crate::core::user_bookmarks::UserBookmark> {
        let bookmark = self.user_bookmarks.get(index).cloned()?;
        self.editing_bookmark = match self.editing_bookmark {
            None => None,
            Some(i) if i == index => {
                self.bookmark_draft = String::new();
                None
            }
            Some(i) if i > index => Some(i - 1),
            Some(i) => Some(i),
        };
        self.user_bookmarks.remove(index);
        Some(bookmark)
    }

    /// Start renaming the user bookmark at `index` (task 094): record
    /// the row as the editing one and pre-fill its field with the
    /// current title. The index is the storage file's, which the state
    /// mirrors. `None` while the index is out of range.
    pub fn start_bookmark_edit(
        &mut self,
        index: usize,
    ) -> Option<crate::core::user_bookmarks::UserBookmark> {
        let bookmark = self.user_bookmarks.get(index)?.clone();
        self.editing_bookmark = Some(index);
        self.bookmark_draft = bookmark.title.clone();
        Some(bookmark)
    }

    /// Update the editing row's draft title as the user types (task
    /// 094). A no-op while no row is being edited (a stale keystroke).
    pub fn set_bookmark_draft(&mut self, title: String) {
        if self.editing_bookmark.is_some() {
            self.bookmark_draft = title;
        }
    }

    /// Save the editing row's new title (task 094): set `title` on the
    /// entry, end the edit, and return the entry's index (the storage
    /// file's, which the caller persists with). `None` while no row is
    /// being edited or its index is out of range.
    pub fn rename_bookmark(&mut self, title: String) -> Option<usize> {
        let index = self.editing_bookmark?;
        let entry = self.user_bookmarks.get_mut(index)?;
        entry.title = title;
        self.editing_bookmark = None;
        self.bookmark_draft = String::new();
        Some(index)
    }

    /// Cancel the editing row (task 094): end the edit, leaving the
    /// entry — and the store — untouched.
    pub fn cancel_bookmark_edit(&mut self) {
        self.editing_bookmark = None;
        self.bookmark_draft = String::new();
    }

    /// The user bookmark being renamed (task 094): its row's index in
    /// the storage file's order, while `None` no row is in edit mode.
    pub fn editing_bookmark(&self) -> Option<usize> {
        self.editing_bookmark
    }

    /// The title the user is typing into the editing row's field (task
    /// 094); empty while no row is being edited.
    pub fn bookmark_draft(&self) -> &str {
        &self.bookmark_draft
    }

    /// The recent files, newest first; the header's File menu lists them
    /// (task 102).
    pub fn recents(&self) -> &[PathBuf] {
        &self.recents
    }

    /// Load the recent files from `file` into the File menu's list
    /// (task 102). A missing or corrupt file loads an empty list (the
    /// core logs it). Called once at startup.
    pub fn load_recents(&mut self, file: &Path) {
        self.recents = crate::core::recents::load(file);
    }

    /// Record `path` as the most recent file in `file` and refresh the
    /// File menu's list from it (task 102): the core moves it to the
    /// front, drops duplicates, and keeps only the maximum (5).
    /// `fingerprint` is the document's content identity (task 156): a
    /// path miss falls back to a fingerprint scan, so a relocated
    /// document keeps its recents slot. Called on every open.
    pub fn record_recent(&mut self, file: &Path, path: &Path, fingerprint: Option<&str>) {
        crate::core::recents::add(file, path, fingerprint);
        self.recents = crate::core::recents::load(file);
    }

    /// Load the user bookmarks of the document at `path` from `file`
    /// (task 070): the core's map is keyed by the document's path, so the
    /// other documents' bookmarks stay out. `fingerprint` is the
    /// document's content identity (task 155): kept in state for the
    /// store's writes, and used once here to move a relocated
    /// document's entry to its current key. A missing or corrupt file
    /// loads an empty list (the core logs the corrupt one; a missing
    /// file is silent). A non-UTF-8 path cannot be the map's key, so
    /// this function returns before reading the file — the list stays
    /// as the open's reset left it (empty), nothing logged. Called on
    /// every open, after the load's reset.
    pub fn load_user_bookmarks(&mut self, file: &Path, path: &Path, fingerprint: Option<&str>) {
        let Some(key) = path.to_str() else {
            return;
        };
        self.document_fingerprint = fingerprint.map(str::to_owned);
        crate::core::user_bookmarks::relocate(file, path, fingerprint);
        self.user_bookmarks = crate::core::user_bookmarks::load(file)
            .remove(key)
            .unwrap_or_default();
    }

    /// The open document's content fingerprint (task 155), for the
    /// bookmark store's writes; `None` while none is known.
    pub fn document_fingerprint(&self) -> Option<&str> {
        self.document_fingerprint.as_deref()
    }

    /// The open-failure banner's message (task 188): the last open
    /// that failed and why, naming the path, or `None` while no open
    /// has failed.
    pub fn open_failure(&self) -> Option<&str> {
        self.open_failure.as_deref()
    }

    /// Raises the open-failure banner with `message` (task 188): a
    /// failed open's report — the path and the error. A successful
    /// open's wipe retires it.
    pub fn report_open_failure(&mut self, message: String) {
        self.open_failure = Some(message);
    }

    /// Dismisses the open-failure banner (task 188): the × beside the
    /// message. The app stays as it is — the notice was the feedback,
    /// not a state to repair.
    pub fn dismiss_open_failure(&mut self) {
        self.open_failure = None;
    }

    /// Load the persisted layout state from `file` (task 063): the window
    /// layout and the per-document layouts. A missing or corrupt file loads
    /// the defaults (the core logs it). Called once at startup.
    pub fn load_state(&mut self, file: &Path) {
        let state = crate::core::state::load(file);
        self.window_layout = state.window;
        self.documents = state.documents;
    }

    /// Write the persisted layout state to `file` (task 063): the window
    /// layout and the per-document layouts. The parent directory is created
    /// if needed, and errors are logged (the core). Called by the debounced
    /// save.
    pub fn save_state(&self, file: &Path) {
        // `window_layout` is `Copy`; `documents` is cloned to build the owned
        // `WindowState` the core's `save` takes by reference.
        let state = crate::core::state::WindowState {
            window: self.window_layout,
            documents: self.documents.clone(),
        };
        crate::core::state::save(file, &state);
    }

    /// The persisted window layout (task 063): read to open the window at the
    /// stored size and position, and updated by the window's resize and move
    /// events.
    pub fn window_layout(&self) -> crate::core::state::WindowLayout {
        self.window_layout
    }

    /// Note the window was resized to `size` (task 063): update the stored
    /// size, marking the state dirty only when it actually changed (a drag
    /// fires many resize events, which the debounced save batches).
    pub fn note_window_resized(&mut self, size: (u32, u32)) {
        if self.window_layout.size != size {
            self.window_layout.size = size;
            self.dirty = true;
        }
    }

    /// Note the window moved to `position` (task 063): update the stored
    /// position, marking the state dirty only when it changed.
    pub fn note_window_moved(&mut self, position: (i32, i32)) {
        if self.window_layout.position != position {
            self.window_layout.position = position;
            self.dirty = true;
        }
    }

    /// The debounced save (task 063): write the persisted state to `file` if
    /// it changed since the last save, then clear the dirty flag. A no-op
    /// while nothing changed.
    pub fn flush_state(&mut self, file: &Path) {
        if self.dirty {
            self.save_state(file);
            self.dirty = false;
        }
    }

    /// Mark the persisted layout changed (task 063): refresh the current
    /// document's live layout in the map so the debounced save persists it.
    /// A no-op on the map while no document is loaded, but the flag is set
    /// either way — called only after a change that must be saved.
    pub fn mark_layout_dirty(&mut self) {
        self.store_current_layout();
        self.dirty = true;
    }

    /// The left pane's width in pixels (task 063/064): read to build the pane
    /// split and persisted with each document's layout.
    pub fn left_width(&self) -> f32 {
        self.left_width
    }

    /// The left pane's rendered width in pixels (task 192): the split's
    /// live ratio — the one a divider drag moved — against the stored
    /// window width, or `left_width`'s ratio while the pane is hidden and
    /// the split holds the main pane alone. The view scales the chapter
    /// rows' tooltip threshold by it, so the threshold tracks the split
    /// instead of guessing one window width.
    pub(in crate::ui) fn left_pane_width(&self) -> f32 {
        let ratio = match self.pane_state.layout() {
            pane_grid::Node::Split { ratio, .. } => *ratio,
            _ => left_width_ratio(self.left_width),
        };
        ratio * self.window_layout.size.0 as f32
    }

    /// Set the left pane's width in pixels (task 064): clamped to
    /// `[MIN_LEFT_PANE_WIDTH, LEFT_WIDTH_REFERENCE - MIN_LEFT_PANE_WIDTH]`
    /// (so a hand-edited stored width can never collapse the pane or consume
    /// the window) and marked dirty so the debounced save persists it. A
    /// repeat of the current width changes nothing (a divider drag fires many
    /// events). The pane split itself is moved by `note_pane_resize`.
    pub fn set_left_width(&mut self, width: f32) {
        let width = width.clamp(
            MIN_LEFT_PANE_WIDTH,
            LEFT_WIDTH_REFERENCE - MIN_LEFT_PANE_WIDTH,
        );
        if (width - self.left_width).abs() < f32::EPSILON {
            return;
        }
        self.left_width = width;
        self.mark_layout_dirty();
    }

    /// The user dragged the pane divider (task 064): the grid's `on_resize`
    /// reports the split's new `ratio`. The grid only reports it — it does
    /// not move the split itself, the app does — so the split is moved to the
    /// ratio (clamped to the pane's range), and the resulting left-pane width
    /// is persisted (task 063's machinery). There is a single split, so the
    /// event's `split` is the one the app set.
    pub fn note_pane_resize(&mut self, event: pane_grid::ResizeEvent) {
        let width = event.ratio * LEFT_WIDTH_REFERENCE;
        self.pane_state.resize(event.split, left_width_ratio(width));
        self.set_left_width(width);
    }

    /// Whether the left pane is visible (task 128): the header's toggle
    /// shows the pane's icon by it, and while `false` the pane split
    /// holds the main pane alone.
    pub fn left_visible(&self) -> bool {
        self.left_visible
    }

    /// The user pressed the header's left-pane toggle (task 128): hide
    /// the pane, or show it again.
    ///
    /// Hiding collapses the pane split to the main pane alone, which
    /// fills the row; the divider is gone with the split, so no resize
    /// can reach `left_width`, and the active mode and the per-mode
    /// offsets are untouched — the pane comes back unchanged. An
    /// in-flight left scroll command is dropped with its mark: its
    /// scrollable is gone, so its confirmation can never arrive, and a
    /// mark left behind would swallow the user's next scroll. Nothing is
    /// commanded: the main pane's own state survives the collapse (the
    /// grid's diff keeps its subtree), so it keeps its offset.
    ///
    /// Showing rebuilds the split at the stored `left_width`, and
    /// commands what the rebuild loses: the grid's diff drops the main
    /// pane's subtree when the second pane re-enters, so the main
    /// scrollable is commanded back to the offset it last reported
    /// (settled with iced's own formula, so the command lands where the
    /// pane settles); and the left pane returns the way a switch to its
    /// active mode does (task 069) — the previews recenter on the
    /// current page (task 019), the other modes restore their
    /// remembered offset. Returns the commands the toggle implies —
    /// `None` on a hide, and on a show that commands nothing (no
    /// document loaded, and no main report to restore).
    pub fn toggle_left_pane(&mut self) -> Option<Vec<(cosmic::iced::widget::Id, f32)>> {
        if self.left_visible {
            self.left_visible = false;
            self.pane_state = pane_state_for(self.left_visible, self.left_width);
            self.pending_left_scroll = None;
            self.mark_layout_dirty();
            return None;
        }
        self.left_visible = true;
        self.pane_state = pane_state_for(self.left_visible, self.left_width);
        self.mark_layout_dirty();
        let mut commands = Vec::new();
        match self.left_mode {
            // The previews recenter on the current page (task 019), as
            // a switch to them does — with its mark, so the
            // confirmation is not mistaken for a user scroll.
            LeftMode::Pages => {
                if let Some(offset) = self.center_on(Pane::Left, self.current_page) {
                    self.mark_left_command(offset);
                    commands.push((LeftMode::Pages.id(), offset));
                }
            }
            // The other modes restore their remembered offset (task
            // 069), as a switch to them does — no mark: a report while
            // the pane shows another mode is ignored by the sync logic.
            mode => commands.push((mode.id(), self.left_offset(mode))),
        }
        // The main pane's subtree was rebuilt at offset 0: command it
        // back to where the user left it, settled to the range iced
        // clamps the command to. No report yet means the pane never
        // moved from the top: nothing to restore.
        if let Some(viewport) = self.viewport(Pane::Main) {
            let offset = self.settled_offset(Pane::Main, self.last_main_offset, viewport);
            commands.push((Pane::Main.id(), offset));
        }
        if commands.is_empty() {
            None
        } else {
            Some(commands)
        }
    }

    /// What the left pane shows.
    pub fn left_mode(&self) -> LeftMode {
        self.left_mode
    }

    /// Set what the left pane shows (task 069), from the pane's mode
    /// tabs.
    ///
    /// Switching to previews returns the left pane with the offset that
    /// centers the current page in it (task 019), so the previews land
    /// on the page the main view is on. Switching to bookmarks or
    /// outline restores that mode's own remembered position: the mode's
    /// scrollable re-enters the tree at the offset the previous mode
    /// left it at, and the command moves it to where the user left it.
    /// A switch to the mode already shown is a no-op. Returns the
    /// scroll command the switch implies — `None` while nothing loaded,
    /// or while the switch is a no-op.
    pub fn set_left_mode(&mut self, mode: LeftMode) -> Option<(cosmic::iced::widget::Id, f32)> {
        if mode == self.left_mode {
            return None;
        }
        self.left_mode = mode;
        match mode {
            LeftMode::Pages => {
                let offset = self.center_on(Pane::Left, self.current_page)?;
                // Remember the command so its confirmation report — the
                // `on_scroll` iced fires on the next redraw — is not
                // mistaken for a user scroll.
                self.mark_left_command(offset);
                Some((LeftMode::Pages.id(), offset))
            }
            // No mark: a left report while the pane shows another mode
            // is ignored by the sync logic, so its confirmation cannot
            // desync the panes.
            _ => Some((mode.id(), self.left_offset(mode))),
        }
    }

    /// The last reported offset of `mode`'s scrollable, or 0 while it
    /// has not reported (task 069).
    pub fn left_offset(&self, mode: LeftMode) -> f32 {
        self.left_offsets.get(&mode).copied().unwrap_or(0.0)
    }

    /// Record the offset `mode`'s scrollable last reported (task 069).
    fn note_left_offset(&mut self, mode: LeftMode, offset: f32) {
        self.left_offsets.insert(mode, offset);
    }

    /// The viewport height `pane` last reported, or `None` until it
    /// reported (task 069).
    fn viewport(&self, pane: Pane) -> Option<f32> {
        match pane {
            Pane::Main => self.main_viewport,
            Pane::Left => self.left_viewport,
        }
    }

    /// The offset from the top of the content that centers `page` in
    /// `pane`'s viewport, using the viewport height `pane` last reported.
    /// Falls back to the page's top while the height is unknown (nothing
    /// scrolled yet), and returns `None` while the pane has no page at
    /// `page`.
    ///
    /// While the height is known, the offset is clamped to the
    /// scrollable's range with iced's own formula
    /// (`offset.clamp(0, (content - viewport).max(0))`), so a recenter of
    /// the first or last page commands the very offset the pane will
    /// settle on: its confirmation report then matches the mark in
    /// `pending_left_scroll` exactly.
    pub(crate) fn center_on(&self, pane: Pane, page: usize) -> Option<f32> {
        let tops = self.page_tops(pane);
        let top = tops.get(page)?;
        let height = match pane {
            Pane::Main => self.pages.get(page).map(|page| page.height as f32),
            Pane::Left => self
                .thumbnails
                .get(page)
                .map(|thumbnail| thumbnail.height as f32),
        }?;
        let offset = match self.viewport(pane) {
            Some(viewport) => {
                let centered = top - (viewport - height) / 2.0;
                self.settled_offset(pane, centered, viewport)
            }
            None => *top,
        };
        Some(offset)
    }

    /// The offset iced will actually settle a command to `offset` on:
    /// clamped to the scrollable's range with iced's own formula (its
    /// `Offset::absolute`: `absolute.min((content - viewport).max(0.0))`,
    /// applied to `absolute.max(0.0)`) — the value its confirmation
    /// report carries.
    pub fn settled_offset(&self, pane: Pane, offset: f32, viewport: f32) -> f32 {
        offset.clamp(0.0, (self.content_height(pane) - viewport).max(0.0))
    }

    /// The scrollable's total content height: the last page's top plus its
    /// height — the geometry iced reports as the scrollable's
    /// `content_bounds`. Zero while the pane has no pages.
    pub(crate) fn content_height(&self, pane: Pane) -> f32 {
        match self.pane_geometry(pane).last() {
            Some((top, height)) => top + height,
            None => 0.0,
        }
    }

    /// Record that the left pane has been commanded to `offset`, so the
    /// report iced fires when it settles there is not mistaken for a user
    /// scroll (see `pending_left_scroll`).
    ///
    /// The mark stores the offset the pane will actually settle on — the
    /// command clamped with iced's own formula — and always follows the
    /// latest command: a superseded command settles the pane elsewhere,
    /// never confirms, and a mark left behind would swallow the user's
    /// next scroll. The mark is set only while the command will actually
    /// move the pane — iced reports nothing while it does not, not for a
    /// scrollable whose content fits its viewport and not for a move
    /// within its own `f32::EPSILON` "unchanged" tolerance — so a mark
    /// without a coming confirmation cannot be left behind.
    fn mark_left_command(&mut self, offset: f32) {
        self.pending_left_scroll = None;
        let Some(viewport) = self.viewport(Pane::Left) else {
            // The clamp needs the viewport: while it is unknown, the
            // confirmation passes through the normal page handling.
            return;
        };
        if self.content_height(Pane::Left) <= viewport {
            // The content fits the viewport: iced reports nothing for a
            // scrollable that does not overflow, so no confirmation will
            // ever arrive — a mark would sit inert.
            return;
        }
        let settled = self.settled_offset(Pane::Left, offset, viewport);
        if (settled - self.left_offset(LeftMode::Pages)).abs() > f32::EPSILON {
            self.pending_left_scroll = Some((settled, viewport));
        }
    }

    /// Prepare one slot per page with its pixel size, no images yet.
    /// Fresh slots mean fresh requests: the previous document's
    /// requested set is dropped with the slots it named.
    pub fn prepare_pages(&mut self, sizes: &[(u32, u32)]) {
        // Fresh main content invalidates an in-flight correction's
        // premise — its confirmation would settle against the old
        // geometry, never match the mark, and swallow the reader's next
        // scroll: drop the mark (the `prepare_thumbnails` precedent for
        // the left pane's recenter).
        self.pending_main_scroll = None;
        self.requested_pages.clear();
        self.pages = sizes
            .iter()
            .map(|&(width, height)| PageState {
                width,
                height,
                image: None,
            })
            .collect();
        self.current_page = 0;
    }

    /// Prepare one thumbnail slot per page with its pixel size, no images yet.
    pub fn prepare_thumbnails(&mut self, sizes: &[(u32, u32)]) {
        // New left content invalidates an in-flight command's premise —
        // its confirmation would settle against the old geometry, never
        // match the mark, and swallow user scrolls: drop the mark. Fresh
        // slots mean fresh requests, too (see `prepare_pages`).
        self.pending_left_scroll = None;
        self.requested_thumbnails.clear();
        self.thumbnails = sizes
            .iter()
            .map(|&(width, height)| ThumbnailState {
                width,
                height,
                image: None,
            })
            .collect();
    }

    /// Store the rendered image for `index`, if a slot exists there.
    pub fn complete_page(&mut self, index: usize, image: Handle) {
        if let Some(page) = self.pages.get_mut(index) {
            page.image = Some(image);
        }
    }

    /// Store the rendered thumbnail for `index`, if a slot exists there.
    pub fn complete_thumbnail(&mut self, index: usize, image: Handle) {
        if let Some(thumbnail) = self.thumbnails.get_mut(index) {
            thumbnail.image = Some(image);
        }
    }

    /// The user scrolled `pane` to `offset` pixels from the top of its
    /// content, reporting the pane's viewport height while at it.
    ///
    /// The report names where the pane now is: the reporting pane's
    /// viewport is requested for rendering (task 056), and if the page at
    /// the top of the viewport changed, the other pane is commanded to the
    /// same page's top so the panes stay in sync.
    ///
    /// A main report also grows the book's run at both ends (tasks 194,
    /// 197): chapters append near the column's end, chapters prepend
    /// near its top — and a prepended report is answered with the
    /// correction command (`ScrollOutcome`'s) that puts the reader's
    /// content back where it was, while the mark in `pending_main_scroll`
    /// swallows the pane's own confirmation and any report in flight.
    ///
    /// Rendering is requested for every report that names pages: a left
    /// report while the pane shows the bookmarks or the outline is in
    /// that content's space, not the previews', so it names no pages and
    /// requests nothing. A report the
    /// sync logic ignores (a deduped programmatic-scroll confirmation, a
    /// content/bounds change under a static pane) still names the pane's
    /// viewport, so its pages are requested too — at worst they are
    /// already requested and the dedupe asks for nothing.
    pub(crate) fn on_scrolled(
        &mut self,
        pane: Pane,
        offset: f32,
        viewport_height: f32,
    ) -> ScrollOutcome {
        // A scroll report settles the panes on (maybe) a new page: the
        // jump-to-page field mirrors the scroll state again, dropping any
        // unsubmitted typed text (task 060).
        self.clear_jump_field();
        match pane {
            // The reporting pane's viewport height (task 069): the left
            // pane's tab row shortens its scrollable relative to the
            // main pane's, so each pane's height comes from its own
            // reports.
            Pane::Main => self.main_viewport = Some(viewport_height),
            Pane::Left => self.left_viewport = Some(viewport_height),
        }
        // A correction in flight (task 197): while the head growth's
        // correction command flies, the main pane's moved reports are
        // the pane's own, not the user's — the confirmation at the
        // commanded offset, or the user scrolling within the sub-frame
        // window before it lands. Both are swallowed (the growth and
        // the sync skipped), so neither re-triggers the growth; their
        // render asks still go out (the left pane's precedent).
        let mut swallowed = false;
        let mut correction = None;
        if pane == Pane::Main {
            // The main pane's position, whatever the report's meaning:
            // it anchors the eviction keep-window (task 057). The left
            // pane's offset is recorded by the sync logic.
            self.last_main_offset = offset;
            if let Some((commanded, mark_viewport)) = self.pending_main_scroll {
                if mark_viewport != viewport_height {
                    // The geometry changed mid-flight: the
                    // confirmation settles against a different clamp
                    // than the mark was computed with. Drop the mark
                    // and process the report normally — at worst one
                    // self-healing resync, instead of a stuck mark
                    // swallowing every later report.
                    self.pending_main_scroll = None;
                } else if (offset - commanded).abs() <= OFFSET_TOLERANCE {
                    // The correction's confirmation: swallow it.
                    self.pending_main_scroll = None;
                    swallowed = true;
                } else {
                    // The user scrolled within the sub-frame window
                    // before the command lands (accepted race):
                    // swallow this report, keep the mark for the
                    // confirmation.
                    swallowed = true;
                }
            }
            if !swallowed && self.book_source.is_some() {
                // The run grows at both ends (tasks 194, 197): near
                // the column's end the next chapter's pages append;
                // near its top the previous chapter's pages prepend,
                // with the correction that puts the reader's content
                // back where it was — before the render ask below, so
                // the joined pages join the same report's request when
                // the viewport reaches them.
                self.extend_book_run(offset, viewport_height);
                correction = self.extend_book_run_head(offset, viewport_height);
            }
        }
        // The reporting pane's viewport, requested for rendering (task
        // 056). A left report while the pane shows bookmarks or the
        // outline is in that content's space, not the previews', so it
        // names no pages.
        let render = if pane == Pane::Main || self.left_mode == LeftMode::Pages {
            self.request_rendering(pane, offset, Some(viewport_height))
        } else {
            Vec::new()
        };
        let sync = if swallowed || correction.is_some() {
            // The report is the pane's own (swallowed), or it triggered
            // a correction (task 197): its offset names a page in the
            // pre-prepend geometry — the prepend shifted the reader's
            // slot with the content, and the confirmation will be
            // swallowed by the mark. Syncing on the stale offset would
            // set the current page to the wrong slot.
            None
        } else {
            self.sync_from_report(pane, offset, viewport_height)
        };
        ScrollOutcome {
            sync,
            render,
            correction,
        }
    }

    /// The panes' sync implied by `pane` reporting at `offset`: if the
    /// page at the top of the viewport changed, remember it and return the
    /// other pane with the offset that puts the same page's top in view, so
    /// the panes stay in sync. The other pane's own scroll report then
    /// names the same page and produces nothing, so the panes cannot
    /// scroll each other in a loop.
    ///
    /// In the `Bookmarks` and `Outline` modes the left scrollable holds
    /// content whose offset has no page meaning (task 069): left-pane
    /// reports are ignored, and main-pane reports remember their top
    /// page (task 019 recenters the previews on it) without commanding
    /// the left pane.
    ///
    /// A programmatic scroll fires `on_scroll` on the next redraw (iced
    /// notifies whenever the viewport changed since the last
    /// notification: a position move, or the scrollable's content or
    /// bounds changing under a static pane). A left report that does not
    /// move the pane is such a content/bounds change — a mode switch, a
    /// document change, a window resize — never a user scroll, and is
    /// ignored: a mode switch back to pages after a recenter reports the
    /// centered offset, which names the page above the centered one, so
    /// letting it through would desync the panes.
    /// While a left command is in flight (`pending_left_scroll`), the
    /// moved reports are the pane's own, not the user's: the one at the
    /// commanded offset is the command's confirmation — drop the mark
    /// and swallow it; any other one is the user scrolling within the
    /// sub-frame window before the command lands (an accepted race) —
    /// ignore it, keeping the mark until the confirmation comes. A
    /// report with a viewport the mark was not computed against means
    /// the geometry changed mid-flight, so the confirmation settles
    /// against a different clamp: drop the mark and process the report
    /// normally — at worst one self-healing resync.
    fn sync_from_report(
        &mut self,
        pane: Pane,
        offset: f32,
        viewport_height: f32,
    ) -> Option<(Pane, f32)> {
        if pane == Pane::Left {
            // The pane's position, whatever the report's meaning: it is
            // what the next commanded scroll moves from. Recorded per
            // mode (task 069) — the report comes from the active
            // mode's scrollable.
            let last = self.left_offset(self.left_mode);
            let moved = (offset - last).abs() > f32::EPSILON;
            self.note_left_offset(self.left_mode, offset);
            if !moved {
                // The pane did not move: the scrollable's content or
                // bounds changed under it (a mode switch, a document
                // change, a window resize), not a user scroll. If the
                // viewport a pending mark was computed with is gone, the
                // mark's premise is too: drop it.
                if let Some((_, mark_viewport)) = self.pending_left_scroll
                    && mark_viewport != viewport_height
                {
                    self.pending_left_scroll = None;
                }
                return None;
            }
            if let Some((commanded, mark_viewport)) = self.pending_left_scroll {
                if mark_viewport != viewport_height {
                    // The geometry changed mid-flight: the confirmation
                    // settles against a different clamp than the mark
                    // was computed with. Drop the mark and process the
                    // report normally — at worst one self-healing
                    // resync, instead of a stuck mark swallowing every
                    // later left scroll.
                    self.pending_left_scroll = None;
                } else if (offset - commanded).abs() <= OFFSET_TOLERANCE {
                    // The command's confirmation: swallow it.
                    self.pending_left_scroll = None;
                    return None;
                } else {
                    // The user scrolled within the sub-frame window
                    // before the command lands (accepted race): swallow
                    // this report, keep the mark for the confirmation.
                    return None;
                }
            }
            if self.left_mode != LeftMode::Pages {
                return None;
            }
        }
        let page = self.page_at_offset(pane, offset)?;
        if page == self.current_page {
            return None;
        }
        self.current_page = page;
        if pane == Pane::Main && self.left_mode != LeftMode::Pages {
            return None;
        }
        let other = pane.other();
        let tops = self.page_tops(other);
        let top = tops.get(page)?;
        if other == Pane::Left {
            // A sync command supersedes any in-flight recenter: see
            // `mark_left_command`.
            self.mark_left_command(*top);
        }
        Some((other, *top))
    }

    /// The user clicked the thumbnail of page `page`.
    ///
    /// Remembers the page and returns the main pane with the offset that
    /// puts the page's top in view. The left pane is not commanded: the
    /// clicked thumbnail is already in its viewport.
    pub fn on_thumbnail_click(&mut self, page: usize) -> Option<(Pane, f32)> {
        let tops = self.page_tops(Pane::Main);
        let top = tops.get(page)?;
        self.current_page = page;
        Some((Pane::Main, *top))
    }

    /// The offset from the top of the content where the top of each page in
    /// `pane` lines up with the top of the viewport.
    pub fn page_tops(&self, pane: Pane) -> Vec<f32> {
        self.pane_geometry(pane).map(|(top, _)| top).collect()
    }

    /// Each page of `pane` as `(its top offset, its height)` in pixels,
    /// stacked from the top of the content with the pane's spacing — the
    /// geometry behind the scroll math. A left entry is the thumbnail
    /// plus the page-number line under it (task 061), so its height is
    /// the thumbnail's plus the number's gap and line.
    fn pane_geometry(&self, pane: Pane) -> impl Iterator<Item = (f32, f32)> + '_ {
        let spacing = match pane {
            Pane::Main => PAGE_SPACING as f32,
            Pane::Left => THUMBNAIL_SPACING as f32,
        };
        let heights: Box<dyn Iterator<Item = f32> + '_> = match pane {
            Pane::Main => Box::new(self.pages.iter().map(|page| page.height as f32)),
            Pane::Left => Box::new(self.thumbnails.iter().map(|thumbnail| {
                thumbnail.height as f32 + THUMBNAIL_NUMBER_GAP + THUMBNAIL_NUMBER_HEIGHT
            })),
        };
        let mut offset = 0.0;
        heights.map(move |height| {
            let top = offset;
            offset += height + spacing;
            (top, height)
        })
    }

    /// The page whose top is at or just above `offset` in `pane`, or `None`
    /// while the pane has no pages. A page top within `OFFSET_TOLERANCE`
    /// below `offset` still counts: a commanded scroll can settle a pixel
    /// short of its target.
    pub fn page_at_offset(&self, pane: Pane, offset: f32) -> Option<usize> {
        self.page_tops(pane)
            .iter()
            .rposition(|&top| top <= offset + OFFSET_TOLERANCE)
    }

    /// The `(first, last)` pages that intersect `pane`'s viewport at
    /// `offset` with `viewport_height` — the pages whose top is above the
    /// viewport's bottom and whose bottom below its top. `None` while the
    /// pane is empty or the offset runs past the content (nothing is
    /// visible there; the scrollable clamps the offset back on layout,
    /// and that report requests the pages it names).
    ///
    /// While `viewport_height` is unknown, the viewport is taken to hold
    /// just the page at `offset` — the conservative start, refined by the
    /// first report, which always carries the height.
    pub(crate) fn visible_pages(
        &self,
        pane: Pane,
        offset: f32,
        viewport_height: Option<f32>,
    ) -> Option<(usize, usize)> {
        // Unknown height: the viewport holds the page at `offset`.
        let viewport = match viewport_height {
            Some(viewport) => viewport,
            None => {
                let page = self.page_at_offset(pane, offset)?;
                return Some((page, page));
            }
        };
        let (mut first, mut last) = (None, None);
        for (index, (top, height)) in self.pane_geometry(pane).enumerate() {
            // The tops grow: past the viewport's bottom, nothing
            // intersects again.
            if top >= offset + viewport {
                break;
            }
            if top + height > offset {
                first = Some(first.unwrap_or(index));
                last = Some(index);
            }
        }
        first.zip(last)
    }

    /// `pane`'s requested set.
    fn requested(&mut self, pane: Pane) -> &mut BTreeSet<usize> {
        match pane {
            Pane::Main => &mut self.requested_pages,
            Pane::Left => &mut self.requested_thumbnails,
        }
    }

    /// The pages `pane` must render to cover its viewport at `offset`
    /// with `viewport_height`, nearest first (task 056): the visible
    /// pages plus `RENDER_BUFFER` on each side, minus what is rendered or
    /// rendering. The returned pages are marked requested, so a repeated
    /// report or scroll asks for nothing — the dedupe of in-flight
    /// requests.
    ///
    /// Empty while the pane has no pages, while the offset runs past the
    /// content, or while every page in range is already requested.
    pub(crate) fn request_rendering(
        &mut self,
        pane: Pane,
        offset: f32,
        viewport_height: Option<f32>,
    ) -> Vec<usize> {
        let Some((first, last)) = self.visible_pages(pane, offset, viewport_height) else {
            return Vec::new();
        };
        let buffer = RENDER_BUFFER;
        let from = first.saturating_sub(buffer);
        // The pane has pages (`visible_pages` found some).
        let count = self.pane_geometry(pane).count();
        let to = (last + buffer).min(count - 1);
        let mut pages: Vec<usize> = (from..=to)
            .filter(|index| !self.requested(pane).contains(index))
            .collect();
        // Nearest first: by distance to the visible range, ties in
        // document order.
        pages.sort_by_key(|index| {
            let distance = if *index < first {
                first - index
            } else if *index > last {
                index - last
            } else {
                0
            };
            (distance, *index)
        });
        self.requested(pane).extend(pages.iter().copied());
        pages
    }

    /// Drop the rendered images the viewports no longer need (task 057):
    /// each pane's pages and thumbnails more than `EVICTION_BUFFER` away
    /// from its last viewport return to the pending placeholder, and are
    /// un-requested, so a scroll back there requests them again. The
    /// layout (the pages' pixel sizes) is untouched, so a pane's position
    /// does not move while its images are dropped.
    pub(crate) fn evict_offscreen(&mut self) {
        self.evict(Pane::Main, self.last_main_offset);
        // In the `Bookmarks` and `Outline` modes the left viewport is
        // that content's space, not the thumbnails': its offset must not
        // evict the previews (task 069).
        if self.left_mode == LeftMode::Pages {
            self.evict(Pane::Left, self.left_offset(LeftMode::Pages));
        }
    }

    /// Evict `pane`'s rendered images outside its keep-window at `offset`:
    /// the visible pages there plus `EVICTION_BUFFER` on each side.
    /// No-op while the offset names no visible page (the pane is empty,
    /// or the offset runs past the content).
    ///
    /// The offset is clamped to the pane's scroll range with iced's own
    /// formula first (`center_on` does the same): a resize that makes
    /// the content fit the viewport clamps the pane to the top without a
    /// report — iced reports nothing for a non-overflowing scrollable —
    /// so the last report's offset can sit past where the pane actually
    /// is, naming a keep-window that excludes the pages on screen.
    fn evict(&mut self, pane: Pane, offset: f32) {
        let viewport = self.viewport(pane);
        let offset = match viewport {
            Some(viewport) => self.settled_offset(pane, offset, viewport),
            None => offset,
        };
        let Some((first, last)) = self.visible_pages(pane, offset, viewport) else {
            return;
        };
        let count = match pane {
            Pane::Main => self.pages.len(),
            Pane::Left => self.thumbnails.len(),
        };
        let keep = |index: usize| {
            index >= first.saturating_sub(EVICTION_BUFFER)
                && index <= last.saturating_add(EVICTION_BUFFER).min(count - 1)
        };
        let evicted: Vec<usize> = (0..count)
            .filter(|index| !keep(*index))
            .filter(|index| match pane {
                Pane::Main => self.pages[*index].image.is_some(),
                Pane::Left => self.thumbnails[*index].image.is_some(),
            })
            .collect();
        for index in evicted {
            match pane {
                Pane::Main => self.pages[index].image = None,
                Pane::Left => self.thumbnails[index].image = None,
            }
            self.requested(pane).remove(&index);
        }
    }

    /// How many main-pane pages have a rendered image.
    pub fn pages_rendered(&self) -> usize {
        self.pages
            .iter()
            .filter(|page| page.image.is_some())
            .count()
    }

    /// How many left-pane thumbnails have a rendered image.
    pub fn thumbnails_rendered(&self) -> usize {
        self.thumbnails
            .iter()
            .filter(|thumbnail| thumbnail.image.is_some())
            .count()
    }

    /// Whether any rendered page image is currently shown in the main
    /// pane. Test-only for now.
    #[cfg(test)]
    pub(crate) fn has_page(&self) -> bool {
        self.pages_rendered() > 0
    }

    /// Whether any rendered thumbnail is currently shown in the left pane.
    /// Test-only for now.
    #[cfg(test)]
    pub(crate) fn has_thumbnail(&self) -> bool {
        self.thumbnails_rendered() > 0
    }

    /// The page the panes are synced on.
    pub fn current_page(&self) -> usize {
        self.current_page
    }

    /// The main pane's render scale (task 059). `pub` (not the Plan's
    /// `pub(crate)`, task 059) because the UI integration tests read it
    /// from outside the crate, as the other state accessors they use.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The window's scale factor (task 177): the display density the
    /// rasters are multiplied by — 1.0 until the window reports its
    /// factor. `pub` for the UI integration tests, as `zoom` above.
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// The render scale of `pane`'s pages (task 177): the pane's logical
    /// scale — the main pane's zoom, the thumbnails' `THUMBNAIL_SCALE` —
    /// times the window's scale factor, so a raster pixel maps to one
    /// physical pixel on a scaled display. The layout stays in logical
    /// space: this is the density rasters are drawn at, never a slot's
    /// size.
    pub fn render_scale(&self, pane: Pane) -> f32 {
        match pane {
            Pane::Main => self.zoom * self.scale_factor,
            Pane::Left => THUMBNAIL_SCALE * self.scale_factor,
        }
    }

    /// The render generation (task 216): the stamp the task seams in
    /// `app.rs` capture at creation into every render message; the
    /// landing arms compare a message's stamp against the current one
    /// — a render queued for a swapped-out file carries the stale
    /// stamp and drops. `pub(crate)`: only the task seams read it.
    pub(crate) fn render_generation(&self) -> u64 {
        self.render_generation
    }

    /// The pages shown in the main pane, in document order — the read
    /// path for `view::panes_row` (task 152); the field stays private.
    /// `pub(in crate::ui)`, not the siblings' `pub`: nothing outside
    /// `ui` reads the pages.
    pub(in crate::ui) fn pages(&self) -> &[PageState] {
        &self.pages
    }

    /// The page thumbnails shown in the left pane, in document order —
    /// the read path for `view::panes_row` (task 152); the field stays
    /// private. `pub(in crate::ui)`, as `pages` above.
    pub(in crate::ui) fn thumbnails(&self) -> &[ThumbnailState] {
        &self.thumbnails
    }

    /// The pane split the two panes are laid out with — the read path
    /// for `view::panes_row` (task 152); the field stays private.
    /// `pub(in crate::ui)`, as `pages` above.
    pub(in crate::ui) fn pane_state(&self) -> &pane_grid::State<Pane> {
        &self.pane_state
    }

    /// The jump-to-page field's displayed text (task 060; task 111): what
    /// the user is typing, else the mirrored current page — the bare
    /// number; the total is the static " / N" suffix beside the field
    /// (task 111) — empty while no document is loaded, a state in which
    /// the field itself is not shown (task 114), and absent for a book
    /// as well (task 203).
    pub fn jump_field_text(&self) -> String {
        self.jump_field
            .clone()
            .unwrap_or_else(|| self.page_indicator().unwrap_or_default())
    }

    /// The header's jump field's mirrored value while it mirrors the
    /// scroll state (task 060; task 111): the current page (1-based),
    /// the bare number — the total is the static suffix beside the
    /// field, `page_total` — `None` while no pages are prepared, and
    /// always for a book (task 203): the old chapter-local reading
    /// reset at every chapter and read as broken, so the owner
    /// (2026-12-14) removed the field for books.
    pub(crate) fn page_indicator(&self) -> Option<String> {
        if self.has_book() {
            return None;
        }
        (!self.pages.is_empty()).then(|| (self.current_page + 1).to_string())
    }

    /// The document's page count (task 111): the jump field's static
    /// " / N" suffix; `None` while no document is loaded, and always
    /// for a book (task 203 — the field is gone for books; a book's
    /// whole-page total would mean paginating every chapter up front,
    /// the work the lazy run exists to avoid).
    pub(crate) fn page_total(&self) -> Option<usize> {
        if self.has_book() {
            return None;
        }
        (!self.pages.is_empty()).then_some(self.pages.len())
    }

    /// The user typed `text` into the jump-to-page field (task 060): the
    /// field shows it until a submit or a scroll report makes it mirror the
    /// scroll state again.
    pub fn on_jump_field(&mut self, text: &str) {
        self.jump_field = Some(text.to_string());
    }

    /// Drop the jump field's typed text so it mirrors the scroll state
    /// again (task 060): after a submit, and on every scroll report.
    pub fn clear_jump_field(&mut self) {
        self.jump_field = None;
    }

    /// Apply `change` to the main pane's render scale (task 059).
    ///
    /// Re-prepares the main pane's pages at the new scale — fresh slots,
    /// so the old-scale images and requested set go with the old
    /// geometry — re-requests the renders the pane's viewport names at
    /// the new scale, and returns them with the offset that puts the
    /// current page's top in view and the render inputs the caller's
    /// task needs (the [`ZoomRefresh`] variant's document or chapter —
    /// no second lookup). Top-aligned, the panes' sync convention: a
    /// centered offset's confirmation report would name the page above
    /// and desync the panes (see `center_on`). The left pane is
    /// untouched — it never zooms.
    ///
    /// A book zooms too (task 185): its slots resize to the new scale
    /// and the seam rebuilds the chapter's document there — the page
    /// count being scale-invariant, only the rasters' density moves.
    ///
    /// `None` while neither a document nor a book is loaded, or while
    /// the change leaves the scale where it is (a step at a clamp, a
    /// 100% that is already at 100%): nothing changed, nothing to
    /// re-render or re-position.
    pub fn set_zoom(&mut self, change: Zoom) -> Option<ZoomRefresh> {
        let target = match change {
            Zoom::In => (self.zoom + ZOOM_STEP).min(MAX_ZOOM),
            Zoom::Out => (self.zoom - ZOOM_STEP).max(MIN_ZOOM),
            Zoom::Reset => ZOOM_RESET,
        };
        if target == self.zoom {
            return None;
        }
        // A zoom needs something to re-render: a document or a book.
        if self.book.is_none() && self.document().is_none() {
            return None;
        }
        self.zoom = target;
        // The context menu's position is a content-space pixel point
        // (task 172); a zoom changes the content's geometry, so the
        // open menu's position goes stale with it — the menu closes
        // with the geometry it opened over.
        self.context_menu = None;
        let current = self.current_page;
        if let Some(document) = self.document() {
            self.prepare_pages(&page_sizes(&document, target));
            // `prepare_pages` resets the synced page to the first.
            self.current_page = current;
            let offset = self.page_tops(Pane::Main)[current];
            let pages = self.request_rendering(Pane::Main, offset, self.viewport(Pane::Main));
            return Some(ZoomRefresh::Document {
                doc: document,
                pages,
                offset,
            });
        }
        // The book (tasks 185, 194): the run's pairs are scale-invariant
        // (the layout they came from does not move with the zoom), so
        // the re-prepare only resizes the slots — the run and its tail
        // survive. A run that will not resolve (its prepare failed — the
        // worker may be gone) leaves the pane empty: the zoom still
        // landed, and the empty pane asks for no renders.
        self.prepare_book_slots();
        if self.pages.is_empty() {
            return Some(ZoomRefresh::Book {
                pages: Vec::new(),
                offset: 0.0,
            });
        }
        let current = current.min(self.pages.len() - 1);
        self.current_page = current;
        let offset = self.page_tops(Pane::Main)[current];
        let pages = self.request_rendering(Pane::Main, offset, self.viewport(Pane::Main));
        Some(ZoomRefresh::Book { pages, offset })
    }

    /// Apply the window's new scale factor (task 177): the display
    /// density moved — the window's first report (`Opened`'s query's
    /// answer) or a monitor move (`Rescaled`).
    ///
    /// Re-prepares both panes at the same logical slot sizes — the
    /// layout does not move, only the rasters' density does — keeping
    /// the current page (the `set_zoom` precedent), and re-requests both
    /// viewports at the new density, returning them with the document so
    /// the caller's render task needs no second lookup. The left pane
    /// re-renders only in the previews' mode: in the Bookmarks and
    /// Outline modes its viewport is in that content's space, so a
    /// scroll report's is nothing there either (see `on_scrolled`).
    ///
    /// `None` when the factor did not move — the window's `Opened` query
    /// and the compositor's first `Rescaled` can both name the factor in
    /// place — or while neither a document nor a book is loaded. The
    /// factor is recorded either way: a file that loads later renders at
    /// it (`render_scale`).
    ///
    /// What refreshes: the document's two panes ([`DensityRefresh::Document`]),
    /// or — with no document open — the book's current chapter
    /// ([`DensityRefresh::Book`], task 185): fresh slots at the new
    /// density, the synced page kept, the main viewport re-requested.
    /// The book's left pane is the Chapters TOC — text, nothing to
    /// re-raster.
    pub fn set_scale_factor(&mut self, factor: f32) -> Option<DensityRefresh> {
        if factor == self.scale_factor {
            return None;
        }
        self.scale_factor = factor;
        if let Some(document) = self.document() {
            return Some(self.refresh_document_density(document));
        }
        // No document: the book's main pane, if a book is open.
        self.book.is_some().then(|| self.refresh_book_density())
    }

    /// Re-prepare the document's panes at the new density (task 177):
    /// fresh slots at the same logical sizes drop the old-density images
    /// and the requested sets, and keep the synced page — the `set_zoom`
    /// precedent — and re-request both viewports. The left pane
    /// re-renders only in the previews' mode: in the other modes its
    /// viewport is in that content's space (see `on_scrolled`).
    fn refresh_document_density(
        &mut self,
        document: Arc<crate::core::open::Document>,
    ) -> DensityRefresh {
        // `document()` hands out an owned `Arc` clone — the render task
        // holds the other half.
        let current = self.current_page;
        self.prepare_pages(&page_sizes(&document, self.zoom));
        self.prepare_thumbnails(&page_sizes(&document, THUMBNAIL_SCALE));
        self.current_page = current;
        let main =
            self.request_rendering(Pane::Main, self.last_main_offset, self.viewport(Pane::Main));
        // The left pane's last-known position: its own reports, or the
        // top while its sync has not reported yet.
        let left = if self.left_mode == LeftMode::Pages {
            self.request_rendering(
                Pane::Left,
                self.left_offset(LeftMode::Pages),
                self.viewport(Pane::Left),
            )
        } else {
            Vec::new()
        };
        DensityRefresh::Document {
            doc: document,
            main,
            left,
        }
    }

    /// Re-prepare the book's main pane at the new density (task 185):
    /// the same shape as the document's main pane — fresh slots at the
    /// same sizes drop the old-density images and the requested set, and
    /// keep the synced page. The book's left pane is the Chapters TOC —
    /// text, nothing to re-raster.
    fn refresh_book_density(&mut self) -> DensityRefresh {
        let current = self.current_page;
        // The run survives (task 194): its pairs are layout-derived, so
        // only the slots' sizes move with the density.
        self.prepare_book_slots();
        self.current_page = current;
        let main =
            self.request_rendering(Pane::Main, self.last_main_offset, self.viewport(Pane::Main));
        DensityRefresh::Book { main }
    }

    /// The main pane's text selection (task 169), for the overlay and
    /// the copy; `None` while nothing is selected.
    pub fn selection(&self) -> Option<&crate::core::selection::Selection> {
        self.selection.as_ref()
    }

    /// The main pane's selection press (task 169): the wrapper's report
    /// of a press over the main pane, with the page under the cursor
    /// (`None` off every page) and the point in the page's pixel space.
    ///
    /// A press on a page's text anchors the selection there — one
    /// glyph, the press's own — and starts a drag from it; a press off
    /// the text (a gap, off the page, a page that will not extract)
    /// clears the selection and any drag in progress.
    pub fn selection_press(&mut self, page: Option<usize>, point: cosmic::iced::Point) {
        let Some((page, byte)) = self.hit_test(page, point) else {
            self.clear_selection();
            return;
        };
        self.selection_drag = Some((page, byte));
        self.set_selection((page, byte), (page, byte));
    }

    /// The main pane's selection drag (tasks 169 and 171): the wrapper's
    /// report of a drag's movement, with the page under the cursor and
    /// the point in the page's pixel space.
    ///
    /// The focus follows the drag anywhere over the pages: on a page's
    /// text, to the glyph under it; off the text but on the page, to the
    /// page's nearest edge char — a drag into a margin extends the
    /// selection to the page's first or last char. A drag onto another
    /// page extends the selection across pages (task 171); dragging back
    /// to the anchor's page shrinks it to that page. Off every page — a
    /// gap, off the column — the focus keeps its last resolved position,
    /// and a drag without a press on the text extends nothing.
    pub fn selection_drag(&mut self, page: Option<usize>, point: cosmic::iced::Point) {
        let Some((start, anchor)) = self.selection_drag else {
            return;
        };
        let Some(focus) = self.hit_test_drag(page, point) else {
            return;
        };
        self.set_selection((start, anchor), focus);
    }

    /// The main pane's selection word (task 170): the wrapper's report
    /// of a double-press over the main pane, with the page under the
    /// cursor (`None` off every page) and the point in the page's pixel
    /// space.
    ///
    /// A double-press on the text selects the word under it — the
    /// run of non-space characters around the press, anchor and focus
    /// at the word's first and last char — with the same overlay and
    /// copy as the drag selection. A double-press off the text (a gap,
    /// a space, off the page) clears, as a press does.
    pub fn selection_word(&mut self, page: Option<usize>, point: cosmic::iced::Point) {
        let Some((page, byte)) = self.hit_test(page, point) else {
            self.clear_selection();
            return;
        };
        let Some((start, end)) = self
            .page_text(page)
            .and_then(|text| word_range(text.text(), byte))
        else {
            self.clear_selection();
            return;
        };
        // The anchor and the focus at the word's first and last char:
        // `range_between` closes the range at the focus char's last
        // byte, so the range is the word's chars and nothing else.
        let last = self
            .page_text(page)
            .and_then(|text| text.text().get(start..end))
            .and_then(|word| word.chars().next_back())
            .map_or(start, |c| end - c.len_utf8());
        self.set_selection((page, start), (page, last));
        // The word ends any drag in progress: the pair's first press
        // started one, and no drag runs from a double-press (the
        // wrapper stops it there) — the stale drag ends here, the
        // invariant local to this method.
        self.selection_drag = None;
    }

    /// The selection's context menu (task 172), for the view: `Some` —
    /// the content-space point the menu opened at — while it is open,
    /// `None` while closed.
    pub fn context_menu(&self) -> Option<cosmic::iced::Point> {
        self.context_menu
    }

    /// The main pane's right-press (tasks 172, 210): the wrapper's
    /// report of a right-press over the main pane, with the page under
    /// the cursor (`None` off every page), the point in the page's
    /// pixel space, and the cursor's content-space position — where
    /// the menu opens.
    ///
    /// Over the selection's rects the context menu opens at the press —
    /// or, already open, moves there; anywhere else — off the
    /// selection's rects, off the text, off every page — it closes.
    /// The rects are the selection the pane draws: the book's stored
    /// view while a book is open, the document's otherwise. With no
    /// selection, nothing opens.
    pub fn selection_context_menu(
        &mut self,
        page: Option<usize>,
        point: cosmic::iced::Point,
        at: cosmic::iced::Point,
    ) {
        if self.over_selection(page, point) {
            self.context_menu = Some(at);
        } else {
            self.context_menu = None;
        }
    }

    /// The context menu's close (task 172): the backdrop's press or the
    /// Copy item's pick report it.
    pub fn context_menu_close(&mut self) {
        self.context_menu = None;
    }

    /// Whether the page-pixel `point` on `page` lands on the selection's
    /// rects (tasks 172, 210): the selection the pane actually draws —
    /// the book's stored view while a book is open, the document's
    /// selection otherwise — checked in its own frame. The document's
    /// leg converts the point to the page's PDF frame — the same
    /// transform the hit test uses — and checks the page's slice's
    /// glyph boxes; the book's leg converts the point into the view's
    /// bottom-left CSS frame (the overlay's flip) and checks the
    /// slot's slice's rects. `false` off every page, with no
    /// selection, or off the selection's rects.
    fn over_selection(&self, page: Option<usize>, point: cosmic::iced::Point) -> bool {
        let Some(page) = page else {
            return false;
        };
        if self.has_book() {
            return self.book_over_selection(page, point);
        }
        let Some(slice) = self
            .selection
            .as_ref()
            .and_then(|selection| selection.slice(page))
        else {
            return false;
        };
        let Some((x, y)) = self.pdf_point(page, point) else {
            return false;
        };
        let point = pdf_oxide::geometry::Point::new(x, y);
        slice.rects.iter().any(|rect| rect.contains_point(&point))
    }

    /// Whether the slot's page-pixel `point` lands on the book
    /// selection's rects (task 210): the view the overlay draws —
    /// `None` with nothing selected, or the slice off the lazy run —
    /// checked in the view's frame. The press's point is the page's
    /// pixel space, top-left; the view stores the rects in the
    /// bottom-left CSS frame (the overlay's flip) — the point
    /// converted into it: divided by the zoom, y flipped against the
    /// CSS page height.
    fn book_over_selection(&self, slot: usize, point: cosmic::iced::Point) -> bool {
        let Some(slice) = self
            .book_selection_view
            .as_ref()
            .and_then(|selection| selection.slice(slot))
        else {
            return false;
        };
        let point = pdf_oxide::geometry::Point::new(
            point.x / self.zoom,
            crate::core::pages::PAGE_HEIGHT_CSS as f32 - point.y / self.zoom,
        );
        slice.rects.iter().any(|rect| rect.contains_point(&point))
    }

    /// The `(page, byte)` of the glyph under `point` (task 169): the
    /// page-pixel point converted to the page's PDF frame and hit
    /// against the page's lazily-built text. `None` when `page` is
    /// `None` (off every page), the page is unknown, or no glyph covers
    /// the point.
    fn hit_test(
        &mut self,
        page: Option<usize>,
        point: cosmic::iced::Point,
    ) -> Option<(usize, usize)> {
        let page = page?;
        let (x, y) = self.pdf_point(page, point)?;
        let byte = self.page_text(page)?.char_at(x, y)?;
        Some((page, byte))
    }

    /// The `(page, byte)` a drag's focus resolves to (task 171): the
    /// glyph under the point, or — off the text but on the page — the
    /// page's nearest edge char, so a drag into a margin extends the
    /// selection to the page's first or last char. `None` off every
    /// page (the wrapper could not resolve the page — a gap, off the
    /// column): the focus keeps its last resolved position.
    fn hit_test_drag(
        &mut self,
        page: Option<usize>,
        point: cosmic::iced::Point,
    ) -> Option<(usize, usize)> {
        let page = page?;
        let (x, y) = self.pdf_point(page, point)?;
        let text = self.page_text(page)?;
        let byte = text.char_at(x, y).or_else(|| text.edge_byte(x, y))?;
        Some((page, byte))
    }

    /// The page-pixel point in the page's PDF-point frame (task 169): x
    /// divided by the zoom — y flipped against the page's pixel height
    /// (PDF's origin is bottom-left, the pixels' top-left), the same
    /// transform the highlights' mapping inverts.
    fn pdf_point(&self, page: usize, point: cosmic::iced::Point) -> Option<(f32, f32)> {
        let height = self.pages.get(page)?.height;
        Some((point.x / self.zoom, (height as f32 - point.y) / self.zoom))
    }

    /// The page's lazily-built text (task 169), or `None` while no
    /// document is loaded. The first call for a page extracts it; a
    /// failed extraction caches the empty page text, so a failing page
    /// is extracted once, not on every pointer event.
    fn page_text(&mut self, page: usize) -> Option<&crate::core::selection::PageText> {
        let document = self.document()?;
        self.page_texts.resize_with(page + 1, || None);
        let slot = self.page_texts.get_mut(page)?;
        Some(slot.get_or_insert_with(|| crate::core::selection::PageText::build(&document, page)))
    }

    /// Record the selection from `anchor` to `focus` — each a
    /// `(page, byte)` (tasks 169 and 171): one slice per page the
    /// range covers, from the anchor's page to the focus's page in
    /// document order — the anchor's page from its byte to the page's
    /// end, the pages between whole, the focus's page from its first
    /// char to its byte — each page's text sliced and the glyphs' boxes
    /// mapped once, here, so the view only draws what it is given. The
    /// copy text is the pages' slices joined with a single newline
    /// (task 171's rule). A page whose text will not extract
    /// contributes no slice and no text.
    fn set_selection(&mut self, anchor: (usize, usize), focus: (usize, usize)) {
        // The lower page leads: an upward drag's focus opens the range.
        let (start, end) = if anchor <= focus {
            (anchor, focus)
        } else {
            (focus, anchor)
        };
        let mut pages = Vec::new();
        let mut parts = Vec::new();
        for page in start.0..=end.0 {
            let Some(text) = self.page_text(page) else {
                continue;
            };
            if text.text().is_empty() {
                continue;
            }
            let range = if page == start.0 && page == end.0 {
                text.range_between(start.1, end.1)
            } else if page == start.0 {
                start.1..text.text().len()
            } else if page == end.0 {
                text.range_between(0, end.1)
            } else {
                0..text.text().len()
            };
            parts.push(text.slice(range.clone()).to_owned());
            pages.push(crate::core::selection::PageSelection {
                page,
                range: range.clone(),
                rects: text.rects(range),
            });
        }
        let text = parts.join("\n");
        self.selection = Some(crate::core::selection::Selection { pages, text });
    }

    /// Drop the selection, any drag in progress, and the context menu
    /// (tasks 169 and 172): a press off the text lands here, as does
    /// the document swap's reset — the menu belongs to the selection,
    /// and both to one document.
    fn clear_selection(&mut self) {
        self.selection = None;
        self.selection_drag = None;
        self.context_menu = None;
    }
}

/// The word run around `byte` in `text` (task 170): the maximal run of
/// non-space characters containing it, as a `[start, end)` byte range.
/// The page's text is the search's span-join (one space after a span
/// unless it ends with one), so a word is a maximal run of non-space
/// characters in it. `None` when `byte` is out of range or sits on a
/// space — a double-press there selects nothing.
fn word_range(text: &str, byte: usize) -> Option<(usize, usize)> {
    let at = text.get(byte..)?.chars().next()?;
    if at.is_whitespace() {
        return None;
    }
    let start = text[..byte]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let end = text[byte..]
        .char_indices()
        .find(|(_, c)| c.is_whitespace())
        .map_or(text.len(), |(i, _)| byte + i);
    Some((start, end))
}

/// The pane split's ratio for the left pane's `width` in pixels (task
/// 064): the width against `LEFT_WIDTH_REFERENCE`, clamped so that, at
/// the reference width, neither pane falls below `MIN_LEFT_PANE_WIDTH`.
fn left_width_ratio(width: f32) -> f32 {
    (width / LEFT_WIDTH_REFERENCE).clamp(
        MIN_LEFT_PANE_WIDTH / LEFT_WIDTH_REFERENCE,
        1.0 - MIN_LEFT_PANE_WIDTH / LEFT_WIDTH_REFERENCE,
    )
}

/// The pane split that lays the two panes out (task 064): the left
/// pane, then the main pane, divided by one vertical split at `ratio`.
/// The pane roles are the grid's per-pane state, so the grid's content
/// builder picks each pane's content by role; the grid's own pane ids
/// are deterministic (`Pane::Left` first, `Pane::Main` second) but are
/// not what the view matches on.
fn build_pane_state(ratio: f32) -> pane_grid::State<Pane> {
    pane_grid::State::with_configuration(pane_grid::Configuration::Split {
        axis: pane_grid::Axis::Vertical,
        ratio,
        a: Box::new(pane_grid::Configuration::Pane(Pane::Left)),
        b: Box::new(pane_grid::Configuration::Pane(Pane::Main)),
    })
}

/// The pane split the app's left layout lays out with (task 064, 128):
/// the split at `left_width`'s ratio while the pane is visible, the
/// main pane alone while it is hidden.
fn pane_state_for(left_visible: bool, left_width: f32) -> pane_grid::State<Pane> {
    if left_visible {
        build_pane_state(left_width_ratio(left_width))
    } else {
        pane_grid::State::with_configuration(pane_grid::Configuration::Pane(Pane::Main))
    }
}

/// The (width, height) in pixels of every page at `scale`, for the pane
/// placeholders. Each entry is the size `core::render::render_page` actually
/// produces for that page (see `core::render::rendered_size`), so a
/// placeholder matches its rendered image and the layout does not jump when
/// a render lands.
pub(crate) fn page_sizes(document: &crate::core::open::Document, scale: f32) -> Vec<(u32, u32)> {
    (0..document.page_count().unwrap_or(0))
        .map(|index| crate::core::render::rendered_size(document, index, scale))
        .collect()
}

/// The page number the jump field's `text` names (task 060): the first run
/// of digits, or `None` while the text holds none. A submitted
/// `"current / total"` (the user pressed Enter without editing) re-parses
/// to the current page — a no-op jump the scroll dedupe swallows.
pub(crate) fn parse_jump_page(text: &str) -> Option<usize> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let digits = text[start..].chars().take_while(|c| c.is_ascii_digit());
    digits.collect::<String>().parse::<usize>().ok()
}

/// The main pane's render scale when a document loads (task 059, 1.0 =
/// 72 dpi): `App::new`'s default and `App::load`'s placeholders.
pub(crate) const DEFAULT_ZOOM: f32 = 2.0;
/// The main pane's smallest render scale (task 059).
pub(crate) const MIN_ZOOM: f32 = 0.5;
/// The main pane's largest render scale (task 059).
pub(crate) const MAX_ZOOM: f32 = 4.0;
/// The step the zoom buttons and Ctrl+wheel move the scale by (task
/// 059): additive — exact in binary, so 100% is always reachable from
/// the default and from the clamps.
pub(crate) const ZOOM_STEP: f32 = 0.25;
/// The scale the "100%" button resets the main pane to (task 059).
pub(crate) const ZOOM_RESET: f32 = 1.0;
/// The render scale of the left pane's thumbnails (1.0 = 72 dpi); shared
/// by main.rs's render task and `App::load`'s placeholders.
pub(crate) const THUMBNAIL_SCALE: f32 = 0.5;
/// The left pane's default width in pixels (task 064): narrower than the old
/// 50/50 pane split — the value a document without a stored width opens at,
/// and `App`'s default. Persisted with each document's layout (task 063).
pub(crate) const DEFAULT_LEFT_PANE_WIDTH: f32 = 160.0;
/// The smallest the divider can pull the left pane (task 064): the pane
/// split's minimum and the clamp for a hand-edited stored width.
pub(in crate::ui) const MIN_LEFT_PANE_WIDTH: f32 = 80.0;
/// The window width the left pane's stored width is measured against (task
/// 064): the default window size. The pane split only knows ratios, so the
/// width is converted to one against this — at the default window size the
/// pane is exactly the stored width, and it scales with the window otherwise.
const LEFT_WIDTH_REFERENCE: f32 = 1280.0;

/// Vertical gap between pages in the main pane.
pub(crate) const PAGE_SPACING: u32 = 10;
/// Vertical gap between thumbnails in the left pane.
pub(crate) const THUMBNAIL_SPACING: u32 = 10;
/// The vertical gap between a thumbnail and the page number under it
/// (task 061).
pub(crate) const THUMBNAIL_NUMBER_GAP: f32 = 2.0;
/// The exact layout height of the page-number line under each thumbnail
/// (task 061): the number's fixed height — the vendored iced's
/// `layout::sized` resolves a fixed `Length` exactly, regardless of the
/// font's line height, so `pane_geometry` can count it per entry.
pub(crate) const THUMBNAIL_NUMBER_HEIGHT: f32 = 14.0;

/// How far below its top a page may be and still count as the page at the
/// top of a viewport, when comparing scroll offsets.
const OFFSET_TOLERANCE: f32 = 1.0;
/// How many pages on each side of the viewport are requested for
/// rendering along with the visible pages (task 056), so a scroll never
/// shows a pending placeholder before the render it names.
pub const RENDER_BUFFER: usize = 2;
/// How many pages on each side of a pane's viewport are kept from
/// eviction (task 057): rendered pages and thumbnails farther away are
/// dropped back to the pending placeholder, so memory stays roughly
/// constant while scrolling a large document.
pub const EVICTION_BUFFER: usize = 5;

#[cfg(test)]
mod tests {
    use super::super::view::panes_row;
    use super::{
        App, DEFAULT_ZOOM, DensityRefresh, EVICTION_BUFFER, LeftMode, MAX_ZOOM, MIN_ZOOM,
        PAGE_SPACING, PageStep, Pane, SearchState, THUMBNAIL_NUMBER_GAP, THUMBNAIL_NUMBER_HEIGHT,
        THUMBNAIL_SCALE, THUMBNAIL_SPACING, ZOOM_RESET, Zoom, ZoomRefresh, left_width_ratio,
        parse_jump_page, word_range,
    };
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use cosmic::iced::widget::image::Handle;

    /// The fixture file `name` in `tests/fixtures`.
    fn fixture_path(name: &str) -> PathBuf {
        crate::core::fixtures_dir().join(name)
    }

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    /// The production send backend resolves the key per send (task
    /// 159): a key stored after boot shows up in the next send's
    /// settings — no restart, and no boot-time D-Bus. The resolution
    /// order itself is `core::secrets`'s tested one; this pins the
    /// per-send read.
    #[test]
    fn the_resolving_backend_resolves_the_key_per_send() {
        use crate::core::secrets::KeyStore;
        use secrecy::ExposeSecret;

        if std::env::var("OPENAI_API_KEY").is_ok() {
            // The env override would win over the store (task 158's
            // order); the store branch is what this test pins.
            return;
        }
        let store: Arc<dyn KeyStore> = Arc::new(crate::core::secrets::FakeKeyStore::empty());
        let backend = super::ResolvingBackend::new(
            Arc::clone(&store),
            crate::core::chat::Settings::default(),
        );
        assert_eq!(backend.llm_settings().api_key.expose_secret(), "");
        store.set("late-key").expect("the fake store takes the key");
        assert_eq!(backend.llm_settings().api_key.expose_secret(), "late-key");
    }

    /// A recents file in the system temp dir, unique to `test`, never the
    /// real `$HOME` — removed first (a leftover from a crashed run) and
    /// after the test.
    fn temp_file(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "provoli-app-recents-{test}-{}.yaml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn finish(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    /// An open search state over the fixture document, with `query`
    /// already run.
    ///
    /// Updated for task 168: typing only stores the query — the
    /// settling tick runs it — so the helper drives the two ticks the
    /// runtime's subscription would (the first clears the change
    /// flag, the second runs).
    fn fixture_search_state(query: &str) -> Result<SearchState, crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();
        state.set_query(query);
        settle(&mut state, Some(&document));
        Ok(state)
    }

    /// Type a query into an open field and let the settling tick run
    /// it (task 168): two ticks — the first clears the change flag,
    /// the second runs the query — the way the runtime's subscription
    /// drives the field while the user types.
    fn type_query(app: &mut App, query: &str) {
        app.on_query(query);
        app.settle_search();
        app.settle_search();
    }

    /// Drive the settling tick over a bare `SearchState` (task 168):
    /// two ticks, as `type_query` does for the app.
    fn settle(state: &mut SearchState, document: Option<&crate::core::open::Document>) {
        state.settle_search(document);
        state.settle_search(document);
    }

    /// An app with the bookmarks fixture loaded, for the bookmark tests.
    fn bookmarks_app() -> Result<App, crate::core::open::OpenError> {
        let path = fixture_path("bookmarks.pdf");
        let mut app = App::new();
        app.set_document(Arc::new(crate::core::open::open_document(&path)?));
        Ok(app)
    }

    /// An app with the fixture document loaded, for the search tests.
    fn search_app() -> Result<App, crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let mut app = App::new();
        app.set_document(Arc::new(crate::core::open::open_document(&path)?));
        Ok(app)
    }

    #[test]
    fn app_default_is_empty() {
        // `Default` builds the same empty app as `new`.
        let app = App::default();
        assert_eq!(app.pages_rendered(), 0);
        assert_eq!(app.thumbnails_rendered(), 0);
        assert_eq!(app.page_tops(Pane::Main).len(), 0);
    }

    #[test]
    fn pane_ids_differ() {
        // Each pane must command its own scrollable; a shared Id would sync
        // one pane's scroll to the other.
        assert_ne!(Pane::Left.id(), Pane::Main.id());
    }

    #[test]
    fn left_mode_ids_differ() {
        // Each mode's restore command must reach its own scrollable; a
        // shared Id would restore one mode's offset onto another's.
        assert_ne!(LeftMode::Pages.id(), LeftMode::Bookmarks.id());
        assert_ne!(LeftMode::Pages.id(), LeftMode::Outline.id());
        assert_ne!(LeftMode::Bookmarks.id(), LeftMode::Outline.id());
    }

    #[test]
    fn view_builds_layout() {
        // A headless build of the real view: the two pane scrollables,
        // each under its own stable id, and the empty app's left pane
        // without its tab row (task 195).
        // The header's controls live in the runtime's header bar, which
        // this content-level view does not include (task 104's
        // re-scope); the File menu's data is tested without a
        // simulator (app.rs's file_menu_* tests).
        use iced_test::simulator;

        let app = App::new();
        let element = panes_row(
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
        let mut ui = simulator(element);

        // The left pane's tab row starts showing once a file opens
        // (task 195): the empty app's view carries no tab.
        assert!(ui.find("▦").is_err(), "no tab while nothing is open");
        assert!(ui.find("★").is_err(), "no tab while nothing is open");
        assert!(ui.find("☰").is_err(), "no tab while nothing is open");

        // The two panes: scrollables, found by the ids the scroll
        // commands target. (The iced fork's scrollable reports a
        // `PreOperation` candidate for its id before the scrollable's
        // own candidate, so the plain id selector stops there —
        // select the scrollable's candidate directly.)
        use iced_test::selector::Candidate;
        let main_id = Pane::Main.id();
        assert!(
            ui.find(move |candidate: Candidate<'_>| match candidate {
                Candidate::Scrollable {
                    id: Some(candidate_id),
                    ..
                } if *candidate_id == main_id => Some(()),
                _ => None,
            })
            .is_ok(),
            "main pane scrollable"
        );
        let left_id = Pane::Left.id();
        assert!(
            ui.find(move |candidate: Candidate<'_>| match candidate {
                Candidate::Scrollable {
                    id: Some(candidate_id),
                    ..
                } if *candidate_id == left_id => Some(()),
                _ => None,
            })
            .is_ok(),
            "left pane scrollable"
        );
    }

    #[test]
    fn the_panes_row_accessors_borrow_their_own_fields() {
        // Task 152: the nine view-data fields are private again; the
        // accessors are their read path, each borrowing the field
        // itself (pointer identity), not a copy.
        let app = App::new();
        assert!(std::ptr::eq(app.pages(), &*app.pages));
        assert!(std::ptr::eq(app.thumbnails(), &*app.thumbnails));
        assert!(std::ptr::eq(app.pane_state(), &app.pane_state));
    }

    #[test]
    fn default_left_width() {
        // The left pane's default is the new constant — narrower than
        // today's 50/50 pane share — and the view lays it out that way:
        // at the simulator's 1024-px width the left pane is well under
        // half.
        use iced_test::simulator;

        let app = App::new();
        assert_eq!(
            app.left_width(),
            super::DEFAULT_LEFT_PANE_WIDTH,
            "the default is the new constant"
        );
        assert!(
            app.left_width() * 2.0 < super::LEFT_WIDTH_REFERENCE,
            "the default is narrower than the old 50/50 share"
        );

        let element = panes_row(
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
        let mut ui = simulator(element);
        // The iced fork's scrollable reports a `PreOperation` candidate
        // for its id before the scrollable's own candidate, so the
        // plain id selector stops there — select the scrollable's
        // candidate directly.
        use iced_test::selector::Candidate;
        let left_id = Pane::Left.id();
        let left = ui
            .find(move |candidate: Candidate<'_>| match candidate {
                Candidate::Scrollable {
                    id: Some(candidate_id),
                    bounds,
                    ..
                } if *candidate_id == left_id => Some(bounds),
                _ => None,
            })
            .expect("the left pane's scrollable");
        let main_id = Pane::Main.id();
        let main = ui
            .find(move |candidate: Candidate<'_>| match candidate {
                Candidate::Scrollable {
                    id: Some(candidate_id),
                    bounds,
                    ..
                } if *candidate_id == main_id => Some(bounds),
                _ => None,
            })
            .expect("the main pane's scrollable");
        assert!(
            left.width < main.width,
            "the left pane opens narrower than the main one: {left:?} vs {main:?}"
        );
    }

    #[test]
    fn set_left_width_clamps_to_the_panes_range() {
        // A width below the minimum clamps up to it...
        let mut app = App::new();
        app.set_left_width(1.0);
        assert_eq!(
            app.left_width(),
            super::MIN_LEFT_PANE_WIDTH,
            "clamped up to the minimum"
        );
        // ...and one that would consume the window clamps down.
        app.set_left_width(super::LEFT_WIDTH_REFERENCE + 100.0);
        assert_eq!(
            app.left_width(),
            super::LEFT_WIDTH_REFERENCE - super::MIN_LEFT_PANE_WIDTH,
            "clamped down to leave the main pane its minimum"
        );
        // A width in range lands exactly.
        app.set_left_width(400.0);
        assert_eq!(app.left_width(), 400.0, "in range, as is");
    }

    #[test]
    fn left_width_ratio_round_trips_at_the_reference_width() {
        // The ratio of a width is the width over the reference width, so
        // the round-trip is exact at the reference...
        assert_eq!(left_width_ratio(160.0) * super::LEFT_WIDTH_REFERENCE, 160.0);
        // ...and the clamps keep both panes above the minimum there.
        assert_eq!(
            left_width_ratio(1.0),
            super::MIN_LEFT_PANE_WIDTH / super::LEFT_WIDTH_REFERENCE,
            "clamped up to the minimum's ratio"
        );
        assert_eq!(
            left_width_ratio(super::LEFT_WIDTH_REFERENCE),
            1.0 - super::MIN_LEFT_PANE_WIDTH / super::LEFT_WIDTH_REFERENCE,
            "clamped down to leave the main pane its minimum"
        );
    }

    #[test]
    fn stored_left_width_applies() -> Result<(), crate::core::open::OpenError> {
        // A stored left width for the fixture in a temp state file;
        // opening the document restores it, and the pane split is
        // rebuilt to it.
        let file = temp_file("stored-left-width");
        let fixture = fixture_path("sample.pdf");
        crate::core::state::set_document(
            &file,
            &fixture,
            crate::core::state::DocLayout {
                left_width: 220.0,
                zoom: 2.0,
                left_visible: true,
            },
        );

        let mut app = App::new();
        app.load_state(&file);
        app.load(
            Arc::new(crate::core::open::open_document(&fixture)?),
            &fixture,
        );

        assert_eq!(app.left_width(), 220.0, "the stored width is applied");
        let ratio = match app.pane_state.layout() {
            cosmic::iced::widget::pane_grid::Node::Split { ratio, .. } => *ratio,
            other => panic!("the panes are one split: {other:?}"),
        };
        assert_eq!(
            ratio,
            left_width_ratio(220.0),
            "the split is the stored width's ratio"
        );
        finish(&file);
        Ok(())
    }

    /// Four pages in both panes, tall enough that neither scrollable's
    /// content fits its viewport: the toggle's commands settle against
    /// real clamps. The main tops are 0, 1010, 2020, 3030 (content
    /// 4030); the left ones 0, 126, 252, 378 (thumbnails plus the
    /// number lines, content 494).
    fn four_page_app() -> App {
        let mut app = App::new();
        app.prepare_pages(&[(200, 1000), (200, 1000), (200, 1000), (200, 1000)]);
        app.prepare_thumbnails(&[(10, 100), (10, 100), (10, 100), (10, 100)]);
        app
    }

    #[test]
    fn left_pane_defaults_to_visible() {
        let app = App::new();
        assert!(app.left_visible());
        assert!(
            matches!(
                app.pane_state.layout(),
                cosmic::iced::widget::pane_grid::Node::Split { .. }
            ),
            "the panes open split: {:?}",
            app.pane_state.layout(),
        );
    }

    #[test]
    fn toggle_left_pane_hides_and_shows_the_split() {
        let mut app = four_page_app();
        app.set_left_width(220.0);
        // The left pane settles into its viewport, then the main pane
        // moves to page 3: the sync commands the previews to its top
        // and marks the command in flight.
        let _ = app.on_scrolled(Pane::Left, 30.0, 400.0);
        let (pane, offset) = app
            .on_scrolled(Pane::Main, 2500.0, 500.0)
            .sync()
            .expect("page changed");
        assert_eq!((pane, offset), (Pane::Left, 252.0));
        assert!(
            app.pending_left_scroll.is_some(),
            "the sync marks its command"
        );

        // The toggle hides the pane: the split collapses to the main
        // pane alone, nothing is commanded, and the in-flight mark is
        // dropped — its scrollable is gone, so its confirmation can
        // never arrive.
        assert!(app.toggle_left_pane().is_none(), "a hide commands nothing");
        assert!(!app.left_visible());
        assert!(
            app.pending_left_scroll.is_none(),
            "the in-flight mark is dropped"
        );
        assert!(app.dirty, "the hide is persisted");
        assert!(
            matches!(
                app.pane_state.layout(),
                cosmic::iced::widget::pane_grid::Node::Pane(_)
            ),
            "the split collapses to the main pane alone: {:?}",
            app.pane_state.layout(),
        );

        // Showing restores the split at the stored width and commands
        // the panes back: the previews recenter on the current page —
        // page 3's thumbnail (top 252, height 100) centered in the
        // 400-tall viewport is 102, clamped to the content's range
        // (494 - 400) — and the main pane returns to its offset
        // (2500, inside its range of 4030 - 500).
        let commands = app.toggle_left_pane().expect("the show commands the panes");
        assert!(app.left_visible());
        assert!(app.dirty, "the show is persisted");
        assert_eq!(
            commands,
            vec![(LeftMode::Pages.id(), 94.0), (Pane::Main.id(), 2500.0),],
            "the previews recenter, the main pane returns to its offset"
        );
        let ratio = match app.pane_state.layout() {
            cosmic::iced::widget::pane_grid::Node::Split { ratio, .. } => *ratio,
            other => panic!("the panes are one split: {other:?}"),
        };
        assert_eq!(
            ratio,
            left_width_ratio(220.0),
            "the split returns at the stored width"
        );

        // The toggle touched nothing else: the width, the zoom, the
        // mode, and the mode's remembered offset are as before.
        assert_eq!(app.left_width(), 220.0);
        assert_eq!(app.zoom(), super::DEFAULT_ZOOM);
        assert_eq!(app.left_mode(), LeftMode::Pages);
        assert_eq!(app.left_offset(LeftMode::Pages), 30.0);
    }

    #[test]
    fn toggle_left_pane_restores_the_other_modes() {
        let mut app = App::new();
        app.prepare_pages(&[(200, 1000), (200, 1000)]);
        app.prepare_thumbnails(&[(10, 100), (10, 100)]);
        // The outline is shown; it settles a little in, and the main
        // pane moves to page 2.
        let _ = app.set_left_mode(LeftMode::Outline);
        let _ = app.on_scrolled(Pane::Left, 40.0, 400.0);
        assert!(
            app.on_scrolled(Pane::Main, 1500.0, 500.0).sync().is_none(),
            "a main report in the outline names no left offset"
        );

        assert!(app.toggle_left_pane().is_none(), "a hide commands nothing");
        assert!(!app.left_visible());

        // Showing restores the outline's remembered offset — not the
        // previews' recenter — plus the main pane's offset; the other
        // modes carry no mark.
        let commands = app.toggle_left_pane().expect("the show commands the panes");
        assert_eq!(
            commands,
            vec![(LeftMode::Outline.id(), 40.0), (Pane::Main.id(), 1500.0)],
            "the outline restores its own offset"
        );
        assert_eq!(app.left_mode(), LeftMode::Outline);
        assert!(
            app.pending_left_scroll.is_none(),
            "the other modes carry no mark"
        );
    }

    #[test]
    fn toggle_left_pane_without_a_document() {
        let mut app = App::new();
        // Nothing loaded: the hide and the show still flip the flag
        // and the split, but command nothing — no pages to recenter,
        // no main report to restore.
        assert!(app.toggle_left_pane().is_none());
        assert!(!app.left_visible());
        assert!(app.toggle_left_pane().is_none());
        assert!(app.left_visible());
        assert!(
            matches!(
                app.pane_state.layout(),
                cosmic::iced::widget::pane_grid::Node::Split { .. }
            ),
            "the split comes back: {:?}",
            app.pane_state.layout(),
        );
    }

    #[test]
    fn hidden_pane_persists_per_document() -> Result<(), crate::core::open::OpenError> {
        let file = temp_file("hidden-pane");
        let fixture = fixture_path("sample.pdf");

        let mut app = App::new();
        app.load(
            Arc::new(crate::core::open::open_document(&fixture)?),
            &fixture,
        );
        assert!(app.left_visible());
        assert!(app.toggle_left_pane().is_none());
        app.save_state(&file);

        // A fresh app opens the same document with the stored state:
        // the pane comes back hidden, its split collapsed, its width
        // and zoom as stored.
        let mut reopened = App::new();
        reopened.load_state(&file);
        reopened.load(
            Arc::new(crate::core::open::open_document(&fixture)?),
            &fixture,
        );
        assert!(
            !reopened.left_visible(),
            "the hidden state is restored on open"
        );
        assert!(
            matches!(
                reopened.pane_state.layout(),
                cosmic::iced::widget::pane_grid::Node::Pane(_)
            ),
            "the split opens collapsed: {:?}",
            reopened.pane_state.layout(),
        );
        assert_eq!(reopened.left_width(), super::DEFAULT_LEFT_PANE_WIDTH);
        assert_eq!(reopened.zoom(), super::DEFAULT_ZOOM);
        finish(&file);
        Ok(())
    }

    #[test]
    fn view_with_rendered_pages() {
        let mut app = App::new();
        app.prepare_pages(&[(2, 2), (4, 4)]);
        app.complete_page(0, dummy_page());
        let _element = panes_row(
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
    fn view_with_pending_pages() {
        let mut app = App::new();
        app.prepare_pages(&[(2, 2), (4, 4)]);
        let _element = panes_row(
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
    fn view_builds_layout_with_search_open() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");
        let _element = panes_row(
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

    #[test]
    fn view_builds_layout_in_bookmarks_mode() {
        let mut app = App::new();
        app.prepare_pages(&[(2, 2), (4, 4)]);
        app.prepare_thumbnails(&[(2, 2), (4, 4)]);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        let _element = panes_row(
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
    fn view_builds_layout_in_outline_mode_with_bookmarks()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = bookmarks_app()?;
        let _ = app.set_left_mode(LeftMode::Outline);
        let _element = panes_row(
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

    #[test]
    fn set_document_populates_bookmarks() -> Result<(), crate::core::open::OpenError> {
        let app = bookmarks_app()?;

        let pairs: Vec<(&str, usize)> = app
            .bookmarks()
            .iter()
            .map(|bookmark| (bookmark.title.as_str(), bookmark.page))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("Provoli bookmark: one", 0),
                ("Provoli bookmark: intro", 0),
                ("Provoli bookmark: two", 1),
            ]
        );
        Ok(())
    }

    #[test]
    fn set_document_without_bookmarks_holds_an_empty_list()
    -> Result<(), crate::core::open::OpenError> {
        // sample.pdf has no outlines: an empty list, not a panic.
        let path = fixture_path("sample.pdf");
        let mut app = App::new();
        app.set_document(Arc::new(crate::core::open::open_document(&path)?));

        assert!(app.bookmarks().is_empty());
        Ok(())
    }

    #[test]
    fn book_is_none_without_a_book() -> Result<(), crate::core::open::OpenError> {
        // A direct pin of the accessor (task 182): nothing loaded, and a
        // PDF loaded — `book()` stays None, the pair the book view and
        // the hints hang off.
        let mut app = App::new();
        assert!(app.book().is_none());
        let path = fixture_path("sample.pdf");
        app.set_document(Arc::new(crate::core::open::open_document(&path)?));
        assert!(app.book().is_none());
        Ok(())
    }

    #[test]
    fn set_document_with_failing_bookmark_extraction_holds_an_empty_list()
    -> Result<(), crate::core::open::OpenError> {
        // bad_outline.pdf's outline points at an object the file does not
        // contain, so bookmark extraction errors (not "no bookmarks"). The
        // document must still load: an empty bookmark list, and the
        // document is still searchable.
        let path = fixture_path("bad_outline.pdf");
        let document = crate::core::open::open_document(&path)?;

        // The fixture actually exercises the Err branch: extraction fails.
        assert!(crate::core::bookmarks::bookmarks(&document).is_err());

        let mut app = App::new();
        app.set_document(Arc::new(document));

        assert!(app.bookmarks().is_empty());

        app.toggle_search();
        type_query(&mut app, "Provoli bad outline");
        assert_eq!(app.search().matches().len(), 1);
        Ok(())
    }

    #[test]
    fn search_closed_by_default() {
        let app = App::new();
        assert!(!app.search().is_open());
        assert_eq!(app.search().current_position(), None);
        assert!(app.search().current_match().is_none());
    }

    #[test]
    fn left_mode_defaults_to_pages() {
        let app = App::new();
        assert_eq!(app.left_mode(), LeftMode::Pages);
    }

    #[test]
    fn set_left_mode_switches_modes() {
        let mut app = App::new();
        assert_eq!(app.left_mode(), LeftMode::Pages);
        assert!(app.set_left_mode(LeftMode::Pages).is_none());
        assert_eq!(app.left_mode(), LeftMode::Pages);

        // Nothing loaded: no page to center, so no scroll command — but
        // the mode still switches, and each switch names the mode's
        // scrollable.
        assert_eq!(
            app.set_left_mode(LeftMode::Bookmarks),
            Some((LeftMode::Bookmarks.id(), 0.0))
        );
        assert_eq!(app.left_mode(), LeftMode::Bookmarks);
        assert_eq!(
            app.set_left_mode(LeftMode::Outline),
            Some((LeftMode::Outline.id(), 0.0))
        );
        assert_eq!(app.left_mode(), LeftMode::Outline);
        assert!(app.set_left_mode(LeftMode::Pages).is_none());
        assert_eq!(app.left_mode(), LeftMode::Pages);
    }

    #[test]
    fn toggle_search_opens_and_closes() {
        let mut app = App::new();
        app.toggle_search();
        assert!(app.search().is_open());
        assert_eq!(app.search().current_position(), None);
        app.toggle_search();
        assert!(!app.search().is_open());
        assert_eq!(app.search().current_position(), None);
    }

    #[test]
    fn query_populates_results_from_document() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");

        assert_eq!(app.search().current_position(), Some((1, 2)));
        assert_eq!(app.search().current_match().expect("a match").page, 0);
        // Both fixture pages match; the highlights are driven off this list.
        assert_eq!(app.search().matches().len(), 2);
        Ok(())
    }

    #[test]
    fn empty_query_holds_no_results() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));
        type_query(&mut app, "");

        assert_eq!(app.search().current_position(), None);
        assert!(app.search().current_match().is_none());
        assert!(app.search().matches().is_empty());
        Ok(())
    }

    #[test]
    fn closing_search_holds_no_results() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));
        app.toggle_search();

        assert!(!app.search().is_open());
        assert_eq!(app.search().current_position(), None);
        assert!(app.search().query().is_empty());
        // No matches while closed, so no highlights are drawn.
        assert!(app.search().matches().is_empty());
        Ok(())
    }

    #[test]
    fn reopening_search_with_same_query_reruns_search() -> Result<(), crate::core::open::OpenError>
    {
        let mut app = search_app()?;
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));
        app.toggle_search();
        assert!(app.search().matches().is_empty());

        // The field reopens empty; the same query re-runs the search.
        app.toggle_search();
        assert!(app.search().query().is_empty());
        type_query(&mut app, "Provoli fixture");

        assert_eq!(app.search().current_position(), Some((1, 2)));
        assert_eq!(app.search().matches().len(), 2);
        Ok(())
    }

    #[test]
    fn set_document_resets_search_state() -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let mut app = search_app()?;
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));

        // A second document instance stands in for a document change.
        app.set_document(Arc::new(crate::core::open::open_document(&path)?));

        // No result state survives the document change.
        assert!(!app.search().is_open());
        assert!(app.search().query().is_empty());
        assert!(app.search().matches().is_empty());
        assert_eq!(app.search().current_position(), None);
        Ok(())
    }

    #[test]
    fn query_without_document_holds_no_results() {
        let mut app = App::new();
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");

        assert_eq!(app.search().current_position(), None);
        assert!(app.search().current_match().is_none());
    }

    #[test]
    fn set_query_while_closed_is_a_noop() -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        assert!(!state.is_open());

        // The field is closed: no query is persisted and no search runs,
        // even with a document that would match — the settle ticks hold
        // nothing either.
        state.set_query("Provoli fixture");
        settle(&mut state, Some(&document));

        assert_eq!(state.query(), "");
        assert!(state.matches().is_empty());
        Ok(())
    }

    /// Typing marks the query pending without running it (task 168):
    /// the matches stay empty until the settling tick runs the query.
    #[test]
    fn typing_marks_the_query_pending_without_running() -> Result<(), crate::core::open::OpenError>
    {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();
        state.set_query("Provoli fixture");

        assert!(
            state.matches().is_empty(),
            "typing runs no search: the matches stay empty"
        );
        // The settle tick is what runs what typing left pending.
        settle(&mut state, Some(&document));
        assert!(
            !state.matches().is_empty(),
            "the settling tick runs the pending query"
        );
        Ok(())
    }

    /// The debounce (task 168): a tick that follows a change runs
    /// nothing — the first tick only clears the change flag — and the
    /// next tick runs the field's latest query.
    #[test]
    fn the_settle_tick_debounces_two_ticks() -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();

        state.set_query("Provoli fixture");
        state.settle_search(Some(&document));
        assert!(
            state.matches().is_empty(),
            "a tick that follows a change runs nothing"
        );
        state.settle_search(Some(&document));
        assert!(!state.matches().is_empty(), "the next tick runs the query");

        // And what it runs is the field's latest text: a second query
        // typed between the ticks is the one that lands.
        state.set_query("Provoli fixture");
        state.set_query("no such string");
        settle(&mut state, Some(&document));
        assert!(
            state.matches().is_empty(),
            "the settle runs the latest query, not the typed-over one"
        );
        Ok(())
    }

    /// Task 212: the settle tick reports whether it ran — the
    /// debounce's first tick and the quiet ticks alike run nothing,
    /// and the rebase (task 212) rides the run alone.
    #[test]
    fn the_settle_tick_reports_whether_it_ran() -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();

        state.set_query("Provoli fixture");
        assert!(
            !state.settle_search(Some(&document)),
            "the debounce's first tick clears the change flag, running nothing"
        );
        assert!(
            state.settle_search(Some(&document)),
            "the next tick runs the query"
        );
        assert!(
            !state.settle_search(Some(&document)),
            "a quiet tick runs nothing"
        );
        Ok(())
    }

    /// A closed field runs no settle search (task 168): its tick is
    /// not subscribed while closed, and the guard covers a tick in
    /// flight across the close. Pinned with a query left pending
    /// across a manual close — without the guard the second tick
    /// would run it and fill the matches.
    #[test]
    fn a_closed_field_runs_no_settle_search() -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();
        state.set_query("Provoli fixture");
        // The field closes with the query still pending — the close
        // path clears the flags, so the test closes the field directly.
        state.open = false;

        settle(&mut state, Some(&document));

        assert!(
            state.matches().is_empty(),
            "a closed field runs nothing, pending query or not"
        );
        Ok(())
    }

    /// The default search distinguishes case (task 071): the "Aa" toggle
    /// starts checked.
    #[test]
    fn search_defaults_to_sensitive() {
        assert!(
            SearchState::default().case_sensitive(),
            "the default search is case-sensitive"
        );
    }

    /// The "Aa" toggle re-runs the current query with the new flag
    /// (task 071): an uppercase query goes from no match to two, and back.
    /// The flag is a setting, not query state: closing the field keeps it.
    #[test]
    fn set_case_sensitive_re_runs_the_query() -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();
        // Typing stores the query; the settling tick runs it (task
        // 168) — the case-sensitive run is what the first assert pins.
        state.set_query("PROVOLI");
        settle(&mut state, Some(&document));
        assert!(state.matches().is_empty(), "case-sensitive: no match");

        // The toggle re-runs the stored query: the fixture line's
        // uppercase prefix now matches both pages.
        state.set_case_sensitive(false, Some(&document));
        assert_eq!(state.matches().len(), 2);
        assert_eq!(state.current_position(), Some((1, 2)));

        // Back to sensitive: the results are gone again.
        state.set_case_sensitive(true, Some(&document));
        assert!(state.matches().is_empty());

        // Closing keeps the flag: it is a setting, not query state.
        state.toggle();
        assert!(state.case_sensitive(), "the flag survives closing");

        // The closed field: the flag is set either way, but the re-run
        // is guarded — it holds no query, so the matches stay empty.
        state.set_case_sensitive(false, Some(&document));
        assert!(!state.case_sensitive(), "the flag is set while closed");
        assert!(state.matches().is_empty(), "a closed field re-runs nothing");
        Ok(())
    }

    /// A toggle inside the settle window does not re-run the query on
    /// the next quiet tick (task 168): the toggle's immediate run
    /// consumes the pending query and its flags, so the ticks find
    /// nothing to run — the stepped match index survives.
    #[test]
    fn a_toggle_inside_the_settle_window_does_not_re_run()
    -> Result<(), crate::core::open::OpenError> {
        let path = fixture_path("sample.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut state = SearchState::default();
        state.toggle();
        state.set_query("Provoli fixture");
        // The toggle lands before any tick: its immediate run is the
        // search for the typed text.
        state.set_case_sensitive(false, Some(&document));
        assert_eq!(state.matches().len(), 2);
        state.step(true);
        let stepped = state.current_position();
        assert!(stepped.is_some(), "the step landed on a match");

        settle(&mut state, Some(&document));

        assert_eq!(
            state.current_position(),
            stepped,
            "the quiet tick ran nothing and kept the stepped index"
        );
        Ok(())
    }

    #[test]
    fn search_step_wraps_around_at_both_ends() -> Result<(), crate::core::open::OpenError> {
        let mut state = fixture_search_state("Provoli fixture")?;
        assert_eq!(state.current_position(), Some((1, 2)));

        state.step(true);
        assert_eq!(state.current_position(), Some((2, 2)));
        // Next from the last wraps to the first.
        state.step(true);
        assert_eq!(state.current_position(), Some((1, 2)));
        // Previous from the first wraps to the last.
        state.step(false);
        assert_eq!(state.current_position(), Some((2, 2)));
        Ok(())
    }

    #[test]
    fn search_step_single_result_stays_put() -> Result<(), crate::core::open::OpenError> {
        // "one" matches only the first fixture page.
        let mut state = fixture_search_state("one")?;
        assert_eq!(state.current_position(), Some((1, 1)));

        state.step(true);
        assert_eq!(state.current_position(), Some((1, 1)));
        state.step(false);
        assert_eq!(state.current_position(), Some((1, 1)));
        Ok(())
    }

    #[test]
    fn search_step_without_matches_is_a_noop() -> Result<(), crate::core::open::OpenError> {
        let mut state = fixture_search_state("no such string")?;
        assert_eq!(state.current_position(), None);

        state.step(true);
        state.step(false);
        assert_eq!(state.current_position(), None);
        Ok(())
    }

    /// Task 211: `current_index` names the match the reader is on in
    /// the live list — the index the overlay reads to draw the current
    /// match apart: the first with a query run, moved by stepping, and
    /// `None` with the field closed or the query without results.
    #[test]
    fn current_index_names_the_match_the_reader_is_on() -> Result<(), crate::core::open::OpenError>
    {
        let mut state = fixture_search_state("Provoli fixture")?;
        assert_eq!(state.current_index(), Some(0), "the first match is current");

        state.step(true);
        assert_eq!(state.current_index(), Some(1), "stepping moves the index");

        // The field closed hides the counter and the index alike.
        state.toggle();
        assert_eq!(state.current_index(), None);

        // A query without results carries no index either.
        let state = fixture_search_state("no such string")?;
        assert_eq!(state.current_index(), None, "no matches, no index");
        Ok(())
    }

    /// Task 212: a fresh search starts at the first match the reader
    /// sees — the reader sits on page 5 of the ten-page fixture, so the
    /// page-5 match ("page 6") is current, not the list's first. The
    /// view does not move, and stepping next moves forward from there
    /// instead of back to the earlier matches.
    #[test]
    fn a_fresh_search_starts_at_the_first_match_the_reader_sees()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = many_pages_app()?;
        app.toggle_search();
        // The reader's position: page 5, as a scroll report leaves it.
        app.current_page = 5;
        type_query(&mut app, "Provoli fixture");

        assert_eq!(
            app.search().current_position(),
            Some((6, 10)),
            "the first match at or after page 5 is current"
        );
        assert_eq!(app.search().current_match().map(|m| m.page), Some(5));
        assert_eq!(app.current_page(), 5, "the rebase does not scroll the view");

        // Stepping next moves forward from there.
        let _offsets = app.on_search_step(true).expect("steps to a match");
        assert_eq!(app.search().current_position(), Some((7, 10)));
        assert_eq!(
            app.current_page(),
            6,
            "the step lands on the next match's page"
        );
        Ok(())
    }

    /// Task 212: with no match at or after the reader's position, the
    /// list's first stays current — the counter names a real match
    /// rather than nothing.
    #[test]
    fn a_search_past_the_last_match_keeps_the_first_current()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = many_pages_app()?;
        app.toggle_search();
        // Beyond every match: the fixture's last sits on page 9.
        app.current_page = 20;
        type_query(&mut app, "Provoli fixture");

        assert_eq!(
            app.search().current_position(),
            Some((1, 10)),
            "no match at or after page 20: the list's first stays current"
        );
        Ok(())
    }

    /// Task 212: the settle tick is a periodic timer, so a tick that
    /// runs nothing must not move the counter — the reader scrolls back
    /// (without stepping) and a quiet tick arrives: the position the
    /// results landed on stands.
    #[test]
    fn a_quiet_tick_does_not_rebase_the_current_match() -> Result<(), crate::core::open::OpenError>
    {
        let mut app = many_pages_app()?;
        app.toggle_search();
        app.current_page = 5;
        type_query(&mut app, "Provoli fixture");
        assert_eq!(app.search().current_position(), Some((6, 10)));

        // The reader scrolls back — no step — and a tick arrives with
        // nothing pending.
        app.current_page = 2;
        let _ = app.settle_search();
        assert_eq!(
            app.search().current_position(),
            Some((6, 10)),
            "a tick that ran nothing leaves the counter where the results landed it"
        );
        Ok(())
    }

    /// Task 212: the case toggle's re-run lands fresh results like the
    /// settle's — the counter rebases onto the reader's match, not the
    /// list's first.
    #[test]
    fn the_case_toggle_rebases_too() -> Result<(), crate::core::open::OpenError> {
        let mut app = many_pages_app()?;
        app.toggle_search();
        app.current_page = 5;
        type_query(&mut app, "Provoli fixture");
        assert_eq!(app.search().current_position(), Some((6, 10)));

        app.set_search_case_sensitivity(false);
        assert_eq!(
            app.search().current_position(),
            Some((6, 10)),
            "the re-run rebases onto the reader's match"
        );
        Ok(())
    }

    /// Task 211: the book's overlay seam pairs the mapped list with the
    /// current match's index in *it* — not the raw list's index, which
    /// the mapping's drops shift. A current match whose chapter the run
    /// does not hold maps to nothing (the darker fill lands on no other
    /// match's box), and a current match in the run maps to its position
    /// in the mapped list.
    #[test]
    fn the_books_mapped_current_index_names_the_mapped_lists_entry() {
        let mut app = App::new();
        app.search.toggle();
        // The dispatch the results carry (task 206's stale check).
        app.search.book_pending = Some(("term".to_string(), 1));
        let book_match = |unit| crate::core::search::BookMatch {
            unit,
            page: 0,
            rect: pdf_oxide::geometry::Rect::new(10.0, 10.0, 20.0, 12.0),
        };
        // Two chapters' matches land, in chapter order.
        app.search
            .append_book_matches("term", 1, vec![book_match(0), book_match(1)]);
        assert_eq!(app.search.book_matches().len(), 2);

        // The run holds only the second chapter: the first match drops
        // from the mapped list. The current match is the first raw one —
        // it maps to nothing, not to the second match's entry.
        app.book_run = vec![(1, 0)];
        let (mapped, current) = app.book_search_view();
        assert_eq!(mapped.len(), 1, "only the run's chapter maps");
        assert_eq!(current, None, "the dropped current match draws nothing");

        // Stepped to the second match: it is in the run, and the current
        // index is its position in the mapped list — the raw index 1
        // would name nothing there.
        app.search.step(true);
        let (_, current) = app.book_search_view();
        assert_eq!(current, Some(0), "the mapped list's position");
    }

    #[test]
    fn on_search_step_lands_both_panes_on_the_result_page()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        // Two distinct page heights, so the tops are not equal.
        app.prepare_pages(&[(1224, 1224), (1584, 1584)]);
        app.prepare_thumbnails(&[(306, 396), (306, 396)]);
        app.toggle_search();
        type_query(&mut app, "Provoli fixture");

        // Both matches are on distinct pages; step to the second. The
        // left pane shows the previews, so both panes land (task 069).
        let (main_top, left_top) = app.on_search_step(true).expect("steps to a match");
        assert_eq!(main_top, 1224.0 + PAGE_SPACING as f32);
        assert_eq!(
            left_top,
            Some(396.0 + THUMBNAIL_NUMBER_GAP + THUMBNAIL_NUMBER_HEIGHT + THUMBNAIL_SPACING as f32)
        );
        // The jump is remembered, so a scroll report naming the same
        // page produces no resync command.
        assert!(
            app.on_scrolled(Pane::Main, main_top + 5.0, 500.0)
                .sync()
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn on_search_step_closed_is_a_noop() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.prepare_pages(&[(1224, 1584), (1224, 1584)]);
        app.prepare_thumbnails(&[(306, 396), (306, 396)]);

        assert!(app.on_search_step(true).is_none());
        assert!(app.on_search_step(false).is_none());
        Ok(())
    }

    #[test]
    fn has_page_tracks_state() {
        let mut app = App::new();
        assert!(!app.has_page());
        // A pending slot reserves space but is not a shown page.
        app.prepare_pages(&[(2, 2)]);
        assert!(!app.has_page());
        app.complete_page(0, dummy_page());
        assert!(app.has_page());
    }

    #[test]
    fn complete_page_ignores_out_of_range() {
        let mut app = App::new();
        app.complete_page(0, dummy_page());
        assert!(!app.has_page());
    }

    #[test]
    fn has_thumbnail_tracks_state() {
        let mut app = App::new();
        assert!(!app.has_thumbnail());
        // A pending slot reserves space but is not a shown thumbnail.
        app.prepare_thumbnails(&[(2, 2)]);
        assert!(!app.has_thumbnail());
        app.complete_thumbnail(0, dummy_page());
        assert!(app.has_thumbnail());
    }

    #[test]
    fn complete_thumbnail_ignores_out_of_range() {
        let mut app = App::new();
        app.complete_thumbnail(0, dummy_page());
        assert!(!app.has_thumbnail());
    }

    /// An app with two pages in both panes: main 100/200 px, left 30/60 px,
    /// so the page tops are [0, 110] in the main pane and [0, 56] in the
    /// left pane (spacing 10, the left entries 46 px tall: the thumbnail
    /// plus the 16 px page-number line, task 061).
    fn two_page_app() -> App {
        let mut app = App::new();
        app.prepare_pages(&[(100, 100), (200, 200)]);
        app.prepare_thumbnails(&[(10, 30), (10, 60)]);
        app
    }

    #[test]
    fn page_tops_accumulate_heights_and_spacing() {
        let app = two_page_app();
        assert_eq!(app.page_tops(Pane::Main), vec![0.0, 110.0]);
        assert_eq!(app.page_tops(Pane::Left), vec![0.0, 56.0]);
    }

    #[test]
    fn page_tops_without_pages() {
        let app = App::new();
        assert!(app.page_tops(Pane::Main).is_empty());
    }

    #[test]
    fn page_at_offset_names_the_top_page() {
        let app = two_page_app();
        assert_eq!(app.page_at_offset(Pane::Main, 0.0), Some(0));
        assert_eq!(app.page_at_offset(Pane::Main, 108.0), Some(0));
        assert_eq!(app.page_at_offset(Pane::Main, 110.0), Some(1));
        assert_eq!(app.page_at_offset(Pane::Main, 999.0), Some(1));
    }

    #[test]
    fn page_at_offset_ignores_subpixel_drift() {
        let app = two_page_app();
        // A commanded scroll can settle up to a pixel short of the target.
        assert_eq!(app.page_at_offset(Pane::Main, 109.0), Some(1));
        assert_eq!(app.page_at_offset(Pane::Main, 109.5), Some(1));
    }

    #[test]
    fn page_at_offset_without_pages() {
        let app = App::new();
        assert_eq!(app.page_at_offset(Pane::Main, 0.0), None);
    }

    /// An app with the ten-page fixture loaded in both panes: main pages
    /// 1224x1584, thumbnails 306x396, spacing 10 — page tops [0, 1594,
    /// ...] in the main pane and [0, 422, ...] in the left pane (its
    /// entries are 412 px tall: the thumbnail plus the 16 px page-number
    /// line, task 061 — 422 px apart, spacing included).
    fn ten_page_app() -> Result<App, crate::core::open::OpenError> {
        let path = fixture_path("many-pages.pdf");
        let document = crate::core::open::open_document(&path)?;
        let mut app = App::new();
        app.load(Arc::new(document), &path);
        Ok(app)
    }

    #[test]
    fn visible_pages_names_the_pages_crossing_the_viewport()
    -> Result<(), crate::core::open::OpenError> {
        let app = ten_page_app()?;
        assert_eq!(
            app.visible_pages(Pane::Main, 0.0, Some(100.0)),
            Some((0, 0))
        );
        // A viewport crossing the fifth page's top names pages 4 and 5.
        assert_eq!(
            app.visible_pages(Pane::Main, 4.0 * 1594.0 + 1500.0, Some(100.0)),
            Some((4, 5))
        );
        assert_eq!(
            app.visible_pages(Pane::Main, 9.0 * 1594.0, Some(100.0)),
            Some((9, 9))
        );
        // Past the content: nothing is visible there.
        assert_eq!(
            app.visible_pages(Pane::Main, 10.0 * 1594.0, Some(100.0)),
            None
        );
        // The left pane's entries are 412 px tall, tops 422 px apart
        // (spacing included).
        assert_eq!(
            app.visible_pages(Pane::Left, 1.0 * 422.0, Some(100.0)),
            Some((1, 1))
        );
        Ok(())
    }

    #[test]
    fn request_rendering_at_the_top_requests_the_first_pages()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // Page one is visible; the render buffer reaches two pages on
        // each side, clamped at the document's start — and the two
        // panes' requests are independent.
        assert_eq!(
            app.request_rendering(Pane::Main, 0.0, Some(100.0)),
            vec![0, 1, 2]
        );
        assert_eq!(
            app.request_rendering(Pane::Left, 0.0, Some(100.0)),
            vec![0, 1, 2]
        );
        Ok(())
    }

    #[test]
    fn request_rendering_clamps_at_the_document_end() -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // Page ten is visible; the buffer reaches two pages up, but the
        // document has no pages past the last.
        assert_eq!(
            app.request_rendering(Pane::Main, 9.0 * 1594.0, Some(100.0)),
            vec![9, 8, 7]
        );
        Ok(())
    }

    #[test]
    fn request_rendering_in_the_middle_nearest_first() -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // Page five is visible; the buffer pages follow, nearest to the
        // viewport first, ties in document order.
        assert_eq!(
            app.request_rendering(Pane::Main, 5.0 * 1594.0, Some(100.0)),
            vec![5, 4, 6, 3, 7]
        );
        Ok(())
    }

    #[test]
    fn request_rendering_spans_the_pages_the_viewport_crosses()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // The viewport crosses page five's top: pages 4 and 5 are
        // visible, the buffer reaches down to 2 and up to 7.
        assert_eq!(
            app.request_rendering(Pane::Main, 4.0 * 1594.0 + 1500.0, Some(100.0)),
            vec![4, 5, 3, 6, 2, 7]
        );
        Ok(())
    }

    #[test]
    fn request_rendering_without_viewport_height_names_just_the_page_at_offset()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // The boot request: the height is unknown while the panes have
        // not reported, so the viewport holds the page at the offset.
        assert_eq!(
            app.request_rendering(Pane::Main, 5.0 * 1594.0, None),
            vec![5, 4, 6, 3, 7]
        );
        Ok(())
    }

    #[test]
    fn request_rendering_dedupes_repeated_reports() -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        app.request_rendering(Pane::Main, 0.0, Some(100.0));
        // The same report again names nothing new — the dedupe of
        // in-flight requests.
        assert!(
            app.request_rendering(Pane::Main, 0.0, Some(100.0))
                .is_empty()
        );
        // A viewport overlapping the requested range but adding page
        // three asks for that page only.
        assert_eq!(
            app.request_rendering(Pane::Main, 1.0 * 1594.0, Some(100.0)),
            vec![3]
        );
        Ok(())
    }

    #[test]
    fn request_rendering_without_pages_or_past_the_content()
    -> Result<(), crate::core::open::OpenError> {
        let mut empty = App::new();
        assert!(
            empty
                .request_rendering(Pane::Main, 0.0, Some(100.0))
                .is_empty()
        );
        let mut app = ten_page_app()?;
        assert!(
            app.request_rendering(Pane::Main, 10.0 * 1594.0, Some(100.0))
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn evict_drops_offscreen_pages() -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // The whole document has been through the viewports: every page
        // and thumbnail of both panes is rendered.
        for index in 0..10 {
            app.complete_page(index, dummy_page());
            app.complete_thumbnail(index, dummy_page());
        }
        // The viewports settle on the last page: the keep window is the
        // visible page plus the eviction buffer on each side, clamped at
        // the document's end — pages 4 to 9 in both panes.
        app.on_scrolled(Pane::Main, 9.0 * 1594.0, 100.0);
        // The left report records the thumbnails' offset (task 069):
        // the eviction's keep window is anchored there.
        app.on_scrolled(Pane::Left, 9.0 * 422.0, 100.0);
        app.evict_offscreen();
        for index in 0..10 {
            // Pages 4 to 9: the last page (9) plus the eviction buffer
            // on each side.
            let kept = index >= 9 - EVICTION_BUFFER;
            assert_eq!(app.pages[index].image.is_some(), kept, "main page {index}");
            assert_eq!(
                app.thumbnails[index].image.is_some(),
                kept,
                "thumbnail {index}"
            );
        }
        // The evicted pages are un-requested: scrolling back to the top
        // requests them again.
        let (_, render, _) = app.on_scrolled(Pane::Main, 0.0, 100.0).into_parts();
        assert_eq!(render, vec![0, 1, 2]);
        Ok(())
    }

    /// A render that lands after the user scrolled past its page is
    /// dropped on arrival (task 057's render arms): the arm stores the
    /// image, then evicts what the viewports left behind — the page
    /// returns to the pending placeholder, un-requested; scrolling back
    /// requests it again.
    #[test]
    fn evict_drops_a_render_that_arrives_past_the_keep_window()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // Page 0's render is in flight while the viewport is at the
        // top...
        app.request_rendering(Pane::Main, 0.0, Some(100.0));
        // ...then the viewport settles on the last page, and the
        // report's eviction runs: page 0 is not rendered yet, so it
        // survives with its request (eviction only drops rendered
        // pages).
        app.on_scrolled(Pane::Main, 9.0 * 1594.0, 100.0);
        app.evict_offscreen();
        assert!(
            app.requested_pages.contains(&0),
            "the in-flight page stays requested"
        );
        // The in-flight render now lands: the `PageRendered` arm stores
        // it...
        app.complete_page(0, dummy_page());
        // ...and evicts what the viewports left behind, dropping the
        // just-arrived image.
        app.evict_offscreen();
        assert!(
            app.pages[0].image.is_none(),
            "the late render is dropped on arrival"
        );
        assert!(
            !app.requested_pages.contains(&0),
            "the dropped page is un-requested"
        );
        // Scrolling back to the top requests the page again.
        let (_, render, _) = app.on_scrolled(Pane::Main, 0.0, 100.0).into_parts();
        assert_eq!(render, vec![0]);
        Ok(())
    }

    #[test]
    fn evict_keeps_the_window() -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        // Every main-pane page is rendered...
        for index in 0..10 {
            app.complete_page(index, dummy_page());
        }
        // ...and the viewport settles on page four: the keep window
        // reaches five pages on each side, so only the last page falls
        // outside it.
        app.on_scrolled(Pane::Main, 3.0 * 1594.0, 100.0);
        app.evict_offscreen();
        assert_eq!(
            app.pages_rendered(),
            9,
            "the keep window (pages 0 to 8) is never evicted"
        );
        assert!(app.pages[9].image.is_none(), "the far page is evicted");
        // The kept pages stay requested: the same report asks for
        // nothing.
        let (_, render, _) = app
            .on_scrolled(Pane::Main, 3.0 * 1594.0, 100.0)
            .into_parts();
        assert!(render.is_empty(), "the keep window is already requested");
        Ok(())
    }

    #[test]
    fn evict_clamps_a_stale_offset_when_the_pane_stops_overflowing()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        for index in 0..10 {
            app.complete_page(index, dummy_page());
        }
        // The viewport settled on the last page in a short window...
        app.on_scrolled(Pane::Main, 9.0 * 1594.0, 100.0);
        // ...then a resize made the content fit the viewport: iced
        // clamps the pane to the top and reports nothing for a
        // non-overflowing scrollable, so the offset stays stale. The
        // clamp must pull the keep window back over the on-screen
        // pages.
        app.main_viewport = Some(20_000.0);
        app.evict_offscreen();
        assert_eq!(
            app.pages_rendered(),
            10,
            "a stale offset must not evict the on-screen pages"
        );
        Ok(())
    }

    #[test]
    fn evict_skips_the_thumbnails_in_bookmarks_and_outline_modes()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = ten_page_app()?;
        for index in 0..10 {
            app.complete_thumbnail(index, dummy_page());
        }
        // The list's offset (in the list's own space) falls within the
        // thumbnails' content: were the left pane evicted, the keep
        // window anchored there would drop the thumbnails far from it.
        // The mode guard — not the offset — is what keeps them all,
        // regardless of the viewport's state (task 069: both
        // non-preview modes keep the thumbnails).
        for mode in [LeftMode::Bookmarks, LeftMode::Outline] {
            app.left_mode = mode;
            app.note_left_offset(mode, 9.0 * 422.0);
            app.evict_offscreen();
            assert_eq!(
                app.thumbnails_rendered(),
                10,
                "no thumbnail is evicted in {mode:?} mode"
            );
        }
        Ok(())
    }

    #[test]
    fn on_scrolled_main_to_left() {
        let mut app = two_page_app();
        let (pane, offset) = app
            .on_scrolled(Pane::Main, 150.0, 500.0)
            .sync()
            .expect("page changed");
        assert_eq!(pane, Pane::Left);
        assert_eq!(offset, 56.0);
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_scrolled_left_to_main() {
        let mut app = two_page_app();
        let (pane, offset) = app
            .on_scrolled(Pane::Left, 60.0, 500.0)
            .sync()
            .expect("page changed");
        assert_eq!(pane, Pane::Main);
        assert_eq!(offset, 110.0);
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_scrolled_same_page_does_not_rescroll() {
        let mut app = two_page_app();
        // The main pane moves to page 2; the left pane is commanded to its top.
        assert!(app.on_scrolled(Pane::Main, 150.0, 500.0).sync().is_some());
        // The left pane lands on page 2 and reports it: no further command.
        assert!(app.on_scrolled(Pane::Left, 56.0, 500.0).sync().is_none());
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_scrolled_same_page_at_top_does_not_rescroll() {
        let mut app = two_page_app();
        // Both panes start on page 1; scrolling the main pane within it is a no-op.
        assert!(app.on_scrolled(Pane::Main, 50.0, 500.0).sync().is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_scrolled_without_pages() {
        let mut app = App::new();
        assert!(app.on_scrolled(Pane::Main, 0.0, 500.0).sync().is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_scrolled_in_the_other_modes_does_not_sync() {
        // In every non-preview mode the left scrollable holds content
        // whose offset has no page meaning (task 069): left-pane reports
        // must not move the main pane or update the current page, and
        // main-pane reports remember their top page (task 019 recenters
        // the previews on it) without commanding the left pane.
        for mode in [LeftMode::Bookmarks, LeftMode::Outline] {
            let mut app = two_page_app();
            let _ = app.set_left_mode(mode);
            assert!(app.on_scrolled(Pane::Left, 50.0, 500.0).sync().is_none());
            assert_eq!(app.current_page, 0);
            assert!(app.on_scrolled(Pane::Main, 150.0, 500.0).sync().is_none());
            assert_eq!(app.current_page, 1);
            // Switching back to previews centers the current page: its
            // thumbnail top is 56, its height 60, the left viewport 500
            // (the report above) — but the whole list (142) is shorter
            // than the viewport, so the centering clamps to the top of
            // the content.
            let (id, offset) = app
                .set_left_mode(LeftMode::Pages)
                .expect("switches back to pages");
            assert_eq!((id, offset), (LeftMode::Pages.id(), 0.0));
        }
    }

    #[test]
    fn on_thumbnail_click_returns_main_page_top() {
        let mut app = two_page_app();
        let (pane, offset) = app.on_thumbnail_click(1).expect("page exists");
        assert_eq!(pane, Pane::Main);
        assert_eq!(offset, 110.0);
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_thumbnail_click_first_page_returns_top() {
        let mut app = two_page_app();
        let (pane, offset) = app.on_thumbnail_click(0).expect("page exists");
        assert_eq!(pane, Pane::Main);
        assert_eq!(offset, 0.0);
    }

    #[test]
    fn on_thumbnail_click_out_of_range_is_a_noop() {
        let mut app = two_page_app();
        assert!(app.on_thumbnail_click(5).is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_thumbnail_click_without_pages() {
        let mut app = App::new();
        assert!(app.on_thumbnail_click(0).is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_thumbnail_click_after_scroll_keeps_sync_loop_free() {
        let mut app = two_page_app();
        // The user scrolled the main pane to page 2; the left pane was commanded.
        assert!(app.on_scrolled(Pane::Main, 150.0, 500.0).sync().is_some());
        // Clicking the first thumbnail commands the main pane back to the top.
        let (pane, offset) = app.on_thumbnail_click(0).expect("page exists");
        assert_eq!((pane, offset), (Pane::Main, 0.0));
        assert_eq!(app.current_page, 0);
        // The main pane lands on page 1 and reports it: no further command.
        assert!(app.on_scrolled(Pane::Main, 0.0, 500.0).sync().is_none());
    }

    /// An app with three pages in both panes, each 60 px tall (spacing 10):
    /// the page tops are [0, 70, 140] in the main pane, and [0, 86, 172]
    /// in the left pane — its entries are 76 px tall (task 061: the
    /// thumbnail plus the 16 px page-number line).
    fn three_page_app() -> App {
        let mut app = App::new();
        app.prepare_pages(&[(100, 60); 3]);
        app.prepare_thumbnails(&[(10, 60); 3]);
        app
    }

    #[test]
    fn set_left_mode_back_to_pages_centers_the_middle_page() {
        let mut app = three_page_app();
        // The main report names the middle page; the left report names
        // the left viewport the recenter clamps against (task 069: each
        // pane's viewport comes from its own reports).
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some());
        assert_eq!(app.current_page, 1);
        let (id, offset) = app
            .set_left_mode(LeftMode::Bookmarks)
            .expect("switches to bookmarks");
        assert_eq!((id, offset), (LeftMode::Bookmarks.id(), 0.0));
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        // Top 86, height 60, left viewport 100: 86 - (100 - 60) / 2.
        assert_eq!((id, offset), (LeftMode::Pages.id(), 66.0));
    }

    #[test]
    fn set_left_mode_back_to_pages_first_page_clamps_at_the_top() {
        let mut app = three_page_app();
        app.on_scrolled(Pane::Main, 5.0, 100.0);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        // 0 - (100 - 60) / 2 overscrolls: pre-clamped to 0, the very
        // offset iced would settle on, so the list lands at the top.
        assert_eq!((id, offset), (LeftMode::Pages.id(), 0.0));
    }

    #[test]
    fn set_left_mode_back_to_pages_last_page_clamps_at_the_end() {
        let mut app = three_page_app();
        app.on_scrolled(Pane::Main, 145.0, 100.0);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        // 172 - (100 - 60) / 2 overscrolls: pre-clamped to content -
        // viewport (3 * 76 + 2 * 10 - 100), the very offset iced would
        // settle on, so the list lands at the bottom.
        assert_eq!((id, offset), (LeftMode::Pages.id(), 148.0));
    }

    #[test]
    fn set_left_mode_back_to_pages_without_scroll_falls_back_to_the_page_top() {
        let mut app = three_page_app();
        // No left report, so the left viewport height is unknown:
        // centering falls back to the page's top.
        app.on_thumbnail_click(2);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        assert_eq!((id, offset), (LeftMode::Pages.id(), 172.0));
    }

    #[test]
    fn recenter_confirmation_report_does_not_desync() {
        let mut app = three_page_app();
        // The user scrolled the main pane to the middle page.
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some());
        assert_eq!(app.current_page, 1);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        // The bookmarks scrollable reports its viewport (task 069: the
        // recenter clamps against the left pane's own viewport).
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        assert_eq!((id, offset), (LeftMode::Pages.id(), 66.0));
        // The command settles and iced reports the new viewport on the
        // next redraw. The centered offset (50) names page 0 at the top,
        // but it is the recenter's own confirmation, not a user scroll:
        // no resync command, and the current page is kept.
        assert!(app.on_scrolled(Pane::Left, offset, 100.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        // A real user scroll afterwards still syncs the panes.
        let (pane, offset) = app
            .on_scrolled(Pane::Left, 175.0, 100.0)
            .sync()
            .expect("page 3 at the top");
        assert_eq!((pane, offset), (Pane::Main, 140.0));
        assert_eq!(app.current_page, 2);
    }

    #[test]
    fn recenter_confirmation_clamped_at_the_top_is_a_noop() {
        let mut app = three_page_app();
        // Scrolling the main pane within page 1: no page change, but the
        // viewport height is learned.
        assert!(app.on_scrolled(Pane::Main, 5.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 0);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        // The bookmarks scrollable reports the left viewport (task 069).
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        // Centering page 0 overscrolls: 0 - (100 - 60) / 2, pre-clamped
        // to the top. The pane is already at the top, so the command
        // moves it nowhere, reports nothing, and marks nothing.
        assert_eq!((id, offset), (LeftMode::Pages.id(), 0.0));
        // The pane's report of its position names the current page: no
        // resync.
        assert!(app.on_scrolled(Pane::Left, 0.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn recenter_confirmation_clamped_at_the_end_matches_the_command() {
        let mut app = three_page_app();
        // The user scrolled the left pane to page 2 (top 86) and the
        // main pane to page 3.
        assert!(app.on_scrolled(Pane::Left, 86.0, 100.0).sync().is_some());
        assert!(app.on_scrolled(Pane::Main, 145.0, 100.0).sync().is_some());
        assert_eq!(app.current_page, 2);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        // The bookmarks scrollable reports the left viewport (task 069).
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        // Centering page 3 overscrolls: 172 - (100 - 60) / 2 = 152,
        // pre-clamped to content - viewport (248 - 100): the pane
        // settles there and reports it.
        assert_eq!((id, offset), (LeftMode::Pages.id(), 148.0));
        // The confirmation matches the pre-clamped command: swallowed,
        // the current page kept, the mark dropped.
        assert!(app.on_scrolled(Pane::Left, 148.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 2);
        // A real user scroll afterwards still syncs the panes.
        assert!(app.on_scrolled(Pane::Left, 5.0, 100.0).sync().is_some());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn stale_left_report_before_confirmation_keeps_the_mark() {
        let mut app = three_page_app();
        // The user scrolled the main pane to the middle page; the left
        // pane was commanded to the page's top (86).
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some());
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        // The bookmarks scrollable reports the left viewport (task 069).
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (_, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        assert_eq!(offset, 66.0);
        // A report of the pane's position from before the recenter
        // command landed: neither a user scroll nor the confirmation —
        // ignored, the mark kept, the page kept.
        assert!(app.on_scrolled(Pane::Left, 86.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        // The confirmation arrives at the commanded offset: swallowed,
        // the mark dropped.
        assert!(app.on_scrolled(Pane::Left, offset, 100.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        // A real user scroll afterwards still syncs the panes.
        assert!(app.on_scrolled(Pane::Left, 175.0, 100.0).sync().is_some());
        assert_eq!(app.current_page, 2);
    }

    #[test]
    fn main_scroll_supersedes_the_pending_recenter() {
        let mut app = three_page_app();
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some()); // page 2
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        // The bookmarks scrollable reports the left viewport (task 069).
        app.on_scrolled(Pane::Left, 50.0, 100.0);
        let (_, recenter) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        assert_eq!(recenter, 66.0);
        // Before the recenter lands, the user scrolls the main pane to
        // page 3: the sync command supersedes the recenter, and the pane
        // settles at the sync target — 172 overscrolls, so iced clamps it
        // to content - viewport (248 - 100) and settles there.
        let (_, sync) = app
            .on_scrolled(Pane::Main, 145.0, 100.0)
            .sync()
            .expect("page 3 in the main pane");
        assert_eq!(sync, 172.0);
        // The confirmation at the settled offset is the command's own
        // report: swallowed, the page kept, the mark dropped — the
        // superseded recenter cannot stick it.
        assert!(app.on_scrolled(Pane::Left, 148.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 2);
        // A real user scroll afterwards still syncs the panes.
        let (_, offset) = app
            .on_scrolled(Pane::Left, 5.0, 100.0)
            .sync()
            .expect("page 1 in the left pane");
        assert_eq!((offset, app.current_page), (0.0, 0));
    }

    #[test]
    fn no_mark_while_the_pane_is_already_centered() {
        let mut app = App::new();
        // A viewport as tall as the thumbnails (60): centering a page is
        // just its top.
        app.prepare_pages(&[(100, 60); 3]);
        app.prepare_thumbnails(&[(10, 60); 3]);
        // The panes settle on the middle page: the left pane reports its
        // sync target, which drops the sync's mark.
        assert!(app.on_scrolled(Pane::Main, 75.0, 60.0).sync().is_some());
        assert!(app.on_scrolled(Pane::Left, 86.0, 60.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        let (id, offset) = app
            .set_left_mode(LeftMode::Pages)
            .expect("switches back to pages");
        // The command (86) leaves the pane where it is (the left
        // viewport, 60, came from the left report above): no move, no
        // confirmation, so no mark.
        assert_eq!((id, offset), (LeftMode::Pages.id(), 86.0));
        // The user's next scroll is still processed, not swallowed.
        let (_, offset) = app
            .on_scrolled(Pane::Left, 175.0, 60.0)
            .sync()
            .expect("page 3 in the left pane");
        assert_eq!((offset, app.current_page), (140.0, 2));
    }

    #[test]
    fn sync_command_past_the_end_confirms_at_the_settled_offset() {
        let mut app = three_page_app();
        // The left report settles the left viewport the mark's clamp
        // uses (task 069: each pane's viewport comes from its own
        // reports).
        app.on_scrolled(Pane::Left, 0.0, 100.0);
        // The user scrolls the main pane to the last page: the left
        // pane is commanded to the last thumbnail's top (172), which
        // overscrolls the scrollable's range (content - viewport:
        // 248 - 100).
        let (_, sync) = app
            .on_scrolled(Pane::Main, 145.0, 100.0)
            .sync()
            .expect("last page in the main pane");
        assert_eq!(sync, 172.0);
        // iced clamps the command to 148 and settles there. The mark
        // stores that settled offset, so the confirmation matches it:
        // swallowed, the page kept, the mark dropped.
        assert!(app.on_scrolled(Pane::Left, 148.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 2);
        // The mark is gone: a real user scroll still syncs the panes.
        let (_, offset) = app
            .on_scrolled(Pane::Left, 5.0, 100.0)
            .sync()
            .expect("page 1 in the left pane");
        assert_eq!((offset, app.current_page), (0.0, 0));
    }

    #[test]
    fn left_content_change_drops_the_pending_mark() {
        let mut app = three_page_app();
        // The left report settles the left viewport the mark is computed
        // with (task 069: each pane's viewport comes from its own
        // reports).
        app.on_scrolled(Pane::Left, 0.0, 100.0);
        // The user scrolls to the middle page: the left pane is
        // commanded to the page's top (86).
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some());
        // A new document replaces the left content before the command
        // confirms: the mark's premise — the old geometry — is gone.
        app.prepare_pages(&[(100, 60); 2]);
        app.prepare_thumbnails(&[(10, 60); 2]);
        // The pane settles at the new range's end (content - viewport:
        // 162 - 100) and reports it: with the dropped mark it names the
        // current page and is a no-op.
        assert!(app.on_scrolled(Pane::Left, 62.0, 100.0).sync().is_none());
        // A real user scroll still syncs the panes; a mark left behind
        // by the old document would have swallowed it.
        let (_, offset) = app
            .on_scrolled(Pane::Left, 90.0, 100.0)
            .sync()
            .expect("page 2 in the left pane");
        assert_eq!((offset, app.current_page), (70.0, 1));
    }

    #[test]
    fn content_change_report_at_a_static_pane_is_ignored() {
        let mut app = three_page_app();
        // The panes settle on the middle page: the left pane is
        // commanded to the page's top (86), and its confirmation is
        // swallowed.
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some());
        assert!(app.on_scrolled(Pane::Left, 86.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        // Switching to bookmarks commands its scrollable to its
        // remembered offset (0 while it has not reported, task 069),
        // and the bookmarks scrollable enters the tree at the top and
        // reports its position: the pane's own report, not a user
        // scroll: ignored, the page kept.
        let (id, offset) = app
            .set_left_mode(LeftMode::Bookmarks)
            .expect("to bookmarks");
        assert_eq!((id, offset), (LeftMode::Bookmarks.id(), 0.0));
        assert!(app.on_scrolled(Pane::Left, 0.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        // Switching back to pages recenters the previews on the middle
        // page: the left pane settles at the centered offset (66),
        // which names the page above it — the recenter's confirmation,
        // swallowed, the page kept.
        let (id, offset) = app.set_left_mode(LeftMode::Pages).expect("back to pages");
        assert_eq!((id, offset), (LeftMode::Pages.id(), 66.0));
        assert!(app.on_scrolled(Pane::Left, 66.0, 100.0).sync().is_none());
        assert_eq!(app.current_page, 1);
        // A real user scroll is still processed, not swallowed.
        let (_, offset) = app
            .on_scrolled(Pane::Left, 5.0, 100.0)
            .sync()
            .expect("page 1 in the left pane");
        assert_eq!((offset, app.current_page), (0.0, 0));
    }

    #[test]
    fn viewport_change_drops_the_pending_mark() {
        let mut app = three_page_app();
        // The left report settles the left viewport the mark is computed
        // with (task 069: each pane's viewport comes from its own
        // reports).
        app.on_scrolled(Pane::Left, 0.0, 100.0);
        // The user scrolls the main pane to the middle page: the left
        // pane is commanded to the page's top (86), marked with the
        // current viewport (100).
        assert!(app.on_scrolled(Pane::Main, 75.0, 100.0).sync().is_some());
        // The window grows taller before the command settles: the
        // scrollable's range shrinks (content - viewport: 248 - 200),
        // so the command settles at 48, not 86, and the report carries
        // the new viewport. The mark was computed with the old one:
        // drop it and process the report normally.
        assert!(app.on_scrolled(Pane::Left, 48.0, 200.0).sync().is_some());
        // The report names the page at the top (page 1): the main pane
        // is re-synced to it — one self-healing resync.
        assert_eq!(app.current_page, 0);
        // The mark is gone: the user's next scroll is still processed.
        let (_, offset) = app
            .on_scrolled(Pane::Left, 90.0, 200.0)
            .sync()
            .expect("page 2 in the left pane");
        assert_eq!((offset, app.current_page), (70.0, 1));
    }

    #[test]
    fn set_left_mode_to_other_modes_restores_their_remembered_offsets() {
        let mut app = three_page_app();
        // Each mode keeps its own offset in its own content's space
        // (task 069): the outline settles mid-list...
        let _ = app.set_left_mode(LeftMode::Outline);
        app.on_scrolled(Pane::Left, 300.0, 100.0);
        // ...the previews settle on page 2...
        let _ = app.set_left_mode(LeftMode::Pages);
        assert!(app.on_scrolled(Pane::Left, 86.0, 100.0).sync().is_some());
        // ...and the bookmarks settle a little in.
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        app.on_scrolled(Pane::Left, 40.0, 100.0);
        // Back to the outline: its remembered offset, not the
        // bookmarks' or the previews'.
        let (id, offset) = app.set_left_mode(LeftMode::Outline).expect("to outline");
        assert_eq!((id, offset), (LeftMode::Outline.id(), 300.0));
        // Back to the bookmarks: their own, not the outline's.
        let (id, offset) = app
            .set_left_mode(LeftMode::Bookmarks)
            .expect("to bookmarks");
        assert_eq!((id, offset), (LeftMode::Bookmarks.id(), 40.0));
        // Back to the previews: the task-019 recenter on the current
        // page (1), not a remembered position.
        let (id, offset) = app.set_left_mode(LeftMode::Pages).expect("to pages");
        assert_eq!((id, offset), (LeftMode::Pages.id(), 66.0));
    }

    /// An app with the many-pages fixture loaded, for the zoom tests.
    fn many_pages_app() -> Result<App, crate::core::open::OpenError> {
        let path = fixture_path("many-pages.pdf");
        let mut app = App::new();
        app.load(Arc::new(crate::core::open::open_document(&path)?), &path);
        Ok(app)
    }

    #[test]
    fn set_zoom_without_a_document_is_a_noop() {
        let mut app = App::new();
        assert!(app.set_zoom(Zoom::In).is_none());
        assert_eq!(app.zoom(), DEFAULT_ZOOM, "the scale never moved");
    }

    #[test]
    fn set_zoom_steps_and_clamps() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        // Up: 2.0 reaches the top clamp in eight steps, and the ninth
        // step moves nothing.
        for _ in 0..8 {
            assert!(app.set_zoom(Zoom::In).is_some());
        }
        assert_eq!(app.zoom(), MAX_ZOOM);
        assert!(app.set_zoom(Zoom::In).is_none());
        // 100%: the reset lands exactly on 1.0 — the step size divides
        // the range — and a second one moves nothing.
        assert!(app.set_zoom(Zoom::Reset).is_some());
        assert_eq!(app.zoom(), ZOOM_RESET);
        assert!(app.set_zoom(Zoom::Reset).is_none());
        // Down: two steps from 1.0 reach the bottom clamp, and the third
        // step moves nothing.
        assert!(app.set_zoom(Zoom::Out).is_some());
        assert_eq!(app.zoom(), 0.75);
        assert!(app.set_zoom(Zoom::Out).is_some());
        assert_eq!(app.zoom(), MIN_ZOOM);
        assert!(app.set_zoom(Zoom::Out).is_none());
        Ok(())
    }

    #[test]
    fn set_zoom_keeps_the_current_page_and_reprepares() -> Result<(), crate::core::open::OpenError>
    {
        let mut app = many_pages_app()?;
        // The user scrolled the main pane to the top of page 5 (at the
        // default zoom) with an 800 px viewport: page 5 alone is
        // visible, and the panes synced on it.
        let tops = app.page_tops(Pane::Main);
        let left_tops = app.page_tops(Pane::Left);
        let _ = app.on_scrolled(Pane::Main, tops[5], 800.0);
        assert_eq!(app.current_page(), 5);

        let ZoomRefresh::Document { pages, offset, .. } =
            app.set_zoom(Zoom::Out).expect("the scale moves")
        else {
            panic!("a document is loaded: the zoom refreshes it");
        };

        // The main pages are re-prepared at 1.75: the page height
        // scales, the spacing does not, and the offset names the
        // current page's top — top-aligned, the panes' sync
        // convention.
        assert_eq!(app.zoom(), 1.75);
        assert_eq!(
            app.current_page(),
            5,
            "the synced page survives the re-prepare"
        );
        let scale = app.zoom() / DEFAULT_ZOOM;
        let row = (tops[1] - tops[0] - PAGE_SPACING as f32) * scale + PAGE_SPACING as f32;
        assert_eq!(offset, 5.0 * row);
        assert_eq!(
            app.page_tops(Pane::Main)[1] - app.page_tops(Pane::Main)[0],
            row,
            "the row scales with the zoom"
        );
        // The viewport's range is re-requested, nearest first: the
        // visible page, then its buffer neighbours (5 ± 2).
        assert_eq!(pages, vec![5, 4, 6, 3, 7]);
        // The left pane never zooms: its geometry is untouched.
        assert_eq!(app.page_tops(Pane::Left), left_tops);
        Ok(())
    }

    #[test]
    fn set_zoom_reprepares_even_without_a_report() -> Result<(), crate::core::open::OpenError> {
        // No scroll yet: the viewport height is unknown, so the request
        // names just the page at the offset — still re-requested, since
        // the re-prepare cleared the requested set.
        let mut app = many_pages_app()?;
        let ZoomRefresh::Document { pages, offset, .. } =
            app.set_zoom(Zoom::In).expect("the scale moves")
        else {
            panic!("a document is loaded: the zoom refreshes it");
        };
        assert_eq!(offset, 0.0, "the current page is still the first");
        assert_eq!(pages, vec![0, 1, 2], "the first page plus the buffer");
        Ok(())
    }

    #[test]
    fn load_resets_the_zoom() -> Result<(), crate::core::open::OpenError> {
        let mut app = many_pages_app()?;
        let _ = app.set_zoom(Zoom::In).expect("the scale moves");
        assert_eq!(app.zoom(), 2.25);

        let path = fixture_path("sample.pdf");
        app.load(Arc::new(crate::core::open::open_document(&path)?), &path);
        assert_eq!(
            app.zoom(),
            DEFAULT_ZOOM,
            "a new document without a stored layout starts at the default zoom"
        );
        Ok(())
    }

    /// Task 177: the render scale is the pane's logical scale times the
    /// window's scale factor — the raster density that maps one raster
    /// pixel onto one physical pixel. The factor starts at 1.0 (no
    /// window reported yet), so the render scales start at the logical
    /// ones.
    #[test]
    fn render_scale_multiplies_the_window_scale_factor() -> Result<(), crate::core::open::OpenError>
    {
        let mut app = many_pages_app()?;
        assert_eq!(app.scale_factor(), 1.0, "no window reported yet");
        assert_eq!(app.render_scale(Pane::Main), DEFAULT_ZOOM);
        assert_eq!(app.render_scale(Pane::Left), THUMBNAIL_SCALE);

        // The owner's display runs at 1.25×: the rasters densify, the
        // logical scales do not.
        let _ = app.set_scale_factor(1.25);
        assert_eq!(app.scale_factor(), 1.25);
        assert_eq!(app.render_scale(Pane::Main), DEFAULT_ZOOM * 1.25);
        assert_eq!(app.render_scale(Pane::Left), THUMBNAIL_SCALE * 1.25);
        Ok(())
    }

    /// Task 177: without a document the factor is still recorded — the
    /// window opens before any document renders — and there is nothing
    /// to re-render.
    #[test]
    fn set_scale_factor_without_a_document_records_only() {
        let mut app = App::new();
        assert!(app.set_scale_factor(1.25).is_none());
        assert_eq!(app.scale_factor(), 1.25);
        assert_eq!(app.render_scale(Pane::Main), DEFAULT_ZOOM * 1.25);
    }

    /// Task 177: an unchanged factor is a no-op — the window's `Opened`
    /// query and the compositor's first `Rescaled` can both name the
    /// factor already in place, and a repeat must not re-render.
    #[test]
    fn set_scale_factor_with_the_same_factor_is_a_noop() -> Result<(), crate::core::open::OpenError>
    {
        let mut app = many_pages_app()?;
        assert!(app.set_scale_factor(1.25).is_some());
        assert!(
            app.set_scale_factor(1.25).is_none(),
            "the repeat asks nothing"
        );
        assert_eq!(app.scale_factor(), 1.25);
        Ok(())
    }

    /// Task 177: the factor change re-prepares both panes at the same
    /// logical slot sizes — the layout does not move — keeps the
    /// current page, and re-requests both viewports at the new density.
    #[test]
    fn set_scale_factor_rerenders_both_panes_at_the_same_layout()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = many_pages_app()?;
        let tops = app.page_tops(Pane::Main);
        // The user scrolled the main pane to the top of page 5 with an
        // 800 px viewport: page 5 alone is visible.
        let _ = app.on_scrolled(Pane::Main, tops[5], 800.0);
        assert_eq!(app.current_page(), 5);

        let DensityRefresh::Document {
            main: main_pages,
            left: left_pages,
            ..
        } = app
            .set_scale_factor(2.0)
            .expect("the factor moves, the document is loaded")
        else {
            panic!("a document is loaded: the factor refreshes it");
        };

        assert_eq!(app.scale_factor(), 2.0);
        assert_eq!(
            app.current_page(),
            5,
            "the synced page survives the re-prepare"
        );
        assert_eq!(
            app.page_tops(Pane::Main)[1] - app.page_tops(Pane::Main)[0],
            tops[1] - tops[0],
            "the slots keep their logical sizes: the layout does not move"
        );
        // The main viewport's range is re-requested, nearest first: the
        // visible page, then its buffer neighbours (5 ± 2) — the zoom's
        // convention.
        assert_eq!(main_pages, vec![5, 4, 6, 3, 7]);
        // The left pane re-renders its previews too: it never reported
        // (its sync is in flight), so its last-known position is the
        // top — the previews at the top, plus the buffer.
        assert_eq!(left_pages, vec![0, 1, 2]);
        Ok(())
    }

    /// Task 177: the left pane in the Bookmarks mode is in that
    /// content's space, not the previews' — the factor change re-renders
    /// no thumbnails there, as a scroll report requests none.
    #[test]
    fn set_scale_factor_in_the_other_modes_renders_no_thumbnails()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = many_pages_app()?;
        let _ = app.set_left_mode(LeftMode::Bookmarks);
        let DensityRefresh::Document {
            main: main_pages,
            left: left_pages,
            ..
        } = app
            .set_scale_factor(2.0)
            .expect("the factor moves, the document is loaded")
        else {
            panic!("a document is loaded: the factor refreshes it");
        };
        assert!(!main_pages.is_empty(), "the main pane still re-renders");
        assert!(left_pages.is_empty(), "the bookmarks are not previews");
        Ok(())
    }

    /// An app with the book fixture open (both halves — the text seam
    /// for the TOC, the render seam for the pages), for the book's
    /// zoom and density tests.
    fn book_app() -> App {
        book_fixture_app("book.epub")
    }

    /// An app with the named book fixture open (both halves — the text
    /// seam for the TOC, the render seam for the pages).
    fn book_fixture_app(fixture: &str) -> App {
        let path = fixture_path(fixture);
        let book = Arc::new(crate::core::epub::open_book(&path).expect("fixture opens"));
        let source =
            Arc::new(crate::core::pages::BlitzPageSource::open(&path).expect("fixture opens"));
        let mut app = App::new();
        app.load_book(book, &path, source);
        app
    }

    /// Task 185: the book's zoom — the chapter's page count is
    /// scale-invariant, so the re-prepare only resizes the slots: the
    /// count holds, the slots grow with the zoom, the current page is
    /// kept, and the viewport is re-requested at the new geometry.
    #[test]
    fn set_zoom_with_a_book_resizes_its_slots() {
        let mut app = book_app();
        let before = (app.pages()[0].width, app.pages()[0].height);
        let ZoomRefresh::Book { pages, offset } = app
            .set_zoom(Zoom::In)
            .expect("a book is open: the zoom refreshes it")
        else {
            panic!("a book is open: the zoom refreshes it");
        };
        let after = (app.pages()[0].width, app.pages()[0].height);
        assert!(
            after.0 > before.0 && after.1 > before.1,
            "the slots grow with the zoom"
        );
        assert_eq!(app.pages().len(), 1, "the page count is scale-invariant");
        assert_eq!(offset, 0.0, "the current page is still the first");
        // The chapter's single page, re-requested: the buffer clamps at
        // the chapter's end (one page — no neighbours).
        assert_eq!(pages, vec![0]);
    }

    /// Task 185: the book's density change — the slots keep their
    /// logical sizes (the layout does not move, like a document's),
    /// the synced page survives, and the main pane's pages re-render at
    /// the new density. The left pane is the TOC: nothing re-rasters.
    #[test]
    fn set_scale_factor_with_a_book_rerenders_at_the_same_layout() {
        let mut app = book_app();
        let before = (app.pages()[0].width, app.pages()[0].height);
        let DensityRefresh::Book { main } = app
            .set_scale_factor(2.0)
            .expect("the factor moves, the book is open")
        else {
            panic!("a book is open: the factor refreshes it");
        };
        let after = (app.pages()[0].width, app.pages()[0].height);
        assert_eq!(
            after, before,
            "the slots keep their logical sizes: the layout does not move"
        );
        assert_eq!(app.current_page(), 0, "the synced page survives");
        assert_eq!(
            main,
            vec![0],
            "the chapter's page re-renders at the new density"
        );
    }

    /// Task 185: a seam that will not paginate (the worker gone — the
    /// seam's contract after a panic) still opens the book: the pane
    /// stays empty — no slots, and a zoom over it asks for no renders.
    #[test]
    fn a_book_whose_chapter_will_not_paginate_opens_empty() {
        // The dead worker: every ask fails the way the seam's does.
        struct DeadSource;
        impl crate::core::pages::PageSource for DeadSource {
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn unit_count(&self) -> Result<usize, crate::core::pages::PageError> {
                Err(crate::core::pages::PageError::Worker("gone".into()))
            }
            fn unit_pages(&self, _unit: usize) -> Result<usize, crate::core::pages::PageError> {
                Err(crate::core::pages::PageError::Worker("gone".into()))
            }
            fn render_page(
                &self,
                _unit: usize,
                _page: usize,
                _scale: f32,
            ) -> Result<crate::core::render::PageImage, crate::core::pages::PageError> {
                Err(crate::core::pages::PageError::Worker("gone".into()))
            }
        }

        let path = fixture_path("book.epub");
        let book = Arc::new(crate::core::epub::open_book(&path).expect("fixture opens"));
        let mut app = App::new();
        app.load_book(book, &path, Arc::new(DeadSource));
        assert!(app.has_book(), "the book opens regardless of the seam");
        assert!(
            app.pages().is_empty(),
            "a chapter that will not paginate prepares no slots"
        );

        // The zoom still lands, but the empty pane asks for no renders.
        let Some(ZoomRefresh::Book { pages, offset }) = app.set_zoom(Zoom::In) else {
            panic!("a book is open: the zoom refreshes it");
        };
        assert!(pages.is_empty(), "the empty pane requests nothing");
        assert_eq!(offset, 0.0);
    }

    /// Task 197: the head growth — a report near the column's top
    /// prepends the previous chapter: the slots join above, the
    /// reader's slot and the render requests shift with them, the
    /// correction command puts the reader's content back where it was,
    /// and the pending mark swallows the pane's own confirmation (and
    /// any report in flight) until it lands.
    #[test]
    fn head_growth_prepends_the_previous_chapter_and_marks_the_correction() {
        let mut app = book_fixture_app("book3.epub");
        // Re-origin to chapter 3: the run is [chapter 2, chapter 3],
        // the reader landed on chapter 3's top.
        assert!(app.select_chapter(2).is_some());
        assert_eq!(app.book_run(), &[(1, 0), (2, 0)]);
        assert_eq!(app.current_page(), 1);
        // The report at the landing, with a viewport the content
        // overflows and the column's top sits within two viewports
        // above (the slots are 2272 px tall at the default zoom).
        let tops = app.page_tops(Pane::Main);
        let landing = tops[1];
        let viewport = 2000.0;
        let (sync, render, correction) =
            app.on_scrolled(Pane::Main, landing, viewport).into_parts();
        // The previous chapter's slots joined above...
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0), (2, 0)],
            "the previous chapter's slots joined above"
        );
        // ...the reader's slot shifted with them (the content moved
        // down with the prepend)...
        assert_eq!(app.current_page(), 2, "the reader's slot shifted with them");
        // ...and the report's sync is skipped: its offset names a page
        // in the pre-prepend geometry.
        assert!(sync.is_none(), "the corrected report does not sync");
        // The correction: the landing plus the prepended chapter's
        // height — one slot's pitch.
        let pitch = crate::core::pages::page_size(app.zoom()).1 as f32 + PAGE_SPACING as f32;
        assert_eq!(
            correction,
            Some(landing + pitch),
            "the correction puts the reader's content back"
        );
        // The prepended page joins the report's render ask.
        assert!(render.contains(&0), "the prepended page renders");
        // A moved report in flight (the correction command has not
        // landed): swallowed — the page never moved.
        app.on_scrolled(Pane::Main, 500.0, viewport);
        assert_eq!(
            app.current_page(),
            2,
            "the in-flight report is swallowed, the mark kept"
        );
        // The correction's confirmation: swallowed — the mark dropped,
        // the reader's page kept.
        let tops = app.page_tops(Pane::Main);
        app.on_scrolled(Pane::Main, tops[2], viewport);
        assert_eq!(
            app.current_page(),
            2,
            "the confirmation is swallowed, the reader's page kept"
        );
        // The mark is gone: a real user scroll is processed again —
        // and the top's report grows nothing (the spine began).
        app.on_scrolled(Pane::Main, 0.0, viewport);
        assert_eq!(app.current_page(), 0, "a real scroll is processed again");
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0), (2, 0)],
            "the head stalls at the first chapter"
        );
    }

    /// Task 200: the head's structural stop latches the stall, the
    /// head's counterpart of the tail's spine-out latch — the field's
    /// doc holds on both stops. Two ways the column's top is the
    /// book's first chapter: grown to it (the prepend reaches chapter
    /// 0) and prepared at it (the origin is chapter 0, no head above
    /// from the start). Either way the latch says so.
    #[test]
    fn the_heads_structural_stop_latches_the_stall() {
        // Grown to it: the run [chapter 1, chapter 2], the report near
        // the top prepends chapter 0 — the column's top is the book's
        // first chapter from there on.
        let mut app = book_fixture_app("book3.epub");
        assert!(app.select_chapter(2).is_some());
        let tops = app.page_tops(Pane::Main);
        app.on_scrolled(Pane::Main, tops[1], 2000.0);
        assert_eq!(
            app.book_run(),
            &[(0, 0), (1, 0), (2, 0)],
            "the prepend reached chapter 0"
        );
        assert!(
            app.book_run_head_stalled,
            "the structural stop latches the head"
        );

        // Prepared at it: the origin is chapter 0 — no head above from
        // the start; the first report near the top asks nothing, and
        // the latch says so.
        let mut app = book_fixture_app("book3.epub");
        app.on_scrolled(Pane::Main, 0.0, 2000.0);
        assert!(
            app.book_run_head_stalled,
            "the prepared-at stop latches the head too"
        );
    }

    /// Task 197: the head stalls when a chapter will not paginate —
    /// the failed chapter's slots do not join, the run keeps its
    /// shape, and the stalled head asks nothing on later reports,
    /// until a new origin re-prepares the run.
    #[test]
    fn head_growth_stalls_when_a_chapter_will_not_paginate() {
        // The seam with one dead chapter: every ask delegates to the
        // real blitz seam, except the first chapter's page count.
        struct FirstChapterDead {
            inner: Arc<crate::core::pages::BlitzPageSource>,
        }
        impl crate::core::pages::PageSource for FirstChapterDead {
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn unit_count(&self) -> Result<usize, crate::core::pages::PageError> {
                self.inner.unit_count()
            }
            fn unit_pages(&self, unit: usize) -> Result<usize, crate::core::pages::PageError> {
                if unit == 0 {
                    Err(crate::core::pages::PageError::Worker("gone".into()))
                } else {
                    self.inner.unit_pages(unit)
                }
            }
            fn render_page(
                &self,
                unit: usize,
                page: usize,
                scale: f32,
            ) -> Result<crate::core::render::PageImage, crate::core::pages::PageError> {
                self.inner.render_page(unit, page, scale)
            }
        }

        let path = fixture_path("book3.epub");
        let book = Arc::new(crate::core::epub::open_book(&path).expect("fixture opens"));
        let source =
            Arc::new(crate::core::pages::BlitzPageSource::open(&path).expect("fixture opens"));
        let mut app = App::new();
        app.load_book(book, &path, Arc::new(FirstChapterDead { inner: source }));
        // Re-origin to chapter 3: the run is [chapter 2, chapter 3] —
        // the dead chapter sits above the head.
        assert!(app.select_chapter(2).is_some());
        assert_eq!(app.book_run(), &[(1, 0), (2, 0)]);
        // The report near the column's top: the head's ask for the
        // previous chapter fails — the run keeps its shape, no
        // correction is due.
        let tops = app.page_tops(Pane::Main);
        let (_, _, correction) = app.on_scrolled(Pane::Main, tops[1], 2000.0).into_parts();
        assert!(correction.is_none(), "the failed prepends correct nothing");
        assert_eq!(app.book_run(), &[(1, 0), (2, 0)], "the run keeps its shape");
        assert!(app.book_run_head_stalled, "the head stalled");
        // The stalled head asks nothing again: a second report near
        // the top grows nothing.
        let tops = app.page_tops(Pane::Main);
        let (_, _, correction) = app.on_scrolled(Pane::Main, tops[1], 2000.0).into_parts();
        assert!(correction.is_none());
        assert_eq!(
            app.book_run(),
            &[(1, 0), (2, 0)],
            "the stalled head stays stalled"
        );
    }

    #[test]
    fn jump_to_page_clamps() {
        let mut app = three_page_app();
        // Below 1 lands on the first page...
        let (main_top, _) = app.jump_to_page(0).expect("a jump lands");
        assert_eq!(main_top, 0.0, "the first page's top");
        assert_eq!(app.current_page, 0);
        // ...and above the total on the last.
        let _ = app.jump_to_page(99).expect("a jump lands");
        assert_eq!(app.current_page, 2, "the last page");
        // In range: the page itself.
        let _ = app.jump_to_page(2).expect("a jump lands");
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn jump_without_document_is_noop() {
        let mut app = App::new();
        assert!(app.jump_to_page(1).is_none(), "nothing to land on");
        assert_eq!(app.current_page, 0, "the page never moved");
    }

    #[test]
    fn jump_to_page_returns_both_pane_tops() {
        let mut app = three_page_app();
        let (main_top, left_top) = app.jump_to_page(2).expect("the middle page");
        // Page 2 (1-based): top 70 in the main pane, top 86 in the left
        // pane (its entries are 16 px taller: the page-number line), the
        // sync convention. The left pane shows the previews, so it
        // lands too (task 069).
        assert_eq!(main_top, 70.0);
        assert_eq!(left_top, Some(86.0));
        assert_eq!(app.current_page, 1, "the panes stay synced on it");
    }

    #[test]
    fn jump_to_page_without_the_previews_lands_only_the_main_pane() {
        let mut app = three_page_app();
        // The left pane shows the outline: a page names no offset in
        // its space, so only the main pane lands (task 069).
        let _ = app.set_left_mode(LeftMode::Outline);
        let (main_top, left_top) = app.jump_to_page(2).expect("the middle page");
        assert_eq!(main_top, 70.0);
        assert_eq!(left_top, None);
        // The outline's remembered position is untouched.
        app.on_scrolled(Pane::Left, 300.0, 100.0);
        let (id, offset) = app
            .set_left_mode(LeftMode::Bookmarks)
            .expect("to bookmarks");
        assert_eq!((id, offset), (LeftMode::Bookmarks.id(), 0.0));
        let (id, offset) = app.set_left_mode(LeftMode::Outline).expect("to outline");
        assert_eq!((id, offset), (LeftMode::Outline.id(), 300.0));
    }

    #[test]
    fn navigation_target_steps_mid_document() {
        let mut app = three_page_app();
        // The middle page (1-based 2): the steps name their neighbors,
        // the jumps the ends.
        app.current_page = 1;
        assert_eq!(app.navigation_target(PageStep::Previous), Some(1));
        assert_eq!(app.navigation_target(PageStep::Next), Some(3));
        assert_eq!(app.navigation_target(PageStep::First), Some(1));
        assert_eq!(app.navigation_target(PageStep::Last), Some(3));
    }

    #[test]
    fn navigation_target_is_none_where_the_step_would_not_move() {
        let mut app = three_page_app();
        // The first page: Page Up and Ctrl+Home would stay put.
        assert_eq!(app.current_page, 0);
        assert_eq!(app.navigation_target(PageStep::Previous), None);
        assert_eq!(app.navigation_target(PageStep::First), None);
        // The last page: Page Down and Ctrl+End would stay put.
        app.current_page = 2;
        assert_eq!(app.navigation_target(PageStep::Next), None);
        assert_eq!(app.navigation_target(PageStep::Last), None);
    }

    #[test]
    fn navigation_target_is_none_without_a_document() {
        let app = App::new();
        for step in [
            PageStep::Previous,
            PageStep::Next,
            PageStep::First,
            PageStep::Last,
        ] {
            assert_eq!(app.navigation_target(step), None, "{step:?}");
        }
    }

    #[test]
    fn parse_jump_page_reads_the_first_number() {
        assert_eq!(parse_jump_page("5"), Some(5));
        assert_eq!(
            parse_jump_page("3 / 42"),
            Some(3),
            "a 'current / total' style string still parses to its page"
        );
        assert_eq!(parse_jump_page("page 12 of 42"), Some(12));
        assert_eq!(parse_jump_page("0"), Some(0));
        assert_eq!(parse_jump_page(""), None);
        assert_eq!(parse_jump_page("no digits"), None);
    }

    #[test]
    fn jump_field_text_is_empty_without_a_document() {
        let app = App::new();
        assert_eq!(app.jump_field_text(), "");
    }

    #[test]
    fn jump_field_text_mirrors_the_scroll_state() {
        // The mirror is the bare current page (task 111): the total is
        // the static suffix beside the field, not part of the value.
        let mut app = three_page_app();
        assert_eq!(app.jump_field_text(), "1");
        // A scroll report moves the mirror to the page it names.
        let _ = app.on_scrolled(Pane::Main, 75.0, 100.0);
        assert_eq!(app.jump_field_text(), "2");
        // Typed text overrides the mirror...
        app.on_jump_field("7");
        assert_eq!(app.jump_field_text(), "7");
        // ...until a submit clears it.
        app.clear_jump_field();
        assert_eq!(app.jump_field_text(), "2");
        // ...or the next scroll report does.
        app.on_jump_field("9");
        let _ = app.on_scrolled(Pane::Main, 150.0, 100.0);
        assert_eq!(app.jump_field_text(), "3");
    }

    #[test]
    fn page_total_is_the_document_page_count() {
        // The suffix has no total while no document is loaded (task
        // 111): the whole jump field is hidden then (task 114).
        let app = App::new();
        assert_eq!(app.page_total(), None);
        let app = three_page_app();
        assert_eq!(app.page_total(), Some(3));
    }

    #[test]
    fn recents_empty_by_default() {
        let app = App::new();
        assert!(app.recents().is_empty());
    }

    #[test]
    fn record_recent_moves_to_front_and_dedupes() {
        let file = temp_file("front-dedup");
        let mut app = App::new();
        app.record_recent(&file, Path::new("/tmp/provoli-a.pdf"), None);
        app.record_recent(&file, Path::new("/tmp/provoli-b.pdf"), None);
        // Re-recording a moves it to the front; the rest keep their order.
        app.record_recent(&file, Path::new("/tmp/provoli-a.pdf"), None);
        assert_eq!(
            app.recents(),
            [
                PathBuf::from("/tmp/provoli-a.pdf"),
                PathBuf::from("/tmp/provoli-b.pdf"),
            ]
        );
        finish(&file);
    }

    #[test]
    fn record_recent_caps_at_five() {
        let file = temp_file("cap");
        let mut app = App::new();
        for index in 0..7 {
            app.record_recent(&file, Path::new(&format!("/tmp/provoli-{index}.pdf")), None);
        }
        // Only the 5 newest survive, newest first.
        assert_eq!(app.recents().len(), 5);
        assert_eq!(app.recents()[0], PathBuf::from("/tmp/provoli-6.pdf"));
        assert_eq!(app.recents()[4], PathBuf::from("/tmp/provoli-2.pdf"));
        finish(&file);
    }

    #[test]
    fn load_recents_reads_what_a_recorded_app_persisted() {
        // A recorded app persists to the file; a fresh app (a "next
        // launch") reads the same list back, newest first.
        let file = temp_file("persist");
        let mut first_launch = App::new();
        first_launch.record_recent(&file, Path::new("/tmp/provoli-b.pdf"), None);
        first_launch.record_recent(&file, Path::new("/tmp/provoli-a.pdf"), None);

        let mut next_launch = App::new();
        next_launch.load_recents(&file);
        assert_eq!(
            next_launch.recents(),
            [
                PathBuf::from("/tmp/provoli-a.pdf"),
                PathBuf::from("/tmp/provoli-b.pdf"),
            ]
        );
        finish(&file);
    }

    #[test]
    fn user_bookmarks_empty_by_default() {
        let app = App::new();
        assert!(app.user_bookmarks().is_empty());
        assert!(app.document_path().is_none());
    }

    #[test]
    fn window_title_is_plain_without_a_document() {
        let app = App::new();
        assert_eq!(app.window_title(), "Provoli");
    }

    #[test]
    fn window_title_names_the_loaded_document() -> Result<(), crate::core::open::OpenError> {
        // The name only, never the fixture's full path.
        let app = ten_page_app()?;
        assert_eq!(app.window_title(), "many-pages.pdf — Provoli");
        Ok(())
    }

    #[test]
    fn load_user_bookmarks_loads_the_open_document_s_list() {
        // Two documents in the file: only the open document's list loads,
        // in the file's order (task 070).
        let file = temp_file("bookmarks-load");
        let a = Path::new("/tmp/provoli-bookmarks-a.pdf");
        let b = Path::new("/tmp/provoli-bookmarks-b.pdf");
        crate::core::user_bookmarks::add(&file, b, Some("fp-b"), None, 0, None);
        crate::core::user_bookmarks::add(&file, a, Some("fp-a"), None, 1, None);
        crate::core::user_bookmarks::add(&file, a, Some("fp-a"), None, 3, None);

        let mut app = App::new();
        app.load_user_bookmarks(&file, a, Some("fp-a"));
        // The document's identity stays in state for the writes (155).
        assert_eq!(app.document_fingerprint(), Some("fp-a"));
        assert_eq!(
            app.user_bookmarks(),
            [
                crate::core::user_bookmarks::UserBookmark {
                    title: "Page 2".into(),
                    page: 1,
                    chapter: None,
                },
                crate::core::user_bookmarks::UserBookmark {
                    title: "Page 4".into(),
                    page: 3,
                    chapter: None,
                },
            ]
        );
        finish(&file);
    }

    #[test]
    fn load_user_bookmarks_without_a_file_loads_nothing() {
        let file = temp_file("bookmarks-missing");
        let mut app = App::new();
        app.load_user_bookmarks(&file, Path::new("/tmp/provoli-missing.pdf"), None);
        assert!(app.user_bookmarks().is_empty());
    }

    #[test]
    fn add_bookmark_records_the_current_page_with_the_default_title() {
        let mut app = two_page_app();
        app.jump_to_page(2).expect("the page exists");
        let bookmark = app.add_bookmark().expect("a page to bookmark");
        assert_eq!(bookmark.title, "Page 2");
        assert_eq!(bookmark.page, 1);
        assert_eq!(app.user_bookmarks(), [bookmark]);
    }

    #[test]
    fn add_bookmark_without_a_document_is_none() {
        let mut app = App::new();
        assert!(app.add_bookmark().is_none());
        assert!(app.user_bookmarks().is_empty());
    }

    #[test]
    fn remove_bookmark_drops_the_entry_and_keeps_the_rest() {
        let mut app = two_page_app();
        app.add_bookmark().expect("the first bookmark");
        app.jump_to_page(2).expect("the page exists");
        app.add_bookmark().expect("the second bookmark");
        let removed = app.remove_bookmark(1).expect("the entry exists");
        assert_eq!(removed.title, "Page 2");
        assert_eq!(app.user_bookmarks().len(), 1);
        assert_eq!(app.user_bookmarks()[0].title, "Page 1");
        assert!(app.remove_bookmark(0).is_some());
        assert!(app.remove_bookmark(0).is_none(), "out of range");
    }

    /// An app with two user bookmarks, for the rename tests (task
    /// 094) — the state's mirror of the storage file's order.
    fn renamed_app() -> App {
        let mut app = two_page_app();
        app.add_bookmark().expect("the first bookmark");
        app.jump_to_page(2).expect("the page exists");
        app.add_bookmark().expect("the second bookmark");
        app
    }

    #[test]
    fn bookmark_edit_starts_saves_and_cancels() {
        // Start: the row is the editing one, its draft pre-filled
        // with the title.
        let mut app = renamed_app();
        let bookmark = app.start_bookmark_edit(0).expect("the entry exists");
        assert_eq!(bookmark.title, "Page 1");
        assert_eq!(app.editing_bookmark(), Some(0));
        assert_eq!(app.bookmark_draft(), "Page 1");

        // Type: the draft follows the field.
        app.set_bookmark_draft("Intro".to_string());
        assert_eq!(app.bookmark_draft(), "Intro");

        // Save: the entry's title changes, the edit ends, and the
        // storage index comes back for the caller to persist.
        let index = app.rename_bookmark("Intro".to_string()).expect("the edit");
        assert_eq!(index, 0);
        assert_eq!(app.user_bookmarks()[0].title, "Intro");
        assert_eq!(app.editing_bookmark(), None);
        assert_eq!(app.bookmark_draft(), "");

        // Cancel: the edit ends, the entry — and its title — kept.
        app.start_bookmark_edit(1).expect("the second entry");
        app.set_bookmark_draft("Anything".to_string());
        app.cancel_bookmark_edit();
        assert_eq!(app.editing_bookmark(), None);
        assert_eq!(app.bookmark_draft(), "");
        assert_eq!(app.user_bookmarks()[1].title, "Page 2");

        // A stale keystroke or submit (no row in edit) is a no-op.
        app.set_bookmark_draft("Stale".to_string());
        assert_eq!(app.bookmark_draft(), "");
        assert!(app.rename_bookmark("Stale".to_string()).is_none());
    }

    #[test]
    fn start_bookmark_edit_out_of_range_starts_nothing() {
        let mut app = renamed_app();
        assert!(app.start_bookmark_edit(9).is_none());
        assert_eq!(app.editing_bookmark(), None);
        assert_eq!(app.bookmark_draft(), "");
    }

    #[test]
    fn remove_bookmark_keeps_the_editing_row_pointing_at_its_entry() {
        let mut app = renamed_app();
        // The editing row keeps its entry as an earlier row goes away.
        app.start_bookmark_edit(1).expect("the second entry");
        app.remove_bookmark(0).expect("the first entry");
        assert_eq!(app.editing_bookmark(), Some(0));
        assert_eq!(app.user_bookmarks()[0].title, "Page 2");

        // Removing the editing row itself ends the edit, its draft
        // with it.
        app.remove_bookmark(0).expect("the editing entry");
        assert_eq!(app.editing_bookmark(), None);
        assert_eq!(app.bookmark_draft(), "");
    }

    #[test]
    fn word_range_expands_to_the_surrounding_word() {
        // The word run (task 170): every byte of a word expands to the
        // same maximal run of non-space characters — punctuation and
        // all, the task's rule; a space — or a byte out of range —
        // selects nothing.
        let text = "Provoli fixture: page one";
        assert_eq!(word_range(text, 0), Some((0, 7)));
        for byte in [3, 6] {
            assert_eq!(word_range(text, byte), Some((0, 7)), "byte {byte}");
        }
        for byte in [8, 11, 15] {
            assert_eq!(word_range(text, byte), Some((8, 16)), "byte {byte}");
        }
        // The boundary neighbours: the spaces around the words, and the
        // text's edges.
        assert_eq!(word_range(text, 7), None);
        assert_eq!(word_range(text, 16), None);
        assert_eq!(word_range(text, text.len()), None);
        assert_eq!(word_range(text, text.len() + 3), None);
    }
}
