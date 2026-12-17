# Nano UX Overhaul: Console-Feel Plan

Goal: Nano should feel like a game console (PS5, Switch, Xbox, Steam Deck "Game Mode"),
not a desktop app with a dark theme. You should be able to do everything from the couch with a
controller: no mouse, no keyboard, no Windows dialogs. Every press should answer with
motion and sound within one frame.

---

## 1. Where we are today (honest audit)

| Area | Today | Console gap |
|---|---|---|
| Home | Fixed grid of cards, scrolls vertically, ribbons by LB/RB | Grid feels like a file browser. Consoles use a horizontal shelf with a big hero for the focused game |
| Game page | `game_detail.rs` exists but is not wired into `View` | No per-game hub (Play, Resume, saves, info, emulator options) |
| Navigation | Mix of top tabs (mouse), list screens, `escape` back. Each view handles keys by hand in `ui/mod.rs` | No navigation stack. B does not always go "back one step". Tabs are not reachable by shoulder buttons everywhere |
| Text entry | Sign-in and Discord forms need a physical keyboard | Needs an on-screen keyboard |
| Adding games | Native Windows file/folder dialogs | Needs an in-app, controller-driven file browser |
| Settings | One flat list | Consoles use a two-pane list (categories left, options right) |
| Feedback | Sliding busy bar, dots, toasts. Sounds exist (rodio) only on select/back | No focus "tick" sound, no scale/glow on focus, no screen transitions |
| Startup | Window appears with content | No boot splash or "press any button" moment |
| In game | Launch veil with a Stop button | No overlay (Guide button) while playing: resume, save sync status, quit |
| Glyphs | Fixed hints | Should auto-switch Xbox / PlayStation / Nintendo / keyboard glyphs by the last input used |

---

## 2. Design pillars

1. **Controller first, mouse welcome.** Every screen is fully usable with D-pad + A/B/X/Y + LB/RB + Start/Select. Mouse and touch still work (handhelds have touchscreens), but never as the only path.
2. **One focus, always visible.** There is always exactly one focused thing, and it is obvious: scale up, accent ring, brighter card, a sound tick.
3. **B always goes back. Guide always gets you home.** A real navigation stack, no dead ends.
4. **10-foot readable.** Minimum 20px body text at 1080p, 28px+ titles, big hit targets (min 64px rows). Also scales well at 800p handhelds (Steam Deck, ROG Ally, Legion Go).
5. **Motion with purpose.** 120-180 ms ease-out on focus and screen changes. Nothing waits on an animation, input is never blocked.
6. **Art is the interface.** Covers and backgrounds carry the screen. The chrome around them stays quiet (keeps the flat Railway look).

---

## 3. New information architecture

```
Boot splash ── Home
                ├── Shelf (recent + all games, horizontal)   ── Game Hub
                │                                               ├── Play / Resume
                ├── Library (full grid, filters, sort)          ├── Saves for this game
                ├── Emulators                                   ├── Info (summary, genres, year)
                ├── Saves & Cloud                               ├── Update info / Fix match
                └── Settings (two-pane)                         └── Remove / Favorite
Anywhere: Start = Quick Menu (side panel)   Guide = Home   In game: Guide = Overlay
```

Top bar becomes **"system bar"**: logo left; section icons centre (switch with LB/RB); right side shows clock, controller battery (when gilrs reports it), cloud status icon, download/sync activity.

---

## 4. Screen-by-screen plan

### 4.1 Boot splash (new)
- Logo fades in on Deep Space, short startup chime, 0.8-1.2 s while the database and covers load in the background.
- Skipped by any button. No spinner unless loading takes longer than 1.5 s.

### 4.2 Home: shelf + hero (replaces grid as the landing page)
- **Hero area (top 55%)**: blurred, darkened background art of the focused game, cross-fading (200 ms) when focus moves. Title, platform badge, last played, play time.
- **Shelf (bottom)**: one horizontal row of covers, "Recently played" first, then the rest. Focused cover scales 1.0 → 1.12 with an accent ring and lifts slightly. The row scrolls so focus stays at the 2nd slot (like PS5).
- Last tile is "All games" → Library.
- **A** = open Game Hub, **X** = play right away, **Y** = favorite, **Start** = quick menu.
- Empty state: big friendly card "Add your first game" → in-app file browser.

