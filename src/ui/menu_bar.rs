//! The top menu bar: the "File" menu (task 065; the trigger is a text
//! label and the zoom controls are rows in its dropdown, task 099),
//! search toggle, search field, next/previous result buttons, and the
//! jump-to-page field. (The left pane's mode tabs sit at the top of the
//! left pane, task 069; the search's result indicator floats on the main
//! pane while the search is open, task 067.)

use std::path::{Path, PathBuf};

use iced::widget::button::Style as ButtonStyle;
use iced::widget::text::Text;
use iced::widget::tooltip::Position;
use iced::widget::{Button, Container, Row, Space, TextInput, button, tooltip};
use iced::{Alignment, Background, Border, Color, Length, Padding, Shadow};
use iced_aw::menu::{DrawPath, Item, Menu, MenuBar};

use super::{App, HIGHLIGHT_COLOR, SearchStep, Zoom, pane_style, text};

/// The [`Id`](iced::widget::Id) of the search field, used to command a
/// focus when the search opens.
pub fn search_field_id() -> iced::widget::Id {
    iced::widget::Id::new("search-field")
}

/// The [`Id`](iced::widget::Id) of the jump-to-page field (task 060), used
/// to find it in the tests.
pub fn jump_field_id() -> iced::widget::Id {
    iced::widget::Id::new("jump-field")
}

/// The top menu bar: the "File" menu (task 065; task 099), the search
/// controls, and — right-aligned — the jump-to-page field. `on_open`
/// reports the file menu's "Open file…" entry; `on_recent` reports a
/// pressed recent entry; `on_properties` reports the file menu's
/// "Document properties…" entry (task 066); `on_zoom` reports the
/// file menu's zoom rows (task 099 moved them out of the bar; the
/// zooming itself is task 059's); `on_toggle` reports the search open
/// and close buttons;
/// `on_input` reports the field's text on every change; `on_step`
/// reports the next/previous result buttons; `on_case_sensitive`
/// reports the "Aa" match-case toggle's new state (task 071);
/// `on_jump_input` reports the jump-to-page field's text on every
/// change, and `on_jump_submit` its text when the user submits it
/// (task 060).
// One closure per interactive widget; bundling them would hide the
// wiring behind a struct the rest of the crate would not use.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
pub fn menu_bar<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Container<'a, M> {
    let controls = if app.search().is_open() {
        open_search(
            app,
            on_open,
            on_recent,
            on_properties,
            on_zoom,
            on_toggle,
            on_input,
            on_step,
            on_case_sensitive,
            on_jump_input,
            on_jump_submit,
        )
    } else {
        closed_search(
            app,
            on_open,
            on_recent,
            on_properties,
            on_zoom,
            on_toggle,
            on_jump_input,
            on_jump_submit,
        )
    };
    Container::new(controls)
        .width(Length::Fill)
        .padding(BAR_PADDING)
        .style(|_| pane_style(BAR_COLOR))
}

