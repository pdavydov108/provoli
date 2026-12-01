fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tracing::info!("provoli started");

    iced::application(provoli::app::boot, provoli::app::update, provoli::app::view)
        .title("Provoli")
        .run()
}
