Technical Plan: Nano — Standalone Console-Grade Emulator
Launcher
Stack: Rust + GPUI (DirectX 11/12)  |  Target: Windows Desktop & Handhelds  |  Architecture: Portable Single-Binary
1. System Overview & Goals
Nano is a lightweight, 120fps+ GPU-accelerated game launcher for Windows inspired by SteamOS, Nintendo Switch, and
DroidDeck. Written entirely in Rust using GPUI, Nano transforms a Windows PC or handheld into a true appliance—hiding desktop
windows and emulator menus behind a fluid, controller-first console interface with built-in theme customization and Steam-like
cross-device cloud saves.
Core Capabilities
Console-Grade UI/UX & Theme Engine: 100% controller-driven spatial navigation, spring-animated 2:3 cover carousels,
dynamic ambient backdrops, spatial audio feedback, and hot-swappable popular themes (Nano Dark, Dracula, Catppuccin
Mocha, Nord, Tokyo Night, Gruvbox Dark, plus custom .toml themes).
Zero-Friction Direct Game Launch: Boots straight into games in fullscreen with suppressed emulator GUIs, splash dialogs,
and console windows, plus a universal controller chord (Guide + Start) that returns cleanly to Nano.
Built-In IGDB Metadata Scraper: Authenticates with Twitch/IGDB OAuth2, identifies games via internal disc serials or sanitized
filenames, and caches high-res covers (t_cover_big), 1080p backdrops, summaries, ratings, and genres offline.
Multi-Emulator Engine Selector: Switch underlying cores (PCSX2, PPSSPP, Dolphin, etc.) globally per platform or per
individual game without touching emulator UIs.
ROM Import/Export (.nanopack) & Cross-Device Cloud Saves: Package ROMs + saves into portable .nanopack archives
and sync memory cards and save states across any remote server (WebDAV, S3, SFTP, SMB, Google Drive, OneDrive) via 
Apache OpenDAL.
2. Technology Stack (Cargo.toml Crates)
Layer Crate Purpose
UI & Rendering gpui, gpui-component DirectX 11/12 GPU-accelerated layout,
flexbox styling, and base UI primitives
Async Runtime tokio Background I/O, process lifecycle tracking,
IGDB scraping, and cloud sync tasks
HTTP & IGDB Client reqwest, serde, serde_json, toml Twitch OAuth2 lifecycle, IGDB Apicalypse
queries, and theme/config serialization
Gamepad & Audio gilrs, rodio Xbox/DualSense/XInput controller polling,
exit chord, and subtle console UI SFX
Database rusqlite (bundled) Portable SQLite database (nano.db) for
IGDB metadata, playtime, and sync state
Cloud Storage opendal Unified Rust data access layer for S3,
WebDAV, Google Drive, SFTP, SMB, etc.
Archives & Hashing zip, sevenz-rust, sha2 .nanopack & save bundle compression,
extraction, and SHA-256 diffing
Windows Process API windows (Win32) CREATE_NO_WINDOW flags, foreground
focus control, and clean process termination
1. 
2. 
3. 
4. 
5. 