/// The "File" menu (task 065): the "File" text label at the bar's left
/// end — COSMIC Files' top-row convention, replacing the ⋮ icon (task
/// 099), whose dropdown holds "Open file…", the recent files (newest
/// first) in a "Recents" submenu that opens on cursor hover (task 093),
/// — while a document is open — "Document properties…" (task 066), and
/// the zoom rows (task 099 moved them out of the bar). `on_open`
/// reports "Open file…"; `on_recent` reports a pressed recent entry;
/// `on_properties` reports "Document properties…"; `on_zoom` reports
/// the zoom rows. The bar keeps its open/close state in the widget
/// tree (iced_aw 0.14), so the app holds none; `close_on_item_click(true)`
/// on the menus gives the standard behavior — a press on an entry
/// closes the menu, and re-pressing the trigger toggles it (the
/// "Recents" header opts out with `close_on_click(false)`: it opens its
/// submenu on hover, and a click on it must not close the dropdown).
fn file_menu<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
) -> MenuBar<'a, M, iced::Theme, iced::Renderer> {
    // The rows are fill-less (task 087): no accent chrome of their own,
    // a neutral fill only while hovered or pressed (see
    // `file_menu_row_style`).
    let mut items = vec![Item::new(file_menu_row(text(OPEN_FILE_TEXT), on_open()))];
    // A divider separates the groups (task 087): one after "Open file…"
    // when recents exist, one after the recents when the properties row
    // exists.
    if !app.recents().is_empty() {
        items.push(menu_divider());
        // The recents live in a submenu behind the "Recents" row (task
        // 093): iced_aw opens it on a cursor move while the menu is
        // open (`try_open_menu` on `CursorMoved`) — the usual recents
        // gesture. `close_on_click(false)`: without it a click on the
        // header falls through to the menu's `close_on_item_click` and
        // closes the whole dropdown.
        items.push(
            Item::with_menu(
                recents_header(),
                // The callback takes the path by value, so each
                // entry's message is pre-built with its own copy of
                // the PathBuf.
                Menu::new(
                    app.recents()
                        .iter()
                        .map(|path| {
                            Item::new(file_menu_row(
                                text(file_name(path)),
                                on_recent(path.clone()),
                            ))
                        })
                        .collect(),
                )
                .width(FILE_MENU_WIDTH)
                .spacing(FILE_MENU_SPACING)
                .padding(Padding::ZERO)
                .close_on_item_click(true),
            )
            .close_on_click(false),
        );
    }
    // Only with a document open: there is nothing to show otherwise.
    if app.document().is_some() {
        items.push(menu_divider());
        items.push(Item::new(file_menu_row(
            text(PROPERTIES_TEXT),
            on_properties(),
        )));
    }
    // The zoom group (task 099): the main pane's zoom controls moved
    // out of the bar into the menu. It is always present and always
    // last, so the leading divider is unconditional.
    items.extend(zoom_group_items(on_zoom));
    // The trigger is plain text, not a button: a button without `on_press`
    // renders disabled, and the bar itself handles the trigger's press.
    // It is the "File" label (task 099), so it needs no tooltip.
    MenuBar::new(vec![Item::with_menu(
        text(FILE_MENU_LABEL),
        Menu::new(items)
            .width(FILE_MENU_WIDTH)
            .spacing(FILE_MENU_SPACING)
            .padding(Padding::ZERO)
            .close_on_item_click(true),
    )])
    .style(file_menu_style)
    // `Backdrop` makes the menu paint the style's `path` fill over the
    // "File" label while the menu is open (the default `FakeHovering`
    // paints no trigger quad; for the plain rows the fill comes from
    // their own style — the menu's `path` tracks the open submenu's path
    // only).
    .draw_path(DrawPath::Backdrop)
    .close_on_item_click(true)
}

/// The zoom group's items (task 099): the divider plus the main
/// pane's zoom rows — "Zoom in" / "Zoom out" / "Reset zoom to 100%" —
/// as flat rows in the menu. `on_zoom` reports a pressed row.
fn zoom_group_items<'a, M: 'a + Clone>(
    on_zoom: impl Fn(Zoom) -> M + 'a,
) -> Vec<Item<'a, M, iced::Theme, iced::Renderer>> {
    vec![
        menu_divider(),
        Item::new(file_menu_row(text(ZOOM_IN_TEXT), on_zoom(Zoom::In))),
        Item::new(file_menu_row(text(ZOOM_OUT_TEXT), on_zoom(Zoom::Out))),
        Item::new(file_menu_row(text(ZOOM_RESET_TEXT), on_zoom(Zoom::Reset))),
    ]
}

/// One of the dropdown's rows (task 087): a button spanning the menu's
/// width, fill-less at rest, at the COSMIC `menu_button` geometry
/// (task 097) — 36 px tall, 16 across / 4 down padding, the 14 px
/// label centered by the row it sits in: iced's button lays its content
/// top-left, so the centering is a `height(Fill)` row, `align_y(Center)`,
/// exactly as COSMIC's own `menu_button` builds it.
fn file_menu_row<'a, M: 'a + Clone>(
    label: Text<'a>,
    on_press: M,
) -> button::Button<'a, M, iced::Theme, iced::Renderer> {
    button(
        Row::new()
            .push(label.size(FILE_MENU_TEXT_SIZE))
            .align_y(Alignment::Center)
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .on_press(on_press)
    .style(file_menu_row_style)
    .padding(FILE_MENU_ROW_PADDING)
    .height(Length::Fixed(FILE_MENU_ROW_HEIGHT))
    .width(Length::Fill)
}

