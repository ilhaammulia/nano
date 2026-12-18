# Nano UI Redesign: Console Home

Research notes from SteamOS (Steam Deck Game Mode), PlayStation 5, Nintendo Switch and Xbox,
then the design system and screen-by-screen layout built from them.

---

## 1. What the consoles do

| Console | First screen | Navigation model | What makes it feel "console" |
|---|---|---|---|
| **PlayStation 5** | Full-screen art of the selected game; one horizontal row of tiles; Library is the last tile of that row | Left/right along the row; down opens the game hub; PS button opens the Control Center overlay | The art *is* the screen. Chrome is almost absent. Everything else is one button away in an overlay |
| **SteamOS / Steam Deck** | Home: "Recent games" shelf of wide capsules with a vibrant game backdrop, tabs for What's New / Friends; Library is a full grid behind its own top tab | Top tabs switched with L1/R1; shelf left/right; "…" opens Quick Access as a slide-over panel | Backdrop art bleeds behind everything; the bottom bar is transparent glass, not a solid band; focused tile glows with its own theme colour |
| **Nintendo Switch** | One centered horizontal row of square tiles on a near-black background; system icons in a small row at the bottom | Left/right on the row; every other function is a small icon in the bottom strip | Extreme sparseness. One row, one focus ring, no panels |
| **Xbox** | Rows of tiles with a top tab strip (Home, Game Pass, …) | Vertical between rows, horizontal within | Dense; closest to a desktop dashboard. We deliberately take less from this |

Sources: whatbrentsay PS5 UI observations, EGM "good and bad of PS5 UX", GSMArena PS5 review,
Pixelrater Steam Deck walkthrough, Valve's Steam Deck design notes (adammarkstevens.com),
GamingOnLinux visual tweak notes (vibrant backdrop, transparent bottom bar).

### What we take

1. **Art is the screen.** Home and Game Hub use the selected game's artwork full-bleed, with
   gradient scrims for legibility. No solid header band, no boxed hero panel.
2. **One horizontal shelf.** Games live in a single row of wide 16:9 cards, not a hero plus a
   wrapping grid. Focused card grows, glows with the focus ring and shows its title.
3. **Library is the last tile.** The PS5 trick: the shelf ends with utility tiles ("Library",
   "Add games") so the full grid is one D-pad press away, and the grid stays a grid.
4. **Top tabs for the shelf** (All / Recently played / Favorites), switched with LB/RB, sitting
   at the top-right like Steam's Home tabs, not big pills in the middle of the content.
5. **Quiet chrome.** Transparent system bar (logo, section name, sync, clock, window buttons) and
   transparent bottom bar (Menu pill + controller hints). Depth comes from scrims, not borders.
6. **Typography carries hierarchy.** The focused game's title is the biggest text on screen
   (48-56 px at 1080p), meta text is muted and small caps.
7. **Motion:** 150-200 ms ease-out. Backdrop cross-fade, card growth, focus lift, screen fade.

### What we drop

- The Home grid ("From your library" below the hero). It duplicated Library and made Home feel
  like a file browser.
- The lighter header band (`zone_top`) on pages. Headers float on the background instead.
- Square 4 px corners on action rows. Console UI is soft: 10-12 px radius everywhere.

---

## 2. Design system

### Surfaces

| Layer | Colour | Use |
|---|---|---|
| Base | `bg_base` | Window fill |
| Scrim | `bg_base` with alpha stops | Top 0 → 42 % of screen: 95 % → 0 %; bottom: 0 % at 35 % → 96 % at 100 %; left: 70 % → 0 % up to 55 % | 
| Glass | `bg_surface` / `bg_elevated` at 78-90 % alpha | Cards, panels over art |
| Line | `border` | 1 px dividers only |
| Focus | `focus_ring` 3 px ring + soft shadow | The single focused thing |

### Type scale (1080p, multiplied by `ui_scale`)

