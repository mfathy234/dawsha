# Dawsha native UI: component spec (Board language, 1.16.5)

Scope: the shared component library for the native window. Every screen is built only from these parts.

Renderer limits this spec is written for: one box shadow per container (offset, blur radius, colour), rounded corners, solid or linear-gradient backgrounds, one border (width, colour). No backdrop blur, no inset shadow, no second shadow, no radial or repeating gradient, no implicit transitions. Where the current app uses one of those, the "How to build" line says what replaces it. Points marked **verify** are API assumptions I did not test against the toolkit.

Notation: `mix(a, b, p)` = p% of `a` over `b`, computed once when a theme loads and stored as an opaque colour. `a@p` = colour `a` at p% alpha.


> Code: `native/crates/desktop/src/ui/`. Screens use only these components; `tests/design_system.rs` fails a rebuilt screen that styles iced widgets itself. `DAWSHA_NATIVE_LAYOUT=gallery` shows every component.

## Motion (replaces the motion rules in 2.9 and item 15 of section 5)

Animate pointer feedback, selection indicators, surface transitions and meaningful state changes. Apply the action itself at once; keep keyboard navigation, typing, terminal output and direct manipulation immediate. Every ordinary transition stays under 220 ms, retargets from where it is when interrupted, stops requesting frames once settled, and turns off with reduced motion.

| Interaction | Duration (ms) | What animates |
|---|---:|---|
| Hover on buttons, rows, chips, tabs, segments | 100 | background, border and label colour (ease-out) |
| Press | 0 down / 100 release | the pressed fill shows at once and eases back |
| Selected view pill, segment, tab underline | 140-160 | position and width of one shared indicator |
| Menu, popover | 160 in / 100 out | opacity and 4-6 px travel from the trigger |
| Tooltip | 125 in / 80 out, after 500 ms | opacity and 2 px travel |
| Dialog and scrim | 200 in / 120 out | opacity and 8 px rise; scrim linear |
| Side panel | 220 in / 160 out | slide and clipped reveal |
| Toast | 220 in / 120 out | fade and 8 px travel from the bottom edge |
| Toggle | 160 | thumb travel; track colour 100 |
| Striped bar | 220 | the fill's extent (stripes stay still) |
| List insert / remove | 160 / 100 | fade and 4 px settle |

---

## 1. Why the native screens look dated (ranked)

1. **Three stacked bars instead of one.** OS title bar, then a launcher row (Folder, Resume, Shell, three agents, worktree, Panel, Settings), then a view row. The current app has a single 48 px bar: logo, views, utilities, one accent "New session" split button. The native top costs about 110 px and puts nine equal-weight buttons where there should be one primary action.
2. **Wrong typeface.** The native build renders the toolkit default sans. The design is built on Geist (UI) and JetBrains Mono (code), with weights 400/500/600 doing most of the hierarchy. Without them nothing else will match.
3. **Outlined everything, filled nothing.** Selected view, selected theme, On/Off, chips ("Live", "Nothing queued") are all thin accent or grey outlines. The Board language uses fills: the active view and the active segment are solid accent with dark ink; chips are soft tinted fills with no border. Outline-as-selection is the single most "old toolkit" signal.
4. **Square-ish, small shapes.** Buttons are about 22 px high with 6 px corners. Board controls are 28 to 34 px high and fully round; cards are 18 px; rows are 12 px.
5. **No anchor.** Home is a stack of same-weight grey boxes. The current Home has two dark anchor cards (Welcome, Pip) with a 40 px metric, a striped bar and a white speech bubble, then quieter cards. In the light theme the anchor stays dark, which is what gives the page a centre.
6. **Text glyphs as icons.** `>`, `×`, `▾`, `−`, `+` typed as text, and letter badges for everything. The design uses a 24-grid, 1.75-stroke, round-cap line icon set.
7. **Density without rhythm.** Row heights of 20 to 24 px, 4 to 8 px gaps everywhere, sections separated only by a bold label. Reference rows are 40 to 50 px in lists, 56 px in settings, with 16/24 px section gaps.
8. **Unstyled leftovers.** Files/Source control shows raw default buttons in a foreign blue-violet and square grey inputs at a larger font size. Any screen that reaches for a toolkit default breaks the whole app; the library must leave no default reachable.
9. **Flat hierarchy in type.** Page title, section title and body are within 2 px of each other and the same weight. Secondary text is too dim on dark and too small.
10. **Colour used as outline, never as meaning.** No amber "needs you", no blue "working" word, ports and states all grey. The design assigns one colour per state and uses it as a soft fill plus ink.
11. **Settings as a modal list.** Eleven themes as full-width radio rows inside a dialog, On/Off as two buttons. Reference: a page with a left category list, a grouped panel, toggles, and theme preview cards.
12. **Alignment slips.** Clipped button at the right edge ("Refresh", "Save command"), inputs running under the scrollbar, the sidebar label in tracked capitals while nothing else is.
13. **No app identity.** No logo mark in the bar and a placeholder window icon.

---

## 2. Foundations

### 2.1 Fonts

- UI: **Geist**. Bundle static instances Regular 400, Medium 500, SemiBold 600 (do not rely on the variable file; **verify** variable-axis support before trying it).
- Mono: **JetBrains Mono** 400, 500, 700 (terminal bold).
- Arabic: the app's "Dawsha Arabic" face (weights 400, 500; 600 maps to 500). Register it as fallback after Geist and after JetBrains Mono. The current app scales it 112% to match Latin; if per-font scaling is not available, accept the default size and do not fake it.
- Set Geist as the application default font so that an unstyled `text` is still correct.
- No italic anywhere in chrome. No capitals-with-tracking labels (the native "SESSIONS" label becomes "Sessions", 12/16 medium, `text_3`).

### 2.2 Type scale

Integer sizes only (the current CSS has 11.5 and 12.5; they are rounded here so glyphs land on the pixel grid). Always set an absolute line height.