/// The "Recents" submenu's header row (task 093): plain text, not a
/// button — in iced 0.14 a button without `on_press` is always
/// `Status::Disabled` and never shows its hover fill. The row chips
/// through the menu's `path` fill while its submenu is open (the same
/// chip the "File" label gets); the submenu opens on the very cursor
/// move that reaches the row, so the two are indistinguishable in use.
/// The row's geometry matches `file_menu_row`'s (task 097: 36 px, the
/// 14 px label centered by the row), so its height and label placement
/// agree with the other rows; the text color is the theme's default,
/// which the rows use explicitly. The row ends in the right-aligned ▶
/// submenu indicator (task 097) — the established Unicode glyph
/// convention for COSMIC's `pan-end-symbolic` icon — in the theme's
/// text color at 75 % alpha (COSMIC's keybinds' muted tone).
fn recents_header<'a, M: 'a + Clone>() -> Container<'a, M> {
    Container::new(
        Row::new()
            .push(text(RECENTS_TEXT).size(FILE_MENU_TEXT_SIZE))
            .push(Space::new().width(Length::Fill))
            .push(
                text(RECENTS_ARROW)
                    .size(FILE_MENU_TEXT_SIZE)
                    .color(recents_arrow_color()),
            )
            .align_y(Alignment::Center)
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(FILE_MENU_ROW_HEIGHT))
    .padding(FILE_MENU_ROW_PADDING)
}

/// The "Recents" row's ▶ indicator color (task 097): the theme's text
/// color at 75 % alpha — COSMIC renders its menu keybinds at
/// `component.on` at 75 % alpha, and the arrow is the row's equivalent
/// secondary glyph. The theme is static (task 080), so the color is
/// resolved from the same `app_theme()` the app runs with.
fn recents_arrow_color() -> Color {
    super::theme::app_theme()
        .extended_palette()
        .background
        .base
        .text
        .scale_alpha(RECENTS_ARROW_ALPHA)
}

/// The dropdown rows' style (task 087): the bar's secondary button with
/// its at-rest fill removed — fill-less rows, the hover and press fills
/// on interaction. The menu's own `path` fill never covers these button
/// rows (it tracks the open submenu's path only — the "File" label and
/// the "Recents" header, which are plain elements, so the menu chips
/// them itself), and the row's hover fill comes from its own style:
/// the theme's `component.hover` (task 090).
/// At rest the fill is gone, and the theme's hover token is a mid-dark
/// gray, so the label uses the theme's light text in both states (the
/// secondary style's `text_color` is derived for readability on its
/// light base fill — near-black, below 4.5:1 on both the dark panel and
/// the mid-dark hover token); the pressed fill stays the secondary's
/// light base, so its Pair-derived dark text is kept there. The rows'
/// rounding is the theme's small radius (task 090): the button style has
/// no radius field, so it rides on the border, which rounds the hover
/// fill as well.
fn file_menu_row_style(theme: &iced::Theme, status: iced::widget::button::Status) -> ButtonStyle {
    let base = iced::widget::button::secondary(theme, status);
    let mut style = match status {
        iced::widget::button::Status::Active => ButtonStyle {
            background: None,
            text_color: theme.extended_palette().background.base.text,
            ..base
        },
        iced::widget::button::Status::Hovered => ButtonStyle {
            background: Some(Background::Color(super::theme::tokens().menu_hover)),
            text_color: theme.extended_palette().background.base.text,
            ..base
        },
        _ => base,
    };
    style.border.radius = super::theme::tokens().menu_radius.into();
    style
}

/// The dropdown's 1 px divider between groups (task 087): a plain item
/// with no press handler, carrying a full-width muted line.
fn menu_divider<'a, M: 'a + Clone>() -> Item<'a, M, iced::Theme, iced::Renderer> {
    Item::new(
        Container::new(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(|_| pane_style(HIGHLIGHT_COLOR)),
    )
}

