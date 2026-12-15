//! The rendered-page seam (task 184, M26): format-agnostic page sources —
//! a PDF or an EPUB book in, RGBA page images out.
//!
//! [`PageSource`] addresses pages by *unit* — a PDF's page, an EPUB's
//! spine chapter — so a viewer can lay out its scroll range without
//! resolving anything expensive; the costly work (blitz parse+resolve
//! for a chapter, then rasterization) happens per page. The EPUB side
//! runs that work on one dedicated worker thread per book: a blitz
//! document is not `Send` (blitz stores trait objects without thread
//! bounds), so [`BlitzPageSource`] feeds the worker jobs over a channel
//! and blocks for the answer — the same blocking shape as the PDF path
//! inside the app's render task, which carries it off the UI thread.
//!
//! The EPUB pipeline is task 180's spike shape, promoted to core: a
//! chapter's blitz document is parsed and resolved once per scale, then
//! each page is painted by scrolling the viewport to its slice and
//! rasterizing that viewport-sized buffer with vello_cpu. The spike
//! example keeps its benchmark harness and imports this module's
//! [`ZipNet`] and the shared spine walk ([`epub::xhtml_chapters`]) rather
//! than carrying copies.
//!
//! The blitz/anyrender/peniko/fontique stack lives here and nowhere else
//! (the task 184 entry in `memory/decisions.md`): the seam's own API —
//! [`PageSource`], [`PageError`], [`PageImage`] — carries no blitz type.
//! The one bounded exception is [`ZipNet`], whose constructor takes an
//! `rbook::Epub`: the example's harness builds one directly, while app
//! code goes through [`BlitzPageSource::open`] and never sees it.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use anyrender::{AntiAliasing, PaintScene as _, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{
    DocumentConfig, LocalName, Node, NodeId, Point, local_name, node::TextLayout, util::Color,
};
use blitz_html::HtmlDocument;
use blitz_paint::paint_scene;
use blitz_traits::{
    net::{Bytes, NetHandler, NetProvider, Request},
    shell::{ColorScheme, Viewport},
};
use parley::{Affinity, Cursor, Selection};
use peniko::{
    Fill,
    kurbo::{Affine, Rect},
};
use rbook::Epub;

use super::epub::{self, EpubError, SpineSource};
use super::open::OpenError;
use super::render::{self, PageImage, RenderError};

/// The page width in CSS px a blitz page is laid out at — the spike's
/// page geometry (task 180). Device pixels are `width * scale`; the
/// constant is the seam's, a viewer needing the size before rendering
/// (placeholders) reads it here or via [`page_size`].
pub const PAGE_WIDTH_CSS: u32 = 800;

/// The page height in CSS px — A4-like, the spike's default. One page is
/// one slice of this height; the chapter's slice count comes from its
/// final layout.
pub const PAGE_HEIGHT_CSS: u32 = 1131;

/// Every resource URL is resolved against this fake origin; the path
/// below it is the zip entry the [`ZipNet`] provider serves.
pub const BASE_URL: &str = "https://book.local";

/// Resolve rounds per chapter. Each round ingests one wave of fetched
/// resources (stylesheet → @import → @font-face chains need a few); the
/// loop normally exits after the fetch count stops growing. The spike's
/// bound (task 180), shared with its example harness.
pub const RESOLVE_CAP: usize = 16;

/// The scale [`BlitzPageSource::unit_pages`] resolves a chapter at when
/// nothing has resolved it yet: the app's main-pane zoom default (task
/// 059), so the common path resolves once and the render reuses it.
/// Page counts are layout-derived — CSS px over CSS px — the same at
/// every scale, and cached once known whichever scale produced them.
const DEFAULT_SCALE: f32 = 2.0;

/// Error from a [`PageSource`]: the document failing to open or be
/// inspected, an index outside the source's range, a page failing to
/// render, or the book's render worker being gone.
#[derive(Debug)]
pub enum PageError {
    /// A PDF document failed to open or be inspected.
    Open(OpenError),
    /// An EPUB container failed to open or its spine could not be read.
    Epub(EpubError),
    /// A unit or page index is outside the source's range; `what` names
    /// which ("unit" or "page").
    OutOfRange {
        /// Which index ran out of range.
        what: &'static str,
        /// The index asked for.
        index: usize,
        /// How many of those the source has.
        count: usize,
    },
    /// A PDF page failed to render.
    Render(RenderError),
    /// The book's render worker could not be spawned, or ended — it
    /// panics take the thread with them, so the book must be reopened.
    Worker(String),
}

impl From<OpenError> for PageError {
    fn from(inner: OpenError) -> Self {
        PageError::Open(inner)
    }
}

impl From<EpubError> for PageError {
    fn from(inner: EpubError) -> Self {
        PageError::Epub(inner)
    }
}

impl From<RenderError> for PageError {
    fn from(inner: RenderError) -> Self {
        PageError::Render(inner)
    }
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PageError::Open(e) => write!(f, "{e}"),
            PageError::Epub(e) => write!(f, "{e}"),
            PageError::OutOfRange { what, index, count } => {
                write!(f, "no {what} {index}: the source has {count}")
            }
            PageError::Render(e) => write!(f, "{e}"),
            PageError::Worker(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for PageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PageError::Open(e) => Some(e),
            PageError::Epub(e) => Some(e),
            PageError::OutOfRange { .. } => None,
            PageError::Render(e) => Some(e),
            PageError::Worker(_) => None,
        }
    }
}

/// A format-agnostic source of rendered pages (task 184, M26): pages are
/// addressed by unit — cheap counts up front, expensive work per page.
///
/// The `Send + Sync` bound is the seam's threading contract: the app's
/// background render task (task 056's shape) clones the source into
/// futures that run off the UI thread, and a core test pins it by
/// rendering from a spawned thread. [`BlitzPageSource`] satisfies the
/// bound through its worker feeder — the blitz documents themselves, not
/// being `Send`, never cross threads.
pub trait PageSource: Send + Sync {
    /// This source as [`Any`][std::any::Any] (task 206): the seam stays
    /// format-agnostic — the app downcasts to a book's concrete source
    /// for the book-only jobs (the text search). A downcast to a source
    /// the app does not hold fails cleanly.
    fn as_any(&self) -> &dyn std::any::Any;

    /// How many units the document has: PDF pages, EPUB chapters. Cheap
    /// by design — a PDF's page count, an EPUB's spine walk — so a
    /// viewer can size its scroll range before touching anything costly.
    fn unit_count(&self) -> Result<usize, PageError>;

    /// How many rendered pages unit `unit` slices into. A PDF unit is
    /// one page; an EPUB chapter's count comes from its blitz layout,
    /// resolved lazily on first ask — and cached once known, layout-
    /// derived and the same at every scale, so later asks never
    /// re-resolve.
    fn unit_pages(&self, unit: usize) -> Result<usize, PageError>;

    /// Render page `page` of unit `unit` at `scale` into an RGBA image.
    ///
    /// `scale` is the device-pixel multiplier: a PDF's scale quantizes to
    /// whole dpi (`render` module's convention), a blitz page rasterizes
    /// its `PAGE_WIDTH_CSS x PAGE_HEIGHT_CSS` layout at `scale x`. The
    /// contract: a positive zoom factor — the caller passes its clamped
    /// viewer zoom; the seam does not police the range.
    fn render_page(&self, unit: usize, page: usize, scale: f32) -> Result<PageImage, PageError>;
}

/// The device-pixel size of a blitz page at `scale`: the CSS layout
/// (`PAGE_WIDTH_CSS x PAGE_HEIGHT_CSS`) times the scale — the spike's
/// viewport convention (task 180). A viewer sizing placeholders before a
/// render reads the geometry here, as the PDF side does via
/// [`render::rendered_size`]. The contract: `scale` is a positive zoom
/// factor — the caller passes its clamped viewer zoom (the app's is, task
/// 059); a zero or negative scale would size an empty page.
pub fn page_size(scale: f32) -> (u32, u32) {
    (
        (PAGE_WIDTH_CSS as f32 * scale) as u32,
        (PAGE_HEIGHT_CSS as f32 * scale) as u32,
    )
}

// --- the PDF side ---

/// A [`PageSource`] over an opened PDF: one unit per page, one rendered
/// page per unit. A thin wrapper over [`render::render_page`] — the PDF
/// path itself is unchanged (task 184).
pub struct PdfPageSource {
    doc: super::open::Document,
}

impl PdfPageSource {
    /// Wraps an opened PDF document as a page source.
    pub fn new(doc: super::open::Document) -> Self {
        Self { doc }
    }
}

impl PageSource for PdfPageSource {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn unit_count(&self) -> Result<usize, PageError> {
        Ok(self.doc.page_count()?)
    }

    fn unit_pages(&self, unit: usize) -> Result<usize, PageError> {
        let count = self.unit_count()?;
        if unit < count {
            Ok(1)
        } else {
            Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count,
            })
        }
    }

    fn render_page(&self, unit: usize, page: usize, scale: f32) -> Result<PageImage, PageError> {
        self.unit_pages(unit)?;
        if page != 0 {
            return Err(PageError::OutOfRange {
                what: "page",
                index: page,
                count: 1,
            });
        }
        Ok(render::render_page(&self.doc, unit, scale)?)
    }
}

// --- the EPUB side: task 180's spike pipeline, on a worker thread ---

/// A request to the book's render worker, and where the answer goes.
/// Jobs carry only owned, sendable data — the worker's blitz documents
/// stay on their thread.
enum Job {
    /// How many pages unit `unit` slices into.
    Pages {
        /// The chapter to count.
        unit: usize,
        /// Where the count goes.
        reply: Sender<Result<usize, PageError>>,
    },
    /// Render page `page` of unit `unit` at `scale`.
    Render {
        /// The chapter to paint.
        unit: usize,
        /// The page within the chapter.
        page: usize,
        /// The device-pixel multiplier.
        scale: f32,
        /// Where the image goes.
        reply: Sender<Result<PageImage, PageError>>,
    },
    /// Search chapter `unit`'s text for `query` (task 206), resolved at
    /// `scale` — the app's render scale, so the search and the renders
    /// share the worker's resolved-document cache.
    Search {
        /// The chapter to search.
        unit: usize,
        /// The literal query.
        query: String,
        /// Whether matching distinguishes case.
        case_sensitive: bool,
        /// The device-pixel multiplier to resolve at.
        scale: f32,
        /// Where the hits go.
        reply: Sender<Result<Vec<TextHit>, PageError>>,
    },
    /// Select the drag's range (tasks 207, 208): the anchor and the
    /// focus points each name their own chapter's slice and the point
    /// within it — the endpoints may sit in different chapters; the
    /// worker resolves them through blitz's selection state machine
    /// and answers with the selected text and the boxes per page slice.
    /// Resolved at `scale` — the app's render scale, like the search.
    Select {
        /// The drag's anchor point.
        anchor: SelectPoint,
        /// The drag's focus point.
        focus: SelectPoint,
        /// The device-pixel multiplier to resolve at.
        scale: f32,
        /// Where the slices go.
        reply: Sender<Result<Vec<SelectionSlice>, PageError>>,
    },
    /// Hit-test the word at a point (task 209): the point names the
    /// slice and the point within it — the slice's CSS-px frame, the
    /// [`TextHit`] frame, origin top-left — and the worker selects the
    /// word run around it over the inline root's laid-out text,
    /// answering the same [`SelectionSlice`]s the drag answers. A point
    /// off the text or on a space selects nothing. Resolved at `scale`
    /// — the app's render scale, like the search.
    Word {
        /// The double-press's point.
        point: SelectPoint,
        /// The device-pixel multiplier to resolve at.
        scale: f32,
        /// Where the slices go.
        reply: Sender<Result<Vec<SelectionSlice>, PageError>>,
    },
}

