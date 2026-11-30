mod core;
mod ui;

use std::path::{Path, PathBuf};

use iced::Task;
use iced::futures::{StreamExt, stream};
use iced::widget::image::Handle;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tracing::info!("provoli started");

    iced::application(boot, update, view).title("Provoli").run()
}

/// A page finished rendering in the background.
enum Message {
    PageRendered { index: usize, image: Handle },
}

/// App state at startup: the fixture document's pages, with their images
/// rendering in the background.
fn boot() -> (ui::App, Task<Message>) {
    load_document(&fixture_path("sample.pdf"))
}

/// Store a rendered page in the app state.
fn update(app: &mut ui::App, message: Message) -> Task<Message> {
    let Message::PageRendered { index, image } = message;
    app.complete_page(index, image);
    Task::none()
}

/// Full window layout. The UI widgets never emit messages; all messages
/// come from the background render task.
fn view(app: &ui::App) -> iced::Element<'_, Message> {
    let layout: iced::Element<'_, iced::Never> = app.view().into();
    layout.map(|message| match message {})
}

/// Open the document at `path`, prepare one page slot per page, and start
/// background rendering of every page. On open error, log it and leave
/// the main pane empty.
fn load_document(path: &Path) -> (ui::App, Task<Message>) {
    let mut app = ui::App::new();
    let doc = match core::open::open_document(path) {
        Ok(doc) => doc,
        Err(e) => {
            tracing::error!(%e, "failed to open document");
            return (app, Task::none());
        }
    };
    app.prepare_pages(&page_heights(&doc));
    (app, render_pages_task(doc))
}

/// The height in pixels of every page at `PAGE_SCALE`, for the layout
/// placeholders. Must match core::render's dpi quantization (scale * 72,
/// rounded).
fn page_heights(doc: &core::open::Document) -> Vec<u32> {
    (0..doc.page_count().unwrap_or(0))
        .map(|index| {
            doc.pdf()
                .get_page_media_box(index)
                .map(|(_, y0, _, y1)| ((y1 - y0) * PAGE_SCALE).round() as u32)
                .unwrap_or(0)
        })
        .collect()
}

/// Render every page of `doc` in the background, emitting one message per
/// rendered page, in document order.
fn render_pages_task(doc: core::open::Document) -> Task<Message> {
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

/// Render every page of `doc`, in document order, one message per page.
/// Pages that fail to render are logged and skipped.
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
    }
    messages
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/")).join(name)
}

/// The render scale for all pages (1.0 = 72 dpi).
const PAGE_SCALE: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn indices_of(messages: &[Message]) -> Vec<usize> {
        messages
            .iter()
            .map(|message| match message {
                Message::PageRendered { index, .. } => *index,
            })
            .collect()
    }

    #[test]
    fn load_document_error_keeps_app_usable() {
        let (app, _task) = load_document(Path::new("/nonexistent/provoli-test-missing.pdf"));
        assert!(!app.has_page());
        let _element = app.view();
    }

    #[test]
    fn load_document_render_error_keeps_app_usable() -> Result<(), core::open::OpenError> {
        // The fixture opens fine; its zero-size MediaBox makes rendering fail.
        // The render task does not run in tests, and the fixture would fail
        // anyway (see `rendered_pages_all_fail`).
        let fixture = fixture_path("render-error.pdf");
        core::open::open_document(&fixture)?;
        let (app, _task) = load_document(&fixture);
        assert!(!app.has_page());
        let _element = app.view();
        Ok(())
    }

    #[test]
    fn rendered_pages_fixture_in_order() -> Result<(), core::open::OpenError> {
        let doc = core::open::open_document(&fixture_path("sample.pdf"))?;
        assert_eq!(indices_of(&rendered_pages(&doc)), vec![0, 1]);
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
        app.prepare_pages(&[2]);
        let _task = update(
            &mut app,
            Message::PageRendered {
                index: 0,
                image: dummy_page(),
            },
        );
        assert!(app.has_page());
    }
}