/// The "File" dropdown's style (task 087): COSMIC-style — the panel is
/// one step lighter than the bar it drops from (`MENU_PANEL_COLOR`),
/// the `path` fill — the quad the menu paints over the "File" label
/// while the menu is open, and over the "Recents" header while its
/// submenu is open (task 093) — is the pane's neutral highlight chip,
/// not the accent tint the default class derives (the secondary hover
/// gray the rows use would clash with the bar's text), and the panel is
/// outlined
/// with the theme's 1 px `divider` instead of the class's 10 px blur
/// shadow (task 090) — COSMIC panels carry no shadow. The `path` chip's
/// rounding is the theme's small radius (task 090), so it agrees with
/// the rows' — the default class's 6 px hover radius would mismatch
/// their 8 px (or the theme's) on the "Recents" header. Everything else
/// keeps the default class: the 8 px panel radius and the palette
/// background as the bar (trigger) background.
fn file_menu_style(theme: &iced::Theme, status: iced_aw::style::Status) -> iced_aw::menu::Style {
    let base = iced_aw::menu::primary(theme, status);
    iced_aw::menu::Style {
        menu_background: Background::Color(MENU_PANEL_COLOR),
        menu_border: Border {
            width: 1.0,
            color: super::theme::tokens().menu_divider,
            ..base.menu_border
        },
        menu_shadow: Shadow::default(),
        path: Background::Color(HIGHLIGHT_COLOR),
        path_border: Border {
            radius: super::theme::tokens().menu_radius.into(),
            ..base.path_border
        },
        ..base
    }
}

/// The search's "Aa" match-case toggle (task 071): pressed, it reports
/// the flag's new state — case-insensitive while off. Highlighted while
/// matching distinguishes case, neutral while off: iced's `Toggler` would
/// show the state too, but its label is drawn, not a `Text` child, so the
/// UI tests could not find or press it. The highlight is the pane's
/// neutral chip, not the accent (task 086), so the Search toggle stays
/// the view's only accent action. The toggle is icon-only, so its tooltip
/// names it (task 085).
fn case_toggle<'a, M: 'a + Clone>(
    case_sensitive: bool,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
) -> iced::widget::tooltip::Tooltip<'a, M, iced::Theme, iced::Renderer> {
    tooltip(
        Button::new(text(CASE_TOGGLE_LABEL))
            .on_press(on_case_sensitive(!case_sensitive))
            .style(move |theme, status| case_toggle_style(case_sensitive, theme, status)),
        text(CASE_TOGGLE_TOOLTIP),
        Position::Top,
    )
}

/// The "Aa" toggle's style (task 086): a neutral (secondary) button, not
/// the accent. It keeps task 071's on/off signal without the accent —
/// while case-matching is on, the secondary base carries the pane's
/// highlight chip, so the toggle reads engaged; while off, it is plain
/// secondary.
fn case_toggle_style(
    case_sensitive: bool,
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> ButtonStyle {
    let base = iced::widget::button::secondary(theme, status);
    if case_sensitive {
        ButtonStyle {
            background: Some(Background::Color(HIGHLIGHT_COLOR)),
            ..base
        }
    } else {
        base
    }
}

/// The open search's field (task 100): a `TextInput` with the magnifier
/// as its leading icon — COSMIC Files' search, where the icon sits inside
/// the field's left end. The field keeps `search_field_id()` (the
/// on-open focus command targets it, task 011) and the bar's right
/// alignment (its `Aa` `‹` `›` `×` follow it; the jump field stays at the
/// very right). `on_input` reports the typed query on every change.
fn search_field<'a, M: 'a + Clone>(
    app: &'a App,
    on_input: impl Fn(String) -> M + 'a,
) -> TextInput<'a, M> {
    TextInput::new(SEARCH_PLACEHOLDER, app.search().query())
        .font(super::theme::tokens().font)
        .icon(iced::widget::text_input::Icon {
            font: super::theme::tokens().font,
            code_point: SEARCH_ICON,
            size: None,
            spacing: SEARCH_ICON_SPACING,
            side: iced::widget::text_input::Side::Left,
        })
        .id(search_field_id())
        .width(SEARCH_FIELD_WIDTH)
        .style(search_field_style)
        .on_input(on_input)
}

/// The open search field's style (task 100): the view's single accent
/// element is the focused field, so `Status::Focused` keeps iced's
/// default accent outline (COSMIC's green border while focused). The
/// other states sit the field flat in the bar: the bar's own surface
/// (the default's `#242424` pane color would read as a darker notch in
/// the `#2e2e2e` bar) with the default's neutral outline.
fn search_field_style(
    theme: &iced::Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    let base = iced::widget::text_input::default(theme, status);
    match status {
        iced::widget::text_input::Status::Focused { .. } => base,
        _ => iced::widget::text_input::Style {
            background: iced::Background::Color(BAR_COLOR),
            ..base
        },
    }
}

