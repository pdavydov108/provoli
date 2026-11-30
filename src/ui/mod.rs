//! User interface: window layout and application state.

use iced::widget::container::{self, Container};
use iced::widget::{Column, Row, column, row};
use iced::{Background, Color, Length};

/// Application state. Empty for now; document, search and mode state arrive
/// with later tasks.
pub struct App;

impl App {
    /// Full window layout: menu bar on top, left and main panes below.
    pub fn view(&self) -> Column<'_, iced::Never> {
        column![menu_bar(), panes_row()]
            .width(Length::Fill)
            .height(Length::Fill)
    }
}

/// Top menu bar placeholder; task 020 adds the actual menu.
fn menu_bar() -> Container<'static, iced::Never> {
    Container::new(row![].height(MENU_BAR_HEIGHT))
        .width(Length::Fill)
        .padding(10)
        .style(|_| pane_style(BAR_COLOR))
}

/// Horizontal split: narrow left pane, wider main pane.
fn panes_row() -> Row<'static, iced::Never> {
    row![left_pane(), main_pane()]
        .height(Length::Fill)
        .spacing(10)
}

/// Left pane placeholder; task 007 adds page thumbnails.
fn left_pane() -> Container<'static, iced::Never> {
    pane(Length::FillPortion(1))
}

/// Main pane placeholder; task 005 adds the rendered pages.
fn main_pane() -> Container<'static, iced::Never> {
    pane(Length::FillPortion(3))
}

fn pane(width: Length) -> Container<'static, iced::Never> {
    Container::new(Column::new())
        .width(width)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
}

fn pane_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

const MENU_BAR_HEIGHT: Length = Length::Fixed(40.0);
const BAR_COLOR: Color = Color::from_rgb8(0x2e, 0x2e, 0x2e);
const PANE_COLOR: Color = Color::from_rgb8(0x24, 0x24, 0x24);

#[cfg(test)]
mod tests {
    use super::App;

    #[test]
    fn view_builds_layout() {
        let app = App;
        let _element = app.view();
    }
}