3. Project & Runtime Directory Structure
Source Tree (nano/)
nano/
├── Cargo.toml
├── assets/
│   ├── fonts/                  # Custom UI fonts (Inter, Rajdhani, JetBrains Mono)
│   ├── icons/                  # Nano logo, SVG controller glyphs (Xbox / PlayStation / Switch)
│   ├── sfx/                    # Subtle console navigation chimes (focus.wav, select.wav, back.wav)
│   └── themes/                 # Built-in theme presets (dracula.toml, catppuccin.toml, nord.toml...)
├── src/
│   ├── main.rs                 # GPUI App bootstrap, borderless fullscreen window, global state
│   ├── core/
│   │   ├── mod.rs
│   │   ├── config.rs           # nano.toml config, active theme, device_id, API & cloud keys
│   │   ├── database.rs         # SQLite schema, migrations, CRUD queries
│   │   └── models.rs           # Structs: Game, EmulatorEngine, IgdbMetadata, SyncManifest
│   ├── emulator/
│   │   ├── mod.rs
│   │   ├── registry.rs         # Headless/fullscreen CLI profiles (PCSX2, PPSSPP, etc.)
│   │   ├── preflight.rs        # Auto-patches emulator .ini files to suppress popups/menus
│   │   └── runner.rs           # Seamless process spawner, launch veil & exit hook
│   ├── rom/
│   │   ├── mod.rs
│   │   ├── scanner.rs          # Recursive folder scan & ISO9660/UDF disc serial parser
│   │   ├── igdb.rs             # Twitch OAuth2 manager + IGDB Apicalypse metadata scraper
│   │   └── bundler.rs          # Import/Export portable .nanopack bundles (ROM + saves)
│   ├── sync/
│   │   ├── mod.rs
│   │   ├── engine.rs           # Apache OpenDAL operator builder & bidirectional sync machine
│   │   ├── manifest.rs         # Cross-device manifest.json hashing, versioning & conflict diff
│   │   └── snapshot.rs         # Local rolling .bak backup manager before overwrites
│   ├── input/
│   │   ├── mod.rs
│   │   ├── gamepad.rs          # gilrs thread -> GPUI navigation & global Guide+Start exit
│   │   └── audio.rs            # Non-blocking rodio UI sound effects player
│   └── ui/
│       ├── mod.rs
│       ├── theme.rs            # ThemeEngine, SemanticColorTokens & live theme hot-swapping
│       ├── views/
│       │   ├── home.rs         # Console home: Continue Playing, Platform Tabs, Cover Carousel
│       │   ├── game_detail.rs  # Full-bleed hero view, Play CTA, engine switcher, save slots
│       │   ├── quick_menu.rs   # Slide-over SteamOS-style Quick Access Drawer (RB/R1)
│       │   ├── rom_manager.rs  # Import/Export modal & IGDB "Fix Match" search picker
│       │   └── settings.rs     # Theme gallery with live preview, emulator & cloud setup
│       └── components/
│           ├── game_card.rs    # Focusable 2:3 cover card with spring scale & accent glow
│           ├── launch_veil.rs  # Fullscreen "Nano Launching..." & cloud sync status screen
│           ├── conflict_modal.rs # Steam-style Local vs. Cloud save conflict picker
│           └── action_bar.rs   # Context-aware bottom controller button legend

Portable Runtime Layout (Next to nano.exe)
4. Console-Grade UI/UX & Theme Engine (ui/)
4.1. Console-First Interaction Model
Nano eliminates desktop UI paradigms (no title bars, scrollbars, hover-only tooltips, or small click targets) in favor of a true living-
room / handheld console experience: * 100% Controller-Driven Spatial Navigation: Every interactive element registers a GPUI 
FocusHandle inside a 2D spatial grid. D-pad and left analog stick inputs move focus smoothly with repeatable acceleration, while
auto-detecting Xbox (A/B/X/Y), PlayStation (Cross/Circle/Square/Triangle), or Nintendo glyphs for the bottom 
action_bar.rs. * Hero Carousel & Dynamic Ambient Backdrop: Focusing a 2:3 cover card scales it smoothly (1.0x -> 
1.12x via 120fps GPUI frame interpolation), illuminates an animated accent glow ring, and cross-fades the background to the
game’s blurred 1080p IGDB artwork tinted by the active theme. * Platform Ribbons (LB / RB): Instant horizontal switching
between All Games, Recently Played, PS2, PSP, and Favorites with smooth slide transitions. * Slide-Over Quick Access Menu
(Guide or Select): Inspired by SteamOS’s right-hand drawer—lets users hot-swap themes, toggle UI sound effects, check cloud
sync status, or trigger a manual library scan without leaving the current screen. * Tactile Audio Feedback (rodio): Ultra-low-
latency subtle console chimes on focus change, selection, and back navigation (can be muted or customized per theme).
4.2. Built-In Theme Engine (ui/theme.rs)
Nano ships with a semantic token architecture (NanoTheme) loaded from embedded or user-editable .toml files, allowing instant
live theme switching without restarting the app:
Theme Preset Background
( bg_base)
Elevated Surface
( bg_surface)
Primary Accent
( accent_primary)
Secondary / Badge
( accent_secondary)
Text Primary
( text_primary)
Nano Dark
(Default)
#0B0E14 #151B26 #38BDF8 (Sky
Cyan)
#818CF8 (Indigo) #F8FAFC
Dracula #282A36 #343746 #BD93F9 (Purple) #FF79C6 (Pink) #F8F8F2
Catppuccin
Mocha
#1E1E2E #313244 #CBA6F7 (Mauve) #89B4FA (Blue) #CDD6F4
Nord #2E3440 #3B4252 #88C0D0 (Frost) #81A1C1 (Arctic) #ECEFF4
Tokyo Night #1A1B26 #24283B #7AA2F7 (Neon
Blue)
#BB9AF7 (Violet) #C0CAF5
Gruvbox Dark #282828 #3C3836 #FABD2F (Warm
Gold)
#FE8019 (Orange) #EBDBB2
Custom .toml Theme Schema (data/themes/custom.toml)
Users can drop any .toml file into data/themes/ and preview it live in Settings -> Appearance:
Nano/
├── nano.exe
└── data/
    ├── nano.db                 # SQLite library, sync records & offline upload queue
    ├── nano.toml               # User settings, active theme, device identity & credentials
    ├── themes/                 # User-dropped custom .toml themes
    ├── cache/media/            # Cached IGDB covers & 1080p backdrops per game_id
    ├── roms/                   # Managed ROM library (ps2/, psp/, etc.)
    ├── saves/                  # Isolated per-game memory cards & save states
    └── backups/                # Pre-sync local rollback snapshots