/// The menu bar's jump-to-page field (task 060): the current page over the
/// total, editable; submitting scrolls both panes to the typed page. The
/// value is `app.jump_field_text()` — what the user is typing, else the
/// scroll state's `"current / total"` — and `on_submit` is built from that
/// same value: iced 0.14's `on_submit` takes a pre-built message, so the
/// closure captures the displayed text at build time.
fn jump_field<'a, M: 'a + Clone>(
    app: &'a App,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> TextInput<'a, M> {
    let value = app.jump_field_text();
    TextInput::new(JUMP_PLACEHOLDER, &value)
        .font(super::theme::tokens().font)
        .id(jump_field_id())
        .width(JUMP_FIELD_WIDTH)
        .on_input(on_jump_input)
        .on_submit(on_jump_submit(value))
}

/// The bar while search is closed: the "File" menu (its zoom rows are
/// in the dropdown, task 099), and — right-aligned at the bar's right
/// end, COSMIC Files' top-row convention (task 100) — the magnifier
/// that opens the search and the jump-to-page field.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn closed_search<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(file_menu(app, on_open, on_recent, on_properties, on_zoom))
        // Right-aligned: the fill space takes the remaining width, so
        // the search and the jump field sit at the bar's right end —
        // COSMIC Files' top-row convention (task 100).
        .push(Space::new().width(Length::Fill))
        // The magnifier (task 100): COSMIC Files' search, at the bar's
        // right end. It is icon-only, so its tooltip names it (task
        // 085), and it reads neutral — the accent is now the focused
        // search field, not a button fill (task 086's "one accent
        // action" rule).
        .push(tooltip(
            button(text(SEARCH_ICON))
                .on_press(on_toggle())
                .style(iced::widget::button::secondary),
            text(SEARCH_ICON_TOOLTIP),
            Position::Top,
        ))
        .push(jump_field(app, on_jump_input, on_jump_submit))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Length::Fixed(BAR_HEIGHT))
}

/// The bar while search is open: the "File" menu (its zoom rows are in
/// the dropdown, task 099), and — right-aligned at the bar's right end
/// in place of the closed magnifier, growing left from it (COSMIC
/// Files' top-row convention, task 100) — the field (the magnifier as
/// its leading icon), the "Aa" match-case toggle (task 071), the
/// next/previous buttons, the button that closes it, and the
/// jump-to-page field. (The result indicator floats on the main pane
/// while the search is open, task 067.)
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn open_search<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(file_menu(app, on_open, on_recent, on_properties, on_zoom))
        // Right-aligned: the fill space takes the remaining width, so
        // the field and its controls sit at the bar's right end — in
        // place of the closed bar's magnifier, growing left from it
        // (COSMIC Files' top-row convention, task 100).
        .push(Space::new().width(Length::Fill))
        .push(search_field(app, on_input))
        .push(case_toggle(
            app.search().case_sensitive(),
            on_case_sensitive,
        ))
        // The result steps and the close are complementary actions, so
        // they read neutral (secondary), not the accent (task 086).
        .push(tooltip(
            button(text("‹"))
                .on_press(on_step(SearchStep::Previous))
                .style(iced::widget::button::secondary),
            text("Previous result"),
            Position::Top,
        ))
        .push(tooltip(
            button(text("›"))
                .on_press(on_step(SearchStep::Next))
                .style(iced::widget::button::secondary),
            text("Next result"),
            Position::Top,
        ))
        .push(tooltip(
            button(text("×"))
                .on_press(on_toggle())
                .style(iced::widget::button::secondary),
            text("Close search"),
            Position::Top,
        ))
        .push(jump_field(app, on_jump_input, on_jump_submit))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Length::Fixed(BAR_HEIGHT))
}

