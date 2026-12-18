# Nano

Nano turns a Windows PC or handheld into a game console for PS2 and PSP games. It is a standalone, controller-first emulator launcher: choose a game from the shelf, press Play, and the emulator opens straight into fullscreen. When you are done, quit and you are back on the shelf.

It is built with Rust and GPUI (DirectX 11/12) and ships as a single portable `nano.exe`, with no installer and no runtime to install.

- **Download:** [latest release](https://github.com/ilhaammulia/nano/releases/latest)
- **Cloud save server:** [server/README.md](server/README.md)
- **Design notes:** [docs/](docs/)

## Features

- **Console home and library.** Full-screen artwork, a horizontal shelf of games with All, Recently played and Favorites tabs, a searchable and sortable Library grid, and a Game Hub with Play, favorite and game details.
- **One-click emulator setup.** Install the latest official PCSX2 (PS2) or PPSSPP (PSP) build into `data/emulators/`. Nano starts it fullscreen with first-run popups and menus suppressed. An existing emulator on your `PATH` works too.
- **Easy game adding.** Add single files, batches or whole folders. Supports `.iso`, `.cso`, `.chd`, `.pbp`, `.cue` + `.bin`, `.zip` and `.7z`, copies disc images into `data/roms/<platform>/` and reads disc serials where possible.
- **Portable `.nanopack` bundles.** Export a game together with its saves, states and artwork as one `.nanopack` file, then import it on another computer.
- **Saves and backups.** One screen for PS2 memory cards, PS2 save states, PSP saves and PSP save states. Browse them, back them up to `data/backups/` or open their folders.
- **Optional cloud saves.** Run the small self-hosted [Nano server](server/README.md), sign in on each device, and saves sync automatically before a game starts and after it closes.
- **Covers and game info.** Add a free RAWG.io API key and Nano fills in summaries and cover art for your games.
- **Themes and accessibility.** Six built-in themes (Nano Dark, Dracula, Catppuccin Mocha, Nord, Tokyo Night, Gruvbox Dark), UI sound effects, a Reduce motion switch and a Large text mode. Controller glyphs match Xbox, PlayStation or Nintendo pads.
- **Discord Rich Presence.** Show what you are playing on your Discord profile.
- **Built-in updates.** Settings → About → Check for updates installs newer GitHub releases for you.

## Download and run

1. Open the [latest release](https://github.com/ilhaammulia/nano/releases/latest).
2. Download `nano-windows-x64.zip`, unzip it and run `nano.exe`.

Nano needs 64-bit Windows 10 or 11 and a DirectX 11 or 12 capable GPU. There is no installer. Games, emulators, settings and save backups live in a `data` folder (see [Where your files live](#where-your-files-live)).

`nano-windows-x64.exe` is attached to each release as well. It is the same program, and it is the file the built-in updater downloads.

## First steps

### 1. Add games

From Home, choose **Add games**. You can also open **ROM manager** from the quick menu for imports, exports and match fixes.

- Pick one or more files, or a folder to scan.
- `.zip` and `.7z` archives are unpacked and any disc images inside are imported.
- Imported disc images are copied into `data/roms/<platform>/`.
- Use **ROM manager → Import** to import every `.nanopack` found in `data/import/`, and **Export** to save the selected game as a `.nanopack` (the save dialog starts in `data/exports/`).
- Use **Fix Match** in ROM manager to re-read disc serials and refresh game info.

### 2. Install an emulator

Open **Emulators** from the Home shelf or the quick menu, choose **PCSX2** for PS2 or **PPSSPP** for PSP, and select **Install**. Nano downloads the latest official build from GitHub into `data/emulators/`.

If you already have PCSX2 or PPSSPP on your `PATH`, Nano can use that instead.

### 3. Optional: covers and summaries with RAWG

1. Get a free API key from [rawg.io/apidocs](https://rawg.io/apidocs).
2. Open `data/nano.toml` while Nano is closed and add:

```toml
[rawg]
api_key = "your-rawg-api-key"
```

3. Start Nano again, then run **ROM manager → Fix Match** to look up info and covers for your games.

### 4. Play

From Home, select a game and press **Play** in the Game Hub. The emulator starts fullscreen.

- **Quit a game and return to Nano:** hold **Guide + Start** or press **L3 + R3** for 1.5 seconds. On an Xbox pad, Guide is the Xbox button; on a PlayStation pad, it is the PS button.
- **In-game menu:** press **Guide** while a game is running to Resume, Sync saves now, or Quit game.

### 5. Optional: cloud saves

Run the [Nano cloud save server](server/README.md) on a home server, NAS or VPS. Then open **Settings → Cloud Saves** (or **Saves → Sign in to cloud saves**) and enter the server address, a username and a password. Repeat on each device with the same username and password.

Syncing runs on its own: Nano pulls newer saves before a game starts, uploads saves while you play, and does a full sync a few seconds after the emulator closes. You can also run **Sync now** from Settings → Cloud Saves.

## Controls

Nano works with a controller, keyboard and mouse. The bottom bar shows the buttons for the screen you are on.

| Action | Controller | Keyboard |
|---|---|---|
| Move | D-pad or left stick | Arrow keys |
| Confirm / open | A (Cross) | Enter |
| Back / cancel | B (Circle) | Esc or Backspace |
| Search / library | X (Square) | X |
| Favorite / sort | Y (Triangle) | Y or F |
| Previous / next tab or filter | LB / RB | PgUp / PgDn |
| Quick menu (from Home) | Select | Tab |
| Controller legend | Guide | on-screen only |
| In-game menu | Guide during a game | controller only |
| Quit a running game | hold Guide + Start or L3 + R3 for 1.5 s | controller only |

Start (Options) also confirms on screens whose bottom bar shows it, such as the file picker and sign-in screens. Text fields (cloud sign-in and Discord setup) open an on-screen keyboard and also accept typing from a physical keyboard.

## Settings at a glance

- **Appearance:** Theme, UI sounds, Reduce motion, Large text.
- **Controllers:** Vibration, Button mapping (Default).
- **Emulators:** shows the PCSX2 and PPSSPP paths and opens the Emulators screen.
- **Cloud Saves:** server address, username, sign in or change account, sync now, sign out.
- **Discord:** turn Rich presence on or off and set your Discord Application ID.
- **Library:** Auto-scan on start, Download covers.
- **About:** version, Check for updates, license (MIT).

## Where your files live

Nano keeps everything in a folder called `data`. It uses the `data` folder next to `nano.exe` when that folder already contains `nano.db`; otherwise it uses a `data` folder in the directory Nano was started from.

| Path | What it holds |
|---|---|
| `data/nano.db` | Game library, metadata and play stats (SQLite) |
| `data/nano.toml` | Settings, cloud sign-in token, RAWG API key and Discord Application ID |
| `data/roms/<platform>/` | Imported disc images |
| `data/emulators/` | Emulators installed from the Emulators screen |
| `data/backups/` | Timestamped copies of saves made before Nano replaces one |
| `data/cache/` | Cached covers, backdrops and RAWG search previews |
| `data/updates/` | A downloaded update before it is installed |
| `data/import/`, `data/exports/` | Import folder and starting folder for `.nanopack` exports |

Saves themselves stay in the emulators' own save folders, so PCSX2 and PPSSPP keep working if you launch them directly.

## Configuration

`data/nano.toml` stores your settings. Appearance, cloud sign-in and the update state are saved by Nano itself. The RAWG key and Discord Application ID are usually added by hand while Nano is closed.

```toml
# data/nano.toml
theme = "Nano Dark"
ui_sounds = true
reduce_motion = false
large_text = false

[rawg]
# Free key from https://rawg.io/apidocs
api_key = "your-rawg-api-key"

[discord]
# Application ID from https://discord.com/developers/applications
client_id = "your-discord-application-id"

[cloud]
server_url = "http://homelab:8787"
username = "alex"
# Saved automatically when you sign in. Your password is never stored.
token = "saved-by-sign-in"
```

Keep `data/nano.toml` private: the cloud token lets that device reach your saves on your server. Signing out in Nano clears the token from this device. To revoke an account's access on the server, use `nano-server user remove <name>`.

## Cloud save server

`server/` contains the self-hosted companion service for cloud saves: a small Rust binary with no external database, packaged as a Docker image. It handles accounts per person, keeps the last 5 older versions of every save and serves the REST API Nano syncs with.

See [server/README.md](server/README.md) for setup, configuration, day-to-day use and security notes.

## Building from source

You need Rust stable. The repository includes a `mise.toml` with the usual tasks:

```sh
mise install
mise run check
mise run build
```

Or use Cargo directly:

```sh
cargo check
cargo test
cargo build --release
```

The release build is `target/release/nano.exe` on Windows (the app icon is embedded from `assets/icons/nano.ico` by `build.rs`) and `target/release/nano` elsewhere. Windows x64 is the release target. Linux builds are used for development and UI checks.

## Releases and updates

Pushing a version tag builds the portable Windows program and publishes it as a GitHub Release:

```sh
git tag v0.2.0
git push origin v0.2.0
```

`.github/workflows/release.yml` checks the tag, stamps its version into `Cargo.toml`, runs `cargo build --release` on Windows and attaches two files to the release:

- `nano-windows-x64.exe`: the portable program, used by the built-in updater.
- `nano-windows-x64.zip`: the same program in a zip for manual downloads.

The workflow can also be started by hand from the Actions tab. A manual run builds and uploads a downloadable workflow artifact without publishing a release.

In the app, **Settings → About → Check for updates** asks GitHub for the latest release. If it is newer than the running version, Nano downloads it into `data/updates`, checks the file size, SHA-256 digest and Windows program header, swaps the executable in place (keeping the previous one as `nano.exe.old`), restarts, and rolls back if the new build does not start. Progress is shown on the same screen.

The current release is [v0.1.0](https://github.com/ilhaammulia/nano/releases/tag/v0.1.0). To ship an update, tag a higher version such as `v0.2.0`.

## Project layout

```
src/
├── main.rs                  GPUI bootstrap: borderless fullscreen window and global state
├── application/             Use cases over the domain and filesystem ports
├── core/                    Config (nano.toml), database open/schema, shared models
├── domain/                  Pure game, library and save types plus repository ports
├── infrastructure/          SQLite and filesystem adapters for saves and the library
├── emulator/                Emulator registry, one-click installer, INI preflight, runner
├── rom/                     Adding/scanned games, RAWG client, thumbnails, .nanopack bundler
├── sync/                    Cloud save sync with the Nano server, manifests and snapshots
├── input/                   Gamepad polling, keyboard/gamepad action mapping, UI sounds
├── discord.rs               Discord Rich Presence
├── updater.rs               GitHub release check, verify, swap and restart
└── ui/                      Theme engine, navigation, views/ and console components
server/                      Self-hosted cloud save server (standalone Rust crate + Dockerfile)
assets/                      Icons, UI sounds and 6 built-in theme presets
docs/                        Technical plan, UX overhaul plan, console UI redesign notes
.github/workflows/           Windows release workflow
```

## Docs

- [docs/NANO_TECHNICAL_PLAN.md](docs/NANO_TECHNICAL_PLAN.md): original architecture and feature plan.
- [docs/UX_OVERHAUL_PLAN.md](docs/UX_OVERHAUL_PLAN.md): console-feel UX plan and audit.
- [docs/UI_REDESIGN.md](docs/UI_REDESIGN.md): research notes behind the console home and screen layouts.

## License

MIT