name= "Catppuccin Mocha"
author= "Catppuccin"
is_dark= true
[colors]
bg_base= "#1E1E2E"
bg_elevated= "#262637"
bg_surface= "#313244"
bg_overlay= "#181825CC" # 80% alpha glass backdrop
text_primary= "#CDD6F4"
text_secondary= "#A6ADC8"
text_muted= "#6C7086"
accent_primary= "#CBA6F7"
accent_secondary= "#89B4FA"
focus_ring= "#F5C2E7"
status_success= "#A6E3A1"
status_warning= "#F9E2AF"
status_danger= "#F38BA8"
[style]
card_radius_px= 12.0
focus_glow_blur_px= 18.0
backdrop_blur_strength= 0.75

5. Database Schema (nano.db)
6. Core Backend Systems
6.1. Seamless Direct Game Launch (Zero Emulator UI)
Headless CLI Profiles (registry.rs): 
PCSX2: pcsx2-qt.exe -batch -fullscreen -nogui -- "{rom_path}" (optional -statefile "{state_file}"). -
batch closes PCSX2 immediately when emulation stops; -nogui hides the Qt menu bar and status bar completely.
PPSSPP: PPSSPPWindows64.exe --fullscreen --escape-exit "{rom_path}" (optional --state="{state_file}").
Pre-Launch INI Patching (preflight.rs): Automatically patches PCSX2.ini and ppsspp.ini before launch to disable
update popups (EnableAutoUpdate = false), bypass first-run wizards (SetupWizardCompleted = true), and enforce per-
game Folder Memory Cards (Slot1_Type = Folder).
Fullscreen Launch Veil & Global Exit Chord: GPUI displays a themed launch splash (launch_veil.rs) while spawning the
emulator with Win32 CREATE_NO_WINDOW. During gameplay, gilrs monitors for Guide + Start (or L3 + R3 held for 1.5s)
to close the emulator cleanly, restore Nano fullscreen focus, and trigger post-exit cloud save sync.
CREATETABLE emulators (
id TEXT PRIMARYKEY,              -- e.g., "pcsx2", "ppsspp"
    name TEXT NOTNULL,               -- e.g., "PCSX2 Qt"
    platform TEXT NOTNULL,           -- e.g., "PS2", "PSP"
    exe_path TEXT NOTNULL,
    version TEXT,                     -- Detected binary version (e.g., "v2.2.0")
    launch_args TEXT NOTNULL,        -- Headless fullscreen CLI args
    saves_dir TEXT NOTNULL,
    states_dir TEXT NOTNULL
);
CREATETABLE games (
id TEXT PRIMARYKEY,              -- Internal Disc Serial (e.g., "SLUS-20312") or SHA256
    igdb_id INTEGER,                  -- Matched IGDB game ID
    title TEXT NOTNULL,
summary TEXT,
    genres TEXT,                      -- JSON array e.g., ["RPG", "Adventure"]
    release_year INTEGER,
    rating REAL,
    platform TEXT NOTNULL,
    rom_path TEXT NOTNULLUNIQUE,
    emulator_id TEXT NOTNULL,
    cover_path TEXT,                  -- Local cached IGDB t_cover_big image
    backdrop_path TEXT,               -- Local cached IGDB t_1080p screenshot/artwork
    is_favorite INTEGERDEFAULT0,
    playtime_seconds INTEGERDEFAULT0,
    last_played_at INTEGER,
FOREIGNKEY(emulator_id) REFERENCES emulators(id)
);
CREATETABLE sync_records (
    game_id TEXT PRIMARYKEY,
    local_memcard_hash TEXT NOTNULL,
    local_states_hash TEXT NOTNULL,
    last_synced_at INTEGERNOTNULL,
    sync_status TEXT NOTNULL,        -- "synced" | "cloud_newer" | "pending_upload" | "conflict"
    remote_provider TEXT NOTNULL,
FOREIGNKEY(game_id) REFERENCES games(id)
);
• 
◦ 
◦ 
• 
• 