/// The file name of `path` (its last component), for the file menu's
/// recent entries and the window title (task 084); the whole path when
/// it has no name (the root).
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The bar's controls' height.
const BAR_HEIGHT: f32 = 40.0;
/// The bar's padding.
const BAR_PADDING: f32 = 10.0;
/// The bar's total height: the controls plus the padding — the
/// properties popup's panel (task 066) anchors below it.
pub const MENU_BAR_TOTAL_HEIGHT: Length = Length::Fixed(BAR_HEIGHT + 2.0 * BAR_PADDING);
const BAR_COLOR: Color = Color::from_rgb8(0x2e, 0x2e, 0x2e);
/// The file menu's trigger label (task 099): the "File" text label,
/// replacing the ⋮ icon (task 065) — COSMIC Files' top-row convention.
/// It is plain text, so no ink nudge or tooltip is needed.
const FILE_MENU_LABEL: &str = "File";
/// The "Open file…" entry's text (task 065).
const OPEN_FILE_TEXT: &str = "Open file…";
/// The "Document properties…" entry's text (task 066).
const PROPERTIES_TEXT: &str = "Document properties…";
/// The zoom rows' text (task 099): the main pane's zoom controls, moved
/// out of the bar into the menu as flat rows.
const ZOOM_IN_TEXT: &str = "Zoom in";
const ZOOM_OUT_TEXT: &str = "Zoom out";
const ZOOM_RESET_TEXT: &str = "Reset zoom to 100%";
/// The recents submenu's header row's text (task 093).
const RECENTS_TEXT: &str = "Recents";
/// The "Recents" row's right-aligned submenu indicator (task 097): the
/// established Unicode glyph convention (×, ★) standing in for
/// COSMIC's 16 px `pan-end-symbolic` icon.
const RECENTS_ARROW: &str = "▶";
/// The "Recents" arrow's alpha (task 097): COSMIC renders its menu
/// keybinds at `component.on` at 75 % alpha; the arrow is muted the
/// same way.
const RECENTS_ARROW_ALPHA: f32 = 0.75;
/// The file menu's dropdown width (task 065): the `Menu`'s default
/// (`Length::Fill`) resolves against the viewport in a vertical menu,
/// spanning nearly the whole window.
const FILE_MENU_WIDTH: f32 = 200.0;
/// The file menu's dropdown item spacing (task 097): zero — the
/// COSMIC menu's rows are contiguous, so the hover fill and the 1 px
/// dividers run edge to edge.
const FILE_MENU_SPACING: f32 = 0.0;
/// The dropdown's panel background (task 087): one step lighter than the
/// bar it drops from — COSMIC's Files' panel is lighter than its window
/// (see the task's Notes for the reference sampling), and the view's gray
/// steps are pane (`#242424`) < bar (`BAR_COLOR`) < panel < chip
/// (`HIGHLIGHT_COLOR`).
const MENU_PANEL_COLOR: Color = Color::from_rgb8(0x33, 0x33, 0x33);
/// The dropdown rows' fixed height (task 097): the COSMIC
/// `menu_button` standard.
const FILE_MENU_ROW_HEIGHT: f32 = 36.0;
/// The dropdown rows' label size (task 097): the COSMIC Body text.
const FILE_MENU_TEXT_SIZE: f32 = 14.0;
/// The dropdown rows' padding (task 097): the COSMIC `menu_button`
/// standard — 16 across, 4 down: the label's vertical centering is the
/// row's (a `height(Fill)` row, `align_y(Center)`), not the padding's.
const FILE_MENU_ROW_PADDING: [f32; 2] = [4.0, 16.0];
/// The search's magnifier glyph (task 100): the bar's closed-state icon
/// and the open field's leading icon — COSMIC's symbolic search icon.
/// U+1F50D renders monochrome on the reference system (fontdb picks
/// `Noto Sans Symbols2` over `Noto Color Emoji`), so it reads like the
/// established Unicode-glyph convention (the ★, ▶ precedent); the
/// colored U+1F50E draws as an emoji and is rejected.
const SEARCH_ICON: char = '\u{1F50D}';
/// The open field's magnifier icon's spacing from the typed text
/// (task 100).
const SEARCH_ICON_SPACING: f32 = 8.0;
/// The magnifier button's tooltip (task 085): the icon is glyph-only, so
/// the tooltip names it.
const SEARCH_ICON_TOOLTIP: &str = "Search in document";
const SEARCH_FIELD_WIDTH: Length = Length::Fixed(200.0);
const SEARCH_PLACEHOLDER: &str = "Search…";
/// The search's match-case toggle's label (task 071): highlighted while
/// matching distinguishes case.
const CASE_TOGGLE_LABEL: &str = "Aa";
/// The toggle's tooltip (task 085): the "Aa" is icon-only, so the
/// tooltip names it.
const CASE_TOGGLE_TOOLTIP: &str = "Toggle case sensitivity";
/// The jump-to-page field's width (task 060): wide enough for
/// `"current / total"` at a realistic total.
const JUMP_FIELD_WIDTH: Length = Length::Fixed(120.0);
/// The jump-to-page field's placeholder (task 082): guidance, not the
/// literal template of the mirror the field shows with a document open
/// ("current / total").
const JUMP_PLACEHOLDER: &str = "Go to page…";