/// The error for a job that never reached the worker, or came back empty
/// because the worker panicked on it or an earlier one.
fn worker_gone() -> PageError {
    PageError::Worker("the book's render worker ended — reopen the book".to_string())
}

/// A [`PageSource`] over an EPUB book: one unit per spine chapter, each
/// chapter sliced into viewport-sized pages by the blitz pipeline task
/// 180's spike proved — parse, resolve, then paint each page by scrolling
/// the viewport to its slice and rasterizing that buffer.
///
/// The pipeline runs on one worker thread per book, which owns the blitz
/// documents (they are not `Send` — blitz stores trait objects without
/// thread bounds) and serializes the chapters' resolves and renders; this
/// struct is the thread's job feeder, `Send + Sync` through the channel.
/// Chapters resolve lazily: [`BlitzPageSource::open`] walks the spine
/// (cheap), and a chapter's document is parsed and resolved on first
/// touch at the requested scale — a scale change rebuilds it, the
/// viewport being parse-time state.
///
/// The worker ends when the last clone of the source drops; a panicked
/// job ends it for good — later calls fail with [`PageError::Worker`],
/// and reopening the book starts a fresh worker.
pub struct BlitzPageSource {
    /// The worker's job feeder. `Sender<Job>` is `Send + Sync` — the
    /// jobs carry only owned, sendable data — which is what lets the
    /// source satisfy the trait's bound.
    tx: Sender<Job>,
    /// The spine's chapter count, kept here so `unit_count` never
    /// round-trips the worker.
    units: usize,
}

impl BlitzPageSource {
    /// Opens the EPUB at `path` and walks its spine — the cheap part; no
    /// chapter is resolved until asked (task 184's unit scoping). The
    /// book's render worker thread starts here and ends when the last
    /// clone of the source drops.
    pub fn open(path: &Path) -> Result<Self, PageError> {
        let epub = Epub::open(path).map_err(EpubError::from)?;
        let sources = epub::xhtml_chapters(&epub)?;
        let units = sources.len();
        let (tx, rx) = channel::<Job>();
        // The worker builds its own state: `WorkerState`'s type carries
        // the blitz documents, which are not `Send`, so only the owned,
        // sendable pieces cross into the thread — the documents are
        // born here and never leave.
        std::thread::Builder::new()
            .name("book-render".to_string())
            .spawn(move || {
                let state = WorkerState::new(Arc::new(ZipNet::new(epub)), sources);
                worker_loop(state, rx)
            })
            .map_err(|e| PageError::Worker(format!("could not spawn the render worker: {e}")))?;
        Ok(Self { tx, units })
    }
}

/// Waits for a job's reply: the transport error (the worker dying
/// mid-job) and the job's own error both surface as the seam's.
fn await_reply<T>(answer: Receiver<Result<T, PageError>>) -> Result<T, PageError> {
    match answer.recv() {
        Ok(result) => result,
        Err(_) => Err(worker_gone()),
    }
}

impl PageSource for BlitzPageSource {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn unit_count(&self) -> Result<usize, PageError> {
        Ok(self.units)
    }

    fn unit_pages(&self, unit: usize) -> Result<usize, PageError> {
        let (reply, answer) = channel();
        self.tx
            .send(Job::Pages { unit, reply })
            .map_err(|_| worker_gone())?;
        await_reply(answer)
    }

    fn render_page(&self, unit: usize, page: usize, scale: f32) -> Result<PageImage, PageError> {
        let (reply, answer) = channel();
        self.tx
            .send(Job::Render {
                unit,
                page,
                scale,
                reply,
            })
            .map_err(|_| worker_gone())?;
        await_reply(answer)
    }
}

impl BlitzPageSource {
    /// Searches chapter `unit`'s text for the literal `query` (task
    /// 206): the worker matches it over each inline root's laid-out
    /// text and returns the matches' boxes in CSS px, one [`TextHit`]
    /// per match. `scale` is the scale to resolve the chapter at — the
    /// app passes its render scale, so the search and the page renders
    /// share the worker's resolved-document cache and never thrash each
    /// other's documents. An empty query matches nothing.
    pub fn search_chapter(
        &self,
        unit: usize,
        query: &str,
        case_sensitive: bool,
        scale: f32,
    ) -> Result<Vec<TextHit>, PageError> {
        let (reply, answer) = channel();
        self.tx
            .send(Job::Search {
                unit,
                query: query.to_string(),
                case_sensitive,
                scale,
                reply,
            })
            .map_err(|_| worker_gone())?;
        await_reply(answer)
    }

    /// Selects the drag's range (tasks 207, 208, 213): the anchor and
    /// the focus points — each a chapter, a slice index within it, and
    /// a point in the slice's CSS-px frame — resolve through blitz's
    /// selection state machine on the worker, and the answer carries
    /// the selected text and the highlight boxes per page slice, in
    /// page order. The endpoints may sit in different chapters: each
    /// chapter's machine is driven in spine order (blitz's selection
    /// machine is per-document). `scale` is the scale to resolve the
    /// chapters at — the app passes its render scale, so the selection
    /// and the renders share the resolved-document cache. A point off
    /// the text within the slice selects nothing; the page's bottom
    /// margin belongs to the page (task 213) — the focus endpoint
    /// extends to the slice's last text position, the anchor's
    /// endpoint selects nothing (the press's parity).
    pub fn select_range(
        &self,
        anchor: SelectPoint,
        focus: SelectPoint,
        scale: f32,
    ) -> Result<Vec<SelectionSlice>, PageError> {
        let (reply, answer) = channel();
        self.tx
            .send(Job::Select {
                anchor,
                focus,
                scale,
                reply,
            })
            .map_err(|_| worker_gone())?;
        await_reply(answer)
    }

    /// Selects the word at a point (task 209): the point — a chapter,
    /// the slice index within it, and a point in the slice's CSS-px
    /// frame — hit-tests on the worker and answers the same
    /// [`SelectionSlice`]s the drag answers: the word's text and its
    /// highlight boxes. A point off the text (or on a space) answers
    /// nothing — the page's bottom margin included (task 213: the
    /// word's point stays strict, the press's parity). Resolved at
    /// `scale` — the app's render scale, like the search and the drag.
    pub fn word_at(
        &self,
        point: SelectPoint,
        scale: f32,
    ) -> Result<Vec<SelectionSlice>, PageError> {
        let (reply, answer) = channel();
        self.tx
            .send(Job::Word {
                point,
                scale,
                reply,
            })
            .map_err(|_| worker_gone())?;
        await_reply(answer)
    }
}

/// One search hit's box (task 206), in CSS px within the chapter's page
/// slice: the slice frame's own coordinates — `PAGE_WIDTH_CSS x
/// PAGE_HEIGHT_CSS`, origin top-left, the frame a rendered slice fills.
/// Plain fields and `f32`s: owned data across the worker channel, no
/// PDF type rides it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRect {
    /// The box's left edge.
    pub x: f32,
    /// The box's top edge.
    pub y: f32,
    /// The box's width.
    pub width: f32,
    /// The box's height.
    pub height: f32,
}

/// One text search hit (task 206): a match's box within the chapter's
/// page slice — the slice the match's top falls in, so a hit's `page`
/// names the slot the highlight draws on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextHit {
    /// The 0-based page slice within the chapter.
    pub page: usize,
    /// The match's box, in the slice's CSS-px frame.
    pub rect: TextRect,
}

/// One endpoint of a book selection drag (tasks 207, 208): the chapter
/// the point's slice lives in, the slice's index within the chapter,
/// and the point in the slice's CSS-px frame — the [`TextHit`] frame,
/// origin top-left. Plain fields and `f32`s: owned data across the
/// worker channel, no PDF type rides it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectPoint {
    /// The 0-based chapter the point's slice lives in.
    pub unit: usize,
    /// The 0-based page slice within the chapter.
    pub page: usize,
    /// The point's x in the slice's CSS-px frame.
    pub x: f32,
    /// The point's y in the slice's CSS-px frame.
    pub y: f32,
}

/// One page slice of a book's drag selection (task 207): the chapter,
/// the page within it, the selected text, and the selection's highlight
/// boxes. The text is the laid-out text of the selected ranges (the
/// parley-collapsed text the geometry is indexed by) with the
/// inline-box sentinels filtered out, the per-root slices joined with a
/// single space — `get_selected_text`'s rule, per page. The rects are
/// in the slice's CSS-px frame (the [`TextHit`] frame, origin top-left),
/// one per line the selection touches.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionSlice {
    /// The chapter the slice lives in.
    pub unit: usize,
    /// The 0-based page slice within the chapter.
    pub page: usize,
    /// The selected text on the page.
    pub text: String,
    /// The selection's highlight boxes on the page, in the slice's
    /// CSS-px frame.
    pub rects: Vec<TextRect>,
}

/// One chapter's resolved blitz document, at the scale its viewport was
/// built at. The viewport is parse-time state, so a render at a
/// different scale rebuilds it (task 184's decision).
struct ResolvedDoc {
    scale: f32,
    doc: HtmlDocument,
}

/// The book's resolved state, living on the render worker thread: the
/// resource provider, the spine, and each chapter's cached page offsets
/// and resolved document.
struct WorkerState {
    net: Arc<ZipNet>,
    /// The spine's XHTML documents, in spine order — the shared walk
    /// ([`epub::xhtml_chapters`]), the same one the book view's chapters
    /// come from.
    sources: Vec<SpineSource>,
    /// Page slice offsets (CSS px from the chapter's top), keyed by
    /// unit — cached once known, layout-derived and the same at every
    /// scale; the page count is the offsets' length (task 187).
    offsets: HashMap<usize, Vec<f64>>,
    /// Resolved documents, keyed by unit — at the last resolved scale.
    resolved: HashMap<usize, ResolvedDoc>,
}

