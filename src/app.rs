//! The iced application: the message type, the boot and update wiring, and
//! the background render task. `main.rs` runs `boot`/`update`/`view`; the
//! UI integration tests (`tests/ui/`) drive the same functions headlessly.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use iced::futures::{StreamExt, stream};
use iced::widget::image::Handle;
use iced::widget::operation::{AbsoluteOffset, focus, scroll_to};

use crate::core;
use crate::ui::{self, THUMBNAIL_SCALE};

/// A page, a thumbnail, the user's scroll, a clicked thumbnail, the
/// search field, the left pane's mode toggle, or the open-file button
/// and the file picker's result.
#[derive(Clone)]
pub enum Message {
    PageRendered {
        index: usize,
        image: Handle,
    },
    ThumbnailRendered {
        index: usize,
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
    /// The user clicked the thumbnail of page `page`: scroll the main
    /// pane to that page.
    ThumbnailClicked {
        page: usize,
    },
    /// The user pressed the search open or close button.
    SearchToggled,
    /// The user typed `query` into the search field.
    QueryChanged {
        query: String,
    },
    /// The user pressed the search next or previous button.
    SearchStep {
        step: ui::SearchStep,
    },
    /// The user pressed the left pane's mode toggle button.
    LeftModeToggled,
    /// The user zoomed the main pane — the menu bar's `+`/`−`/`100%`
    /// buttons or Ctrl+wheel over it.
    Zoom {
        change: ui::Zoom,
    },
    /// The user typed `text` into the menu bar's jump-to-page field
    /// (task 060): the field shows it until it is submitted or a scroll
    /// report makes it mirror the scroll state again.
    JumpField {
        text: String,
    },
    /// The user submitted the menu bar's jump-to-page field (task 060)
    /// with `text`: scroll both panes to the page it names.
    JumpSubmitted {
        text: String,
    },
    /// The user pressed the menu bar's "Open" button: pick a file.
    OpenFile,
    /// The user chose a file to open — the picker returned `path`, or they
    /// pressed a recent-files entry: open it, replacing the loaded document.
    FileChosen {
        path: PathBuf,
    },
    /// The user cancelled the file picker.
    FilePickerCancelled,
}

/// App state at startup: the document named by the first command-line
/// argument, with its images rendering in the background. With no
/// argument the app starts empty: the menu bar's "Open" button is the
/// way in.
pub fn boot() -> (ui::App, Task<Message>) {
    match std::env::args().nth(1) {
        Some(argument) => boot_with(&PathBuf::from(argument)),
        None => empty_app(),
    }
}

/// The app with no document: the recent-files list loaded for display, and
/// the menu bar's "Open" button the way in.
fn empty_app() -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    app.load_recents(&recents_file());
    (app, Task::none())
}

