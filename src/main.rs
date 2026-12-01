mod core;
mod ui;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use iced::futures::{StreamExt, stream};
use iced::widget::image::Handle;
use iced::widget::operation::{AbsoluteOffset, focus, scroll_to};

use ui::PAGE_SCALE;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tracing::info!("provoli started");

    iced::application(boot, update, view).title("Provoli").run()
}

/// A page, a thumbnail, the user's scroll, a clicked thumbnail, the
/// search field, or the left pane's mode toggle.
#[derive(Clone)]
enum Message {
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
}

/// App state at startup: the fixture document's pages, with their images
/// rendering in the background.
fn boot() -> (ui::App, Task<Message>) {
    boot_with(&fixture_path("sample.pdf"))
}

/// Open the document at `path` and, on success, prepare the app for it.
/// On open error, log it and leave the app empty but usable.
fn boot_with(path: &Path) -> (ui::App, Task<Message>) {
    match core::open::open_document(path) {
        Ok(document) => load_document(Arc::new(document)),
        Err(e) => {
            tracing::error!(%e, "failed to open document");
            (ui::App::new(), Task::none())
        }
    }
}

/// Store a rendered page or thumbnail, resync the panes after the user
/// scrolled one of them, scroll the main pane to a clicked thumbnail's
/// page, update the search field's state (its query and stepping
/// through the results, which scrolls both panes), or switch the left
/// pane's mode, re-centering the previews on the current page when
/// switching back to them.
fn update(app: &mut ui::App, message: Message) -> Task<Message> {
    match message {
        Message::PageRendered { index, image } => {
            app.complete_page(index, image);
            Task::none()
        }
        Message::ThumbnailRendered { index, image } => {
            app.complete_thumbnail(index, image);
            Task::none()
        }
        Message::Scrolled {
            pane,
            offset,
            viewport_height,
        } => match app.on_scrolled(pane, offset, viewport_height) {
            // The visible page changed: scroll the other pane to it.
            Some((target, offset)) => scroll_to(target.id(), AbsoluteOffset { x: 0.0, y: offset }),
            // Same page: no command, which keeps the panes from scrolling
            // each other in a loop.
            None => Task::none(),
        },
        Message::ThumbnailClicked { page } => match app.on_thumbnail_click(page) {
            // Command the main pane to the clicked page's top.
            Some((target, offset)) => scroll_to(target.id(), AbsoluteOffset { x: 0.0, y: offset }),
            // No such page (nothing loaded): nothing to do.
            None => Task::none(),
        },
        Message::SearchToggled => {
            app.toggle_search();
            if app.search().is_open() {
                // The field just appeared: put the caret in it.
                focus(ui::search_field_id())
            } else {
                Task::none()
            }
        }
        Message::QueryChanged { query } => {
            app.on_query(&query);
            Task::none()
        }
        Message::SearchStep { step } => match app.on_search_step(step == ui::SearchStep::Next) {
            // Both panes land on the result's page. The scroll commands
            // fire `on_scroll` on the next redraw, but those reports name
            // the same page and produce no further command, so the panes
            // cannot sync-loop.
            Some((main_top, left_top)) => Task::batch(vec![
                scroll_to(
                    ui::Pane::Main.id(),
                    AbsoluteOffset {
                        x: 0.0,
                        y: main_top,
                    },
                ),
                scroll_to(
                    ui::Pane::Left.id(),
                    AbsoluteOffset {
                        x: 0.0,
                        y: left_top,
                    },
                ),
            ]),
            // Closed search or no matches: nothing to step to.
            None => Task::none(),
        },
        Message::LeftModeToggled => match app.toggle_left_mode() {
            // Switched back to pages: recenter the previews on the current
            // page. The command's own confirmation report (programmatic
            // scrolls fire `on_scroll` on the next redraw) is deduped by
            // the app, so the panes cannot sync-loop.
            Some((target, offset)) => scroll_to(target.id(), AbsoluteOffset { x: 0.0, y: offset }),
            // Switched to bookmarks (or nothing loaded): the shared
            // scrollable keeps its position, so nothing to command.
            None => Task::none(),
        },
    }
}

/// Full window layout. The pane scrollables report the user's scrolling,
/// the left pane reports clicked thumbnails, the menu bar reports the
/// search field and the left pane's mode toggle; all other messages come
/// from the background render task.
fn view(app: &ui::App) -> iced::Element<'_, Message> {
    app.view(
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
    )
    .into()
}

/// Prepare one page slot per page in `document` and start background
/// rendering of every page. The document is already opened (by
/// `boot_with`); here it is only shared, never opened.
fn load_document(document: Arc<core::open::Document>) -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    app.prepare_pages(&page_sizes(&document, PAGE_SCALE));
    app.prepare_thumbnails(&page_sizes(&document, THUMBNAIL_SCALE));
    // Share the document: App keeps it for text search, the render task
    // takes the other `Arc`.
    app.set_document(Arc::clone(&document));
    (app, render_pages_task(document))
}