impl WorkerState {
    fn new(net: Arc<ZipNet>, sources: Vec<SpineSource>) -> Self {
        Self {
            net,
            sources,
            offsets: HashMap::new(),
            resolved: HashMap::new(),
        }
    }

    fn check_unit(&self, unit: usize) -> Result<(), PageError> {
        if unit < self.sources.len() {
            Ok(())
        } else {
            Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            })
        }
    }

    /// The chapter's page count: cached once any resolve has produced
    /// it — layout-derived, the same at every scale — else resolved at
    /// `scale` now.
    fn pages_for(&mut self, unit: usize, scale: f32) -> Result<usize, PageError> {
        if let Some(offsets) = self.offsets.get(&unit) {
            return Ok(offsets.len());
        }
        self.check_unit(unit)?;
        let (offsets, doc) = resolve_chapter(&self.net, &self.sources[unit], scale);
        let pages = offsets.len();
        self.offsets.insert(unit, offsets);
        self.resolved.insert(unit, ResolvedDoc { scale, doc });
        Ok(pages)
    }

    /// Resolves unit `unit` at `scale` if its document is not cached
    /// there, checks `page` against the chapter's page count, and
    /// paints: scroll the document to the page's slice offset and
    /// rasterize the viewport-sized buffer — the spike's one-shot shape
    /// (180), with the offsets block-aligned since task 187.
    fn render_page(
        &mut self,
        unit: usize,
        page: usize,
        scale: f32,
    ) -> Result<PageImage, PageError> {
        self.check_unit(unit)?;
        let fresh = self
            .resolved
            .get(&unit)
            .is_some_and(|resolved| resolved.scale == scale);
        if !fresh {
            // A scale change rebuilds the document; the offsets ride
            // along with the resolve.
            let (offsets, doc) = resolve_chapter(&self.net, &self.sources[unit], scale);
            self.offsets.insert(unit, offsets);
            self.resolved.insert(unit, ResolvedDoc { scale, doc });
        }
        let Some(offsets) = self.offsets.get(&unit) else {
            // The resolve above records the offsets with the document, so
            // this cannot happen; the fallback pins the invariant rather
            // than panicking.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let Some(&top) = offsets.get(page) else {
            return Err(PageError::OutOfRange {
                what: "page",
                index: page,
                count: offsets.len(),
            });
        };
        // The slice runs to the next page's offset — or, on the last
        // page, to the chapter's end.
        let next_top = offsets.get(page + 1).copied();
        let Some(resolved) = self.resolved.get_mut(&unit) else {
            // Same invariant as the offsets above: painted only after a
            // resolve recorded it.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let content_height = f64::from(resolved.doc.root_element().final_layout().size.height);
        let slice_end = next_top.unwrap_or(content_height);
        Ok(paint_page(&mut resolved.doc, top, slice_end - top, scale))
    }

    /// Searches chapter `unit`'s laid-out text for the literal `query`
    /// (task 206): resolves the chapter at `scale` if it is not cached
    /// there — the same cache the renders use, so a search and a render
    /// never thrash each other's documents — matches the query over
    /// every inline root's text, and returns the hits' boxes in CSS px
    /// within their page slices. An empty query matches nothing.
    fn search_chapter(
        &mut self,
        unit: usize,
        query: &str,
        case_sensitive: bool,
        scale: f32,
    ) -> Result<Vec<TextHit>, PageError> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        self.check_unit(unit)?;
        let fresh = self
            .resolved
            .get(&unit)
            .is_some_and(|resolved| resolved.scale == scale);
        if !fresh {
            // A scale change rebuilds the document; the offsets ride
            // along with the resolve, the render's shape.
            let (offsets, doc) = resolve_chapter(&self.net, &self.sources[unit], scale);
            self.offsets.insert(unit, offsets);
            self.resolved.insert(unit, ResolvedDoc { scale, doc });
        }
        let Some(offsets) = self.offsets.get(&unit) else {
            // The resolve above records the offsets with the document,
            // so this cannot happen; the fallback pins the invariant
            // rather than panicking.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let Some(resolved) = self.resolved.get(&unit) else {
            // Same invariant as the offsets above.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let mut hits = Vec::new();
        collect_text_hits(
            &resolved.doc,
            resolved.doc.root_element(),
            query,
            case_sensitive,
            offsets,
            scale,
            &mut hits,
        );
        Ok(hits)
    }

    /// Selects the drag's range (tasks 207, 208, 213): resolves the
    /// anchor's and the focus's chapters at `scale` — the same cache the
    /// renders and the search use — and answers with the selected text
    /// and the highlight boxes per page slice, in page order. A
    /// same-chapter drag keeps 207's machine walk (find, set, extend on
    /// one document); a cross-chapter one drives each chapter's machine
    /// in spine order — blitz's selection machine is per-document. The
    /// points are slice-local CSS px; the document's frame adds the
    /// slice's offset to y. A point off the text within the slice
    /// selects nothing (207's collapse rule, per endpoint); the page's
    /// bottom margin belongs to the page (task 213): the focus
    /// endpoint extends to the slice's last text position, the
    /// anchor's endpoint selects nothing (the press's parity).
    fn select_range(
        &mut self,
        anchor: SelectPoint,
        focus: SelectPoint,
        scale: f32,
    ) -> Result<Vec<SelectionSlice>, PageError> {
        if anchor.unit == focus.unit {
            return self.select_chapter(anchor.unit, anchor, focus, scale);
        }
        // The drag spans chapters: the endpoints in spine order — the
        // spine-first chapter keeps its endpoint, the spine-last its.
        let (first_unit, last_unit) = if anchor.unit < focus.unit {
            (anchor.unit, focus.unit)
        } else {
            (focus.unit, anchor.unit)
        };
        // Both endpoints resolve through their own chapters' hit tests
        // (the machine is per-document), each by its role (task 213):
        // the anchor's endpoint strict — a point in the page's bottom
        // margin belongs to no text, the press's parity — the focus's
        // endpoint through the drag's edge rule, the margin extending
        // to the page's last char. A point off the text within the
        // slice selects nothing — 207's collapse rule, per endpoint.
        let (first_pos, last_pos) = if anchor.unit < focus.unit {
            (
                self.find_position(&anchor, scale)?,
                self.find_position_drag(&focus, scale)?,
            )
        } else {
            (
                self.find_position_drag(&focus, scale)?,
                self.find_position(&anchor, scale)?,
            )
        };
        let (Some(first_pos), Some(last_pos)) = (first_pos, last_pos) else {
            return Ok(Vec::new());
        };
        // The spine order's three parts, collected into one
        // (chapter, page)-keyed map so the answer reads in page order:
        // the spine-first chapter from its endpoint to the chapter's
        // text end, the chapters between whole, the spine-last chapter
        // from the text start to its endpoint.
        let mut slices: BTreeMap<(usize, usize), SelectionSlice> = BTreeMap::new();
        for unit in first_unit..=last_unit {
            let (from, to) = if unit == first_unit {
                (Some(first_pos), None)
            } else if unit == last_unit {
                (None, Some(last_pos))
            } else {
                (None, None)
            };
            for slice in self.select_chapter_span(unit, from, to, scale)? {
                slices.insert((slice.unit, slice.page), slice);
            }
        }
        Ok(slices.into_values().collect())
    }

    /// Resolves chapter `unit` at `scale` if its document is not cached
    /// there (task 208's extraction of the resolve every job carries):
    /// the same cache the renders and the search use — a scale change
    /// rebuilds it, the offsets riding along with the resolve.
    fn resolve_at(&mut self, unit: usize, scale: f32) -> Result<(), PageError> {
        self.check_unit(unit)?;
        let fresh = self
            .resolved
            .get(&unit)
            .is_some_and(|resolved| resolved.scale == scale);
        if !fresh {
            let (offsets, doc) = resolve_chapter(&self.net, &self.sources[unit], scale);
            self.offsets.insert(unit, offsets);
            self.resolved.insert(unit, ResolvedDoc { scale, doc });
        }
        Ok(())
    }

    /// The page slice's frame (tasks 187, 213): the slice's top — its
    /// offset — and its bottom: the next page's top, the block-aligned
    /// break (task 187), or, off the last page, the content's end. The
    /// white space between the slice's last text and the bottom is the
    /// page's bottom margin (task 187): a point at or past the bottom
    /// sits in it.
    fn slice_frame(&self, unit: usize, page: usize) -> Result<(f64, f64), PageError> {
        let Some(offsets) = self.offsets.get(&unit) else {
            // The resolve records the offsets with the document; the
            // fallback pins the invariant rather than panicking.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let Some(&top) = offsets.get(page) else {
            return Err(PageError::OutOfRange {
                what: "page",
                index: page,
                count: offsets.len(),
            });
        };
        let Some(resolved) = self.resolved.get(&unit) else {
            // Same invariant as the offsets above.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let bottom = offsets
            .get(page + 1)
            .copied()
            .unwrap_or_else(|| f64::from(resolved.doc.root_element().final_layout().size.height));
        Ok((top, bottom))
    }

    /// The endpoint's document position (tasks 208, 213): resolves the
    /// chapter at `scale` and hit-tests the point in it — the slice's
    /// offset added to y, the frame the offsets cut — `None` off the
    /// text. A point in the page's bottom margin — the white space the
    /// block-aligned break leaves below the slice's last text (task
    /// 187) — belongs to no text: `None`, the press's parity (207's
    /// collapse rule). The drag's edge rule — a focus in the margin
    /// extends to the page's last char — lives in `find_position_drag`.
    fn find_position(
        &mut self,
        point: &SelectPoint,
        scale: f32,
    ) -> Result<Option<(NodeId, usize)>, PageError> {
        self.resolve_at(point.unit, scale)?;
        let (top, bottom) = self.slice_frame(point.unit, point.page)?;
        let doc_y = f64::from(point.y) + top;
        // The page's bottom margin belongs to no text — the press's
        // parity (207's collapse rule).
        if doc_y >= bottom {
            return Ok(None);
        }
        self.hit_text(point, doc_y)
    }

    /// The endpoint's document position for a drag's focus (tasks 208,
    /// 213): a point inside the page's slice resolves through the hit
    /// test like `find_position`; a point in the page's bottom margin
    /// resolves to the slice's last text position — the book's mirror
    /// of the PDF's edge rule (task 171): a drag into a margin extends
    /// to the page's last char, never into the next page's text. The
    /// chapter resolves and the slice frame cuts once per endpoint;
    /// the document y rides through both branches (tasks 214, 215).
    fn find_position_drag(
        &mut self,
        point: &SelectPoint,
        scale: f32,
    ) -> Result<Option<(NodeId, usize)>, PageError> {
        self.resolve_at(point.unit, scale)?;
        let (top, bottom) = self.slice_frame(point.unit, point.page)?;
        let doc_y = f64::from(point.y) + top;
        if doc_y >= bottom {
            // The margin: the slice's last text position — the last
            // inline root with a layout above the frame's bottom, at
            // the end of its laid-out text.
            let Some(resolved) = self.resolved.get(&point.unit) else {
                // The resolve above records the document; the fallback
                // pins the invariant rather than panicking.
                return Err(PageError::OutOfRange {
                    what: "unit",
                    index: point.unit,
                    count: self.sources.len(),
                });
            };
            return Ok(last_root_above(&resolved.doc, bottom));
        }
        self.hit_text(point, doc_y)
    }

    /// The hit test at a point's document y (tasks 208, 213, 215):
    /// blitz's hit test over the laid-out text — `None` off the text.
    /// The caller computes the document y — the slice's top added to
    /// y — and rides it in, so the conversion sits in one place per
    /// call path.
    fn hit_text(
        &self,
        point: &SelectPoint,
        doc_y: f64,
    ) -> Result<Option<(NodeId, usize)>, PageError> {
        let Some(resolved) = self.resolved.get(&point.unit) else {
            // The caller's frame cut checked the document above; the
            // fallback pins the invariant rather than panicking.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: point.unit,
                count: self.sources.len(),
            });
        };
        Ok(resolved.doc.find_text_position(point.x, doc_y as f32))
    }

    /// Drives one chapter's selection machine over a span (tasks 208,
    /// 209) and collects its slices: `from` and `to` name the
    /// selection's endpoints within the chapter — `None` the
    /// chapter's text start/end (the first/last inline root, at offset
    /// 0 and the laid-out text's length), `Some` a resolved endpoint
    /// (a drag's or the word's). The machine's state is the job's
    /// scratch: cleared after collecting, like the same-chapter walk's,
    /// so a later render does not bake the highlights into the raster.
    fn select_chapter_span(
        &mut self,
        unit: usize,
        from: Option<(NodeId, usize)>,
        to: Option<(NodeId, usize)>,
        scale: f32,
    ) -> Result<Vec<SelectionSlice>, PageError> {
        self.resolve_at(unit, scale)?;
        let Some(offsets) = self.offsets.get(&unit) else {
            // The resolve above records the offsets with the document,
            // so this cannot happen; the fallback pins the invariant
            // rather than panicking.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let Some(resolved) = self.resolved.get_mut(&unit) else {
            // Same invariant as the offsets above.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        // The chapter's own endpoints: the first/last inline root — a
        // chapter without one contributes nothing.
        let Some(from) = from.or_else(|| inline_root_end(&resolved.doc, false)) else {
            return Ok(Vec::new());
        };
        let Some(to) = to.or_else(|| inline_root_end(&resolved.doc, true)) else {
            return Ok(Vec::new());
        };
        resolved.doc.set_text_selection(from.0, from.1, to.0, to.1);
        let slices = collect_selection_slices(&resolved.doc, offsets, unit, scale);
        resolved.doc.clear_text_selection();
        Ok(slices)
    }

    /// Selects the drag's range within one chapter (task 207's walk):
    /// resolves the chapter at `scale` if it is not cached there, hits
    /// the anchor through blitz's selection state machine, sets the
    /// selection at it, and extends to the focus — blitz's own pointer
    /// loop's shape. The points are slice-local CSS px; the document's
    /// frame adds the slice's offset to y. Each endpoint resolves by
    /// its role (task 213): the anchor strict — a point off the text
    /// selects nothing, and the page's bottom margin belongs to no
    /// text (the press's parity); the focus through the drag's edge
    /// rule — a point in the bottom margin extends to the page's last
    /// char, and a point off the text elsewhere leaves the drag
    /// collapsed at the anchor.
    fn select_chapter(
        &mut self,
        unit: usize,
        anchor: SelectPoint,
        focus: SelectPoint,
        scale: f32,
    ) -> Result<Vec<SelectionSlice>, PageError> {
        self.resolve_at(unit, scale)?;
        // The endpoints' document positions, each by its role (task
        // 213): the anchor strict — a point off the text, the page's
        // bottom margin included, selects nothing (the press's
        // parity) — the focus through the drag's edge rule, the
        // bottom margin extending to the page's last char.
        let Some((node, offset)) = self.find_position(&anchor, scale)? else {
            return Ok(Vec::new());
        };
        let focus_pos = self.find_position_drag(&focus, scale)?;
        let Some(offsets) = self.offsets.get(&unit) else {
            // The resolve above records the offsets with the document,
            // so this cannot happen; the fallback pins the invariant
            // rather than panicking.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        let Some(resolved) = self.resolved.get_mut(&unit) else {
            // Same invariant as the offsets above.
            return Err(PageError::OutOfRange {
                what: "unit",
                index: unit,
                count: self.sources.len(),
            });
        };
        // The machine: the anchor sets the selection, the focus extends
        // it — blitz's own pointer loop's shape. No scrolling: the hit
        // reads the document's frame, not the viewport's (task 205's
        // finding). A focus resolving to nothing — a point off the
        // text within the slice — leaves the drag collapsed at the
        // anchor.
        resolved.doc.set_text_selection(node, offset, node, offset);
        if let Some((focus_node, focus_offset)) = focus_pos {
            resolved
                .doc
                .update_selection_focus(focus_node, focus_offset);
        }
        let slices = collect_selection_slices(&resolved.doc, offsets, unit, scale);
        // The machine's state is the job's scratch: the slices carry the
        // answer home, and the document's selection is cleared so a
        // later render of the chapter does not bake the highlights into
        // the raster — the view draws them from the slices instead.
        resolved.doc.clear_text_selection();
        Ok(slices)
    }

    /// The word at a point (task 209): hit-tests the point through the
    /// drag's own hit test (208's `find_position`), expands the hit
    /// into the word run around it in the root's laid-out text, and
    /// drives the chapter's machine over the word's span — the same
    /// walk the cross-chapter span runs (set, collect, clear). A point
    /// off the text or on a space selects nothing.
    fn word_at(
        &mut self,
        point: SelectPoint,
        scale: f32,
    ) -> Result<Vec<SelectionSlice>, PageError> {
        // The hit: off the text, nothing selects.
        let Some((node, offset)) = self.find_position(&point, scale)? else {
            return Ok(Vec::new());
        };
        // The word's range around the hit: a hit on a space (or a root
        // without a layout) selects nothing.
        let word = {
            let Some(resolved) = self.resolved.get(&point.unit) else {
                // find_position resolved the chapter at `scale`, so the
                // document is cached there; the fallback pins the
                // invariant rather than panicking.
                return Err(PageError::OutOfRange {
                    what: "unit",
                    index: point.unit,
                    count: self.sources.len(),
                });
            };
            word_range_at(&resolved.doc, node, offset)
        };
        let Some((start, end)) = word else {
            return Ok(Vec::new());
        };
        self.select_chapter_span(point.unit, Some((node, start)), Some((node, end)), scale)
    }
}