| Role | Size / line | Weight | Colour | Used for |
|---|---|---|---|---|
| `metric_xl` | 40 / 40 | 600 | `anchor_ink` | the one big number in an anchor card |
| `display` | 28 / 32 | 600 | `text` | Home greeting; tile values on Usage; Settings page titles |
| `page_title` | 20 / 28 | 600 | `text` | every page header except Home and Settings; Settings groups |
| `dialog_title` | 16 / 24 | 600 | `text` | dialog and popover titles, empty-state titles, Settings rows |
| `section_title` | 14 / 20 | 600 | `text` | section headings inside a page |
| `card_title` | 13 / 20 | 600 | `text` | card heads, list row titles, table header emphasis |
| `body` | 13 / 20 | 400 | `text` | default text |
| `label` | 13 / 20 | 500 | `text` or `text_2` | buttons, nav, tabs, field labels, segments |
| `secondary` | 12 / 16 | 400 | `text_2` | second line of a row, help text, footers |
| `caption` | 11 / 14 | 500 | `text_3` | small chips, counters, keyboard hints, column heads |
| `chip` | 12 / 12 | 500 | per variant | chip label (md, lg uses 13) |
| `mono` | 13 / 20 | 400 | `text` | paths, ports, code, branch names |
| `mono_sm` | 12 / 16 | 400 | `text_2` | pane footer, status bar |
| `terminal` | user size (13 default) × 1.55 | 400 | `term_fg` | terminal grid only |

Rules:
- Three text colours only: `text`, `text_2` (secondary), `text_3` (tertiary, never below 12 px for sentences; 11 px is for single words and numbers).
- Changing numbers (clock, counts, percentages, sizes) go in a fixed-width, end-aligned slot so they do not jitter. Use `mono` when a column of numbers must line up (ports, memory, line numbers).
- Paragraphs max 640 px wide (settings, empty states, dialog text).
- Letter spacing: none. If the toolkit exposes it later, apply −0.01 em to `display` and `metric_xl` only.

### 2.3 Spacing

| Token | px | Use |
|---|---|---|
| `sp_h` | 2 | gap between segments, between nav pills, between tabs |
| `sp_1` | 4 | icon to label inside a chip; menu padding; stacked label and value |
| `sp_2` | 8 | icon to label in buttons and rows; gap between sibling buttons; chip row gap |
| `sp_3` | 12 | row inner padding (inline); gap between form fields; card-in-card padding |
| `sp_4` | 16 | card padding; grid gap; top bar inline padding; section title to content |
| `sp_5` | 20 | page header block padding; anchor card padding |
| `sp_6` | 24 | page inline padding; dialog padding; gap between sections |
| `sp_7` | 32 | gap between major groups on a long page |
| `sp_8` | 48 | bottom padding of a scrolling page |

Control heights: `h_xs` 20, `h_sm` 24, `h_md` 28, `h_lg` 32, `h_xl` 36. Every control has a fixed height and centres its content on both axes; padding is inline only. This is what stops labels sitting high.

### 2.4 Radii

| Token | px | Elements |
|---|---|---|
| `r_micro` | 4 | search-hit highlight, tiny marks |
| `r_badge` | 6 | 18 px file-status badge, changed table cell, agent letter mark at 16 to 20 px |
| `r_control` | 8 | checkbox (4 for the 16 px box), menu items inside `r_pop` menus, inline code |
| `r_tab` | 10 | pane-strip tab |
| `r_tile` | 12 | list rows, form fields, textareas, code wells, inner tiles, kanban cards, rail tiles |
| `r_pop` | 14 | menus, select popups, tooltips (8 for tooltips under 28 px high) |
| `r_card` | 18 | cards, panes, dialogs, toasts, side-panel outer corner, grids |
| `r_pill` | height / 2 | buttons, icon buttons, chips, segmented controls, search fields, bars, toggles |

Nesting rule: inner radius = outer radius − padding, floor 8. A 12 px tile inside an 18 px card needs at least 6 px of padding around it; if there is less, the inner radius drops to match.

### 2.5 Colour tokens

Base values come from the theme bundle exactly as today (`bg`, `chrome`, `surface`, `raised`, `overlay`, `well`, `text`, `accent`, `on_accent`, terminal colours). Dark default for reference:

`bg #121419`, `chrome #16191f`, `surface #1b1f26`, `raised #20252d`, `overlay #272d37`, `well #0f1115`, `text #e8ebf1`, `text_2 #aab3c3`, `text_3 #8c96a8`, `accent #34d399`, `on_accent #04261b`, `needs #ffa54f`, `working #72b4ff`, `done #4ade9f`, `danger #ff8080`, `danger_fill #d6393f`, `on_danger_fill #ffffff`.

Light overrides: `text_2 #414c5c`, `text_3 #52607a`, `needs`/`needs_ink #9a4a00`, agent marks as in the stylesheet.

Derived at theme load (all opaque unless noted):

