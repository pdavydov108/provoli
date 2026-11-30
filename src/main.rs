mod core;
mod ui;

use std::path::{Path, PathBuf};

use iced::widget::image::Handle;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tracing::info!("provoli started");

    iced::application(boot, (), ui::App::view)
        .title("Provoli")
        .run()
}

/// App state at startup: the fixture document's first page, if it loaded.
fn boot() -> ui::App {
    let mut app = ui::App::new();
    load_fixture_page(&mut app);
    app
}

/// Open the hardcoded fixture document and show its first page.
fn load_fixture_page(app: &mut ui::App) {
    load_page(app, &fixture_path("sample.pdf"));
}

/// Open the document at `path` and show its first page; on core error,
/// log it and leave the main pane empty.
fn load_page(app: &mut ui::App, path: &Path) {
    let doc = match core::open::open_document(path) {
        Ok(doc) => doc,
        Err(e) => {
            tracing::error!(%e, "failed to open document");
            return;
        }
    };
    let page = match core::render::render_page(&doc, 0, FIRST_PAGE_SCALE) {
        Ok(page) => page,
        Err(e) => {
            tracing::error!(%e, "failed to render first page");
            return;
        }
    };
    let pages = doc.page_count().unwrap_or(0);
    tracing::info!(
        pages,
        width = page.width,
        height = page.height,
        "first page rendered"
    );
    app.set_page(Handle::from_rgba(page.width, page.height, page.rgba));
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/")).join(name)
}

const FIRST_PAGE_SCALE: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_page_error_keeps_app_usable() {
        let mut app = ui::App::new();
        load_page(&mut app, Path::new("/nonexistent/provoli-test-missing.pdf"));
        let _element = app.view();
    }

    #[test]
    fn load_page_render_error_keeps_app_usable() -> Result<(), core::open::OpenError> {
        // The fixture opens fine; its zero-size MediaBox makes rendering fail.
        let fixture = fixture_path("render-error.pdf");
        core::open::open_document(&fixture)?;
        let mut app = ui::App::new();
        load_page(&mut app, &fixture);
        // Render failed, so the app must still have no page.
        assert!(!app.has_page());
        let _element = app.view();
        Ok(())
    }
}