/// The inline root's content-box origin in document CSS px (tasks 206
/// and 207): blitz-paint's mapping inverted — the node's absolute
/// position plus its border+padding inset and the subpixel offset, the
/// line boxes sitting `block_offset` below the content box's top. The
/// parley geometry (device px at the layout's scale) sits relative to
/// this origin, divided by the scale.
fn inline_content_origin(node: &Node, text_layout: &TextLayout) -> (f64, f64) {
    let inset = node.final_layout().padding + node.final_layout().border;
    let origin = node.absolute_position(0.0, 0.0);
    let x = f64::from(origin.x)
        + f64::from(inset.left)
        + f64::from(text_layout.content_box_subpixel_offset.x);
    let y = f64::from(origin.y)
        + f64::from(inset.top)
        + f64::from(text_layout.content_box_subpixel_offset.y)
        + f64::from(text_layout.block_offset);
    (x, y)
}

/// One range's selected text (task 207): the layout text's slice with
/// the inline-box sentinels filtered out — the rule
/// `get_selected_text` filters by, per root, so the selection's text
/// reads like the page's. `None` when the slice is out of bounds or
/// empty once filtered: the range contributes nothing.
fn selected_text(text_layout: &TextLayout, start: usize, end: usize) -> Option<String> {
    let text = text_layout.text.get(start..end)?;
    let mut filtered = String::with_capacity(text.len());
    for (index, ch) in text.char_indices() {
        if !text_layout.is_inline_box_char(start + index) {
            filtered.push(ch);
        }
    }
    (!filtered.is_empty()).then_some(filtered)
}

/// The selected ranges as page slices (tasks 207, 208): one range per
/// inline root spanned, in document order — each root's geometry and
/// text cut into page slices by the search's mapping. The slices are
/// keyed by their first page — a root's lines straddle a break only for
/// a block taller than a page — so the answer reads in page order.
fn collect_selection_slices(
    doc: &HtmlDocument,
    offsets: &[f64],
    unit: usize,
    scale: f32,
) -> Vec<SelectionSlice> {
    let scale = f64::from(scale);
    let mut slices: BTreeMap<usize, SelectionSlice> = BTreeMap::new();
    for (node_id, start, end) in doc.get_text_selection_ranges() {
        let Some(node) = doc.get_node(node_id) else {
            continue;
        };
        let Some(text_layout) = node
            .element_data()
            .and_then(|el| el.inline_layout_data.as_ref())
        else {
            continue;
        };
        let (origin_x, origin_y) = inline_content_origin(node, text_layout);
        let anchor_cursor =
            Cursor::from_byte_index(&text_layout.layout, start, Affinity::Downstream);
        let focus_cursor = Cursor::from_byte_index(&text_layout.layout, end, Affinity::Downstream);
        // The range's boxes: parley's selection geometry over the
        // byte range — one rect per line the range touches — mapped
        // to document CSS px and cut into their page slices.
        let mut rects: Vec<TextRect> = Vec::new();
        let mut first_page: Option<usize> = None;
        Selection::new(anchor_cursor, focus_cursor).geometry_with(
            &text_layout.layout,
            |bounds, _| {
                let x = origin_x + bounds.x0 / scale;
                let y = origin_y + bounds.y0 / scale;
                let page = offsets.partition_point(|&top| top <= y).saturating_sub(1);
                first_page.get_or_insert(page);
                rects.push(TextRect {
                    x: x as f32,
                    y: (y - offsets[page]) as f32,
                    width: ((bounds.x1 - bounds.x0) / scale) as f32,
                    height: ((bounds.y1 - bounds.y0) / scale) as f32,
                });
            },
        );
        // The range's page and text: the boxes' first page, and the
        // range's slice with the sentinels filtered, the root's
        // contribution to the selection's text.
        let Some(first_page) = first_page else {
            continue;
        };
        let Some(text) = selected_text(text_layout, start, end) else {
            continue;
        };
        let slice = slices.entry(first_page).or_insert_with(|| SelectionSlice {
            unit,
            page: first_page,
            text: String::new(),
            rects: Vec::new(),
        });
        if !slice.text.is_empty() {
            // The join between the roots' slices: a single space,
            // the rule `get_selected_text` joins with.
            slice.text.push(' ');
        }
        slice.text.push_str(&text);
        slice.rects.extend(rects);
    }
    slices.into_values().collect()
}