| Role | Size | Weight |
|---|---|---|
| Hero title | 52 px | Bold |
| Page title | 40 px | Bold |
| Section / shelf title | 24 px | Semibold |
| Card title | 20 px | Semibold |
| Body | 18 px | Regular |
| Meta / eyebrow | 13-14 px, uppercase, tracked | Bold, muted |

### Radii: cards 12 px, tiles 10 px, pills 999 px, panels 14 px.

### Components (`src/ui/components/console.rs`)

- `backdrop(art, c)`: full-bleed image + top/bottom/left gradient scrims.
- `shelf_card(...)`: 16:9 game card with focus growth, ring, caption.
- `utility_card(...)`: 16:9 tile with icon + label for Library / Add games.
- `eyebrow(text, c)`: tracked uppercase label.
- `meta_chip(text, c)`: small rounded badge (platform, cloud state).
- `glass_panel(...)`: translucent rounded container for sub-screens.

---

## 3. Screens

### Home (new)

```
┌────────────────────────────────────────────────────────────────┐
│  ◉ NANO │ HOME                              ☁ Synced  ● 12:40  – ▢ ✕ │  transparent system bar
│                                                                │
│            (full-bleed art of the focused game)                │
│                                                                │
│   PS2 · LAST PLAYED YESTERDAY · 3.5 HOURS      ALL  RECENT  ★  │  ribbon tabs, top right
│   TEKKEN 5                                                     │  hero title 52 px
│   ▶ PLAY      ⋯ More                                           │
│                                                                │
│  ╭─────────╮ ╭──────╮ ╭──────╮ ╭──────╮ ╭──────╮ ╭──────╮     │
│  │ Tekken 5│ │ GOW2 │ │ GT4  │ │ MG3  │ │ LIB  │ │  +   │     │  shelf, focus grows
│  ╰─────────╯ ╰──────╯ ╰──────╯ ╰──────╯ ╰──────╯ ╰──────╯     │
│  [≡ MENU]              Ⓐ Open  Ⓧ Library  Ⓨ Favorite  LB RB   │  transparent bottom bar
└────────────────────────────────────────────────────────────────┘
```

- LB/RB switch ribbon (All Games / Recently Played / Favorites), with counts.
- A or click on the focused card opens Game Hub; X or the Library tile opens Library;
  Y toggles favorite; ⋯ or Options opens the card menu.
- Empty library: centered "Your library is empty" with Add Games / Add Folder buttons.

### Library

- Backdrop: focused game's art, heavily dimmed (scrims do that automatically), so the grid
  sits on a soft wash of the selected game.
- Header: eyebrow "LIBRARY", big title, count + sort line; search pill on the right.
- Filter chips left-aligned: All / PS2 / PSP / Favorites / Recently played.
- Grid tiles get a caption underneath: title (one line, ellipsis) + platform. Focused tile
  lifts 4 px and gets the 3 px ring.

### Game Hub

- Backdrop is the full-bleed art with gradient scrims (replaces the hard 380 px banner).
- Left: cover 16:9 card, then the four actions. Play stays accent-filled; rows are 10 px radius.
- Right: video info card is now translucent glass (no boxed border look), stats as chips.

### Sub-screens (Settings, Emulators, Saves, ROM Manager)

- `page()` header: no solid band. Big title, small uppercase eyebrow above it, Back pill on the
  right. Body unchanged.
- Two-pane Settings already exists; rows use 10 px radius and the focus ring.
- `backdrop` is not used on sub-screens; plain `bg_base` keeps long lists calm.

---

## 4. Motion

| Event | Motion |
|---|---|
| Focus a shelf card | Grows 16:9 inside its slot over 170 ms; ring |
| Ribbon tab change | Shelf rebuilds; backdrop stays on the focused game |
| Open a screen | Body fades in and drifts up 10 px over 140 ms |
| Backdrop change | 150 ms cross-fade between previous and current art |
| Quick menu | Slides in from the right (existing) |
| Reduce motion | All of the above snap instantly |
