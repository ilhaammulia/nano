# Nano

**A lightweight, controller-first emulator launcher built with Rust and GPUI.**

[![Release](https://img.shields.io/github/v/release/ilhaammulia/nano?label=release)](https://github.com/ilhaammulia/nano/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D6)](#requirements)
[![License](https://img.shields.io/badge/license-MIT-green)](#license)

Nano turns a Windows PC or handheld into a dedicated game console for **PlayStation 1**, **PlayStation 2**, **PlayStation Portable**, **Nintendo GameCube**, and **Nintendo 3DS**, with experimental support for **Android** apps. Pick a game from the shelf, press **Play**, and launch straight into fullscreen with emulator menus suppressed. Quit with a controller chord and land right back on your shelf.

It ships as a single portable `nano.exe` with no installer and no external runtime required.

- [Latest Release](https://github.com/ilhaammulia/nano/releases/latest)
- [Cloud Save Server](server/README.md)
- [Design & Architecture Docs](docs/)

## Screenshots

![Home screen with the featured game, game shelf, and gaming news](docs/screenshots/home.png)

| Library | Game page |
|---|---|
| ![Library grid with console filters](docs/screenshots/library.png) | ![Game page with cover, play stats, and actions](docs/screenshots/game-page.png) |
| **Emulators** | **Settings** |
| ![Emulators screen](docs/screenshots/emulators.png) | ![Appearance settings](docs/screenshots/settings.png) |

Same Home screen in Catppuccin Mocha, Dracula, Nord, and Tokyo Night:

![Home screen in four themes](docs/screenshots/themes.png)

*The first five screenshots use the Ember theme. Games, artwork, and news pictures are made-up samples; Nano ships without games.*

## Features

- **Console UI & Game Page** — Home with a featured game, a shelf (`All games`, `Recently played`, `Favorites`), a searchable and sortable Library grid with console filters, and a game page with cover, play stats, disc serial, and quick actions.
- **One-Click Emulator Setup** — Download and configure **DuckStation** (PS1), **PCSX2** (PS2), **PPSSPP** (PSP), **Dolphin** (GameCube), **Azahar** (3DS), and **Tinydroid** (Android) into `data/emulators/`, or automatically detect existing installs on your `PATH`.
- **Simple Game Management** — Add single files, batches, or whole folders. Supports `.iso`, `.cso`, `.chd`, `.pbp`, `.cue` + `.bin`, GameCube images (`.rvz`, `.gcm`, `.gcz`, `.wbfs`), 3DS files (`.3ds`, `.cci`, `.cxi`, `.cia`, `.3dsx`), Android apps (`.apk`), `.zip`, and `.7z`, copies them into `data/roms/<platform>/`, and reads the disc itself to tell PS1, PS2, and PSP games apart and find their serial.
- **Automatic Artwork & Metadata** — Fetches titles, summaries, release years, covers, and banners from **Hasheous**, with **libretro-thumbnails** as a fallback for covers. No API key needed.
- **Portable `.nanopack` Bundles** — Export any game with its saves, save states, and artwork as a single `.nanopack` archive for easy migration between machines.
- **Unified Saves & Backups** — Manage memory cards, saves, and save states of the console emulators from one screen, with local backups in `data/backups/`.
- **Optional Cloud Sync** — Pair with the self-hosted [Nano Server](server/README.md) for automatic pre-launch pulls, in-game background uploads, and post-exit sync across devices.
- **Low Resource Footprint** — Bounded LRU decoded image cache (48 entries max), resized card/hero thumbnails, single shared media HTTP client with timeouts, and adaptive polling (5 Hz idle UI check, 4 Hz gamepad hot-plug when disconnected).
- **Themes & Accessibility** — Seven built-in themes (`Nano Dark`, `Ember`, `Dracula`, `Catppuccin Mocha`, `Nord`, `Tokyo Night`, `Gruvbox Dark`), with named themes using their official palette colors. Plus UI sound effects, **Reduce motion**, **Large text**, and brand-matched controller glyphs (Xbox, PlayStation, Nintendo).
- **Gaming News** — Optional headlines under your games, with a global or Indonesian news region.
- **RetroAchievements** — Optional achievement progress for your games, using your own username and Web API key.
- **Discord Rich Presence** — Display your active game on Discord.
- **Built-In Auto-Updater** — Check, verify (size, SHA-256, PE header), swap, and roll back GitHub releases in-app from **Settings → About**.

## Requirements

- **OS:** 64-bit Windows 10 or 11 (Linux builds are supported for development and UI checks)
- **GPU:** DirectX 11 or 12 compatible graphics card

## Quick Start

1. Download `nano-windows-x64.zip` from the [latest release](https://github.com/ilhaammulia/nano/releases/latest), extract it, and run `nano.exe`.
2. Open **Emulators** from the top bar or the quick menu, select the emulator for your console, and choose **Install**.
3. From Home, select **Add games** to import ROMs/disc images (or use **ROM manager** for `.nanopack` bundles and **Fix Match**).
4. Select any game and press **Play**.

## Controls

Nano works seamlessly with controllers, keyboard, and mouse. The bottom action bar adapts to every screen.

| Action | Controller | Keyboard |
|---|---|---|
| Navigate | D-pad / Left stick | Arrow keys |
| Confirm / Open | A (Cross) | Enter |
| Back / Cancel | B (Circle) | Esc / Backspace |
| Library (Home) / Search (Library) | X (Square) | `X` |
| Favorite (Home) / Sort (Library) | Y (Triangle) | `Y` |
| Previous / Next tab or filter | LB / RB | PgUp / PgDn |
| Previous / Next section | LT / RT | Alt + `1` to `5` |
| Quick menu (Home) | Select | `Tab` |
| Controller legend | Guide | On-screen |
| In-game menu | Guide (while playing) | Controller only |
| Quit running game | Hold Guide + Start or L3 + R3 (1.5s) | Controller only |

## Configuration

Settings live in `data/nano.toml`. Most options are managed inside the app; API keys and Discord IDs can also be added directly while Nano is closed:

```toml
theme = "Nano Dark"
ui_sounds = true
reduce_motion = false
large_text = false
auto_scan = true         # look up new games automatically
download_covers = true
show_news = true
news_region = "global"   # or "indonesian"

[retroachievements]
enabled = true
username = "your-username"
# Web API key from https://retroachievements.org/controlpanel.php
api_key = "your-web-api-key"

[discord]
enabled = true
# Optional: your own Application ID from https://discord.com/developers/applications
client_id = "your-discord-application-id"

[cloud]
server_url = "http://homelab:8787"
username = "alex"
# Stored automatically on sign-in. Passwords are never saved locally.
token = "saved-by-sign-in"
```

> Keep `data/nano.toml` private—it stores your cloud device token and API keys. Signing out removes the token locally; use `nano-server user remove <name>` on the server to revoke an account.

## Data Layout

Nano stores local files under `data/` (adjacent to `nano.exe` if `data/nano.db` exists there, otherwise under the working directory):

| Path | Contents |
|---|---|
| `data/nano.db` | Game library, metadata, and play stats (SQLite) |
| `data/nano.toml` | Preferences, API keys, and cloud session token |
| `data/roms/<platform>/` | Imported ROMs and disc images |
| `data/emulators/` | Emulators installed by Nano |
| `data/android/` | Data of Android apps; kept when Tinydroid is reinstalled or removed |
| `data/backups/` | Timestamped save backups created before replacements |
| `data/cache/` | Cached cover art, banners, thumbnails, and search previews |
| `data/import/`, `data/exports/` | Default folders for `.nanopack` bundles |
| `data/updates/` | Downloaded release binaries prior to swap |

Saves stay in each emulator's native directory so every emulator keeps working standalone.

## Android Apps

Android support uses [Tinydroid](https://github.com/zhinea/tinydroid), an early project that runs Android 11 apps in a window without a virtual machine. Nano downloads it from its own release page only when you choose **Install**.

- Needs 64-bit (x64) Windows 10 version 1803 or newer. Native code inside an app must be built for `arm64-v8a`.
- There are no Google Play services, and not every app or game works. See Tinydroid's [list of tested apps](https://github.com/zhinea/tinydroid/blob/main/docs/apps.md).
- Controllers do not work inside apps. Use a mouse, touch, or keyboard. The Nano exit combination still closes the app.
- Press `F11` for full screen. Tinydroid remembers it for each app.
- Only one Tinydroid can run at a time.
- App data in `data/android/` is not part of Nano's save backups, cloud sync, or `.nanopack` bundles.
- Tinydroid is free for noncommercial use only and has its own license. Its program is not signed, so Windows may show a warning.

## Building from Source

Requires Rust stable:

```sh
cargo check
cargo test
cargo build --release
```

If you use [mise](https://mise.jdx.dev/):

```sh
mise install
mise run check
mise run build
```

Release binaries are written to `target/release/nano.exe` on Windows (with icon embedding via `build.rs`) and `target/release/nano` on Linux.

## Project Structure

```text
src/
├── main.rs            Entry point and GPUI bootstrap
├── application/       Use cases over domain and filesystem ports
├── core/              Config (`nano.toml`) and compatibility re-exports
├── domain/            Pure game, library, and save models + repository ports
├── infrastructure/    SQLite and filesystem adapters
├── emulator/          Registry, one-click installer, INI preflight, runner
├── rom/               Scanner, library ops, metadata client (Hasheous, libretro-thumbnails), thumbnails, `.nanopack` bundler
├── sync/              Cloud save sync engine, snapshots, and HTTP client
├── input/             Gamepad polling (gilrs), action mapping, UI audio (rodio)
├── ui/                Theme engine, navigation stack, focus manager, views/, and components/
├── discord.rs         Discord Rich Presence integration
├── retroachievements.rs  RetroAchievements progress
└── updater.rs         GitHub Release check, verification, swap, and rollback
server/                Standalone self-hosted cloud save server crate (Docker-ready)
assets/                Icons, sound effects, emulator logos, and 7 built-in themes
docs/                  Architecture, UX overhaul, and UI redesign notes, plus screenshots
```

## Releases

Push a semantic version tag to trigger `.github/workflows/release.yml`, which builds Windows x64 binaries and publishes a GitHub Release with `nano-windows-x64.exe` (used by the in-app updater) and `nano-windows-x64.zip`:

```sh
git tag v0.2.0
git push origin v0.2.0
```

The release version comes from the tag: the workflow writes it into `Cargo.toml` before building, so the version in the repository does not need a manual bump.

## Contributing

Issues and pull requests are welcome. Before opening a PR:

1. Keep changes focused and run `cargo test`.
2. Never commit local runtime files under `data/`.
3. Update relevant documentation (`README.md` or `server/README.md`) when changing user-facing behavior.

## License

MIT