/// The chapter's text endpoint (task 208): the first or the last
/// inline root's document position, walked in document order — offset
/// 0 for the start, the laid-out text's length for the end. `None`
/// when the chapter holds no inline root with a layout.
fn inline_root_end(doc: &HtmlDocument, last: bool) -> Option<(NodeId, usize)> {
    fn walk(doc: &HtmlDocument, node: &Node, last: bool, found: &mut Option<(NodeId, usize)>) {
        if node.flags.is_inline_root()
            && let Some(text_layout) = node
                .element_data()
                .and_then(|el| el.inline_layout_data.as_ref())
        {
            // The first root keeps its slot; the last overwrites as
            // the walk reaches it.
            if found.is_none() || last {
                let offset = if last { text_layout.text.len() } else { 0 };
                *found = Some((node.id, offset));
            }
        }
        for &child_id in &node.children {
            if let Some(child) = doc.get_node(child_id) {
                walk(doc, child, last, found);
            }
        }
    }
    let mut found = None;
    walk(doc, doc.root_element(), last, &mut found);
    found
}

/// The document position at a page slice's last text (task 213): walks
/// the DOM in document order, keeps the last inline root with a layout
/// whose box top sits above the slice's bottom, at the end of its
/// laid-out text — the target of a drag into the page's bottom margin,
/// the page's last char. The block-aligned break (task 187) keeps
/// every root the slice holds whole inside it, so the root's text end
/// is the slice's last text position; `None` when the slice holds no
/// such root — a chapter without text.
fn last_root_above(doc: &HtmlDocument, bottom: f64) -> Option<(NodeId, usize)> {
    fn walk(doc: &HtmlDocument, node: &Node, bottom: f64, found: &mut Option<(NodeId, usize)>) {
        if node.flags.is_inline_root()
            && let Some(text_layout) = node
                .element_data()
                .and_then(|el| el.inline_layout_data.as_ref())
            && f64::from(node.absolute_position(0.0, 0.0).y) < bottom
        {
            // The walk's order is the document's: each root above the
            // bottom overwrites the last, the walk's final one the
            // slice's.
            *found = Some((node.id, text_layout.text.len()));
        }
        for &child_id in &node.children {
            if let Some(child) = doc.get_node(child_id) {
                walk(doc, child, bottom, found);
            }
        }
    }
    let mut found = None;
    walk(doc, doc.root_element(), bottom, &mut found);
    found
}

/// The word's byte range at a document position (task 209): the run
/// around the offset in the node's laid-out text. `None` when the node
/// holds no layout or the offset sits on a space — a double-press
/// there selects nothing.
fn word_range_at(doc: &HtmlDocument, node: NodeId, offset: usize) -> Option<(usize, usize)> {
    let node = doc.get_node(node)?;
    let text_layout = node
        .element_data()
        .and_then(|el| el.inline_layout_data.as_ref())?;
    word_range(&text_layout.text, offset)
}

/// The word run around `byte` in `text` (task 209): the maximal run of
/// non-space characters containing it, as a `[start, end)` byte range —
/// the PDF's rule (task 170's `word_range` in `ui/state.rs`) over the
/// inline root's parley-collapsed text, the laid-out text the geometry
/// and the selection machine are indexed by. `None` when `byte` is out
/// of range or sits on a space. Inline-box sentinels are not spaces: a
/// run across one keeps its box's geometry, and the answer's text
/// filters the sentinels out (the `selected_text` rule).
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

/// Walks the chapter's DOM collecting the search hits (task 206): every
/// inline root's laid-out text is matched — the collapsed text the
/// layout's geometry is indexed by — and each match's selection geometry
/// is mapped back to a CSS-px box in its page slice. Text and
/// non-inline nodes contribute nothing of their own; the walk is
/// [`collect_block_tops`]'s shape over the same tree.
fn collect_text_hits(
    doc: &HtmlDocument,
    node: &Node,
    query: &str,
    case_sensitive: bool,
    offsets: &[f64],
    scale: f32,
    hits: &mut Vec<TextHit>,
) {
    if node.flags.is_inline_root()
        && let Some(text_layout) = node
            .element_data()
            .and_then(|el| el.inline_layout_data.as_ref())
    {
        collect_node_hits(
            node,
            text_layout,
            query,
            case_sensitive,
            offsets,
            scale,
            hits,
        );
    }
    for &child_id in &node.children {
        if let Some(child) = doc.get_node(child_id) {
            collect_text_hits(doc, child, query, case_sensitive, offsets, scale, hits);
        }
    }
}

/// One inline root's hits (task 206): the literal `query`'s byte ranges
/// in the root's laid-out text, each range's selection geometry mapped
/// to the match's own box — the union of the geometry's per-line rects —
/// in CSS px within its page slice.
fn collect_node_hits(
    node: &Node,
    text_layout: &TextLayout,
    query: &str,
    case_sensitive: bool,
    offsets: &[f64],
    scale: f32,
    hits: &mut Vec<TextHit>,
) {
    let scale = f64::from(scale);
    for (start, end) in query_ranges(&text_layout.text, query, case_sensitive) {
        // The match's boxes: parley's selection geometry over the byte
        // range — the same API blitz-paint draws its own text selection
        // with — in the layout's device-px space, one rect per line the
        // match touches.
        let anchor = Cursor::from_byte_index(&text_layout.layout, start, Affinity::Downstream);
        let focus = Cursor::from_byte_index(&text_layout.layout, end, Affinity::Downstream);
        let selection = Selection::new(anchor, focus);
        let mut union: Option<(f64, f64, f64, f64)> = None;
        selection.geometry_with(&text_layout.layout, |bounds, _| {
            union = Some(match union {
                Some((x0, y0, x1, y1)) => (
                    x0.min(bounds.x0),
                    y0.min(bounds.y0),
                    x1.max(bounds.x1),
                    y1.max(bounds.y1),
                ),
                None => (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
            });
        });
        let Some((x0, y0, x1, y1)) = union else {
            // A collapsed selection (the range landed inside one cluster)
            // has no geometry: nothing to highlight.
            continue;
        };
        // The box in document CSS px — blitz-paint's mapping inverted:
        // the geometry sits relative to the inline root's content-box
        // origin at the layout's scale.
        let (origin_x, origin_y) = inline_content_origin(node, text_layout);
        let x = origin_x + x0 / scale;
        let y = origin_y + y0 / scale;
        // The page slice the match's top falls in, and the box in the
        // slice's own frame.
        let page = offsets.partition_point(|&top| top <= y).saturating_sub(1);
        hits.push(TextHit {
            page,
            rect: TextRect {
                x: x as f32,
                y: (y - offsets[page]) as f32,
                width: ((x1 - x0) / scale) as f32,
                height: ((y1 - y0) / scale) as f32,
            },
        });
    }
}

/// The byte ranges of the literal `query` in `text` (task 206): the
/// exact matches when the search is case-sensitive, else the matches
/// over the lowercased forms with each range's indices mapped back to
/// `text` — the layout's text is what `Cursor::from_byte_index`
/// consumes, so the ranges must index it, and a char's lowercase
/// expansion can differ in length from the char itself.
fn query_ranges(text: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    if case_sensitive {
        return text
            .match_indices(query)
            .map(|(start, _)| (start, start + query.len()))
            .collect();
    }
    let folded = text.to_lowercase();
    let query = query.to_lowercase();
    // Each original char's position in the folded text, so a folded
    // range maps back to the original's byte indices.
    let mut origins: Vec<(usize, usize)> = Vec::with_capacity(text.chars().count());
    let mut folded_len = 0;
    for (original, ch) in text.char_indices() {
        origins.push((folded_len, original));
        for lower in ch.to_lowercase() {
            folded_len += lower.len_utf8();
        }
    }
    origins.push((folded_len, text.len()));
    let map_back = |folded_idx: usize| {
        let entry = origins.partition_point(|&(folded, _)| folded <= folded_idx);
        origins[entry.saturating_sub(1)].1
    };
    folded
        .match_indices(&query)
        .map(|(start, _)| (map_back(start), map_back(start + query.len())))
        .collect()
}

/// Paints one page of a resolved document: scroll the viewport to the
/// page's slice offset (CSS px from the chapter's top) and rasterize
/// the slice's rows over white — the spike's one-shot shape (180), on
/// the worker thread. The slice ends at the next page's break (task
/// 187), so the page never shows a block cut in half; below the slice,
/// the slot keeps its uniform height as white — the page's bottom
/// margin.
fn paint_page(doc: &mut HtmlDocument, top: f64, slice_height: f64, scale: f32) -> PageImage {
    let (width, height) = page_size(scale);
    // The slice's device rows: the same truncation `page_size` uses,
    // capped at the slot's full height. The sub-pixel row it drops sits
    // below the slice's last row: in the margin before the break, or —
    // when a block ends flush at it — the block's own last row.
    let slice_h = ((slice_height * f64::from(scale)) as u32).min(height);
    doc.set_viewport_scroll(Point { x: 0.0, y: top });
    let buffer = render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| {
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                Color::WHITE,
                None,
                &Rect::new(0.0, 0.0, width as f64, slice_h as f64),
                AntiAliasing::Enabled,
            );
            paint_scene(scene, doc, scale as f64, width, slice_h, 0, 0);
        },
        width,
        slice_h,
    );
    let mut rgba = vec![255u8; (width * height) as usize * 4];
    rgba[..buffer.len()].copy_from_slice(&buffer);
    PageImage {
        width,
        height,
        rgba,
    }
}

/// The render worker's loop: serve jobs until the last sender drops —
/// every [`BlitzPageSource`] clone gone, the book closed. A job that
/// panics ends the thread the same way: later jobs then fail with
/// [`PageError::Worker`], and reopening the book starts a fresh worker.
/// All blitz documents live and die here; they are not `Send`, which is
/// why they never cross this thread (task 184's threading decision).
fn worker_loop(mut state: WorkerState, rx: Receiver<Job>) {
    while let Ok(job) = rx.recv() {
        match job {
            Job::Pages { unit, reply } => {
                let _ = reply.send(state.pages_for(unit, DEFAULT_SCALE));
            }
            Job::Render {
                unit,
                page,
                scale,
                reply,
            } => {
                let _ = reply.send(state.render_page(unit, page, scale));
            }
            Job::Search {
                unit,
                query,
                case_sensitive,
                scale,
                reply,
            } => {
                let _ = reply.send(state.search_chapter(unit, &query, case_sensitive, scale));
            }
            Job::Select {
                anchor,
                focus,
                scale,
                reply,
            } => {
                let _ = reply.send(state.select_range(anchor, focus, scale));
            }
            Job::Word {
                point,
                scale,
                reply,
            } => {
                let _ = reply.send(state.word_at(point, scale));
            }
        }
    }
}

