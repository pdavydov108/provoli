mod ui;

fn main() -> iced::Result {
    tracing_subscriber::fmt::init();
    tracing::info!("provoli started");

    iced::application(|| ui::App, (), ui::App::view)
        .title("Provoli")
        .run()
}
