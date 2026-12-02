fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tracing::info!("provoli started");

    iced::application(provoli::app::boot, provoli::app::update, provoli::app::view)
        .title("Provoli")
        // The window opens at the stored layout (task 063): its size and
        // position are set in the initial window settings, before the window
        // exists — a post-create resize or move would be lost to the
        // compositor's initial size negotiation (Wayland).
        .window(provoli::app::window_settings())
        // The window's resize/move events and the debounced-save tick (task
        // 063): the functional `application` API has no built-in
        // subscription, so it is injected here.
        .subscription(provoli::app::subscription)
        .run()
}