6.2. Built-In IGDB Metadata Scraper (rom/igdb.rs)
Twitch OAuth2 Lifecycle: Uses user-configured Twitch Client ID and Client Secret in nano.toml to request and auto-refresh 
app_access_token credentials.
Serial & Title Matching: Reads SYSTEM.CNF (PS2) or PARAM.SFO (PSP) inside .iso files to extract exact serials
(SLUS-20312, ULUS-10041), falling back to regex-cleaned filenames to query IGDB’s /v4/games endpoint (platforms = 
(8) for PS2, (38) for PSP).
Offline Media Cache & Fix Match Modal: Downloads t_cover_big and t_1080p assets to data/cache/media/
{game_id}/ and provides an in-app Fix Match picker for manual overrides.
6.3. ROM Import & .nanopack Portable Export (rom/bundler.rs)
Import: Accepts .iso, .chd, .cso, .bin/.cue, .zip/ .7z, or .nanopack archives, extracts them to data/roms/
{platform}/, scrapes IGDB metadata in parallel, and registers entries in nano.db.
Export (.nanopack): Bundles the ROM image, isolated memory card folder, save states, cached IGDB artwork, and 
manifest.json into a single portable archive.
6.4. Steam-Like Cross-Device Cloud Save Sync (sync/)
Powered by Apache OpenDAL (opendal::Operator), connecting natively to WebDAV, S3/R2/MinIO, SFTP, SMB, Google
Drive, or Dropbox using canonical paths (/nano-cloud/saves/{platform}/{game_id}/): * Pre-Launch Pull: Compares
SHA-256 hashes against remote manifest.json; snapshots local saves to data/backups/{game_id}/{timestamp}/ before
downloading newer remote memcard.zip (and states.ziponly ifemulator_version matches the local binary). * Post-Exit
Atomic Push: Zips modified saves on exit, uploads via .tmp atomic rename, and updates manifest.json with device name,
timestamp, and playtime. * Offline Queue & Conflict Modal: Queues offline handheld sessions in nano.db for automatic
background retry when back online, and presents a side-by-side GPUI Local vs. Cloud comparison modal if two devices diverge
offline.
7. Phased Development Roadmap
Phase 1: Nano Console Shell, Theme Engine & Gamepad Bridge (Week 1)
Build GPUI borderless fullscreen window, ThemeEngine with built-in presets (Dracula, Catppuccin, Nord, Tokyo Night,
Gruvbox), gilrs 2D spatial focus navigation, rodio UI sounds, and the launch veil + exit chord.
Phase 2: Headless Emulator Runner & Preflight Patcher (Week 2)
Implement PCSX2 (-batch -fullscreen -nogui) and PPSSPP (--fullscreen --escape-exit) launch profiles, version
detection, and .ini popup suppression.
Phase 3: ISO Serial Parser & Built-In IGDB Scraper (Week 3)
Implement Twitch OAuth2 token caching, Apicalypse search queries, t_cover_big / t_1080p local caching, and the
console-friendly “Fix Match” picker.
Phase 4: Save State Picker, .nanopack Bundles & OpenDAL Sync (Week 4)
Add pre-launch save state slot booting, .nanopack import/export, and the cross-device cloud save state machine with
offline queue and conflict resolution modal.
• 
• 
• 
• 
• 
1. 
◦ 
2. 
◦ 
3. 
◦ 
4. 
◦ 