### 4.3 Library (the current grid, upgraded)
- Keeps the fixed grid, adds a filter strip: All / PS2 / PSP / Favorites / Recently added (LB/RB or LT/RT).
- Sort (Select button): A-Z, last played, play time, year.
- Jump letters: right stick or long-press D-pad scrolls fast with a big letter overlay (A, B, C...).

### 4.4 Game Hub (wire up and redesign `game_detail.rs`)
- Full-screen background art, cover on the left, big **Play** button focused by default.
- **Resume** (loads newest save state) when a state exists.
- Rows: Saves for this game (memory card / states, cloud status per save), Info, Update info, Favorite, Remove from library.
- Cloud badge: "Synced 2 min ago" / "Will sync before play".

### 4.5 Quick Menu (side panel, Start button)
- Slides in from the right (160 ms) over a dimmed screen, like Switch/Steam's quick access.
- Tiles: Add games, Fetch covers, Sync saves now, Theme, Sounds on/off, Sleep display, Exit Nano.
- Shows live status at the top: downloads, sync, last error.

### 4.6 Settings: two-pane
- Left: categories (Appearance, Controllers, Emulators, Cloud saves, Discord, Library, About).
- Right: options for the focused category; moving right enters the pane, B goes back to categories.
- Toggles and sliders work with left/right on the D-pad. Changes save instantly (no "Save config" row).

### 4.7 Emulators and Saves & Cloud
- Same two-pane pattern. Emulators show a card each with version, install state, an animated progress ring while downloading.
- Saves grouped per game (with cover) instead of per raw folder, using the game's disc serial to match memory card folders and states.

### 4.8 On-screen keyboard (new component)
- Opens for any text field (cloud server, username, password, Discord ID, search).
- Grid keyboard navigated by D-pad, **A** type, **B** backspace, **Y** space, **X** shift, **Start** done, **LB/RB** move cursor. Has ".", ":", "/", digits row for server addresses.
- A physical keyboard still types directly when one is used.

### 4.9 In-app file browser (new, replaces native dialogs)
- Drives: lists drives (Windows) / home and mounts (mac/Linux), then folders; shows only game files (.iso, .chd, .cso, .bin/.cue, .zip, .7z, .nanopack).
- **A** open folder / pick file, **X** "Add this whole folder", **Y** toggle multi-select, **B** up one level.
- Remembers the last folder. Native dialogs stay available from the mouse as a fallback.

### 4.10 Launch and in-game overlay
- Launch: the veil zooms the cover into full screen, shows "Syncing saves..." then "Starting", then hands off.
- While playing, **Guide** (or the L3+R3 chord) brings Nano to front with an overlay: Resume, Sync now, Save status, Quit game. Quitting shows "Saving to cloud..." with the busy bar, then returns to the same spot on the shelf.

### 4.11 Notifications
- Small cards slide in at the top-right and stack (max 3): "Covers updated for 12 games", "Saves uploaded", "PCSX2 installed". Errors stay until dismissed with a button press.
- Replaces the bottom toast, which collides with the hint bar.

---

## 5. Cross-cutting systems (build these first)

