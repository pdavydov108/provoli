//! The top menu bar: search toggle, search field, and result indicator.

use iced::widget::{Container, Row, TextInput, button, text};
use iced::{Alignment, Color, Length};

use super::{App, pane_style};

/// The [`Id`](iced::widget::Id) of the search field, used to command a
/// focus when the search opens.
pub fn search_field_id() -> iced::widget::Id {
    iced::widget::Id::new("search-field")
}

/// The top menu bar. `on_toggle` reports the search open and close
/// buttons; `on_input` reports the field's text on every change.
pub fn menu_bar<'a, M: 'a + Clone>(
    app: &'a App,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
) -> Container<'a, M> {
    let contents = if app.search().is_open() {
        open_search(app, on_toggle, on_input)
    } else {
        closed_search(on_toggle)
    };
    Container::new(contents)
        .width(Length::Fill)
        .padding(10)
        .style(|_| pane_style(BAR_COLOR))
}

/// The bar while search is closed: just the button that opens it.
fn closed_search<'a, M: 'a + Clone>(on_toggle: impl Fn() -> M + 'a) -> Row<'a, M> {
    Row::new()
        .push(button(text("Search")).on_press(on_toggle()))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(MENU_BAR_HEIGHT)
}

/// The bar while search is open: the field, the result indicator, and
/// the button that closes it.
fn open_search<'a, M: 'a + Clone>(
    app: &'a App,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(
            TextInput::new(SEARCH_PLACEHOLDER, app.search().query())
                .id(search_field_id())
                .width(SEARCH_FIELD_WIDTH)
                .on_input(on_input),
        )
        .push(text(result_text(app)))
        .push(button(text("×")).on_press(on_toggle()))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(MENU_BAR_HEIGHT)
}

/// The indicator shown next to the field: whether the query has results
/// and, if so, how many.
fn result_text(app: &App) -> String {
    match app.search().result_count() {
        Some(0) => "no results".to_string(),
        Some(1) => "1 result".to_string(),
        Some(count) => format!("{count} results"),
        // The indicator is only shown while the search is open.
        None => String::new(),
    }
}

const MENU_BAR_HEIGHT: Length = Length::Fixed(40.0);
const BAR_COLOR: Color = Color::from_rgb8(0x2e, 0x2e, 0x2e);
const SEARCH_FIELD_WIDTH: Length = Length::Fixed(200.0);
const SEARCH_PLACEHOLDER: &str = "Search…";
