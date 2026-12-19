# Nano

**A lightweight, controller-first emulator launcher built with Rust and GPUI.**

[![Release](https://img.shields.io/github/v/release/ilhaammulia/nano?label=release)](https://github.com/ilhaammulia/nano/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D6)](#requirements)
[![License](https://img.shields.io/badge/license-MIT-green)](#license)

Nano turns a Windows PC or handheld into a dedicated game console for **PlayStation 2**, **PlayStation Portable**, and **Nintendo 3DS**. Pick a game from the shelf, press **Play**, and launch straight into fullscreen with emulator menus suppressed. Quit with a controller chord and land right back on your shelf.

It ships as a single portable `nano.exe` with no installer and no external runtime required.

- [Latest Release](https://github.com/ilhaammulia/nano/releases/latest)
- [Cloud Save Server](server/README.md)
- [Design & Architecture Docs](docs/)

## Features

- **Console UI & Game Hub** — Full-screen artwork, horizontal home shelf (`All`, `Recently Played`, `Favorites`), searchable and sortable Library grid, and a two-column Game Hub with play stats, disc serial, metadata facts, and quick actions.
- **One-Click Emulator Setup** — Download and configure **PCSX2** (PS2), **PPSSPP** (PSP), and **Azahar** (3DS) into `data/emulators/`, or automatically detect existing installs on your `PATH`.
- **Simple Game Management** — Add single files, batches, or whole folders. Supports `.iso`, `.cso`, `.chd`, `.pbp`, `.cue` + `.bin`, `.zip`, and `.7z`, copies images into `data/roms/<platform>/`, and reads disc serials where available.
- **Automatic Artwork & Metadata** — Fetches game summaries, genres, release years, and cover art from **TheGamesDB**, with optional **RAWG.io** fallback and review scores.
- **Portable `.nanopack` Bundles** — Export any game with its saves, save states, and artwork as a single `.nanopack` archive for easy migration between machines.
- **Unified Saves & Backups** — Manage PS2 memory cards, PS2 save states, PSP saves, and PSP save states from one screen with local backups in `data/backups/`.
- **Optional Cloud Sync** — Pair with the self-hosted [Nano Server](server/README.md) for automatic pre-launch pulls, in-game background uploads, and post-exit sync across devices.
- **Low Resource Footprint** — Bounded LRU decoded image cache (48 entries max), resized card/hero thumbnails, single shared media HTTP client with timeouts, and adaptive polling (5 Hz idle UI check, 4 Hz gamepad hot-plug when disconnected).
- **Themes & Accessibility** — Six built-in themes (`Nano Dark`, `Dracula`, `Catppuccin Mocha`, `Nord`, `Tokyo Night`, `Gruvbox Dark`), UI sound effects, **Reduce motion**, **Large text**, and brand-matched controller glyphs (Xbox, PlayStation, Nintendo).
- **Discord Rich Presence** — Display your active game on Discord.
- **Built-In Auto-Updater** — Check, verify (size, SHA-256, PE header), swap, and roll back GitHub releases in-app from **Settings → About**.

## Requirements

- **OS:** 64-bit Windows 10 or 11 (Linux builds are supported for development and UI checks)
- **GPU:** DirectX 11 or 12 compatible graphics card

## Quick Start

1. Download `nano-windows-x64.zip` from the [latest release](https://github.com/ilhaammulia/nano/releases/latest), extract it, and run `nano.exe`.
2. Open **Emulators** from Home or the quick menu, select **PCSX2**, **PPSSPP**, or **Azahar**, and choose **Install**.
3. From Home, select **Add games** to import ROMs/disc images (or use **ROM manager** for `.nanopack` bundles and **Fix Match**).
4. Select any game and press **Play**.

## Controls

Nano works seamlessly with controllers, keyboard, and mouse. The bottom action bar adapts to every screen.

| Action | Controller | Keyboard |
|---|---|---|
| Navigate | D-pad / Left stick | Arrow keys |
| Confirm / Open | A (Cross) | Enter |
| Back / Cancel | B (Circle) | Esc / Backspace |
| Search / Library | X (Square) | `X` |
| Favorite / Sort | Y (Triangle) | `Y` / `F` |
| Previous / Next tab | LB / RB | PgUp / PgDn |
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

[rawg]
# Optional free key from https://rawg.io/apidocs (enables RAWG fallback & scores)
api_key = "your-rawg-api-key"

[discord]
# Optional Application ID from https://discord.com/developers/applications
client_id = "your-discord-application-id"

[cloud]
server_url = "http://homelab:8787"
username = "alex"
# Stored automatically on sign-in. Passwords are never saved locally.
token = "saved-by-sign-in"
```

> Keep `data/nano.toml` private—it stores your cloud device token. Signing out removes the token locally; use `nano-server user remove <name>` on the server to revoke an account.

## Data Layout

Nano stores local files under `data/` (adjacent to `nano.exe` if `data/nano.db` exists there, otherwise under the working directory):

| Path | Contents |
|---|---|
| `data/nano.db` | Game library, metadata, and play stats (SQLite) |
| `data/nano.toml` | Preferences, API keys, and cloud session token |
| `data/roms/<platform>/` | Imported ROMs and disc images |
| `data/emulators/` | Managed PCSX2, PPSSPP, and Azahar installations |
| `data/backups/` | Timestamped save backups created before replacements |
| `data/cache/` | Cached cover art, banners, thumbnails, and search previews |
| `data/import/`, `data/exports/` | Default folders for `.nanopack` bundles |
| `data/updates/` | Downloaded release binaries prior to swap |

Saves stay in each emulator's native directory so PCSX2, PPSSPP, and Azahar continue working standalone.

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
├── rom/               Scanner, library ops, TheGamesDB/RAWG client, thumbnails, `.nanopack` bundler
├── sync/              Cloud save sync engine, snapshots, and HTTP client
├── input/             Gamepad polling (gilrs), action mapping, UI audio (rodio)
├── ui/                Theme engine, navigation stack, focus manager, views/, and components/
├── discord.rs         Discord Rich Presence integration
└── updater.rs         GitHub Release check, verification, swap, and rollback
server/                Standalone self-hosted cloud save server crate (Docker-ready)
assets/                Icons, sound effects, emulator logos, and 6 built-in themes
docs/                  Architecture, UX overhaul, and UI redesign notes
```

## Releases

Push a semantic version tag to trigger `.github/workflows/release.yml`, which builds Windows x64 binaries and publishes a GitHub Release with `nano-windows-x64.exe` (used by the in-app updater) and `nano-windows-x64.zip`:

```sh
git tag v0.2.0
git push origin v0.2.0
```

The current version in `Cargo.toml` is `0.1.5` ([v0.1.5 release](https://github.com/ilhaammulia/nano/releases/tag/v0.1.5)).

## Contributing

Issues and pull requests are welcome. Before opening a PR:

1. Keep changes focused and run `cargo test`.
2. Never commit local runtime files under `data/`.
3. Update relevant documentation (`README.md` or `server/README.md`) when changing user-facing behavior.

## License

MIT
