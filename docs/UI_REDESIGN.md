# Nano UI: clean style

How Nano's screens are drawn. The idea is a calm desktop launcher that still works from a sofa:
one page colour, panels a small tone lighter, one accent, and almost no lines.

## Rules

1. **Depth comes from tone, not borders.** Page `bg_base`, panel `bg_surface`, control `soft()`,
   hover `soft_hover()`. Nothing has a border at rest.
2. **One accent.** Solid `accent_primary` is kept for the main action (Play, Add games in an empty
   library) and switches that are on. Active tabs get a soft grey fill and an accent icon.
3. **Focus is always visible.** The focused item has a 2 px `focus_ring` border and `focus_fill()`.
   The border is there at rest too, but clear, so nothing moves.
4. **Sentence case, few sizes.** No words in capitals. Bold is for titles only.
5. **Facts are icon + short text** in the muted colour. Muted text is lifted at load time until it
   reads on panels (`keep_muted_readable` in `theme.rs`), so any palette is safe.
6. **Badges are tinted, not solid:** the tone at about 15 % with text in the same tone.
7. **Themes only change colours.** A theme named after a known palette uses only that
   palette's published colours, badges and button fills included; a test checks it.
   `Ember` is the warm black and orange-red one made for this style.

## Sizes

| Role | Size |
|---|---|
| Game title on its page | 30 px bold |
| Page title | 26 px bold |
| Panel title | 18-20 px bold |
| Row label, card title | 15-16 px medium |
| Description, value | 13-14 px |
| Radii | badge 7-8, button 10, card 12-14, dialog 16 |

Text sizes use `rems`, so Large text scales them. Heights that hold text use `text_scale`.

## Shared parts

- `components/buttons.rs`: `primary_button`, `pill_button`, `icon_button`, `chip_tab`, `row_button`, `toggle`
- `components/console.rs`: `platform_chip`, `fact`, `meta_chip`, `shelf_card`, `utility_card`, `library_tile`
- `components/steam.rs`: `page` (title and Back), `hint`, `key_cap`

## Screens

- **Home:** "Your games" with three tabs and Add games; a wide card with the selected game's art and
  a bar under it (cover, facts, favorite, details, Play); the shelf; compact news cards.
- **Library:** title, filter tabs with counts, cover grid with title and platform below each cover.
- **Game page:** art fades into the page; cover and actions on the left, facts and About on the right.
- **Settings:** icon list on the left, one grouped card on the right. Each row has a label, a short
  description and a switch or value. The description comes from `option_hint`.
- **Emulators, Saves, ROM manager:** cards or rows on the plain page.

Everything works by mouse, keyboard and controller, and down to a window 800 px wide.
Below 1000 px the section tabs show icons only.

## Motion

Changes take 150-200 ms: art cross-fades, screens fade in, the Quick Menu slides in.
Reduce motion turns all of it off.
