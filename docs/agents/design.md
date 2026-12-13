# Provoli Design

Source of truth for Provoli's visual design: colors, type, spacing, and
components. As-built reference (final pass 2026-12-05, after tasks
101–103) — when code and this file disagree, the code wins until a
design task updates this file.

## Principles

- Dark, flat, minimal. No gradients, no shadows, no iconography library —
  plain text glyphs are the icons, plus the platform's own symbolic
  icons where COSMIC provides them (the search magnifier, task 102).
- Two-surface hierarchy: dark panes sit under the COSMIC header (whose
  chrome is the runtime's, task 102); floating elements (chips, panels)
  are one more step lighter.
- Neutral gray surfaces; the chromatic elements are the system accent
  (the active COSMIC theme's — the focused search field's outline, see
  Colors → Chrome) and the yellow search highlight.
- Compatible with COSMIC DE dark: neutral surfaces; the only accent is
  the system's own (Colors → Chrome).

## Colors

All surfaces are neutral grays. Values and their defining constants:

| Token / constant | Value | Role | Defined in |
|---|---|---|---|
| `PANE_COLOR` | `#242424` | Left and main pane background | `src/ui/mod.rs` |
| `PENDING_PAGE_COLOR` | `#2f2f2f` | Main pane loading placeholder fill | `src/ui/main_view.rs` |
| `PENDING_THUMBNAIL_COLOR` | `#2f2f2f` | Thumbnail loading placeholder fill | `src/ui/left_view.rs` |
| `COUNTER_COLOR` | `#3a3a3a` | Search result counter chip | `src/ui/main_view.rs` |
| `PANEL_COLOR` | `#3a3a3a` | Properties popup panel | `src/ui/properties.rs` |
| `CURRENT_THUMBNAIL_CHIP_COLOR` | `#3a3a3a` | Chip behind the current page number | `src/ui/left_view.rs` |
| `TAB_ACTIVE_COLOR` | `#3a3a3a` (alias of the above) | Active mode-tab fill | `src/ui/left_view.rs` |
| `HIGHLIGHT_COLOR` (pane chip) | `#3a3a3a` | The pane's neutral gray chip (the `pub(crate)` const; a *different* const from the yellow search highlight below): current page-number chip, the `Aa` match-case chip | `src/ui/mod.rs` |
| `PENDING_PAGE_TEXT_COLOR` | `#a3a3a3` | "Page N — loading…" note and the empty-state hint, main pane | `src/ui/main_view.rs` |
| `PENDING_THUMBNAIL_TEXT_COLOR` | `#a3a3a3` | "Page N — loading…" note, thumbnails (intentional duplication) | `src/ui/left_view.rs` |
| `THUMBNAIL_NUMBER_COLOR` | `#a3a3a3` | Page numbers under thumbnails (alias of the above) | `src/ui/left_view.rs` |
| `"No bookmarks yet"` hint | `#a3a3a3` | Bookmarks empty-state hint (uses the above) | `src/ui/left_view.rs` |
| `CURRENT_THUMBNAIL_NUMBER_COLOR` | `#e0e0e0` | Current page number | `src/ui/left_view.rs` |
| `TAB_ACTIVE_TEXT_COLOR` | `#e0e0e0` (alias of the above) | Active mode-tab glyph | `src/ui/left_view.rs` |
| `HIGHLIGHT_COLOR` (search) | `rgba(255, 255, 0, 0.5)` | Search match highlights, main pane (a private const of the same name, distinct from the pane's gray chip above) | `src/ui/main_view.rs` |

**Frost (task 127):** while the live theme's frost is on
(`cosmic::theme::Theme::transparent` — the compositor's blur, flipped at
runtime by `Action::BlurEnabled`), the hand-rolled gray surfaces draw at
the theme's frost alpha — the alpha the theme puts on its own frosted
backgrounds (`cosmic.background(true).base`, derived from the theme's
`alpha_map`; ≈ 0.76 on COSMIC's Medium preset) — so the compositor's
blur shows through them; the hues above are unchanged. Frosted:
`PANE_COLOR` (both panes, incl. the main pane's background around the
pages), `COUNTER_COLOR`, `PANEL_COLOR`, `CURRENT_THUMBNAIL_CHIP_COLOR`,
`TAB_ACTIVE_COLOR`, and `HIGHLIGHT_COLOR`'s chip uses (the `Aa` toggle).
Still opaque: `PENDING_PAGE_COLOR` / `PENDING_THUMBNAIL_COLOR` (they
stand in for page/thumbnail *content*, not chrome — built with
`pane_container_opaque`, which never applies the frost) and the yellow
search highlight (on the page). Mechanism: each surface's theme-class
closure receives the live theme at styling time (`frost_aware`,
`src/ui/view.rs`), so a runtime frost flip re-styles the surfaces with no
app-side caching; with the frost off the rendering is byte-identical to
before. The `⋮` dropdown is the theme's own `responsive_menu_bar`
(task 101) — theme chrome, not a hand-rolled surface.

**Chrome — the COSMIC theme (task 080; task 101):** the app runs on
libcosmic's own theme: `cosmic::theme::Theme::system_dark()` set from
`Settings` at boot, process-global, so the window background, all
buttons, both text inputs, scrollbars, and the File menu all render
from it. Task 080's hand-built iced `Theme` (`src/ui/theme.rs`) and
the v1 files' RON parse (`core::cosmic`) are gone (task 101) — the
cosmic-theme crate loads the v1 theme files itself, and the theme's
values reach the widgets through the platform:
- **The system's COSMIC theme (when present):** the COSMIC DE dark
  files — the focused search field's outline is the system accent
  (green `#689D6A` on the reference machine), the interface font is
  the theme's (Type), and the density-driven spacing (Spacing &
  geometry) reads the theme's spacing scale — COSMIC's interface
  density materializes in the `spacing` file (task 098's contract),
  so switching density in the settings changes the app.
- **The built-in fallback:** while the system theme is absent,
  cosmic-theme's own dark defaults apply.
The app stays dark regardless (always-dark, task 080's decision —
following the system light mode is a possible follow-up). The
density-driven values read the active theme's scale through
`cosmic::theme::spacing()` directly (task 119 deleted the old
`src/ui/theme.rs` accessor module).

**Button style — one accent action per view (task 086, task 100,
task 102, task 125):** the theme primary (the system accent) is
reserved for the view's single main action. Task 100 made it the
**focused search field's outline** (the theme's focused text-input
border — the platform `TextInput`'s default class, task 102), not a
button fill: every header button — the closed-header magnifier, the
search's `Aa` `‹` `›` `×` — and the close/remove `×` controls (the
properties panel, the bookmark rows) plus the bookmarks' add button
(task 125) use the cosmic standard button (a neutral fill derived
from the background, never the accent). The
search's `Aa` keeps its on/off signal without the accent: case-matching
on carries the pane's neutral `HIGHLIGHT_COLOR` chip, off is plain
standard.

## Type

- Font: the active theme's interface font (task 090; task 101):
  libcosmic sets it from the theme at boot, so the `text()` helper
  (`src/ui/mod.rs`) is plain iced text — "Open Sans" regular on the
  reference machine (the v1 files carry no font file, so the COSMIC
  default). The header's two inputs set it explicitly via
  `TextInput::font(cosmic::font::default())` (`src/ui/menu_bar.rs`);
  the bookmark-edit field (`src/ui/left_view.rs`, task 094) relies on
  the active theme.
- Base text size: 14 px — the COSMIC runtime's `default_text_size`
  (`cosmic::app::Settings::default()`), not iced's 16 px default.
- Markdown (task 166): the assistant's chat replies render through
  iced's markdown widget (`src/ui/chat.rs`) at the app's base 14 px —
  `MARKDOWN_TEXT_SIZE`, not iced's 16 px default. Heading levels
  scale from the base automatically (h1 2×, each level 25% smaller);
  inline code and code blocks are monospace; links take the active
  theme's palette primary (the style comes off the cosmic theme's
  iced palette). The reader's own turns stay plain `text()` — parsing
  what they typed would mangle it.
- Fixed sizes in use:

| Size | Used for |
|---|---|
| 11 px | Page numbers under thumbnails |
| 12 px | Thumbnail loading note |
| 14 px | Search counter (`COUNTER_TEXT_SIZE`); search field stand-in placeholder (`SEARCH_FIELD_TEXT_SIZE`); properties labels (`LABEL_SIZE`); markdown body (`MARKDOWN_TEXT_SIZE`, task 166) |
| 16 px | Main-pane loading note; properties title (`PANEL_TITLE_SIZE`) |
| 16 px | Mode-tab glyphs (`TAB_GLYPH_SIZE`) |

## Spacing & geometry

| Constant | Value | Role |
|---|---|---|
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
| `chapter_row_spacing()` (task 186) | theme token: `space_xxs` (8 px at the Standard scale) | Chapters list rows |
| `chapter_break()` (task 186) | theme token: `space_s` (16 px at the Standard scale) | Extra break before top-level Chapters rows |
| `counter_padding()` (task 098) | theme token: `space_xxs` (8 px at the Standard scale) | Search counter chip |
| `header_spacing()` (task 098) | theme token: `space_xs` (12 px at the Standard scale) | Properties header → first row |
| `panel_padding()` (task 098) | theme token: `space_xs` (12 px at the Standard scale) | Properties panel |
| `row_spacing()` (task 098) | theme token: `space_xxxs` (4 px at the Standard scale) | Properties rows |
| `jump_suffix_spacing()` (task 113) | theme token: `space_xxxs` (4 px at the Standard scale) | Header jump input → its `" / total"` suffix |
| `FILE_MENU_WIDTH` | 224 px | The header menus' uniform dropdown width (task 102; task 134; task 135 — widened for the rows' key columns) |