/// Parses and resolves one chapter at `scale`: the viewport is set at
/// parse time (it is parse-time state), the resolve loop ingests fetched
/// resources until nothing new arrives, and the page offsets are picked
/// at block boundaries from the final layout (task 187). Returns the
/// offsets and the document — the caller caches them beside the
/// document, so they outlive a rebuild at another scale. The shape task
/// 180's spike measured, kept verbatim —
/// the blitz API is beta (`=0.3.0-beta.7`), and the spike example is its
/// smoke test.
fn resolve_chapter(
    net: &Arc<ZipNet>,
    source: &SpineSource,
    scale: f32,
) -> (Vec<f64>, HtmlDocument) {
    let (width, height) = page_size(scale);
    let mut doc = HtmlDocument::from_xml(
        source.xhtml(),
        DocumentConfig {
            base_url: Some(format!("{BASE_URL}/{}", source.href())),
            net_provider: Some(Arc::clone(net) as Arc<dyn NetProvider>),
            viewport: Some(Viewport::new(width, height, scale, ColorScheme::Light)),
            ..Default::default()
        },
    );
    // One resolve ingests the previous wave of fetches and may trigger the
    // next; stop once nothing new arrives and nothing critical is pending.
    let mut seen_fetches = usize::MAX;
    for _ in 0..RESOLVE_CAP {
        doc.resolve_at_time_origin();
        let fetches = net.stats().0;
        if fetches == seen_fetches && !doc.has_pending_critical_resources() {
            break;
        }
        seen_fetches = fetches;
    }
    let content_height = f64::from(doc.root_element().final_layout().size.height);
    let offsets = page_offsets(content_height, &block_tops(&doc));
    // The offsets travel back to the caller, which caches them beside
    // the document — they outlive a rebuild at another scale; the page
    // count is their length.
    (offsets, doc)
}

/// The y of every block-box top in a resolved chapter, in CSS px from
/// the chapter's top, in document order — the places a page break may
/// land (task 187). [`page_offsets`] sorts them. The root element is
/// skipped: it always sits at 0 and would pin the first page's start to
/// the margin above the content instead of the content's own top.
fn block_tops(doc: &HtmlDocument) -> Vec<f64> {
    let mut tops = Vec::new();
    for &child_id in &doc.root_element().children {
        if let Some(child) = doc.get_node(child_id) {
            collect_block_tops(doc, child, &mut tops);
        }
    }
    tops
}

/// Walks the chapter's DOM collecting the block-box tops (see
/// [`block_tops`]); text and inline nodes contribute nothing of their
/// own.
fn collect_block_tops(doc: &HtmlDocument, node: &Node, tops: &mut Vec<f64>) {
    if node.try_layout_data().is_some() && is_break_boundary(node) {
        tops.push(f64::from(node.absolute_position(0.0, 0.0).y));
    }
    for &child_id in &node.children {
        if let Some(child) = doc.get_node(child_id) {
            collect_block_tops(doc, child, tops);
        }
    }
}

/// Whether a page break may land at this node's top: a block-level box —
/// blitz's own predicate, which already passes over `display: none`,
/// floats and out-of-flow boxes — or an in-flow replaced element, so an
/// `<img>` moves whole to the next page even at its default inline
/// display.
fn is_break_boundary(node: &Node) -> bool {
    if node.is_or_contains_block() {
        return true;
    }
    let Some(el) = node.element_data() else {
        return false;
    };
    is_replaced_tag(&el.name.local) && node.oof_containing_block.get().is_none()
}

/// The replaced tags — blitz-dom's own list (`is_replaced_element`,
/// crate-private there), mirrored so an inline `<img>` counts as a
/// break boundary.
fn is_replaced_tag(name: &LocalName) -> bool {
    *name == local_name!("img")
        || *name == local_name!("svg")
        || *name == local_name!("canvas")
        || *name == local_name!("video")
        || *name == local_name!("embed")
        || *name == local_name!("iframe")
}

/// The y offsets (CSS px from the chapter's top) each page's slice
/// starts at. Every offset after the first is the last block top at or
/// before `start + PAGE_HEIGHT_CSS`: the break lands between blocks and
/// the page ends early, the margin below it the page's bottom whitespace
/// (task 187). With no block top in that window — a box taller than a
/// page — the offset falls back to `start + PAGE_HEIGHT_CSS` and the box
/// splits: the documented limit.
fn page_offsets(content_height: f64, block_tops: &[f64]) -> Vec<f64> {
    // A top at or past the content's end would open a zero-height
    // slice — a trailing zero-height block, say — so it is not a
    // candidate.
    let mut tops: Vec<f64> = block_tops
        .iter()
        .copied()
        .filter(|&top| top < content_height)
        .collect();
    tops.sort_by(f64::total_cmp);
    tops.dedup();
    let page = PAGE_HEIGHT_CSS as f64;
    // The first page starts at the document's first block top, not at
    // 0: the margin above the content is not something a page should
    // show, and starting a full-page first block at 0 would strand an
    // empty sliver page above it instead.
    let mut start = tops.first().copied().unwrap_or(0.0);
    let mut offsets = vec![start];
    while start + page < content_height {
        let ideal = start + page;
        // The last block top the page can break at without cutting a
        // block open — `rposition` over the sorted tops finds it from
        // the end.
        let cut = tops.iter().rposition(|&top| start < top && top <= ideal);
        start = cut.map_or(ideal, |i| tops[i]);
        offsets.push(start);
    }
    offsets
}

// --- the book's own resources, served to blitz ---

/// A [`NetProvider`] backed by the EPUB zip: every fetch (images, linked
/// CSS, `@font-face` fonts) is a synchronous zip read answered straight
/// to the handler — blitz-dom ingests it on the next resolve, so no
/// async runtime is involved. Fetch counts double as the resolve loop's
/// "is anything still arriving" signal; misses are reported per book,
/// since a miss is a resource the book expected and the zip did not
/// have.
///
/// The spike's resource provider (task 180), moved to core with the
/// pipeline (task 184): [`BlitzPageSource`] builds one per book, and the
/// spike example imports this rather than carrying a copy. The stats
/// (`stats`, `sample_misses`) serve that fidelity report.
pub struct ZipNet {
    epub: Mutex<Epub>,
    fetches: AtomicUsize,
    hits: AtomicUsize,
    misses: AtomicUsize,
    missed_urls: Mutex<Vec<String>>,
}

impl ZipNet {
    /// Wraps an opened EPUB as the resource provider for its chapters.
    /// The app reaches this through [`BlitzPageSource::open`]; the spike
    /// example builds one directly around its own spine walk.
    pub fn new(epub: Epub) -> Self {
        ZipNet {
            epub: Mutex::new(epub),
            fetches: AtomicUsize::new(0),
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
            missed_urls: Mutex::new(Vec::new()),
        }
    }

    /// (fetches, hits, misses) so far — the resolve loop's "is anything
    /// still arriving" signal and the fidelity report's counts.
    pub fn stats(&self) -> (usize, usize, usize) {
        (
            self.fetches.load(Ordering::Relaxed),
            self.hits.load(Ordering::Relaxed),
            self.misses.load(Ordering::Relaxed),
        )
    }

    /// Up to three missed URLs with their errors — a miss is a resource
    /// the book expected and the zip did not have.
    pub fn sample_misses(&self) -> Vec<String> {
        // A poisoned lock means an earlier fetch panicked; the list is
        // report-only, so an empty sample beats failing the report.
        self.missed_urls
            .lock()
            .map(|urls| urls.iter().take(3).cloned().collect())
            .unwrap_or_default()
    }

    /// Reads one zip entry for a resolved resource URL. Blitz resolves
    /// every URL container-absolute (the base url is the chapter's own
    /// manifest href), while rbook resolves bare paths OPF-relative — so
    /// the same entry is addressable in three forms and the first hit
    /// wins: the URL path as-is, the same without its leading slash, and
    /// the package directory's prefix stripped (the OPF-relative form).
    fn read_entry(&self, url_path: &str) -> Result<Vec<u8>, String> {
        // A poisoned lock means a fetch panicked earlier; the archive
        // itself is fine to keep.
        let epub = self.epub.lock().unwrap_or_else(|e| e.into_inner());
        let bare = url_path.trim_start_matches('/');
        let package_dir = epub.package().directory().decode().to_string();
        let opf_relative = bare.strip_prefix(package_dir.as_str()).map(str::to_string);
        let mut candidates = vec![url_path.to_string(), bare.to_string()];
        candidates.extend(opf_relative);
        let mut last_error = None;
        for candidate in candidates {
            match epub.read_resource_bytes(candidate.as_str()) {
                Ok(bytes) => return Ok(bytes),
                Err(err) => last_error = Some(err.to_string()),
            }
        }
        Err(last_error.unwrap_or_else(|| "empty candidate list".to_string()))
    }
}

impl NetProvider for ZipNet {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        self.fetches.fetch_add(1, Ordering::Relaxed);
        let url = request.url.to_string();
        match self.read_entry(request.url.path()) {
            Ok(bytes) => {
                self.hits.fetch_add(1, Ordering::Relaxed);
                handler.bytes(url, Bytes::from(bytes));
            }
            Err(err) => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut missed) = self.missed_urls.lock()
                    && missed.len() < 8
                {
                    missed.push(format!("{url}: {err}"));
                }
                handler.error(url, err);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::core::epub::open_book;
    use crate::core::fixtures_dir;
    use crate::core::open::open_document;
    use blitz_traits::net::{NetHandler, Request, Url};

    fn fixture(name: &str) -> std::path::PathBuf {
        fixtures_dir().join(name)
    }

    /// FNV-1a over the page's pixels: the signature the render tests pin.
    /// A renderer or dependency change that moves a pixel moves this —
    /// the update is then deliberate, recorded in the task's Notes.
    fn checksum(image: &PageImage) -> u64 {
        image.rgba.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    // --- the seam's threading contract ---

    #[test]
    fn page_sources_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PdfPageSource>();
        assert_send_sync::<BlitzPageSource>();
    }

    #[test]
    fn renders_from_a_spawned_thread() {
        let doc = open_document(&fixture("sample.pdf")).expect("fixture opens");
        let source = Arc::new(PdfPageSource::new(doc));
        let rendered = std::thread::spawn(move || {
            let source = &*source;
            let count = source.unit_count().expect("unit count");
            let image = source.render_page(0, 0, 1.0).expect("page renders");
            (count, image.width, image.height)
        })
        .join()
        .expect("the render thread joins");
        assert!(rendered.0 >= 1);
        assert_eq!((rendered.1, rendered.2), (612, 792));
    }