/// The (width, height) in pixels of every page at `scale`, for the pane
/// placeholders. Must match core::render's dpi quantization
/// (scale * 72, rounded).
fn page_sizes(doc: &core::open::Document, scale: f32) -> Vec<(u32, u32)> {
    (0..doc.page_count().unwrap_or(0))
        .map(|index| {
            doc.pdf()
                .get_page_media_box(index)
                .map(|(x0, y0, x1, y1)| {
                    (
                        ((x1 - x0) * scale).round() as u32,
                        ((y1 - y0) * scale).round() as u32,
                    )
                })
                .unwrap_or((0, 0))
        })
        .collect()
}

/// Render every page of `doc` in the background, emitting one message per
/// rendered page, in document order.
fn render_pages_task(doc: Arc<core::open::Document>) -> Task<Message> {
    Task::stream(
        stream::once(async move {
            let started = std::time::Instant::now();
            let messages = rendered_pages(&doc);
            tracing::info!(
                rendered = messages.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "pages rendered"
            );
            messages
        })
        .flat_map(stream::iter),
    )
}

/// Render every page of `doc`, in document order, one main-page message and
/// one thumbnail message per page. Pages that fail to render are logged
/// and skipped.
fn rendered_pages(doc: &core::open::Document) -> Vec<Message> {
    let mut messages = Vec::new();
    for index in 0..doc.page_count().unwrap_or(0) {
        match core::render::render_page(doc, index, PAGE_SCALE) {
            Ok(page) => messages.push(Message::PageRendered {
                index,
                image: Handle::from_rgba(page.width, page.height, page.rgba),
            }),
            Err(e) => tracing::error!(page = index, %e, "failed to render page"),
        }
        match core::render::render_page(doc, index, THUMBNAIL_SCALE) {
            Ok(page) => messages.push(Message::ThumbnailRendered {
                index,
                image: Handle::from_rgba(page.width, page.height, page.rgba),
            }),
            Err(e) => tracing::error!(page = index, %e, "failed to render thumbnail"),
        }
    }
    messages
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/")).join(name)
}

/// The render scale for left-pane thumbnails (1.0 = 72 dpi).
const THUMBNAIL_SCALE: f32 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn page_indices_of(messages: &[Message]) -> Vec<usize> {
        messages
            .iter()
            .filter_map(|message| match message {
                Message::PageRendered { index, .. } => Some(*index),
                Message::ThumbnailRendered { .. }
                | Message::Scrolled { .. }
                | Message::ThumbnailClicked { .. }
                | Message::SearchToggled
                | Message::QueryChanged { .. }
                | Message::SearchStep { .. }
                | Message::LeftModeToggled => None,
            })
            .collect()
    }

    fn thumbnail_indices_of(messages: &[Message]) -> Vec<usize> {
        messages
            .iter()
            .filter_map(|message| match message {
                Message::ThumbnailRendered { index, .. } => Some(*index),
                Message::PageRendered { .. }
                | Message::Scrolled { .. }
                | Message::ThumbnailClicked { .. }
                | Message::SearchToggled
                | Message::QueryChanged { .. }
                | Message::SearchStep { .. }
                | Message::LeftModeToggled => None,
            })
            .collect()
    }

    #[test]
    fn boot_with_error_keeps_app_usable() {
        let (app, _task) = boot_with(Path::new("/nonexistent/provoli-test-missing.pdf"));
        assert!(!app.has_page());
        let _element = app.view(|_, _| (), |_| (), |_, _| (), || (), |_| (), |_| (), || ());
    }

    #[test]
    fn load_document_render_error_keeps_app_usable() -> Result<(), core::open::OpenError> {
        // The fixture opens fine (once — `load_document` only shares the
        // document); its zero-size MediaBox makes rendering fail. The
        // render task does not run in tests, and the fixture would fail
        // anyway (see `rendered_pages_all_fail`).
        let document = core::open::open_document(&fixture_path("render-error.pdf"))?;
        let (app, _task) = load_document(Arc::new(document));
        assert!(!app.has_page());
        let _element = app.view(|_, _| (), |_| (), |_, _| (), || (), |_| (), |_| (), || ());
        Ok(())
    }

    #[test]
    fn rendered_pages_fixture_in_order() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        let messages = rendered_pages(&doc);
        assert_eq!(page_indices_of(&messages), vec![0, 1]);
        assert_eq!(thumbnail_indices_of(&messages), vec![0, 1]);
        Ok(())
    }

    #[test]
    fn page_sizes_fixture() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        // The fixture page is 612x792 pt; at scale 0.5 (36 dpi) that is
        // 306x396 px, and at PAGE_SCALE 2.0 (144 dpi) 1224x1584 — the
        // value the main-view placeholders rely on, so the layout does
        // not jump when a render lands.
        assert_eq!(
            page_sizes(&doc, THUMBNAIL_SCALE),
            vec![(306, 396), (306, 396)]
        );
        assert_eq!(
            page_sizes(&doc, PAGE_SCALE),
            vec![(1224, 1584), (1224, 1584)]
        );
        Ok(())
    }

    #[test]
    fn rendered_pages_all_fail() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("render-error.pdf"))?;
        assert!(rendered_pages(&doc).is_empty());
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
    fn update_search_query_populates_results() -> Result<(), core::open::OpenError> {
        let document = core::open::open_document(&fixture_path("sample.pdf"))?;
        let (mut app, _task) = load_document(Arc::new(document));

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
        let (mut app, _task) = load_document(Arc::new(document));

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
        let (mut app, _task) = load_document(Arc::new(document));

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
