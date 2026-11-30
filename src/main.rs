fn main() -> iced::Result {
    tracing_subscriber::fmt::init();
    tracing::info!("provoli started");

    iced::application(|| (), (), view).title("Provoli").run()
}

/// Empty frame, rendered until task 002 adds the layout.
fn view(_state: &()) -> iced::widget::Column<'_, iced::Never> {
    iced::widget::Column::new()
}
