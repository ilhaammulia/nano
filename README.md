# Nano

Standalone console-grade emulator launcher. Rust + GPUI (DirectX 11/12), targeting Windows desktop and handhelds as a portable single binary.

Full technical plan: [docs/NANO_TECHNICAL_PLAN.md](docs/NANO_TECHNICAL_PLAN.md)

## Stack

- **UI:** `gpui` + `gpui-component`
- **Async:** `tokio`
- **HTTP / IGDB:** `reqwest`, `serde`, `serde_json`, `toml`
- **Input / audio:** `gilrs`, `rodio`
- **Database:** `rusqlite` (bundled SQLite, `data/nano.db`)
- **Cloud sync:** `opendal` (WebDAV, S3/R2/MinIO, SFTP, SMB, Google Drive, Dropbox)
- **Archives / hashing:** `zip`, `sevenz-rust`, `sha2`
- **Win32:** `windows` (`CREATE_NO_WINDOW`, focus, process control)

## Project layout

```
src/
├── main.rs                  GPUI bootstrap, borderless fullscreen, global state
├── core/                    config.rs, database.rs, models.rs
├── emulator/                registry.rs, preflight.rs, runner.rs
├── rom/                     scanner.rs, igdb.rs, bundler.rs
├── sync/                    engine.rs, manifest.rs, snapshot.rs
├── input/                   gamepad.rs, audio.rs
└── ui/                      theme.rs, views/, components/
assets/                      fonts/, icons/, sfx/, themes/ (6 built-in presets)
docs/                        NANO_TECHNICAL_PLAN.md (extracted plan text)
```

## Toolchain

Uses [mise](https://mise.jdx.dev/) for interpreters (`mise.toml` pins Rust stable):

```
mise install
mise run check
mise run build
```

## Roadmap

| Phase | Week | Scope |
|---|---|---|
| 1 | 1 | GPUI shell, ThemeEngine presets, gamepad spatial nav, UI sounds, launch veil + exit chord |
| 2 | 2 | Headless PCSX2/PPSSPP launch profiles, version detection, `.ini` popup suppression |
| 3 | 3 | ISO serial parser, Twitch OAuth2, IGDB Apicalypse scraping, media cache, Fix Match |
| 4 | 4 | Save state slot booting, `.nanopack` bundles, OpenDAL sync with offline queue + conflict modal |