The remaining spacing values stay fixed (task 098): the 10 px ones
(`PANE_ROW_SPACING`, `PAGE_SPACING`,
`THUMBNAIL_SPACING`, and the pane and bookmark-entry literal
10 px call sites) exist on no COSMIC density scale (the nearest
tokens are 8 and 12), as does the 2 px `THUMBNAIL_NUMBER_GAP` —
mapping any of them would drift the app at the Standard scale. The
hit areas (`PANE_DIVIDER_LEEWAY`) do not follow the density either.
The header menus' own geometry (their rows, padding, radius) is
COSMIC's menu widget's (task 102), not ours.

Fixed element widths: search field 200 px, jump-to-page input 40 px
(task 111's split: just wide enough for a 3-digit page; the static
" / total" suffix beside it sizes to its digits),
properties panel 360 px (labels 90 px). Left pane: default 160 px, minimum
80 px, width stored per document (ratio measured against a 1280 px
reference window).

## Components

**Window title** (compositor chrome, drawn by the COSMIC header): `Provoli`
with no document open, `<file name> — Provoli` with one — the name only,
never the full path; re-evaluated on every render (task 084, `src/ui/mod.rs`
`App::window_title()`, reported to the cosmic runtime via
`set_window_title` after each `update` (task 101), and to the header's
centered title via `set_header_title` from the same string (task 109 —
the runtime keeps the two fields separate and does not sync them; the
title renders in the header's own `text::heading` style, 14 px bold).

**Header** (the COSMIC header, task 102): the top row is the real COSMIC
header drawn by the runtime — title in the center, the window's close /
maximize buttons at its right end, our content packed into its start
and end regions (the in-content 40 px bar of tasks 065–101 is gone; its
height, padding and colors were the bar's own and are no longer ours).
The header's own chrome — background, the window's close/maximize
buttons — is the runtime's; only the start/end content is ours.
Start region (task 102; the View menu, task 134; the rows' hotkeys,
task 135): the File and View menus — `File` and `View` triggers (the
cosmic menu's `MenuRoot` button styles them, task 099's convention)
via `responsive_menu_bar` (`src/app.rs` `header_start`), 224 px
dropdowns each (`FILE_MENU_WIDTH` as `ItemWidth::Uniform`, widened in
task 135 for the rows' key columns) with COSMIC's own menu geometry
and styling (the pinned widget replaces task 087/090/097's hand-built
`file_menu_style`: its panel, border, 36 px rows, hover/press fills,
dividers and radius are the theme's). The File menu lists "Open
file…" first (its "Ctrl + O" hotkey right-aligned, task 135), then a
"New window" row (its "Ctrl + Shift + N" hotkey, task 137 — task 144
put it behind "Open file…"; pressing it spawns an independent
`provoli` process, the process model, `memory/decisions.md`), then a
"Recents" folder — absent while the recents list is empty —
that opens on hover and lists the recents, up to 5, newest first,
task 093 (the menu's actions must be `Copy`, so a pressed entry
carries its index in the list as displayed; the app resolves it,
`src/app.rs` `HeaderAction`), and "Document properties…" while a
document is open. The View menu carries the zoom rows "Zoom in" /
"Zoom out" / "Reset zoom to 100%" moved out of the File menu (task
134), each with its hotkey right-aligned — "Ctrl + =" / "Ctrl + -" /
"Ctrl + 0" (task 135): the zoom controls live in the menu, and the
current scale is not shown in the bar (superseding task 083's scale
label). The menus'
responsive
collapse is tracked by the runtime under a stable bar id
(`menu_bar_id()`, task 102); its state travels the app's
`Message::Surface` channel, re-emitted as `cosmic::Action::Surface`
for the runtime to intercept (the pinned libcosmic's own
`examples/application` pattern). End region (task 102;
`src/ui/menu_bar.rs` `header_end`): the search, COSMIC Files' style
(task 100) — the platform's own symbolic search icon
(`system-search-symbolic`, resolved against the system icon theme —
task 100's U+1F50D stand-in is gone, the icon's ink is the theme's),
in an icon button at the header's right end when closed — no tooltip
(task 110 removed the search's, matching COSMIC Files: the header has
no room above, so a tooltip lands on the button and steals its hover);
clicking it
opens the field in its place, right-aligned and growing left — the
platform's `TextInput` (it alone carries a leading icon) with the
symbolic icon inside the field's left end (the pinned
`text_input::search_input`'s convention: 16 px icon, 8 px padding),
then the `Aa` case toggle, `‹` `›` step and `×` close to its right —
and the jump-to-page field, at the header's very right end — the
editable page input (the bare current page, task 111) beside the
static " / total" suffix (task 111: the total is plain text,
impossible to type over); the whole field is absent while no document
is open (task 114). The placeholder "Go to page…" (task 082) shows
only while the user has cleared the input with a document open. The
suffix's ink is nudged down to sit on the input's midline
(task 111): a bare `Text` rides the baseline while the `TextInput`
re-centers its digits (task 106), so the two would otherwise drift
apart vertically. The header's buttons are all neutral (the cosmic
standard button, no accent); the view's single accent element is the
search field while it is focused — the theme's `Status::Focused` text
input outline (task 086's "one accent action" rule, checked). The
search's `Aa` carries a neutral `HIGHLIGHT_COLOR` chip as its fill
while case-matching is on (task 086; task 101's
`cosmic::theme::Button::Custom` class, the cosmic standard button with
the chip overriding its fill in every state).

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
hint replaces the page column: "No document open — open a file from the
File menu" (`PENDING_PAGE_TEXT_COLOR`, task 081; the wording follows the
menu's "File" trigger, task 103).

**Properties popup**: invisible full-viewport backdrop (any press closes),
panel anchored at the content's top — directly under the COSMIC header,
task 102 — left-aligned, 360 px wide, label/value
rows, missing values shown as `—`. A header row carries the
"Document properties" title and an `×` close button in the top right
(task 082); the `×` is neutral secondary (task 086); the backdrop's press remains the secondary close path.

**Divider**: iced `pane_grid` split, 10 px gap, draggable, width persisted
per document.

## States

- **Default / hover / focus**: the active COSMIC theme (task 101) —
  button fills are all neutral secondary; the focus accent is the
  search field's focused outline in the theme primary (the system
  accent — the platform `TextInput`'s default class, task 102)
  (tasks 086, 100).
- **Loading**: pending page/thumbnail placeholders (see above).
- **Empty**: with no document, the main pane shows a centered muted
  hint pointing at the header's "File" menu (task 081; task 103); the
  left pane is still blank; the jump field is absent (task 114).
  Bookmarks mode shows "No bookmarks yet"; Outline mode shows
  "No bookmarks".
- **Error**: no in-UI error state. Open/render/search failures are logged
  (`tracing`) and the app stays in the previous/empty state.
- **Disabled**: no control ever renders a disabled state; zoom and
  search controls are pressable (silent no-ops) before a document is
  open — the jump field is absent in that state (task 114).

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
   stays by design only for the zoom and search controls
   (silent no-ops before a document opens, see States) — the
   jump field is absent in that state (task 114).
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
   `src/ui/mod.rs`, reported to the runtime's window title from
   `src/app.rs` — task 101 replaced the then-current `TitleFn` closure in
   `src/main.rs`).
9. ~~**Icon-only controls carry ambiguous accessible names.** `⋮`, `+`, `−`,
   `‹`, `›`, `×`, the tab glyphs, and the row `×` are single glyphs with no
   tooltip or label; meaning rests on position.~~ — theme side fixed by
   task 080 (the tab glyphs are now fill-less muted gray and read as
   icons); tooltip side fixed by task 085 (every icon-only control —
   the ⋮, the zoom cluster, the search controls, the properties `×`,
   the mode tabs, and the bookmark-row `×` — carries a tooltip with its
   meaning; iced's default top position, snapped to stay on-screen);
   then superseded for the search by task 110: the magnifier and the
   open search's `Aa` `‹` `›` `×` carry no tooltips (COSMIC Files'
   search is tooltip-free; in the 32 px header a top-positioned
   tooltip has no room and lands on the button, stealing its hover).
   The ⋮ and zoom-cluster tooltips left with tasks 099/102; the
   remaining tooltip-wrapped controls are the properties `×`, the
   mode tabs, and the bookmark-row `×`; button-style side
   fixed by task 086 (only the Search toggle keeps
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