    // --- the PDF side ---

    #[test]
    fn pdf_source_matches_the_document_page_count() {
        let doc = open_document(&fixture("sample.pdf")).expect("fixture opens");
        let expected = doc.page_count().expect("page count");
        let source = PdfPageSource::new(doc);
        assert_eq!(source.unit_count().expect("unit count"), expected);
        assert_eq!(source.unit_pages(0).expect("unit pages"), 1);
        assert!(source.unit_pages(expected).is_err());
        assert!(source.render_page(expected, 0, 1.0).is_err());
    }

    #[test]
    fn pdf_page_renders_with_a_stable_signature() {
        // vector.pdf is the font-independent render pin: three filled
        // rectangles and no text, so the raster depends on no font the
        // machine happens to have (see the signatures' provenance note).
        let doc = open_document(&fixture("vector.pdf")).expect("fixture opens");
        let source = PdfPageSource::new(doc);
        let image = source.render_page(0, 0, 1.0).expect("page renders");
        assert_eq!((image.width, image.height), (612, 792));
        assert_eq!(checksum(&image), PDF_PAGE0_SIGNATURE);
    }

    // --- the EPUB side ---

    #[test]
    fn blitz_source_counts_chapters_like_the_book_seam() {
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        let book = open_book(&fixture("book.epub")).expect("book reads");
        let count = source.unit_count().expect("unit count");
        assert!(count >= 1);
        assert_eq!(count, book.chapters().len());
    }

    #[test]
    fn blitz_source_searches_a_chapter_text() {
        // Task 206: a chapter's search returns the matches' boxes in
        // CSS px within the page slice's frame — one hit per match,
        // inside the 800×1131 slice, and case sensitivity holds.
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        let hits = source
            .search_chapter(0, "stormy", false, 1.0)
            .expect("chapter searches");
        assert_eq!(hits.len(), 1, "one \"stormy\" in chapter 1");
        let hit = &hits[0];
        assert_eq!(hit.page, 0);
        assert!(hit.rect.x > 0.0, "the match sits past the margin");
        assert!(hit.rect.width > 0.0 && hit.rect.height > 0.0);
        assert!(hit.rect.x + hit.rect.width <= PAGE_WIDTH_CSS as f32 + 1.0);
        assert!(hit.rect.y >= 0.0 && hit.rect.y + hit.rect.height <= PAGE_HEIGHT_CSS as f32);

        let case = source
            .search_chapter(0, "STORMY", true, 1.0)
            .expect("chapter searches");
        assert!(
            case.is_empty(),
            "case-sensitive search misses the lowercase"
        );
        assert!(
            source
                .search_chapter(0, "", false, 1.0)
                .expect("chapter searches")
                .is_empty(),
            "an empty query matches nothing"
        );
        let insensitive = source
            .search_chapter(0, "STORMY", false, 1.0)
            .expect("chapter searches");
        assert_eq!(insensitive.len(), 1, "case-insensitive search hits");
    }

    #[test]
    fn blitz_source_selects_a_dragged_range() {
        // Task 207: a drag's anchor and focus points resolve through
        // the worker's selection state machine — the answer carries the
        // selected text and the per-line highlight boxes in slice-local
        // CSS px, one slice per page the selection touches.
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        // The search's hit box gives the drag's points: press a pixel
        // inside the word's left edge, drag to its right.
        let hits = source
            .search_chapter(0, "stormy", false, 1.0)
            .expect("chapter searches");
        let hit = hits[0];
        let mid_y = hit.rect.y + hit.rect.height / 2.0;
        let point = |x| SelectPoint {
            unit: 0,
            page: hit.page,
            x,
            y: mid_y,
        };
        let slices = source
            .select_range(
                point(hit.rect.x + 1.0),
                point(hit.rect.x + hit.rect.width - 1.0),
                1.0,
            )
            .expect("the range selects");
        assert_eq!(slices.len(), 1, "the drag stays on one page");
        let slice = &slices[0];
        assert_eq!(slice.unit, 0);
        assert_eq!(slice.page, hit.page);
        assert!(
            slice.text.contains("stormy"),
            "the selected text: {:?}",
            slice.text
        );
        assert!(!slice.rects.is_empty(), "the selection highlights");
        for rect in &slice.rects {
            assert!(rect.x >= 0.0 && rect.x + rect.width <= PAGE_WIDTH_CSS as f32 + 1.0);
            assert!(rect.y >= 0.0 && rect.y + rect.height <= PAGE_HEIGHT_CSS as f32 + 1.0);
        }
    }

    /// Task 208: a drag whose endpoints sit in different chapters
    /// selects across them — one slice per touched page in page order,
    /// the spine-first chapter from its endpoint to the chapter's text
    /// end, the spine-last chapter from the text start to its
    /// endpoint — in both drag directions (the machine normalizes
    /// direction; the answer reads in page order either way).
    #[test]
    fn blitz_source_selects_across_chapters() {
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        // The fixture's words and their hit boxes: "stormy" in chapter
        // 1 (unit 0), "continues" in chapter 2 (unit 1) — the search's
        // boxes give the drag's points, the same frame the points take.
        let stormy = &source
            .search_chapter(0, "stormy", false, 1.0)
            .expect("chapter searches")[0];
        let continues = &source
            .search_chapter(1, "continues", false, 1.0)
            .expect("chapter searches")[0];
        let point = |unit: usize, hit: &TextHit, at_right_edge: bool| SelectPoint {
            unit,
            page: hit.page,
            x: if at_right_edge {
                hit.rect.x + hit.rect.width - 1.0
            } else {
                hit.rect.x + 1.0
            },
            y: hit.rect.y + hit.rect.height / 2.0,
        };

        // Down the spine: the anchor in chapter 1, the focus in
        // chapter 2 — chapter 1's slice runs to the chapter's end
        // (past "really."), chapter 2's starts at the chapter's start
        // (the heading) and reaches the focus's word.
        let slices = source
            .select_range(point(0, stormy, false), point(1, continues, true), 1.0)
            .expect("the range selects");
        assert_eq!(slices.len(), 2, "one slice per touched chapter");
        assert_eq!((slices[0].unit, slices[0].page), (0, 0), "page order");
        assert_eq!((slices[1].unit, slices[1].page), (1, 0), "page order");
        assert!(
            slices[0].text.contains("stormy") && slices[0].text.contains("really"),
            "chapter 1's slice: {:?}",
            slices[0].text
        );
        assert!(
            slices[1].text.contains("Chapter 2") && slices[1].text.contains("story"),
            "chapter 2's slice: {:?}",
            slices[1].text
        );
        assert!(!slices[0].rects.is_empty(), "chapter 1 highlights");
        assert!(!slices[1].rects.is_empty(), "chapter 2 highlights");

        // Up the spine: the endpoints swapped — the same two slices in
        // the same page order (the machine normalizes the direction).
        let slices = source
            .select_range(point(1, continues, true), point(0, stormy, false), 1.0)
            .expect("the range selects");
        assert_eq!(slices.len(), 2, "one slice per touched chapter");
        assert_eq!((slices[0].unit, slices[0].page), (0, 0), "page order");
        assert_eq!((slices[1].unit, slices[1].page), (1, 0), "page order");

        // The anchor in the page's bottom margin selects nothing —
        // the press's parity (task 213): the margin belongs to the
        // page for a drag's focus, not for an anchor off the text.
        let off_text = SelectPoint {
            unit: 0,
            page: 0,
            x: 0.0,
            y: 1100.0,
        };
        let slices = source
            .select_range(off_text, point(1, continues, true), 1.0)
            .expect("the range selects");
        assert!(slices.is_empty(), "the anchor off the text: {:?}", slices);
        // The spine-last endpoint in the page's bottom margin extends
        // to the chapter's last text char (task 213's edge rule — the
        // margin belongs to the page): the range runs to "here.".
        let margin_last = SelectPoint {
            unit: 1,
            page: 0,
            x: 100.0,
            y: 1100.0,
        };
        let slices = source
            .select_range(point(0, stormy, false), margin_last, 1.0)
            .expect("the range selects");
        assert_eq!(slices.len(), 2, "one slice per touched chapter");
        assert!(
            slices[1].text.contains("Chapter 2") && slices[1].text.contains("here."),
            "chapter 2's slice to its end: {:?}",
            slices[1].text
        );
        // The symmetric leg: a focus off the text within the slice
        // still collapses — 207's rule (task 213 refined it: the
        // page's bottom margin belongs to the page, a point off the
        // text elsewhere does not). The point sits in the gap between
        // the chapter's two blocks — the h1's box ends at 43, the
        // paragraph starts at 64 — inside the slice, on no text.
        let off_text_last = SelectPoint {
            unit: 1,
            page: 0,
            x: 400.0,
            y: 50.0,
        };
        let slices = source
            .select_range(point(0, stormy, false), off_text_last, 1.0)
            .expect("the range selects");
        assert!(slices.is_empty(), "the focus off the text: {:?}", slices);
    }

    /// Task 209: the word hit-test at a point — the word's range
    /// selects and the answer carries the same slices the drag
    /// answers (one slice, exactly the word's text and boxes); a point
    /// off the text selects nothing.
    #[test]
    fn blitz_source_selects_the_word_at_a_point() {
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        // The fixture's word and its hit box: "stormy" in chapter 1
        // (unit 0) — the search's box gives the double-press's point,
        // the same frame the points take.
        let stormy = &source
            .search_chapter(0, "stormy", false, 1.0)
            .expect("chapter searches")[0];
        let center_y = stormy.rect.y + stormy.rect.height / 2.0;
        let point = SelectPoint {
            unit: 0,
            page: stormy.page,
            x: stormy.rect.x + stormy.rect.width / 2.0,
            y: center_y,
        };
        let slices = source.word_at(point, 1.0).expect("the word selects");
        assert_eq!(slices.len(), 1, "exactly one slice");
        assert_eq!((slices[0].unit, slices[0].page), (0, stormy.page));
        assert_eq!(slices[0].text, "stormy", "exactly the word");
        assert!(!slices[0].rects.is_empty(), "the word highlights");
        for rect in &slices[0].rects {
            assert!(rect.x >= 0.0 && rect.x + rect.width <= PAGE_WIDTH_CSS as f32 + 1.0);
            assert!(rect.y >= 0.0 && rect.y + rect.height <= PAGE_HEIGHT_CSS as f32 + 1.0);
        }

        // A point off the text selects nothing — the page's bottom
        // margin included (task 213: the word's point stays strict,
        // the press's parity); y=1100 sits below the content's end,
        // in the margin.
        let off_text = SelectPoint {
            unit: 0,
            page: 0,
            x: 0.0,
            y: 1100.0,
        };
        let slices = source.word_at(off_text, 1.0).expect("the word selects");
        assert!(slices.is_empty(), "off the text: {:?}", slices);
    }