| Token | Dark | Light |
|---|---|---|
| `line` | white@8 | rgb(21,27,35)@12 |
| `line_strong` | white@18 | rgb(21,27,35)@30 |
| `hover` | text@7 | text@5 |
| `press` | text@12 | text@10 |
| `fill_neutral` | text@8 | text@8 |
| `accent_ink` | mix(accent, white, 84) | mix(accent, black, 86) |
| `accent_soft` | mix(accent, surface, 14) | same formula |
| `accent_soft_hover` | mix(accent, surface, 22) | same |
| `accent_hover` | mix(accent, white, 88) | same |
| `accent_press` | mix(accent, black, 90) | same |
| `needs_soft` | mix(needs, surface, 14) | same |
| `danger_soft` | mix(danger, surface, 14) | same |
| `done_soft` | mix(done, surface, 14) | same |
| `working_soft` | mix(working, surface, 14) | same |
| `stripe_a`, `stripe_b` | accent, mix(accent, white, 65) | same |
| `anchor_bg_from` | mix(accent, #14161b, 16) | same (anchor stays dark in light themes) |
| `anchor_bg_to` | #14161b | #14161b |
| `anchor_ink`, `anchor_muted` | #e8ebf1, #9aa3b2 | same |
| `anchor_line`, `anchor_fill` | white@12, white@5 | same |
| `focus` | accent@70 | accent |
| `scrim` | rgb(5,7,10)@62 | rgb(24,28,40)@40 |
| `shadow` | rgb(4,6,10) | rgb(24,28,40) |

Colour-use rules:
- **Accent fill** (solid `accent`, ink `on_accent`) marks exactly: the current view, the active segment, the primary button, the "now" marker. One primary button per region.
- **Accent soft** marks a selected item inside a list (file, table, option, rail button).
- **State colours** always appear as soft fill + ink, never as an outline: working → `accent_soft`/`accent_ink` (the word "working" in the sidebar may use `working` blue as plain text), needs you → `needs_soft`/`needs_ink`, done → `done_soft`/`done`, error or exited → `danger_soft`/`danger`, idle → `fill_neutral`/`text_3`.
- Never state by colour alone: every state chip carries its word.
- Contrast floor: body text 4.5:1, `text_3` on `surface` must still pass 4.5:1 (it does in both shipped palettes; themes that fail fall back to `text_2`).

### 2.6 Borders, rings, seams

The current app draws its quiet edge as an inset ring. Natively that is simply the container's own 1 px border.

- `ring`: 1 px `line`. The edge of a card, pane, field at rest, segmented track.
- `ring_strong`: 1 px `line_strong`. Default buttons, overlays, dialogs.
- `seam`: a 1 px `line` rule where whole regions meet (top bar bottom, sidebar edge, page header bottom, table rows). Seams are separate 1 px containers, not borders, so radii are unaffected.
- `focus_ring`: border becomes 2 px `focus`. Borders paint inside the bounds, so this does not move layout. Keyboard focus only; a pointer press shows no ring (text fields excepted). If the toolkit gives buttons no focus state, the library tracks a focused id itself; do not skip this.
- `selected_ring`: 1.5 px → use 2 px `accent`, for picked cards (theme card, mission task).

### 2.7 Elevation

One shadow each. Dark themes rely on the border; the shadow only separates overlays.

| Level | Background | Border | Shadow (offset, blur, colour) dark | light | Used by |
|---|---|---|---|---|---|
| `e0` | region colour | none | none | none | bars, sidebar, page canvas |
| `e1` | `surface` | `ring` | (0,1) 3 `shadow`@30 | (0,4) 16 `shadow`@10 | cards, panes, panels, kanban cards |
| `e2` | `overlay` | `ring_strong` | (0,16) 40 black@50 | (0,14) 36 `shadow`@22 | menus, select popups, popovers, toasts, tooltips |
| `e3` | `surface` | `ring_strong` | (0,24) 64 black@60 | (0,24) 64 `shadow`@28 | dialogs, command palette (over `scrim`) |

No shadow on buttons, chips, fields or rows. No glow.

### 2.8 Icons

- Reuse the existing set in `ui/icons.rs`: 24 × 24 view box, stroke 1.75, round caps and joins, no fill. Render as SVG with the colour taken from the parent's text colour.
- Sizes: 14 (inside chips, `h_sm`/`h_md` buttons, tabs, pane header), 16 (default: rows, buttons, fields, menus), 18 (top-bar utilities, file rail), 20 (empty-state mark). Nothing else.
- Icon colour = the label colour of its control; decorative leading icons in rows use `text_3`.
- Stroke stays 1.75 at every size; the check mark uses 2.2.
- No text characters as icons (`>`, `x`, `v`, `+`, `-`, arrows). Chevron, close, plus, minus, terminal prompt all exist in the set.
- Agent marks: 20 px square, `r_badge`, agent background and ink from the theme, one letter in `caption` 600. 16 px variant in tabs.
- Spinner: 14 px, 1.5 stroke, 30% ring plus a quarter arc, one turn per 800 ms, linear.
- App identity: the logo mark (rounded square, the Arabic letter dal in green glass drawn as a terminal prompt, with a glowing mint cursor) at 28 px as the first item in the top bar, and the same mark exported as the window and taskbar icon (16, 24, 32, 48, 256 px).

### 2.9 Motion

Tokens: `dur_1` 100 ms, `dur_2` 160 ms, `dur_3` 220 ms. Curve `ease_out` = cubic-bezier(.23, 1, .32, 1); panels use (.32, .72, 0, 1). There are no implicit transitions natively, so only the list below is animated (driven from the frame clock); everything else changes in one frame, which is correct for things seen hundreds of times a day.

Animate:
- Toggle knob travel and track colour: `dur_2`.
- Striped bar fill width when its value changes: `dur_3`. No marching stripes.
- Menu, popover, select popup, tooltip enter: opacity 0→1 and 4 px rise, `dur_2`. Exit: opacity only, `dur_1`. Tooltip: 500 ms delay for the first, none while moving between neighbours.
- Dialog enter: scrim and dialog opacity, `dur_2`; exit `dur_1`.
- Toast: enter slide 8 px from its edge + fade `dur_3`; exit fade `dur_2`, along the same path.
- Side panel open/close: width, `dur_3`, panel curve. Leaves the way it came.
- Skeleton pulse: opacity .5↔1 over 1200 ms. Spinner as above.
- Pip: its own art animations only.

Do not animate: hover and press colours, view switches, tab changes, segmented changes, anything triggered from the keyboard, list reordering, terminal content.

Press feedback is immediate: the pressed colour appears on pointer-down, the action fires on release.

Reduced motion (system setting): durations become 0 for movement and size; opacity changes keep `dur_1`; spinner and Pip idle loops stop.

---

## 3. Components

Common state model for every pressable part (the library applies it; screens cannot override):

| State | Neutral surface | Accent fill | Soft fill |
|---|---|---|---|
| hover | background `hover`, ink `text` | `accent_hover` | soft mixed to 22% |
| pressed | `press` | `accent_press` | soft mixed to 28% |
| disabled | ink and fill at 55% alpha, no hover, tooltip says why | same | same |
| focus (keyboard) | 2 px `focus` border | 2 px `focus` border with 2 px `bg` gap if possible, else `text` border | 2 px `focus` |
| selected | per component | n/a | n/a |

Minimum pointer target 24 × 24; 28 preferred. Every control gets a tooltip if it has no visible label.

### 3.1 App top bar

One row, always. Height 48, background `chrome`, bottom `seam`, inline padding 16, gap 12.

Left to right:
1. Logo mark button, 28 px, opens the app menu.
2. **View switch** (3.2).
3. Flexible space.
4. Context slot, only on Sessions: the layout segmented control (Grid / Board / Side panel) and a "View" ghost menu button.
5. Limit rings: 28 px rings with the agent mark beside them, one per signed-in agent.
6. Utilities: icon buttons 32 px (search, clipboard, notifications, settings), icon 18, gap 4.
7. **New session** split button (3.10), `h_xl` 36, accent.

Refinements over the current app:
- Everything in the native launcher row moves into the New session menu: agents (mark + name + shortcut), Shell, Resume, "In a new worktree" as a checkable row, and the folder as the menu's header line with "Change…". The folder also shows in the sidebar's project list. Nothing else may add a second row.
- Overflow: when the bar is too narrow, trailing views fold into a "More" pill with a menu. The bar never wraps and never scrolls, and 80 px of it always stay free to move the window by.
- The three window buttons stand at the far right of this same bar (`ui/caption.rs`: 46 wide, the bar's height, close hover `danger_fill`), after New session. They are the topmost layer, so no menu or dialog covers them, and they are not Tab stops. Whatever else stands at the window's top end keeps `App::caption_room()` free.
- Every place at the window's top that no control takes moves the window; double-click maximizes and right-click opens the system menu. This is one layer under the whole page (`free_places` in `view.rs`), so a new control in the bar needs nothing.
- The window stays a normal Windows window with only its caption taken off (`winsafe/src/frame.rs`), so its edges, shadow and snapping are Windows' own. Settings > Appearance can bring the Windows title bar back; then `caption_room()` is 0.
- In the Sidebar frame the buttons stand on the row over the work, or on the tab row while nothing stands beside the session.
- Never show the app name as text in the bar; the logo is the name.

How to build: a `row` in a container with `chrome` background; the seam is a 1 px container below it.

### 3.2 View switch

- Items: pills, height 30, padding 0 12, radius pill, gap 2, `label` 13/500.
- Rest: transparent, `text_2`. Hover: `hover`, `text`. Pressed: `press`.
- Current: fill `accent`, ink `on_accent`, weight 500. No outline, no underline. Hover on current does nothing.
- Icons: none. Words only, one word each.
- Views that are layouts of the same thing (grid, focus, chat) are not top-level views; they are the Sessions context slot.

### 3.3 Page header

- Height 64 min, padding 16 24, bottom `seam`. Title `page_title`; optional subtitle `secondary` in `text_3` on the next line (then height 72).
- Optional inline segmented control 16 px after the title (page-level sub-views).
- Trailing actions end-aligned, gap 8; at most one primary. Actions that do not fit move into a "More" icon button; nothing clips at the edge.
- Home uses the tall variant: 96 min, `display` greeting, date in `secondary`, then end-aligned pulse chips (lg, with state dot), clock in `label` `text_2` (fixed-width slot), and a ghost "Customize" button. Background: a horizontal linear gradient from mix(accent, bg, 8) at 0 to `bg` at 55% (stands in for the radial glow).

Refinement: on Home the greeting is shown once. If the Welcome card is visible, the header drops its title and shrinks to a 56 px utility row (date, pulse chips, clock, Customize). The current app shows the greeting and the counts twice.

### 3.4 Section

- Title `section_title`, optional description `secondary` `text_2` 4 px below, content 12 px below that. 24 px between sections; 32 px between major groups.
- A section has no box of its own. Put a card around content only when it is a group of rows (settings panel) or a self-contained object.
- Optional trailing action: ghost button aligned to the title baseline.
- No divider lines between sections; space does the work.

### 3.5 Card

Plain card
- `e1`: background `surface`, `ring`, radius 18.
- Head (optional): min height 44, padding 8 8 8 16, title `card_title`, then space, then trailing chips or ghost tools (`h_md`). No head divider.
- Body padding 16 (0 16 16 under a head).
- Cards never nest. Inside a card use tiles: radius 12, `ring`, background `well` (recessed) or `fill_neutral` at 3 to 5% (raised), padding 10 to 14.

Interactive card (whole card is the target: theme card, kanban card, mission task)
- Hover: border `line_strong`. Pressed: background mix(text, surface, 4).
- Selected: 2 px `accent` border; no fill change. Attention: background `needs_soft`, border needs@45.
- Kanban cards use radius 12 because they sit inside a 16 px column.

Anchor card (the dark feature card: Welcome, Pip, mission hero, the tokens tile)
- Background: linear gradient at 135°, `anchor_bg_from` at 0, `anchor_bg_to` at 58% and at 100%. No border in dark themes; in light themes no border either (it is the darkest thing on the page).
- Ink `anchor_ink`, secondary `anchor_muted`. Inner tiles: `anchor_fill` with `anchor_line`, radius 12. Chips inside use the `on_dark` variant (3.6). Bars inside use track white@10.
- Padding 20. Shadow as `e1`.
- At most two anchor cards per page, and only in the first row. The focused terminal pane header uses the same gradient (3.20) so focus reads the same everywhere.

### 3.6 Chip / pill

Read-only by default; fixed height, label centred, never wraps, truncates with an ellipsis at a max width given by the caller.

| Size | Height | Padding | Font | Icon / dot |
|---|---|---|---|---|
| sm | 20 | 0 8 | 11/500 | 12 icon, 6 dot |
| md | 22 | 0 10 | 12/500 | 14 icon, 7 dot |
| lg | 28 | 0 14 | 13/500 | 14 icon, 7 dot |

Gap icon to label 5. No border.

| Variant | Fill | Ink |
|---|---|---|
| neutral | `fill_neutral` | `text_2` |
| muted | `fill_neutral` | `text_3` |
| accent (working, live, ok) | `accent_soft` | `accent_ink` |
| needs | `needs_soft` | `needs_ink` |
| done | `done_soft` | `done` |
| error | `danger_soft` | `danger` |
| on_dark (inside anchor) | white@10 | `anchor_ink`; needs on dark: rgb(255,165,79)@22 with ink #ffc58f |
| mono (branch, path) | as neutral | `mono_sm` font |

Clickable chip (branch chip, filter chip): same look, hover fill text@14, pressed text@18, pointer cursor, focus ring. A chip with a count is a counter: height 18, min width 18, padding 0 6, 11/500.

Refinements: the current Home chips carry a 1 px border and a `well` fill while the rest of the app uses borderless soft fills; use the borderless style everywhere. A state dot leads the label only in pulse chips (need you / working / done); elsewhere the tint is enough.

### 3.7 Striped progress bar

- Track: height 8 (sm 6, lg 14, hero 22), radius pill, fill `fill_neutral` (text@9); inside anchor white@10.
- Fill: from the start edge, radius pill, diagonal stripes at −45°, 5 px `stripe_a` and 5 px `stripe_b`, period 10 px measured across the stripe.
- Levels: normal uses accent; high (≥ 80%) uses `needs` with mix(needs, white, 65); full or failed uses `danger` likewise.
- Empty/unknown: no fill; the track shows a hatch of 1 px lines of text@9 every 7 px. Zero is an empty plain track; "no reading" is the hatch. They are different states.
- Minimum visible fill when value > 0: equal to the height (a dot).
- Always paired with its number in text; the bar is never the only carrier of the value.
- RTL: fill starts from the right.

How to build: repeating gradients are not available, so draw on a canvas. (1) Track: one rounded rectangle. (2) Fill: one rounded rectangle in `stripe_a`, width = value. (3) Stripes: parallelograms in `stripe_b`, clipped to the rectangle `x ∈ [h/2, fillWidth − h/2]`, full height; the two round end caps stay solid `stripe_a`. At 6 to 14 px heights this is indistinguishable from a true clipped pattern. Cache the geometry by (width, height, value rounded to 1 px). **verify** the canvas clip is rectangular only; if a path clip exists, clip to the fill's rounded shape instead.

### 3.8 Segmented control

- Track: padding 3, radius pill, background `surface`, `ring`. Gap 2.
- Segment: height 28 (compact 24 inside toolbars and pane headers), padding 0 14 (compact 0 10), radius pill, `label` 13/500, `text_2`. Optional 14 px leading icon, gap 6.
- Hover: `hover`, `text`. Selected: fill `accent`, ink `on_accent`; hover on selected does nothing.
- Quiet variant (pane header "Terminal | Chat", file "File | Changes"): track `fill_neutral` at 6% with no ring; selected segment is `surface` with `ring` and `text` ink, not accent. Use quiet when an accent segment would compete with an accent element already in the same bar.
- Tinted variant (settings rows): the quiet track; the selected segment is `accent_soft` with `accent_ink` and no edge, as the open entry of the Settings menu.
- 2 to 5 options, one word each. More than 5, or long labels, is a select or tabs.
- Replaces every pair of On/Off buttons that is really a choice between modes. A plain on/off is a toggle (3.12).
- Disabled segment: 55% alpha, skipped by arrow keys.

### 3.9 Buttons

All buttons: radius pill, `label` 13/500, gap 8, icon 16 (14 at sm), one line.

| Size | Height | Padding inline |
|---|---|---|
| sm | 28 | 12 |
| md (default) | 32 | 14 |
| lg | 36 | 18 |

| Variant | Rest | Hover | Pressed |
|---|---|---|---|
| default | `raised`, `ring_strong`, `text` | `raised` + `hover` layer (mix(text, raised, 7)), border text@28 | mix(text, raised, 12) |
| primary | `accent`, no border, `on_accent` | `accent_hover` | `accent_press` |
| danger | `danger_fill`, `on_danger_fill` | mix(danger_fill, white, 90) | mix(danger_fill, black, 90) |
| danger-quiet (inline "Discard…") | transparent, `danger` ink | `danger_soft` | danger soft at 22% |
| ghost | transparent, `text_2` | `hover`, `text` | `press` |
| on-anchor | white@8, border white@14, `anchor_ink` | white@12 | white@16 |
| inverse (one per anchor card) | #ffffff, ink #1d1a17 | #e9ecf1 | #dfe3ea |

- Icon button: square → circle, 28 (sm 24, lg 32), ghost colours, icon 16 (18 in the top bar). Toggled-on: `accent_soft` fill, `accent_ink`. Always has a tooltip.
- Keyboard hint inside a button: 11/500 in a 20 px pill, fill = the button's ink at 16%.
- Loading: the label stays, the leading icon becomes the spinner, the button is inert. Width does not change.
- Labels are verb + object ("Add project", "Save command", "Choose folder"). A trailing "…" means a dialog follows.
- Order in a row: secondary actions first, the primary at the end. Destructive actions sit apart at the start or behind "More".
- Default vs ghost: default for standalone actions; ghost for actions inside a row, card head or toolbar where a ring would add clutter.

### 3.10 Split button

- Two parts sharing one pill: main (label, optional leading plus icon, optional keyboard hint) and a chevron part 30 px wide. 1 px divider of the ink at 20% between them, inset 8 px top and bottom.
- Sizes as buttons; the top-bar one is lg (36).
- Each part has its own hover and pressed colour; the outer radius stays pill, the inner edges are square.
- The chevron opens a menu aligned to the button's end edge. The main part runs the last-used or default choice; its label names that choice when it is not the default.
- Variants: primary (top bar New session) and default (elsewhere).

### 3.11 Text field

- Height 36 (compact 28 in toolbars), padding 0 12, radius 12, background `well`, border 1 px `line_strong` (text@22 in light), `body` 13. Placeholder `text_3`.
- Search/filter variant: radius pill, leading 16 px search icon in `text_3`, padding 0 14, optional trailing keyboard-hint pill or clear icon button (20 px).
- Hover: border text@28. Focus: 2 px `focus` border (pointer or keyboard). Invalid: 2 px `danger` border and a 12/16 `danger` message 4 px below that says what to fix. Disabled: 55% alpha.
- Label above: `label` 13/500 `text`, 6 px gap. Help text below: `secondary`. Labels are never placeholders.
- Mono variant for paths, commands, patterns.
- Multi-line: same skin, radius 12, padding 10 12, min 3 lines.
- Text direction follows the first strong character (Arabic input aligns right).
- Fields size to content meaning: a name is 240 to 320 px, a path fills the row. A field never runs under the scrollbar; the page's inline padding applies inside scrollables.

Refinement: the current app mixes 8, 12 and pill radii on inputs. Rule: pill = search or filter; 12 = everything you type a value into.

### 3.12 Toggle, checkbox, radio, stepper

- Toggle: 38 × 22 pill. Off: track mix(text, surface, 18), knob 16 px white with shadow (0,1) 2 black@30. On: track `accent`, knob moves 16 px. Focus ring around the track. The label is to the left in settings rows, to the right when inline.
- Checkbox: 16 px, radius 4, `ring_strong` on `well`; checked: `accent` fill with a 12 px check in `on_accent`. Hit area 24.
- Radio: 16 px circle; checked: 2 px `accent` border and a 8 px `accent` dot.
- Stepper (font size): a 28 px high pill track like a segmented control with minus icon button, value in a 32 px fixed slot (`label`, end-aligned), plus icon button.

### 3.13 Select / dropdown

- Trigger: looks like a text field (height 32 in toolbars, 36 in forms), radius 12 in forms and pill in toolbars, value in `label` `text`, trailing 14 px chevron in `text_3`. Min width 140. Open state: 2 px `focus` border.
- Popup: `e2`, radius 14, padding 4, min width = trigger width, max height 320 then scroll. Opens below, aligned to the start edge, 4 px gap; flips above when there is no room.
- Option: height 32, radius 8, padding 0 10, optional leading icon 16, label `body`, optional trailing hint in `caption` mono. Hover/keyboard-active: `hover`. Selected: `accent_soft` fill, `accent_ink`, trailing check 14.
- Group label: `caption` `text_3`, padding 8 10 4. Separator: 1 px `line` with 4 px block margin.
- Type-ahead and arrow keys work; Esc closes and returns focus to the trigger.
- Menus (context, split-button, "More") are the same popup and option; destructive options use `danger` ink and sit last after a separator.
- Up to about 5 short mutually exclusive choices shown at once should be a segmented control; a theme choice is a card grid, not a select.

### 3.14 List row

- Height 40 single-line, 52 two-line; radius 12; inline padding 12; gap 10.
- Slots: leading (16 icon in `text_3`, or a 28 px round icon well with `fill_neutral`, or a 20 px agent mark) → title `card_title` (13/600) or `label` (13/500) for lighter lists → secondary line `secondary` `text_3` → flexible space → trailing meta (`secondary` or mono, fixed-width slot per column) → trailing chip → trailing actions (ghost icon buttons, 28).
- Hover: `hover`. Pressed: `press`. Selected: `accent_soft` (sidebar session rows use `raised` + `ring` instead, because the sidebar already has accent elsewhere).
- Trailing actions are always present for keyboard users and visually at 0 opacity until hover or focus; a destructive one is never the nearest to the title.
- The title truncates with an ellipsis; the chip and actions never shrink.
- Rows in a plain list have 2 px gaps and no dividers. Rows in a panel (settings) are 56 min high, have no radius and no hover, and are separated by a 1 px `line` rule inset to the panel padding.
- Group header row: 28 high, `caption`/12 px medium `text_3`, optional counter chip, optional collapse chevron.
- Sidebar error line ("Folder not found"): 16 icon + 12/16 text in `danger`, action as a default sm button at the end.

### 3.14b Settings page

- Settings uses the same bar, cards (3.5), controls, corners, colours and type roles as the rest. It has no sizes of its own; it is read more than scanned, so it takes the larger roles below.
- The projects list is hidden while Settings is open; the menu stands in its place, at its width.
- Menu: "Back to sessions" and the search stay, the list scrolls. The pages stand in named groups (`SettingsSection::GROUPS`) under a group header row (3.14) that folds. An entry is a 16 px icon and one name, 32 high, pill; the open one is `accent_soft` with `accent_ink`, as in the top bar. A search or the arrow keys open a folded group.
- Page: one centred column, at most 1100 px, that scrolls as a whole. It opens with a `display` title and one `body` sentence, with "Reset defaults" (lg) at their end where the page has it. No seam under them; 32 px between groups.
- Group (`ui::pref_group`): a `page_title` over one card of rows. A sentence stands under the title only when it says more than the title does.
- Row (`ui::pref_row`): a 20 px icon (`Item::icon`), a `dialog_title` title, a short `body` hint, and the control at the end. A 1 px `seam` parts the rows, inset to the card padding. The person's own things (rules, presets, logins) have no icon.
- A group holds 1 to 7 rows about one thing. A new setting joins the group it belongs to; General is not the default place for it.
- Say what the setting does; keep every fact about secrets, deletion and permissions.
- A wrong typed value: the field's own error (3.11). A setting that could not be saved goes back, and a callout over the page says so.
- "Reset defaults" (`app/settings_reset.rs`): each page lists its own settings there, and a new setting joins its page's list. It asks first and names what changes. It never touches logins, tokens, permissions, prompts, rules or recordings.
- A new row's title also goes into the search words in `view/settings/search.rs`; a test checks it. A renamed row keeps its old name with `Item::also`.

### 3.15 Table / grid

- Container: `ring`, radius 18, clipped. No shadow. Or edge-to-edge under a page header with no container (Services list).
- Header row: height 34, background mix(text, chrome, 5), `secondary` 12/500 `text_2`, bottom `seam`. Sort indicator: 12 px chevron after the label.
- Body row: height 36 for data grids (database results: mono 12/16, cell padding 0 10), 48 for object lists (services: `card_title` name with a leading 28 px icon well). Bottom `seam` on every row but the last. Hover `hover`; selected `accent_soft`.
- Columns: text start-aligned, numbers end-aligned in mono, status as a chip, actions at the end. Column widths are fixed or proportional per table; they do not change with content while scrolling.
- Cell states: edited `accent_soft` with a 1 px accent@55 border, radius 6; picked edited cell mixes accent to 24%; a null value shows the word "null" in `text_3`, upright.
- Empty table: header stays, body shows the inline empty state (3.17).
- Horizontal scroll inside the container; the first column may be pinned with a `seam` on its end edge.

### 3.16 Tabs

Pane strip (session tabs)
- Strip: height 36, no background of its own (sits on `chrome`), gap 2, scrolls horizontally without a scrollbar; overflow ends in a "more" pill (height 26, padding 0 10) with a menu.
- Tab: height 30, radius 10, padding 0 4 0 10, max width 220 (the selected tab may grow to its content, cap 320), `text_2`.
- Content order: index (11/500, 14 px slot) → agent mark 16 → name (`label`, truncates, max 130; 200 when selected) → project (`caption` `text_3`) → status word (12/500, coloured: working `accent_ink`, needs `needs_ink`, done `done`, exited `danger`, idle `text_3` 400) → plan mini-bar (30 × 6 striped bar + count) → close icon button 22.
- Hover: `hover`. Selected: `surface` fill, `ring`, `text` ink, and a 2 px `accent` underline, inset 10 px from each side, drawn as a 2 px pill at the tab's bottom edge.
- Close appears on hover and on the selected tab; its slot is always reserved so the tab does not change width.
- Middle-click closes; closing a running session goes through the confirm dialog.

Underline tabs (document tabs, tool tabs, bottom panel tabs, request tabs)
- Height 36, padding 0 12, radius 12 12 0 0, `label` `text_2`, optional 14 icon and counter chip.
- Selected: `surface` fill, `text`, 2 px `accent` line along the bottom edge. Hover: `hover`.
- Text-only variant (right panel "Outline | Activity", bottom panel): no fill; selected is `text` + the 2 px underline only.

Choosing: segmented control switches a mode of the same content (2 to 5 options); underline tabs switch between documents or panels; the view switch is only in the top bar.

### 3.17 Empty, loading, error states

Empty
- Inside a pane, side panel, card or settings page: start-aligned, not centred. Padding 24. Title `dialog_title` weight 500 (or `card_title` inside a card), one sentence in `body` `text_3` max 360 px, then at most one primary and one ghost button, 12 px above them.
- Whole-page empty (first run): centred block, 20 px icon in a 44 px `fill_neutral` circle, same text rules.
- Inside a card on Home: one line of `body` `text_3`, no icon, no button unless there is exactly one obvious next step.
- Copy says what will appear here and how to make it appear. Never "No data".
- Drop zones and empty kanban columns: dashed look is not available; use a tile with the hatch (3.7) at radius 12 and a centred `secondary` label.

Loading
- Under 300 ms: show nothing. After that: skeleton blocks for lists and cards (radius 6 bars of `fill_neutral`, heights matching the text they replace: 12 and 10 px; pulse per 2.9), or a 14 px spinner + label inline for a single value or button.
- Long work with known progress uses the striped bar and a number. Loading banners inside an editor are a full-width tile: `raised`, title `card_title`, text `secondary`.
- Content never jumps when loaded: skeletons take the final size.

Error
- Inline (field): see 3.11.
- Block (a pane or card that failed): start-aligned like empty; 16 px alert icon in `danger`, title `dialog_title` weight 500, what happened in plain words, the technical detail in a mono well (radius 12, `well`, selectable, max 6 lines then scroll), then "Try again" (default) and one alternative (ghost).
- Callout (a warning that does not block): tile radius 18, fill `needs_soft` (or `danger` mixed 11% into `surface` for errors), 16 px icon, text `body`, optional trailing button. No coloured side stripe.
- Messages name the thing and the fix ("Folder not found: `<path>`. Choose its new location to resume this session.").

### 3.18 Confirm dialog

- Scrim over the whole window. Dialog: `e3`, width 460 (max window − 32), radius 18, padding 24, gap 12.
- Title `dialog_title`: the action as a question that names the kind of thing ("Close this session?").
- Message `body` `text_2`, max 3 lines: names the specific item in `text` weight 500 inside quotation marks, then the consequence ("“Refactor totals module” is still running. Closing it stops the agent; unsaved terminal output is lost.").
- Optional: a list of affected items in a `well` tile (max 5 rows then "and 12 more"), or one checkbox ("Also delete the worktree folder").
- Actions: end-aligned, gap 8, height 32. Cancel (default variant) first, then the confirm button whose label is the verb plus the item name: `Close “Refactor totals module”`, `Delete “orders.ts”`, `Discard changes in “src/orders.ts”`. Names longer than 28 characters are shortened in the middle. Destructive confirm uses the danger variant; non-destructive uses primary.
- Keyboard: focus starts on Cancel; Esc and scrim click cancel; Enter activates the focused button only. Tab cycles inside the dialog.
- API shape that makes this unskippable: `confirm(kind, item_name, consequence, verb, on_confirm)`. The library builds the title, message and button label; there is no free-text button label and no way to call a destructive operation's message without passing through it. Bulk form: `confirm_many(kind, names, verb)` → button "Delete 14 files", list shown in the well.
- Typed confirmation (enter the name) only for losing work that cannot be recreated (delete a project's data, drop a table).
- Reversible actions do not get a dialog; they get a toast with Undo.

Other dialogs (forms) share the frame: optional close icon button at top end (12 px inset), fields per 3.11, footer actions as above. Settings is a page, not a dialog.

### 3.19 Toast, tooltip, side panel

Toast
- `e2`, radius 18, padding 12 16, max width 380, `body`; optional leading 16 icon (state colour), optional one action as ghost sm button, close icon button 22 at the end.
- Position: bottom end corner, 16 px from the edges, 8 px stack gap, max 3 visible; newest at the bottom.
- Lifetime 5 s (8 s with an action); pauses while hovered or while the window is unfocused; errors stay until dismissed.
- Variants: neutral, success (accent icon), error (border danger@45, icon `danger`). No coloured backgrounds.
- A toast confirms something the user just did or reports background completion. It never carries the only copy of an error the user must act on.

Tooltip
- `e2` colours, radius 8, padding 6 8 (height about 26), `secondary` 12/16 in `text`, optional keyboard hint in mono `text_3` after 8 px.
- Max width 280, wraps to 3 lines. Placed 6 px from the target, below by default, flipped when clipped. No arrow.
- Shows on hover (delay per 2.9) and on keyboard focus. Never contains actions or essential information.

Side panel
- Docked at the end edge of the content area, width 360 default (resizable 280 to 560, 4 px invisible grab strip with `line_strong` on hover), background `surface`, start-edge `seam`, start corners radius 18 when it overlays content (peek panels) and square when it is a docked column.
- Head: height 48, padding 0 8 0 16, title `card_title` or text-only tabs (3.16), trailing icon buttons (pin, close).
- Body: scrolls; padding 16; sections per 3.4 with 20 px gaps.
- Foot (optional): height 52, top `seam`, actions end-aligned.
- Overlay variant has shadow `e2` and no scrim; clicking outside does not close it (Esc and the close button do).
- The left sidebar is the mirror: width 272, background `chrome`, end-edge `seam`; search field (pill, 36) + icon buttons at top with 12 px padding; group headers; rows per 3.14 with 8 px inline margin; foot bar 44 with two ghost buttons.

### 3.20 Terminal pane and header

Pane
- `e1` container: radius 18, `ring`, background `term_bg` (`well`). Gap between panes 12; panes sit on `bg`.
- Focused pane: border `line_strong`@24 (not accent). Unfocused terminal text at 86% alpha in dark themes.

Header
- Height 36, padding 0 6 0 10, gap 8, background `raised`; top corners follow the pane radius.
- Focused pane: header background is the anchor gradient with `anchor_ink`; chips inside switch to `on_dark`. This replaces the native green outline as the focus signal and matches the Home anchor cards.
- Content order: agent mark 20 → "index · title" (`card_title`, truncates, min 3 characters) → project chip (sm, muted) → state chip (md: working accent with spinner, needs, done, exited error) → context meter (14 px ring + percent in `caption`, fixed slot) → quiet segmented "Terminal | Chat" (compact 24) → flexible space → icon buttons 28 (plan, maximize, more, close; icon 14).
- Priority when narrow: below 560 px hide project/origin chips; below 360 px hide the context meter and shrink icon buttons to 24; below 300 px hide the branch chip in the footer. Title and state chip are the last to go.
- A header may hold one default sm button for a required action ("Restart").

Footer
- Min height 28, padding 0 12, `mono_sm` `text_3`, bottom corners follow the pane radius. Model and context first, a mini striped meter (48 × 6), counts in fixed slots, a ghost "Review N files" action, branch chip (mono, ghost until hover) at the end.

In-pane blocking state (folder missing, exited): the block error layout from 3.17, start-aligned at the vertical centre with 24 px padding, on the terminal background.

Plan bar (optional row under the header): height 32, radius 12, margin 6, `raised`; label, striped bar 64 × 6, "3/6" in a fixed slot.

---

## 4. Home board layout

Page: scrolls vertically; background `bg`; header per 3.3; grid padding 20 24 48.

Grid: 12 equal columns, 16 px gap, row unit 64 px (a card that spans n rows is n × 64 + (n − 1) × 16 high). Natively, build it as stacked rows of proportional columns (7:5, then 3:6:3) with fixed heights from the row unit; cards fill their cell.

Default order and spans (wide, content ≥ 1040 px):

| Row | Card | Columns | Rows | Kind |
|---|---|---|---|---|
| 1 | Welcome | 1–7 | 4 (304 px) | anchor |
| 1 | Pip | 8–12 | 4 | anchor |
| 2 | Agent limits (one small card per agent, stacked) | 1–3 | 3 each | plain |
| 2 | Your day (timeline) | 4–9 | 6 or more | plain |
| 2 | Needs you | 10–12 | 3 | plain |
| 2b | Pull request | 10–12 | 3 | plain |
| 2c | Up next | 10–12 | 3 | plain |
| 3 | Tokens today | 1–6 | 4 | plain |
| 3 | Dev ports | 7–12 | 4 | plain, internal scroll |

Medium (680 to 1039 px): Welcome 12 cols; Pip 12 cols at 3 rows; then limits 6 + needs 6; Your day 12; the rest 6 + 6. Narrow (< 680 px): single column in the same order, Pip directly after Welcome.

Welcome (anchor) contents, top to bottom: greeting `display` in `anchor_ink` with one state chip (on_dark: "1 working" / "All quiet") → end-aligned command search (pill, 34 high, border white@14, hint pill) → stat tile (`anchor_fill`, radius 12, padding 14 16): `metric_xl` "1" + "/ 2 done today" 15/400 `anchor_muted`, sub-line `secondary`; beside it the hero striped bar (22 high) with "agent · 62% · resets 13:46" under it → bottom row: one inverse button when something needs the user ("Go to what needs you"), otherwise a muted on_dark chip "Nothing needs you right now".

What "Pip-centred" means in layout terms (my reading of the stylesheet and the reference screenshot; I did not see a separate written definition):
1. Pip is one of the two anchor cards in the first row, the same height as Welcome and on the same dark surface in every theme. It is never a small widget lower down, and the first row is never three cards.
2. Inside the card, the art (130 px, 100 px when the card is under 440 px wide) sits at the end side, vertically centred on the card, with 12 px to the edge and a 84 × 10 px perch pill under it. Content is padded 150 px at the end so nothing runs under the art.
3. Pip's status chip mirrors the page state in words ("Watching · 1 agent working", "Resting"), so the top row reads as "what is happening" beside "who is watching it".
4. The speech bubble is the only pure white surface on the page (radius 14 with a 4 px corner toward Pip, 13 px text, max 200 px wide, shadow (0,8) 20 black@50). It points at the art and, when a session needs the user, it is a button that goes there. One white element, so the eye lands on it.
5. The attention column sits directly under Pip: Needs you, then Pull request, then Up next. Reading order is Pip → bubble → Needs you.
6. Pip's numbers (cheered today `metric_xl`, then three small tiles: Pets, Naps, Streak) use anchor tiles; the footer line is palette name + "Customize Pip" as an underlined text link in `anchor_muted`.
7. Outside Home, Pip is a 56 px floating companion at the bottom end corner with 16 px margins, above page content and below overlays; it must not cover a pane footer's branch chip (lift it by the footer height on Sessions).

Card rules on Home: every plain card has a head (title + optional chips + ghost tools) except limits cards; no card shows only a title and one grey sentence at full width: an empty card collapses to its 3-row minimum and uses the Home empty line (3.17). Dev ports rows use the table row (mono port in a fixed 64 px slot, name `label`, meta `secondary`, state chip, ghost "Free port…" action that goes through confirm).

Timeline (Your day): hours scale row 24 high with `caption` labels and the current time as an accent pill; one lane per session: name cell (agent mark + `label`, 30% width, min 110) and a 40 px track with the hatch background, radius pill; bars inset 4 px, pill radius: working = `accent` with a white chip label, done = mix(done, surface, 30), needs = `needs_soft` with needs@45 border, idle = `raised`. The "now" line is a 2 px accent@70 vertical rule (solid; dashes are not worth a canvas).

---

## 5. Do not (the library makes these impossible)

1. No raw toolkit widget on a screen. The library exports every button, field, picker, scrollable and text style; screen modules do not import the toolkit's widget constructors or style types. Lint for it.
2. No colour, size, radius, spacing or font literal outside the tokens module. Components take variants and sizes as enums, never numbers or colours.
3. No second row in the top bar, and no app title text in it.
4. No outline as a selected state. Selected is a fill (accent, accent soft, or surface + underline for tabs).
5. No accent outline around panes, cards or buttons for focus; keyboard focus is the 2 px focus ring, pane focus is the anchor header.
6. No more than one primary button in a region, and no more than two anchor cards on a page.
7. No card inside a card; use tiles. No shadow on anything that is not `e1`, `e2` or `e3`.
8. No text characters as icons, and no icon button without a tooltip.
9. No On/Off button pairs (toggle), no radio list for 2 to 5 modes (segmented), no modal for settings (page).
10. No destructive call that bypasses `confirm`; no confirm button labelled "OK", "Yes" or "Delete" alone.
11. No state shown by colour alone, and no state colour used for decoration.
12. No capitals-with-tracking labels, no fourth text colour, no font size outside the scale, no bold above 600.
13. No control without a fixed height; no label that can wrap inside a button, chip, tab or segment; no control clipped by the window edge or scrollbar (actions overflow into "More").
14. No centred empty states inside panes and panels; no blank card.
15. No animation on hover, view change or keyboard actions; nothing longer than 220 ms.
16. No coloured side stripe on rows, cards or callouts; no gradient on text; no glow.
17. No side-by-side unlabeled inputs in a row as a form (name / folder / command): each field has a label above it.
18. No hand-drawn progress bar: the striped bar component only, always with its number.