| System | What it does | Where |
|---|---|---|
| **Navigation stack** | `Vec<View>` with push/pop; B pops, Guide clears to Home; each view remembers its focus when you come back | `ui/nav.rs` (new), shrinks the big `match` in `ui/mod.rs` |
| **Focus model** | Each screen exposes a list of focusable items with 2D positions; one shared "move focus in direction" function instead of per-view `move_focus` | `ui/focus.rs` (new) |
| **Input mapper** | Turns gamepad, keyboard, mouse into the same actions (`Up, Down, Left, Right, Accept, Back, Alt, Alt2, PrevTab, NextTab, Menu, Guide`). Adds key repeat with acceleration (400 ms delay, then 90 ms → 40 ms) | `input/actions.rs` (new) over `gamepad.rs` |
| **Glyph set** | Detects controller type from gilrs name (Xbox / DualSense / Switch Pro / generic) or keyboard; footer hints and keyboard show matching icons | `components/glyphs.rs` (new, SVG icons in `assets/icons/`) |
| **Motion** | Small tween helper on top of `busy::anim_ms()`: `ease_out(from, to, started, ms)`; used for focus scale, hero cross-fade, panel slides | `components/motion.rs` (new) |
| **Sound** | Focus tick, select, back, open panel, error, launch, boot chime; volume and on/off in Settings; never more than one tick per 40 ms | `input/audio.rs` + `assets/sfx/` |
| **Scaling** | One `ui_scale` from window height (800p handheld = 1.0, 1080p = 1.2, 4K = 2.0), applied to all sizes | theme tokens |
| **Hint bar** | One consistent bottom bar on every screen, built from the screen's available actions, so hints are never wrong | `components/action_bar.rs` (exists, generalise) |

---

## 6. Visual language updates (keeps the Railway tokens)

- Focus: accent ring 3px Supernova `#A05FCF` + 1.12 scale + 8% brighter surface. No drop shadows (flat stays).
- Background: blurred game art at 25-35% under a Deep Space gradient; plain Deep Space where there is no art.
- Type scale for 10-foot: 20 body / 24 row title / 32 section / 48-64 hero title.
- Icons for sections and badges (PS2, PSP, cloud, favorite) instead of text labels where possible.
- Corner radius 12 cards, 8 rows, 999 pills; 1px borders as today.

---

## 7. Phases

| Phase | Scope | Result |
|---|---|---|
| **1. Foundations** | Input mapper with repeat, navigation stack, focus model, motion helper, sound ticks, hint bar, UI scale | Every existing screen already feels more "console": back always works, focus moves smoothly, sounds on every move |
| **2. Home & Game Hub** | Boot splash, hero + shelf home, Library grid with filters/sort, Game Hub, background cross-fade | The main loop (pick game → play) feels like a console |
| **3. No keyboard, no mouse** | On-screen keyboard, in-app file browser, two-pane Settings (instant save), Emulators/Saves redesign, per-game saves | Whole app usable from the couch with only a controller |
| **4. Play experience** | Launch zoom, in-game Guide overlay, notification stack, system bar (clock, battery, sync status), glyph auto-detect | Polished, "it just works" feeling around playing |
| **5. Polish & handhelds** | Steam Deck / ROG Ally / Legion Go sizes, touch gestures (swipe shelf), performance pass (cover thumbnails cached at display size, 120 fps target), accessibility (larger text, reduce motion) | Ready for release |

Suggested order inside each phase: build the system, convert one screen, check on Windows, then convert the rest.

---

## 8. How we check it (needs your Windows machine)

- A **controller-only test**: unplug mouse and keyboard; go from first launch to playing a game with cloud saves set up. Any step that needs another device is a bug.
- Every screen: B goes back, Guide goes home, focus never gets lost or invisible.
- Feel: no dropped frames while scrolling the shelf with 200+ games; focus response under 16 ms.
- Sizes: 1280×800 (handheld), 1920×1080, 3840×2160.

---

## 9. Risks and open questions

- **GPUI blur**: real background blur may not be available. Fallback is pre-blurred, downscaled art made once and cached next to the cover.
- **Bringing Nano to front during a game** (Guide overlay) depends on Windows focus rules. It may need the Win32 `SetForegroundWindow` dance or a small always-on-top overlay window.
- **Controller battery** is not reported for every controller by gilrs. Hide it when unknown.
- **Sound assets**: we need short UI sounds with a licence that allows shipping (make our own or use CC0 packs).
- The size of `ui/mod.rs` (2,000+ lines): Phase 1 should split it per screen, or every later phase gets slower.
