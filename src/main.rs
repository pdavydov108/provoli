// Used from the UI starting with task 005.
#[allow(dead_code)]
mod core;
mod ui;

fn main() -> iced::Result {
    tracing_subscriber::fmt::init();
    tracing::info!("provoli started");

    iced::application(|| ui::App, (), ui::App::view)
        .title("Provoli")
        .run()
}
