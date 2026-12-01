//! The top menu bar: open-file button, left pane mode toggle, search
//! toggle, search field, result indicator, and next/previous result
//! buttons.

use iced::widget::{Container, Row, TextInput, button, text};
use iced::{Alignment, Color, Length};

use super::{App, LeftMode, SearchStep, pane_style};

/// The [`Id`](iced::widget::Id) of the search field, used to command a
/// focus when the search opens.
pub fn search_field_id() -> iced::widget::Id {
    iced::widget::Id::new("search-field")
}

/// The top menu bar. `on_open` reports the open-file button;
/// `on_mode_toggle` reports the left pane's mode toggle button;
/// `on_toggle` reports the search open and close buttons; `on_input`
/// reports the field's text on every change; `on_step` reports the
/// next/previous result buttons.
pub fn menu_bar<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_mode_toggle: impl Fn() -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
) -> Container<'a, M> {
    let contents = if app.search().is_open() {
        open_search(app, on_open, on_mode_toggle, on_toggle, on_input, on_step)
    } else {
        closed_search(app, on_open, on_mode_toggle, on_toggle)
    };
    Container::new(contents)
        .width(Length::Fill)
        .padding(10)
        .style(|_| pane_style(BAR_COLOR))
}

/// The bar while search is closed: the open-file button, the left
/// pane's mode toggle, and the button that opens the search.
fn closed_search<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_mode_toggle: impl Fn() -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(button(text("Open")).on_press(on_open()))
        .push(button(text(mode_button_text(app))).on_press(on_mode_toggle()))
        .push(button(text("Search")).on_press(on_toggle()))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(MENU_BAR_HEIGHT)
}

/// The bar while search is open: the open-file button, the left pane's
/// mode toggle, the field, the result indicator, the next/previous
/// buttons, and the button that closes it.
fn open_search<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_mode_toggle: impl Fn() -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(button(text("Open")).on_press(on_open()))
        .push(button(text(mode_button_text(app))).on_press(on_mode_toggle()))
        .push(
            TextInput::new(SEARCH_PLACEHOLDER, app.search().query())
                .id(search_field_id())
                .width(SEARCH_FIELD_WIDTH)
                .on_input(on_input),
        )
        .push(text(result_text(app)))
        .push(button(text("‹")).on_press(on_step(SearchStep::Previous)))
        .push(button(text("›")).on_press(on_step(SearchStep::Next)))
        .push(button(text("×")).on_press(on_toggle()))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(MENU_BAR_HEIGHT)
}

/// The label of the left pane's mode button: the mode a press switches
/// to.
fn mode_button_text(app: &App) -> &str {
    match app.left_mode() {
        LeftMode::Pages => "Bookmarks",
        LeftMode::Bookmarks => "Pages",
    }
}

/// The indicator shown next to the field: the current result's position
/// and the total, or that there are no results.
fn result_text(app: &App) -> String {
    match app.search().current_position() {
        Some((position, total)) => format!("{position} of {total} results"),
        // No matches while the field is open.
        None if app.search().is_open() => "no results".to_string(),
        // The indicator is only shown while the search is open.
        None => String::new(),
    }
}

const MENU_BAR_HEIGHT: Length = Length::Fixed(40.0);
const BAR_COLOR: Color = Color::from_rgb8(0x2e, 0x2e, 0x2e);
const SEARCH_FIELD_WIDTH: Length = Length::Fixed(200.0);
const SEARCH_PLACEHOLDER: &str = "Search…";

#[cfg(test)]
mod tests {
    use super::{App, mode_button_text, search_field_id};

    #[test]
    fn search_field_id_is_stable() {
        // The focus command targets this exact id: repeated calls must
        // return the same id, or focus-on-open would miss the field.
        assert_eq!(search_field_id(), search_field_id());
    }

    #[test]
    fn mode_button_text_is_the_mode_a_press_switches_to() {
        // The label announces what a press will do, not the current
        // mode. A fresh app starts in pages mode (LeftMode's default).
        let mut app = App::new();
        assert_eq!(mode_button_text(&app), "Bookmarks");

        let _ = app.toggle_left_mode();
        assert_eq!(mode_button_text(&app), "Pages");
    }
}
