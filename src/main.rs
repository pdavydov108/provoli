fn main() -> cosmic::iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    // The platform logs through the `log` crate (task 101: the fork's
    // iced_winit logs "Window attributes" at window creation; `just
    // visual` waits for it) — route those records into tracing.
    let _ = tracing_log::LogTracer::init();
    tracing::info!("provoli started");

    // The document named by the first command-line argument, if any
    // (task 101): libcosmic receives the flags and boots the app from
    // them.
    let flags = provoli::app::Flags {
        path: std::env::args().nth(1).map(std::path::PathBuf::from),
    };

    // The always-dark COSMIC theme (task 080): read once, before the
    // window exists.
    cosmic::app::run::<provoli::app::App>(
        cosmic::app::Settings::default()
            // The window opens at the stored size (task 063; task 101
            // restored the size only — COSMIC places its windows), set
            // before the window is created: a post-create resize would
            // be lost to the compositor's initial size negotiation
            // (Wayland).
            .size(provoli::app::window_size())
            .theme(cosmic::theme::system_dark()),
        flags,
    )
}
