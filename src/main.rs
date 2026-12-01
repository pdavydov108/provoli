mod core;
mod ui;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use iced::futures::{StreamExt, stream};
use iced::widget::image::Handle;
use iced::widget::operation::{AbsoluteOffset, focus, scroll_to};
use pdf_oxide::geometry::Rect;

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

/// Command `pane` to scroll to an absolute top `offset`. Shared by the
/// arms that scroll a single pane to a known page: a scroll that changed
/// the visible page, a thumbnail click, and re-centering after a mode
/// switch.
fn command_scroll(pane: ui::Pane, offset: f32) -> Task<Message> {
    scroll_to(pane.id(), AbsoluteOffset { x: 0.0, y: offset })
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
            Some((target, offset)) => command_scroll(target, offset),
            // Same page: no command, which keeps the panes from scrolling
            // each other in a loop.
            None => Task::none(),
        },
        Message::ThumbnailClicked { page } => match app.on_thumbnail_click(page) {
            // Command the main pane to the clicked page's top.
            Some((target, offset)) => command_scroll(target, offset),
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
            Some((target, offset)) => command_scroll(target, offset),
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
/// placeholders. Each entry is the size `core::render::render_page` actually
/// produces for that page (see `rendered_extent`), so a placeholder matches
/// its rendered image and the layout does not jump when a render lands.
fn page_sizes(doc: &core::open::Document, scale: f32) -> Vec<(u32, u32)> {
    (0..doc.page_count().unwrap_or(0))
        .map(|index| rendered_extent(doc, index, scale))
        .collect()
}

/// The (width, height) in pixels that `core::render::render_page` produces
/// for `page_index` at `scale`, without rendering the pixels. Mirrors the
/// render's size pipeline: the /CropBox∩/MediaBox box (falling back to the
/// media box), the /Rotate turn, the same `round(scale * 72)` dpi
/// quantization (clamped ≥ 1) as `core::render`, and `ceil`.
fn rendered_extent(doc: &core::open::Document, page_index: usize, scale: f32) -> (u32, u32) {
    let Some(page) = doc.pdf().get_page_info(page_index).ok() else {
        return (0, 0);
    };
    let rect = render_box(&page.media_box, page.crop_box.as_ref());
    let (width, height) = rotated_extent(&rect, page.rotation);
    // Same quantization as core::render::dpi_for_scale.
    let dpi = (scale * 72.0).round().max(1.0) as u32;
    let factor = dpi as f32 / 72.0;
    (
        (width * factor).ceil() as u32,
        (height * factor).ceil() as u32,
    )
}

/// The /CropBox∩/MediaBox box pdf_oxide renders: the crop box clamped to the
/// media box, falling back to the media box when there is no crop box or the
/// two do not overlap. Mirrors pdf_oxide's `page_render_box`.
fn render_box(media: &Rect, crop: Option<&Rect>) -> Rect {
    let Some(crop) = crop else {
        return *media;
    };
    let x0 = crop.x.max(media.x);
    let y0 = crop.y.max(media.y);
    let x1 = (crop.x + crop.width).min(media.x + media.width);
    let y1 = (crop.y + crop.height).min(media.y + media.height);
    if x1 <= x0 || y1 <= y0 {
        return *media;
    }
    Rect::from_points(x0, y0, x1, y1)
}

/// The (width, height) of `rect` in points after its /Rotate turn: a 90° or
/// 270° turn swaps the axes. Mirrors pdf_oxide's `rotated_page_extent`.
fn rotated_extent(rect: &Rect, rotation: i32) -> (f32, f32) {
    match rotation.rem_euclid(360) {
        90 | 270 => (rect.height, rect.width),
        _ => (rect.width, rect.height),
    }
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

    /// Assert `page_sizes(doc, scale)` equals the size `render_page` actually
    /// produces, for every page.
    fn assert_sizes_match_render(doc: &core::open::Document, scale: f32) {
        for (index, &(width, height)) in page_sizes(doc, scale).iter().enumerate() {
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
        assert_sizes_match_render(&doc, PAGE_SCALE);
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
        let sizes = page_sizes(&doc, 0.0001);
        assert!(
            sizes.iter().all(|(w, h)| *w > 0 && *h > 0),
            "sizes: {sizes:?}"
        );
        assert_sizes_match_render(&doc, 0.0001);
        Ok(())
    }

    #[test]
    fn render_box_without_crop_is_media() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        assert_eq!(render_box(&media, None), media);
    }

    #[test]
    fn render_box_clamps_crop_to_media() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        // A crop box that extends past the media box is clamped to it.
        let crop = Rect::from_points(-10.0, -10.0, 700.0, 900.0);
        let rect = render_box(&media, Some(&crop));
        assert_eq!((rect.width, rect.height), (612.0, 792.0));
    }

    #[test]
    fn render_box_overlapping_crop() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        let crop = Rect::from_points(100.0, 100.0, 400.0, 500.0);
        let rect = render_box(&media, Some(&crop));
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (100.0, 100.0, 300.0, 400.0)
        );
    }

    #[test]
    fn render_box_disjoint_crop_falls_back_to_media() {
        let media = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        // A crop box that does not overlap the media box renders nothing, so
        // fall back to the media box.
        let crop = Rect::from_points(1000.0, 1000.0, 1100.0, 1100.0);
        assert_eq!(render_box(&media, Some(&crop)), media);
    }

    #[test]
    fn rotated_extent_swaps_axes_on_quarter_turns() {
        let rect = Rect::from_points(0.0, 0.0, 612.0, 792.0);
        assert_eq!(rotated_extent(&rect, 0), (612.0, 792.0));
        assert_eq!(rotated_extent(&rect, 90), (792.0, 612.0));
        assert_eq!(rotated_extent(&rect, 180), (612.0, 792.0));
        assert_eq!(rotated_extent(&rect, 270), (792.0, 612.0));
        // /Rotate -90 is legal and means 270.
        assert_eq!(rotated_extent(&rect, -90), (792.0, 612.0));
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
