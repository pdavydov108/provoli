# Provoli Design

Source of truth for Provoli's visual design: colors, type, spacing, and
components. As-built reference (generated 2026-12-03) — when code and this
file disagree, the code wins until a design task updates this file.

## Principles

- Dark, flat, minimal. No gradients, no shadows, no iconography library —
  plain text glyphs are the icons.
- Two-surface hierarchy: dark panes sit on a slightly lighter bar; floating
  elements (chips, panels) are one more step lighter.
- Neutral gray surfaces; the chromatic elements are the system accent
  (loaded from COSMIC when present — the focused search field's
  outline, see Colors → Chrome) and the yellow search highlight.
- Compatible with COSMIC DE dark: neutral surfaces; the only accent is
  the system's own (Colors → Chrome).

## Colors

All surfaces are neutral grays. Values and their defining constants:

| Token / constant | Value | Role | Defined in |
|---|---|---|---|
| `PANE_COLOR` | `#242424` | Left and main pane background | `src/ui/mod.rs` |
| `BAR_COLOR` | `#2e2e2e` | Menu bar background | `src/ui/menu_bar.rs` |
| `PENDING_PAGE_COLOR` | `#2f2f2f` | Main pane loading placeholder fill | `src/ui/main_view.rs` |
| `PENDING_THUMBNAIL_COLOR` | `#2f2f2f` | Thumbnail loading placeholder fill | `src/ui/left_view.rs` |
| `MENU_PANEL_COLOR` | `#333333` | File-menu dropdown panel (task 087) | `src/ui/menu_bar.rs` |
| `COUNTER_COLOR` | `#3a3a3a` | Search result counter chip | `src/ui/main_view.rs` |
| `PANEL_COLOR` | `#3a3a3a` | Properties popup panel | `src/ui/properties.rs` |
| `CURRENT_THUMBNAIL_CHIP_COLOR` | `#3a3a3a` | Chip behind the current page number | `src/ui/left_view.rs` |
| `TAB_ACTIVE_COLOR` | `#3a3a3a` (alias of the above) | Active mode-tab fill | `src/ui/left_view.rs` |
| `HIGHLIGHT_COLOR` (pane chip) | `#3a3a3a` | The pane's neutral gray chip (the `pub(crate)` const; a *different* const from the yellow search highlight below): current page-number chip, the `Aa` match-case chip, the file-menu dividers + open-trigger chip (task 087) | `src/ui/mod.rs` |
| `PENDING_PAGE_TEXT_COLOR` | `#a3a3a3` | "Page N — loading…" note and the empty-state hint, main pane | `src/ui/main_view.rs` |
| `PENDING_THUMBNAIL_TEXT_COLOR` | `#a3a3a3` | "Page N — loading…" note, thumbnails (intentional duplication) | `src/ui/left_view.rs` |
| `THUMBNAIL_NUMBER_COLOR` | `#a3a3a3` | Page numbers under thumbnails (alias of the above) | `src/ui/left_view.rs` |
| `"No bookmarks yet"` hint | `#a3a3a3` | Bookmarks empty-state hint (uses the above) | `src/ui/left_view.rs` |
| `CURRENT_THUMBNAIL_NUMBER_COLOR` | `#e0e0e0` | Current page number | `src/ui/left_view.rs` |
| `TAB_ACTIVE_TEXT_COLOR` | `#e0e0e0` (alias of the above) | Active mode-tab glyph | `src/ui/left_view.rs` |
| `HIGHLIGHT_COLOR` (search) | `rgba(255, 255, 0, 0.5)` | Search match highlights, main pane (a private const of the same name, distinct from the pane's gray chip above) | `src/ui/main_view.rs` |
| File-menu panel border (task 090) | theme token: the `primary` container's `divider` (fallback `HIGHLIGHT_COLOR`) | The "File" menu's 1 px outline — the built-in 10 px blur shadow is dropped | `src/ui/theme.rs` (`theme::Tokens`) |
| File-menu row hover (task 090) | theme token: the `primary` container's `component.hover` (fallback `HIGHLIGHT_COLOR`) | The "File" menu rows' hover fill (the pressed fill stays the secondary's) | `src/ui/theme.rs` (`theme::Tokens`) |

**Chrome — custom theme (task 080):** the app sets a custom iced `Theme`
(`src/ui/theme.rs`, loaded once at boot), so the window background, all
buttons, both text inputs, scrollbars, and the iced_aw menu dropdown
render from it instead of iced's blue-purple default. Two sources:
- **Built-in (fallback):** flat gray — background `#242424`
  (`PANE_COLOR`), text `#e0e0e0`, primary `#4a4a4a` (button fills),
  muted `#8f8f8f` for the remaining state colors.
- **COSMIC DE dark (when present):** `src/core/cosmic.rs` parses
  `~/.config/cosmic/…` and substitutes COSMIC's `background` and
  `accent` for the built-in background and primary — on such systems
  the focused search field's outline is the system accent (green
  `#689D6A` on the reference machine). A light system, or
  missing/unparseable files, keep the built-in palette (Provoli stays
  dark).
- **Full token set (task 089):** the same reader now loads the whole
  v1 token set — the `background`/`primary`/`secondary` layer
  containers (each with a 12-color `component` block), the twelve
  role components, the spacing scale (`space_xxxs`…`space_xxxl`),
  the corner-radius scale (`radius_0`…`radius_xl`), the
  high-contrast flag and the interface font (defaulting to
  "Open Sans" — the v1 files carry no font file) — into iced-free
  structs in `core::cosmic` (RON-parsed via `ron`; a missing or
  unparseable file leaves its part `None`/default). The palette
  mapping above consumes background + accent; task 090 consumes the
  rest of the set the UI needs — the interface font (Type) and the
  file menu's panel border color (`primary` container's `divider`),
  row hover fill (`primary` container's `component.hover`) and row
  radius (`radius_s`) — resolved once into `theme::Tokens`
  (`src/ui/theme.rs`), with the built-in `HIGHLIGHT_COLOR` / no
  rounding fallback while the theme or its part is absent. Task 098
  consumes the spacing scale as well — COSMIC's interface density
  materializes in the `spacing` file — the density-driven spacing
  (Spacing & geometry) reads its tokens, falling back to the built-in
  Standard scale while the theme (or its file) is absent.

**Button style — one accent action per view (task 086, task 100):** the
palette primary (the system accent) is reserved for the view's single
main action. Task 100 made it the **focused search field's outline**
(iced's default `Status::Focused` text-input border, the accent), not a
button fill: every menu-bar button — the closed-bar magnifier, the
search's `Aa` `‹` `›` `×` — and the close/remove `×` controls (the
properties panel, the bookmark rows) use iced's
`button::secondary` (a neutral fill derived from the background, never
the accent). The search's `Aa` keeps its on/off signal without
the accent: case-matching on carries the pane's neutral
`HIGHLIGHT_COLOR` chip, off is plain secondary.

## Type

- Font: the theme font (task 090): the loaded COSMIC theme's
  `FontConfig` — "Open Sans" regular on the reference machine (the v1
  files carry no font file, so the COSMIC default) — baked into every
  text via the `text()` helper (`src/ui/mod.rs`) and set on all three
  text inputs via `TextInput::font` (search and jump in
  `src/ui/menu_bar.rs`, the bookmark-edit field in `src/ui/left_view.rs`,
  task 094).
- Base text size: iced default 16 px.
- Fixed sizes in use:

| Size | Used for |
|---|---|
| 11 px | Page numbers under thumbnails |
| 12 px | Thumbnail loading note |
| 14 px | Search counter; properties labels; file-menu dropdown row labels (`FILE_MENU_TEXT_SIZE`, task 097 — the COSMIC Body size) |
| 16 px | Everything default; main-pane loading note; properties title and values |
| 16 px | Mode-tab glyphs (`TAB_GLYPH_SIZE`) |

## Spacing & geometry

| Constant | Value | Role |
|---|---|---|
| `BAR_HEIGHT` | 40 px | Menu bar controls height |
| `BAR_PADDING` | 10 px | Menu bar padding |
| `PANE_ROW_SPACING` | 10 px | Gap between the two panes |
| `PANE_DIVIDER_LEEWAY` | 8 px | Divider hit area, each side |
| `PAGE_SPACING` | 10 px | Between pages, main pane |
| `THUMBNAIL_SPACING` | 10 px | Between thumbnail entries, left pane |
| `THUMBNAIL_NUMBER_GAP` | 2 px | Thumbnail → page number |
| `THUMBNAIL_NUMBER_HEIGHT` | 14 px | Fixed height of the number line |
| `TAB_HEIGHT` | 28 px | Mode-tabs row |
| `tab_spacing()` (task 098) | theme token: `space_xxxs` (4 px at the Standard scale) | Between tabs |
| `tab_content_spacing()` (task 098) | theme token: `space_xxs` (8 px at the Standard scale) | Tabs row → pane content |
| `TAB_LINE_HEIGHT` | 12.5 px | Mode-tab glyph line height (task 088) |
| `bookmark_spacing()` (task 098) | theme token: `space_xxxs` (4 px at the Standard scale) | Bookmark/outline rows |
| `counter_padding()` (task 098) | theme token: `space_xxs` (8 px at the Standard scale) | Search counter chip |
| `header_spacing()` (task 098) | theme token: `space_xs` (12 px at the Standard scale) | Properties header → first row |
| `panel_padding()` (task 098) | theme token: `space_xs` (12 px at the Standard scale) | Properties panel |
| `row_spacing()` (task 098) | theme token: `space_xxxs` (4 px at the Standard scale) | Properties rows |
| `FILE_MENU_WIDTH` / `FILE_MENU_SPACING` | 200 px / 0 px | Dropdown; the rows are contiguous — the hover fill and the 1 px dividers run edge to edge (task 097) |
| `FILE_MENU_ROW_HEIGHT` | 36 px | Dropdown row height (task 097, the COSMIC `menu_button` standard) |
| `FILE_MENU_ROW_PADDING` | 4 px / 16 px | Dropdown row padding, down / across (task 097 — the label's vertical centering is an inner `height(Fill)` row's, not the padding's) |
| Dropdown menu padding (task 097) | 0 px | iced_aw's `Menu` default of 5 px is dropped; with zero spacing the fill and dividers touch the panel's edges |
| File-menu row radius (task 090) | theme token: `radius_s` (8 px on the reference machine; 0 while the theme is absent) | The "File" menu rows' rounding (the button style has no radius field, so it rides on the border) |

The remaining spacing values stay fixed (task 098): the 10 px ones
(`BAR_PADDING`, `PANE_ROW_SPACING`, `PAGE_SPACING`,
`THUMBNAIL_SPACING`, and the menu-bar, pane and bookmark-entry literal
10 px call sites) exist on no COSMIC density scale (the nearest
tokens are 8 and 12), as does the 2 px `THUMBNAIL_NUMBER_GAP` —
mapping any of them would drift the app at the Standard scale. The
hit areas (`PANE_DIVIDER_LEEWAY`) and the file-menu geometry
(task 097 — COSMIC's menu rows are 36 px fixed regardless of
density) do not follow the density either.

Fixed element widths: search field 200 px, jump-to-page field 120 px,
properties panel 360 px (labels 90 px). Left pane: default 160 px, minimum
80 px, width stored per document (ratio measured against a 1280 px
reference window).

## Components

**Window title** (compositor chrome, not an iced widget): `Provoli` with no
document open, `<file name> — Provoli` with one — the name only, never the
full path; re-evaluated on every render (task 084, `src/ui/mod.rs`
`App::window_title()` + the `TitleFn` closure in `src/main.rs`).

**Menu bar** (40 px + 10 px padding): file menu trigger `File` (plain text,
not a button — COSMIC Files' top-row convention, task 099, replacing
task 065's ⋮ icon) with a 200 px dropdown ("Open file…", a "Recents"
row — absent while the recents list is empty — whose 200 px submenu
opens on hover and lists the recents, up to 5, newest first, task 093,
"Document properties…" while a document is open, then — after a
divider — the zoom rows "Zoom in" / "Zoom out" / "Reset zoom to 100%",
task 099: the zoom controls moved out of the bar into the menu, and the
current scale is no longer shown anywhere in the bar, superseding
task 083's scale label) · search, COSMIC Files' style (task 100): a
magnifier icon (U+1F50D, neutral secondary — its glyph-only face gets
the "Search in document" tooltip, task 085) at the bar's right end
when closed; clicking it opens the field in its place, right-aligned
and growing left — a `TextInput` with the magnifier as its leading
`icon` (8 px from the text), then the `Aa` case toggle, `‹` `›` step
and `×` close to its right · jump-to-page field, right-aligned,
mirrors `current / total`, placeholder "Go to page…" (task 082). The
bar's buttons are all neutral (secondary); the view's single accent
element is the search field while it is focused — iced's default
`Status::Focused` outline in the palette primary (the system accent);
the unfocused field sits flat in the bar (`BAR_COLOR` background, the
default's neutral outline, its `#242424` default background would read
as a darker notch). The search's `Aa` carries a neutral
`HIGHLIGHT_COLOR` chip while case-matching is on (task 086). The "File" dropdown is COSMIC-style (task 087): the panel is `MENU_PANEL_COLOR` — one step lighter than the bar it drops from — outlined by a 1 px border in the theme's `divider` color and carrying no shadow (task 090; the built-in 10 px blur shadow is dropped), with fill-less 36 px rows of 14 px labels (task 097, the COSMIC `menu_button` standard) rounded at the theme's `radius_s` (task 090; the theme's light text at rest and on the hover fill — the hover token is a mid-dark gray, so the Pair-derived dark text is below 4.5:1 on it — and the Pair-derived dark text on the pressed fill, which stays light), at zero item spacing and zero panel padding (task 097) so the hover fill and the 1 px dividers run edge to edge, a 1 px `#3a3a3a` divider (the pane's `HIGHLIGHT_COLOR` chip, `src/ui/mod.rs`) between the "Open file…" / "Recents" / "Document properties…" / zoom groups, and a fill on the hovered row — the theme's `component.hover` (task 090) — and the pressed row (`secondary.base`), with the light theme text and the Pair-derived dark text respectively; while the menu is open the "File" label itself carries a neutral `HIGHLIGHT_COLOR` chip. iced_aw 0.14 has no hover state for the trigger, so the "File" label reads plain at rest (COSMIC highlights menu labels on hover too — documented deviation, task 099). The "Recents" row is plain text, not a button — a button without a press action is always `Disabled` in iced 0.14 and would never take the hover — and it carries `.close_on_click(false)` so a click on the submenu's parent does not close the whole menu (task 093); it ends in a right-aligned ▶ submenu indicator (task 097, the established Unicode stand-in for COSMIC's `pan-end-symbolic` icon) in the theme's text color at 75 % alpha — COSMIC's muted keybind tone; while its submenu is open the menu paints the `path` fill (already `HIGHLIGHT_COLOR`) over the parent row, rounded at the theme's `radius_s` via the style's `path_border` override (the built-in chip's 6 px radius would not match the rows' 8 px). The submenu panel reuses `file_menu_style` — the same `MENU_PANEL_COLOR` fill, 1 px `divider` border, no shadow — and lists the recents newest first with the same row style.

**Left pane** (160 px default): mode-tabs row with three equal-width tabs —
`▦` Pages, `★` Bookmarks, `☰` Outline; the active tab gets the `#3a3a3a`
fill and bright glyph; inactive tabs are fill-less with the muted glyph
(task 080) — the active chip is the pane's only highlight.
Content per mode: page thumbnails with 11 px page numbers (current page
bright on a chip) · Bookmarks: fill-width "+ Add current page" button, rows
of title / "p. N" / `×` remove (neutral secondary, task 086), or the "No bookmarks yet" hint; a row's title is editable in place — a single press navigates to the row's page, the second press on the row within the double-click window replaces the title with the row's fill-width field, pre-filled with the title and focused, Enter saves the typed title (trimmed; a blank title is rejected, the row keeps its title) and Esc cancels the edit, leaving the title and the store untouched (task 094) · Outline:
title / "p. N" rows, or the "No bookmarks" note.

**Main pane**: pages as a continuous vertical column (10 px gaps); a pending
page reserves its exact pixel size with a `#2f2f2f` fill and centered
"Page N — loading…" note; search matches get translucent yellow rectangles;
while search is open, a `#3a3a3a` counter chip floats in the top-left corner
("N of M results" / "no results"). With no document open, a centered muted
hint replaces the page column: "No document open — open a file from the ⋮
menu" (`PENDING_PAGE_TEXT_COLOR`, task 081).

**Properties popup**: invisible full-viewport backdrop (any press closes),
panel anchored below the menu bar, left-aligned, 360 px wide, label/value
rows, missing values shown as `—`. A header row carries the
"Document properties" title and an `×` close button in the top right
(task 082); the `×` is neutral secondary (task 086); the backdrop's press remains the secondary close path.

**Divider**: iced `pane_grid` split, 10 px gap, draggable, width persisted
per document.

## States

- **Default / hover / focus**: the custom theme (task 080) — button
  fills are all neutral secondary; the focus accent is the search
  field's `Status::Focused` outline in the palette primary (the
  system accent when COSMIC is loaded) (tasks 086, 100).
- **Loading**: pending page/thumbnail placeholders (see above).
- **Empty**: with no document, the main pane shows a centered muted
  hint pointing at the `⋮` menu (task 081); the left pane is still
  blank. Jump field shows the
  "Go to page…" placeholder and does nothing. Bookmarks mode shows "No
  bookmarks yet"; Outline mode shows "No bookmarks".
- **Error**: no in-UI error state. Open/render/search failures are logged
  (`tracing`) and the app stays in the previous/empty state.
- **Disabled**: no control ever renders a disabled state; zoom, search and
  jump controls are pressable (silent no-ops) before a document is open.

## Known issues

Tracked here until fixed by design tasks 080–088 (in `tasks/backlog/`);
each lists its task. When a task lands, mark its entry fixed (strikethrough).

1. ~~**Default-theme accent clashes with the palette.** All buttons and text
   inputs render with iced's default blue-purple chrome while every custom
   surface is flat gray (screenshot: menu-bar buttons; left-pane inactive
   tabs). No custom `Theme` is set.~~ — fixed by task 080 (custom theme,
   `src/ui/theme.rs`).
2. ~~**Mode-tab emphasis is inverted.** The active tab is a muted `#3a3a3a`
   gray while inactive tabs render as the default blue buttons — inactive
   tabs stand out more than the active one. The Bookmarks tab's `★` glyph
   is not visible in the screenshot (possible missing font glyph), leaving a
   solid blue square.~~ — fixed by task 080 (inactive tabs are now
   fill-less with the muted glyph; the active tab's chip is the pane's only
   highlight).
3. ~~**No-document state has no affordance.** A blank window;
    nothing tells the user to open a file.~~ — fixed by task 081
    (centered empty-state hint in the main pane, `src/ui/main_view.rs`).
4. ~~**Jump field placeholder is literal template text** ("page / total")
   rather than guidance~~ — fixed by task 082 (the placeholder is
   now "Go to page…", `src/ui/menu_bar.rs`); the dead-control half
   stays by design (silent no-ops before a document opens, see
   States).
5. ~~**Zoom state is invisible.** `+`/`−`/`100%` were fixed labels;
   the current scale (default 200 %) was shown nowhere.~~ — fixed
   by task 083 (the third button now reads the current scale as a
   whole percentage, e.g. `200%`; pressing it keeps the reset,
   `src/ui/menu_bar.rs`).
6. ~~**Contrast below 4.5:1 for the loading notes.** `#8f8f8f` on the
   `#2f2f2f` placeholder fill measured ≈ 4.1:1 (both the 12 px
   thumbnail note and the 16 px main-pane note).~~ — fixed by
   task 082 (both notes are now `#a3a3a3`, ≈ 5.3:1 on the fill;
   the aliased pane numbers and hints move to `#a3a3a3` as well,
   ≈ 6.2:1 on the pane).
7. ~~**Properties popup has no title or close affordance.** The
   invisible backdrop means users must guess that a click anywhere
   closes it; the panel content is also un-titled.~~ — fixed by
   task 082 (the panel's header carries a "Document properties"
   title and an `×` close button, `src/ui/properties.rs`; the
   backdrop stays the secondary path).
8. ~~**The open document’s name appears nowhere.** The window
   title stayed "Provoli"; nothing in the UI labeled the current
   file.~~ — fixed by task 084 (the title is now
   "<file name> — Provoli", `App::window_title()` in
   `src/ui/mod.rs` + the `TitleFn` closure in `src/main.rs`).
9. ~~**Icon-only controls carry ambiguous accessible names.** `⋮`, `+`, `−`,
   `‹`, `›`, `×`, the tab glyphs, and the row `×` are single glyphs with no
   tooltip or label; meaning rests on position.~~ — theme side fixed by
   task 080 (the tab glyphs are now fill-less muted gray and read as
   icons); tooltip side fixed by task 085 (every icon-only control —
   the ⋮, the zoom cluster, the search controls, the properties `×`,
   the mode tabs, and the bookmark-row `×` — carries a tooltip with its
   meaning; iced's default top position, snapped to stay on-screen);
   button-style side fixed by task 086 (only the Search toggle keeps
   the palette primary/accent; the zoom cluster, the search's `Aa`
   `‹` `›` `×`, and the close/remove `×` controls are neutral
   secondary — one accent action per view, see Colors → Chrome).
10. ~~**Icon glyphs are not centered.** The ⋮ trigger and the mode-tab
    glyphs (▦ ★ ☰) sit low in their button zones: the glyph's ink sits
    low within the font's line box and nothing centers it.~~ — fixed by
    task 088 (the ⋮ trigger's vertical padding is split asymmetrically
    by `DOTS_INK_NUDGE`, and the tab glyphs' line box is fixed to
    `TAB_LINE_HEIGHT` and pushed by each mode's `tab_ink_nudge`, so the
    ink reads centered in the button; the ink's centering is
    font-specific — the fallback glyphs' offsets are calibrated on this
    machine's fonts — and verified on the task's screenshot. The glyphs
    sat low, not low-left: the horizontal ink offset is ≤ 0.2 px).
11. ~~**The file-menu dropdown doesn't match COSMIC.** Under the custom
    theme the iced_aw panel is already dark, rounded and shadowed, but
    its rows are default accent-filled buttons with no group dividers,
    so the dropdown reads as a stack of accent blocks. Reference:
    COSMIC Files' menu (`/tmp/opencode/shots/files_dropdown.png`) —
    neutral ~36 px rows, neutral hover fill, 1 px dividers between
     groups.~~ — fixed by task 087 (the dropdown keeps the iced_aw
    `MenuBar`; `src/ui/menu_bar.rs` styles the panel `MENU_PANEL_COLOR`,
    the rows fill-less with the bar's secondary hover gray on hover, and
    1 px dividers separate the groups); the border/shadow half — the
    panel's 1 px `divider`-colored outline with no shadow, the token
    hover fill and the `radius_s` row rounding — is closed by
    task 090.