    /// Task 213: a drag whose focus sits in the page's bottom margin —
    /// the white space the block-aligned break (task 187) leaves below
    /// the slice's last text — extends to the page's last text char,
    /// the book's mirror of the PDF's edge rule (task 171): the
    /// selection never leaves the page. Today the margin's point maps
    /// past the slice — into the next page's text on a multi-page
    /// chapter, past the content's end on the fixture's single-page
    /// chapter, where the drag collapses at the anchor; the rule is
    /// the same either way.
    #[test]
    fn blitz_source_a_drag_into_the_bottom_margin_extends_to_the_page_last_char() {
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        // The fixture's last paragraph of chapter 1: "The second
        // paragraph of the book & then some — really." — the search's
        // box gives the anchor inside the paragraph; the focus sits in
        // the page's bottom margin, below the content's end (the
        // slice's bottom on the single-page chapter).
        let second = &source
            .search_chapter(0, "second", false, 1.0)
            .expect("chapter searches")[0];
        let anchor = SelectPoint {
            unit: 0,
            page: second.page,
            x: second.rect.x + 1.0,
            y: second.rect.y + second.rect.height / 2.0,
        };
        let margin = SelectPoint {
            unit: 0,
            page: second.page,
            x: 100.0,
            y: 1100.0,
        };
        let slices = source
            .select_range(anchor, margin, 1.0)
            .expect("the range selects");
        assert_eq!(slices.len(), 1, "the drag stays on the page");
        assert_eq!((slices[0].unit, slices[0].page), (0, second.page));
        assert!(
            slices[0].text.contains("second") && slices[0].text.contains("really"),
            "the paragraph selected through the page's last char: {:?}",
            slices[0].text
        );
        assert!(!slices[0].rects.is_empty(), "the selection highlights");
        for rect in &slices[0].rects {
            assert!(rect.x >= 0.0 && rect.x + rect.width <= PAGE_WIDTH_CSS as f32 + 1.0);
            assert!(rect.y >= 0.0 && rect.y + rect.height <= PAGE_HEIGHT_CSS as f32 + 1.0);
        }
    }

    /// Task 209: the word rule's boundaries — the run around a
    /// character is the maximal run of non-space characters, and a
    /// press on a space (or out of range) selects nothing. The rule
    /// over the laid-out text; the seam pin above pins the job's
    /// answer shape.
    #[test]
    fn word_range_pins_the_space_boundary() {
        // "It was a dark and stormy night." — "stormy" at 18..24.
        let text = "It was a dark and stormy night.";
        assert_eq!(
            word_range(text, 18),
            Some((18, 24)),
            "the word's first char"
        );
        assert_eq!(word_range(text, 21), Some((18, 24)), "the word's middle");
        assert_eq!(word_range(text, 23), Some((18, 24)), "the word's last char");
        assert_eq!(word_range(text, 17), None, "the space before it");
        assert_eq!(word_range(text, 24), None, "the space after it");
        assert_eq!(word_range(text, text.len()), None, "past the end");
    }

    #[test]
    fn blitz_chapter_slices_into_pages_and_renders() {
        // blocks.epub is the font-independent render pin: fixed-height
        // blocks and one image, no text, so the raster depends on no
        // font the machine happens to have (see the signatures'
        // provenance note). It also slices into several pages, which
        // the book fixtures are too small to do.
        let source = Arc::new(BlitzPageSource::open(&fixture("blocks.epub")).expect("book opens"));
        // Render through the source from a spawned thread: the worker
        // handoff is part of the seam (task 184), not a UI detail.
        let worker_source = Arc::clone(&source);
        let (pages, size, signature) = std::thread::spawn(move || {
            let source = &*worker_source;
            let pages = source.unit_pages(0).expect("unit pages");
            let image = source
                .render_page(0, 0, DEFAULT_SCALE)
                .expect("page renders");
            (pages, (image.width, image.height), checksum(&image))
        })
        .join()
        .expect("the render thread joins");
        assert!(pages >= 1);
        assert_eq!(page_size(DEFAULT_SCALE), size);
        assert_eq!(signature, BLITZ_PAGE0_SIGNATURE);
        // The page count is cached once known: the main thread's ask
        // returns it without a re-resolve.
        assert_eq!(source.unit_pages(0).expect("unit pages again"), pages);
        if pages > 1 {
            let second = source
                .render_page(0, 1, DEFAULT_SCALE)
                .expect("page 1 renders");
            assert_eq!((second.width, second.height), size);
        }
        assert!(source.render_page(0, pages, DEFAULT_SCALE).is_err());
    }

    #[test]
    fn blitz_render_at_a_new_scale_rebuilds_the_chapter() {
        let source = BlitzPageSource::open(&fixture("book.epub")).expect("book opens");
        let small = source.render_page(0, 0, 1.0).expect("page renders");
        assert_eq!(page_size(1.0), (small.width, small.height));
        // The page count survives the scale change: cached once known,
        // no re-resolve behind it.
        let pages = source.unit_pages(0).expect("unit pages");
        assert!(pages >= 1);
        // A different scale rebuilds the document (the viewport is
        // parse-time state) — same chapter, doubled pixels.
        let doubled = source.render_page(0, 0, 2.0).expect("page renders");
        assert_eq!(page_size(2.0), (doubled.width, doubled.height));
        assert_eq!(source.unit_pages(0).expect("unit pages after"), pages);
        let count = source.unit_count().expect("unit count");
        assert!(source.unit_pages(count).is_err());
    }

    // --- block-aligned page breaks (task 187) ---

    /// Whether a raster's last device row is pure white: the page ends
    /// in its bottom margin, not mid-block.
    fn last_row_is_white(image: &PageImage) -> bool {
        let row = (image.height - 1) as usize * image.width as usize * 4;
        image.rgba[row..].iter().all(|&byte| byte == 255)
    }

    /// Whether a raster carries the fixture image's red — the only red
    /// thing in `blocks.epub`.
    fn has_red(image: &PageImage) -> bool {
        image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 200 && px[1] < 80 && px[2] < 80)
    }

    #[test]
    fn book_pages_end_in_whitespace_not_mid_block() {
        let source = BlitzPageSource::open(&fixture("blocks.epub")).expect("book opens");
        let pages = source.unit_pages(0).expect("unit pages");
        assert!(pages >= 2, "the fixture chapter must slice into pages");
        for page in 0..pages {
            let image = source
                .render_page(0, page, DEFAULT_SCALE)
                .expect("page renders");
            assert!(
                last_row_is_white(&image),
                "page {page} ends mid-block: its last raster row carries content"
            );
        }
    }

    #[test]
    fn book_image_moves_whole_to_a_single_page() {
        let source = BlitzPageSource::open(&fixture("blocks.epub")).expect("book opens");
        let pages = source.unit_pages(0).expect("unit pages");
        let with_red: Vec<usize> = (0..pages)
            .filter(|&page| {
                has_red(
                    &source
                        .render_page(0, page, DEFAULT_SCALE)
                        .expect("page renders"),
                )
            })
            .collect();
        assert_eq!(
            with_red.len(),
            1,
            "the fixture image is cut across pages {with_red:?}"
        );
    }

    // --- the resource provider ---

    /// What a fetch's handler received — the test's eyes on the
    /// provider's answer.
    #[derive(Default)]
    struct Recording {
        bytes: Mutex<Option<(String, usize)>>,
        error: Mutex<Option<String>>,
    }

    impl Recording {
        fn bytes(&self) -> Option<(String, usize)> {
            self.bytes.lock().unwrap().clone()
        }
        fn error(&self) -> Option<String> {
            self.error.lock().unwrap().clone()
        }
    }

    struct RecordingHandler(Arc<Recording>);

    impl NetHandler for RecordingHandler {
        fn bytes(self: Box<Self>, resolved_url: String, bytes: Bytes) {
            *self.0.bytes.lock().unwrap() = Some((resolved_url, bytes.len()));
        }
        fn error(self: Box<Self>, url: String, error: String) {
            *self.0.error.lock().unwrap() = Some(format!("{url}: {error}"));
        }
    }

    #[test]
    fn zipnet_serves_book_entries_and_reports_misses() {
        let book = Epub::open(fixture("book.epub")).expect("book opens");
        let sources = epub::xhtml_chapters(&book).expect("spine reads");
        let net = ZipNet::new(book);
        assert_eq!(net.stats(), (0, 0, 0));
        assert!(net.sample_misses().is_empty());

        // A hit: the first chapter's own entry, addressed the way
        // resolve_chapter addresses it — the bytes reach the handler
        // and the counts move.
        let hit_url = format!("{BASE_URL}/{}", sources[0].href());
        let hit = Arc::new(Recording::default());
        net.fetch(
            0,
            Request::get(Url::parse(&hit_url).expect("url parses")),
            Box::new(RecordingHandler(Arc::clone(&hit))),
        );
        assert_eq!(net.stats(), (1, 1, 0));
        let (served, len) = hit.bytes().expect("the handler got bytes");
        assert_eq!(served, hit_url);
        assert!(len > 0);

        // A miss: a resource the book did not have — the handler hears
        // the error, and the sample names it.
        let miss_url = format!("{BASE_URL}/no/such.css");
        let miss = Arc::new(Recording::default());
        net.fetch(
            0,
            Request::get(Url::parse(&miss_url).expect("url parses")),
            Box::new(RecordingHandler(Arc::clone(&miss))),
        );
        assert_eq!(net.stats(), (2, 1, 1));
        assert!(miss.error().is_some());
        let sample = net.sample_misses();
        assert_eq!(sample.len(), 1);
        assert!(sample[0].starts_with(&miss_url));
    }

    // Pixel-signature pins over font-independent fixtures, so a page's
    // hash is the same on every machine. The originals pinned
    // system-font renders (sample.pdf's Helvetica, book.epub's serif):
    // those hash differently wherever the installed font set differs,
    // which is what failed CI — the runner's fonts are not the dev
    // machine's. vector.pdf (three filled rectangles) and blocks.epub
    // (fixed blocks + image) carry no text, so neither raster consults
    // a font. Recorded 2026-12-15 (debug profile, rustc 1.100.1) and
    // verified identical under a 0-font fontconfig: vector.pdf page 0
    // at scale 1.0, blocks.epub chapter 0 page 0 at scale 2.0. A pixel
    // anywhere in a page moves the value; updating it is a deliberate,
    // recorded change (task Notes convention).
    const PDF_PAGE0_SIGNATURE: u64 = 9606741383426388709;
    const BLITZ_PAGE0_SIGNATURE: u64 = 16515218518341071141;
}
