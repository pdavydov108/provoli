fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tracing::info!("provoli started");

    // The theme is static (task 080): the COSMIC files are read once,
    // before the window exists.
    let theme = provoli::ui::theme::app_theme();

    iced::application(provoli::app::boot, provoli::app::update, provoli::app::view)
        // The title follows the open document (task 084): `Provoli`, or
        // `<file name> — Provoli` with one; the functional builder's
        // `TitleFn` re-evaluates it on every render.
        .title(|app: &provoli::ui::App| app.window_title())
        .theme(move |_: &provoli::ui::App| theme.clone())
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