#[cfg(test)]
mod tests {
    use super::{
        file_menu_row_style, file_menu_style, file_name, jump_field_id, recents_arrow_color,
        search_field_id,
    };
    use std::path::Path;

    #[test]
    fn file_name_is_the_last_component() {
        assert_eq!(file_name(Path::new("/home/user/doc.pdf")), "doc.pdf");
        assert_eq!(file_name(Path::new("doc.pdf")), "doc.pdf");
        // No file name (the root): the whole path.
        assert_eq!(file_name(Path::new("/")), "/");
    }

    #[test]
    fn search_field_id_is_stable() {
        // The focus command targets this exact id: repeated calls must
        // return the same id, or focus-on-open would miss the field.
        assert_eq!(search_field_id(), search_field_id());
    }

    #[test]
    fn jump_field_id_is_stable() {
        // The tests find the field by this exact id: repeated calls must
        // return the same id.
        assert_eq!(jump_field_id(), jump_field_id());
    }

    /// The dropdown panel is outlined with the theme's 1 px divider and
    /// carries no shadow (task 090): COSMIC panels have no blur.
    #[test]
    fn file_menu_panel_is_outlined_without_a_shadow() {
        let style = file_menu_style(&iced::Theme::Dark, iced_aw::style::Status::Active);
        assert_eq!(style.menu_border.width, 1.0, "the 1 px panel outline");
        assert_eq!(
            style.menu_border.color,
            crate::ui::theme::tokens().menu_divider,
            "the theme's divider is the outline color"
        );
        assert_eq!(style.menu_shadow, iced::Shadow::default(), "no shadow");
    }

    /// The "Recents" arrow is the theme's text color at 75 % alpha
    /// (task 097): COSMIC's keybind treatment — the same hue as the
    /// rows' labels, muted by the alpha.
    #[test]
    fn recents_arrow_is_the_text_color_at_75_alpha() {
        let text = crate::ui::theme::app_theme()
            .extended_palette()
            .background
            .base
            .text;
        let arrow = recents_arrow_color();
        assert_eq!((arrow.r, arrow.g, arrow.b), (text.r, text.g, text.b));
        assert!(
            (arrow.a - 0.75 * text.a).abs() < 1e-6,
            "the 75 % alpha: {arrow:?} vs text {text:?}"
        );
    }

    /// The dropdown rows hover with the theme's `component.hover` fill
    /// and the theme's light text on it (the secondary's Pair-derived
    /// dark text is below 4.5:1 on the mid-dark token), keep their
    /// fill-less at rest with the theme's light text, keep the
    /// secondary's light pressed fill and its Pair-derived dark text,
    /// and are rounded at the theme's small radius (task 090; the
    /// full state table pinned, task 092).
    #[test]
    fn file_menu_rows_hover_with_the_theme_token_and_radius() {
        let theme = iced::Theme::Dark;
        let hover = file_menu_row_style(&theme, iced::widget::button::Status::Hovered);
        assert_eq!(
            hover.background,
            Some(iced::Background::Color(
                crate::ui::theme::tokens().menu_hover
            )),
            "the theme's component hover is the row fill"
        );
        assert_eq!(
            hover.text_color,
            theme.extended_palette().background.base.text,
            "the light text keeps the label readable on the token"
        );
        let at_rest = file_menu_row_style(&theme, iced::widget::button::Status::Active);
        assert!(at_rest.background.is_none(), "the at-rest row is fill-less");
        assert_eq!(
            at_rest.text_color,
            theme.extended_palette().background.base.text,
            "the light text at rest, as on the hover"
        );
        // The pressed arm is the untouched secondary: its light base
        // fill, with the Pair-derived dark text.
        let pressed = file_menu_row_style(&theme, iced::widget::button::Status::Pressed);
        let secondary_base = theme.extended_palette().secondary.base;
        assert_eq!(
            pressed.background,
            Some(iced::Background::Color(secondary_base.color)),
            "the pressed fill is the secondary's light base"
        );
        assert_eq!(
            pressed.text_color, secondary_base.text,
            "the Pair-derived dark text stays on the pressed fill"
        );
        for style in [hover, at_rest, pressed] {
            assert_eq!(
                style.border.radius,
                crate::ui::theme::tokens().menu_radius.into(),
                "the theme's small radius rounds the row"
            );
        }
    }
}