/// Open the document at `path` and, on success, prepare the app for it.
/// On open error, log it and leave the app empty but usable.
pub fn boot_with(path: &Path) -> (ui::App, Task<Message>) {
    match core::open::open_document(path) {
        Ok(document) => load_document(Arc::new(document), path),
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

/// Ask the user to pick a file, on a background thread: rfd's picker
/// blocks that thread until the user acts, so iced's event loop never
/// blocks, and the result reaches `update` as `FileChosen` or
/// `FilePickerCancelled`.
fn open_file_picker() -> Task<Message> {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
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

/// Open the file `path` the picker returned, replacing the loaded
/// document on success; on open error, log it and leave the current
/// document untouched.
fn open_chosen(app: &mut ui::App, path: PathBuf) -> Task<Message> {
    match core::open::open_document(&path) {
        Ok(document) => {
            let document = Arc::new(document);
            // Shared: `App` keeps one `Arc` for text search and
            // bookmarks; the render task takes the other.
            app.load(Arc::clone(&document));
            // Record the open in the recent-files list (task 022): the core
            // moves it to the front, drops duplicates, keeps the top 5, and
            // persists it.
            app.record_recent(&recents_file(), &path);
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
            Task::batch(vec![first_render(app, document), scroll_panes_to(0.0, 0.0)])
        }
        Err(e) => {
            tracing::error!(%e, "failed to open document");
            Task::none()
        }
    }
}

/// Command `pane` to scroll to an absolute top `offset`. Shared by the
/// arms that scroll a single pane to a known page: a scroll that changed
/// the visible page, a thumbnail click, and re-centering after a mode
/// switch.
fn command_scroll(pane: ui::Pane, offset: f32) -> Task<Message> {
    scroll_to(pane.id(), AbsoluteOffset { x: 0.0, y: offset })
}

/// Command both panes to absolute top offsets; used by the search-step
/// arm (both land on the result's page) and by opening a new document
/// (both land on page one). The commands' own confirmation reports
/// (programmatic scrolls fire `on_scroll` on the next redraw) name the
/// same page when they arrive, so the app dedupes them and the panes
/// cannot sync-loop.
fn scroll_panes_to(main_top: f32, left_top: f32) -> Task<Message> {
    Task::batch(vec![
        command_scroll(ui::Pane::Main, main_top),
        command_scroll(ui::Pane::Left, left_top),
    ])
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

/// Store a rendered page or thumbnail (evicting what the viewports left
/// behind, task 057), resync the panes after the user scrolled one of
/// them, scroll the main pane to a clicked thumbnail's
/// page, update the search field's state (its query and stepping
/// through the results, which scrolls both panes), switch the left
/// pane's mode (re-centering the previews on the current page when
/// switching back to them), or open a picked file (replacing the loaded
/// document).
pub fn update(app: &mut ui::App, message: Message) -> Task<Message> {
    match message {
        Message::PageRendered { index, image } => {
            app.complete_page(index, image);
            // The render can land after the user scrolled past its page
            // (task 057): evict what the viewports left behind.
            app.evict_offscreen();
            Task::none()
        }
        Message::ThumbnailRendered { index, image } => {
            app.complete_thumbnail(index, image);
            app.evict_offscreen();
            Task::none()
        }
        Message::Scrolled {
            pane,
            offset,
            viewport_height,
        } => {
            // The report's two consequences (task 056): the panes'
            // sync, and the pages the reporting pane newly needs
            // rendered.
            let (sync, pages) = app.on_scrolled(pane, offset, viewport_height).into_parts();
            // The report settled the pane's position: what the viewports
            // left behind is evicted (task 057).
            app.evict_offscreen();
            let sync_task = sync.map(|(target, offset)| {
                // The visible page changed: command the other pane to
                // it.
                command_scroll(target, offset)
            });
            let render_task = if pages.is_empty() {
                None
            } else {
                // The viewport the report names: one background render
                // per new page, nearest first. A report cannot name
                // pages while no document is loaded.
                app.document().map(|doc| {
                    let scale = match pane {
                        // The main pane renders at the user's zoom; the
                        // thumbnails never do (task 059).
                        ui::Pane::Main => app.zoom(),
                        ui::Pane::Left => THUMBNAIL_SCALE,
                    };
                    render_task(doc, pane, scale, pages)
                })
            };
            match (sync_task, render_task) {
                // Neither — the panes' own confirmation, the same page
                // again: no task, which keeps the panes from scrolling
                // each other in a loop.
                (None, None) => Task::none(),
                (Some(task), None) | (None, Some(task)) => task,
                (Some(first), Some(second)) => Task::batch([first, second]),
            }
        }
        Message::ThumbnailClicked { page } => match app.on_thumbnail_click(page) {
            // Command the main pane to the clicked page's top.
            Some((target, offset)) => command_scroll(target, offset),
            // No such page (nothing loaded): nothing to do.
            None => Task::none(),
        },
        Message::SearchToggled => {
            app.toggle_search();
            focus_search_if_open(app.search().is_open())
        }
        Message::QueryChanged { query } => {
            app.on_query(&query);
            Task::none()
        }
        Message::SearchStep { step } => match app.on_search_step(step == ui::SearchStep::Next) {
            Some((main_top, left_top)) => scroll_panes_to(main_top, left_top),
            // Nothing to step to: closed, no matches, or unprepared page.
            None => Task::none(),
        },
        Message::Zoom { change } => {
            let Some((pages, offset)) = app.set_zoom(change) else {
                // No document, or the scale did not move (a step at a
                // clamp, a 100% that is already at 100%).
                return Task::none();
            };
            // The pane's geometry changed: command it to the offset that
            // keeps the current page's top in view. The confirmation
            // report names that same page, so it dedupes (no sync loop);
            // a stale-geometry report that lands before the command is
            // the same self-healing race as a document change.
            let scroll = command_scroll(ui::Pane::Main, offset);
            match app.document() {
                // `set_zoom` returned, so a document is loaded; its
                // viewport's pages re-render at the new scale.
                Some(doc) => {
                    Task::batch([scroll, render_task(doc, ui::Pane::Main, app.zoom(), pages)])
                }
                None => scroll,
            }
        }
        Message::JumpField { text } => {
            // The field shows the typed text until a submit or a scroll
            // report makes it mirror the scroll state again.
            app.on_jump_field(&text);
            Task::none()
        }
        Message::JumpSubmitted { text } => {
            // The submit drops the typed text, so the field mirrors the
            // (new) current page again.
            app.clear_jump_field();
            match ui::parse_jump_page(&text).and_then(|page| app.jump_to_page(page)) {
                Some(((_, main_top), (_, left_top))) => {
                    // Both panes land on the page (top-aligned, deduped);
                    // their confirmation reports request the renders, as in
                    // the search-step arm.
                    scroll_panes_to(main_top, left_top)
                }
                // No document, or the text named no page: nothing to do.
                None => Task::none(),
            }
        }
        Message::LeftModeToggled => match app.toggle_left_mode() {
            // Switched back to pages: recenter the previews on the current
            // page; the confirmation report is deduped, so no sync loop.
            Some((target, offset)) => command_scroll(target, offset),
            // Switched to bookmarks (or nothing loaded): the shared
            // scrollable keeps its position, so nothing to command.
            None => Task::none(),
        },
        Message::OpenFile => {
            // The picker blocks its own thread, not iced's event loop.
            open_file_picker()
        }
        Message::FileChosen { path } => open_chosen(app, path),
        Message::FilePickerCancelled => Task::none(),
    }
}

/// Full window layout. The pane scrollables report the user's scrolling,
/// the left pane reports clicked thumbnails, the menu bar reports the
/// open-file button, the recents entries, the search field, the left
/// pane's mode toggle, the main pane's zoom buttons, and the
/// jump-to-page field; all other messages come from the background render
/// task.
pub fn view(app: &ui::App) -> iced::Element<'_, Message> {
    app.view(
        || Message::OpenFile,
        |path| Message::FileChosen { path },
        |offset, viewport_height| Message::Scrolled {
            pane: ui::Pane::Left,
            offset,
            viewport_height,
        },
        |page| Message::ThumbnailClicked { page },
        |offset, viewport_height| Message::Scrolled {
            pane: ui::Pane::Main,
            offset,
            viewport_height,
        },
        || Message::SearchToggled,
        |query| Message::QueryChanged { query },
        |step| Message::SearchStep { step },
        || Message::LeftModeToggled,
        |change| Message::Zoom { change },
        |text| Message::JumpField { text },
        |text| Message::JumpSubmitted { text },
    )
    .into()
}

/// Prepare the app for `document` (already opened from `path`) and start
/// background rendering of the pages both viewports name at the top of
/// the document (task 056). The document is only shared, never opened:
/// `App::load` stores one `Arc` for text search and bookmarks, the render
/// tasks take the others. The open is recorded in the recent-files list
/// (task 022).
fn load_document(document: Arc<core::open::Document>, path: &Path) -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    app.load(Arc::clone(&document));
    app.record_recent(&recents_file(), path);
    let task = first_render(&mut app, document);
    (app, task)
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
        render_task(Arc::clone(&doc), ui::Pane::Main, app.zoom(), main_pages),
        render_task(doc, ui::Pane::Left, THUMBNAIL_SCALE, left_pages),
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
) -> Task<Message> {
    Task::stream(
        stream::iter(pages)
            .then(move |index| {
                let doc = Arc::clone(&doc);
                async move {
                    match core::render::render_page(&doc, index, scale) {
                        Ok(page) => Some(render_message(pane, index, page)),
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

/// The message for `pane`'s render of `index`.
fn render_message(pane: ui::Pane, index: usize, page: core::render::PageImage) -> Message {
    let image = Handle::from_rgba(page.width, page.height, page.rgba);
    match pane {
        ui::Pane::Main => Message::PageRendered { index, image },
        ui::Pane::Left => Message::ThumbnailRendered { index, image },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn boot_with_error_keeps_app_usable() {
        let (app, _task) = boot_with(Path::new("/nonexistent/provoli-test-missing.pdf"));
        assert!(!app.has_page());
        let _element = app.view(
            || (),
            |_| (),
            |_, _| (),
            |_| (),
            |_, _| (),
            || (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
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
        let _element = app.view(
            || (),
            |_| (),
            |_, _| (),
            |_| (),
            |_, _| (),
            || (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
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
        iced::futures::executor::block_on(async {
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
        assert!(task_messages(render_task(doc, ui::Pane::Main, 1.0, pages)).is_empty());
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

    #[test]
    fn update_stores_rendered_page() {
        let mut app = ui::App::new();
        app.prepare_pages(&[(2, 2)]);
        let _task = update(
            &mut app,
            Message::PageRendered {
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
        assert_eq!(app.search().current_position(), Some((1, 2)));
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
    fn update_left_mode_toggle_flips_mode() {
        let mut app = ui::App::new();
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);

        let _task = update(&mut app, Message::LeftModeToggled);
        assert_eq!(app.left_mode(), ui::LeftMode::Bookmarks);

        let _task = update(&mut app, Message::LeftModeToggled);
        assert_eq!(app.left_mode(), ui::LeftMode::Pages);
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
}
