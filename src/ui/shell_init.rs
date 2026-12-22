//! Initialization and startup wiring for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn new(
        theme_engine: ThemeEngine,
        config: Arc<Mutex<NanoConfig>>,
        db: Arc<Mutex<rusqlite::Connection>>,
        data_dir: PathBuf,
        cx: &mut Context<Self>,
    ) -> Self {
        let config_ref = config.lock().map(|c| c.clone()).unwrap_or_default();
        let all_games = Self::load_all_games(&db);
        let games = Self::ribbon_games(&all_games, 0);
        let settings_state = SettingsState::new(&config_ref);
        let quick_menu_state = QuickMenuState::new(&config_ref);
        let rom_manager_state = RomManagerState::from_games(all_games.clone());
        let theme = theme_engine.active().cloned().expect("no built-in theme loaded");

        // Controller input is translated into the same key names the keyboard uses,
        // so every screen has exactly one input path.
        let subscription = cx.observe_global::<Gamepad>(|this, cx| {
            let (just_pressed, exit_requested, left_stick) = {
                let gp = cx.global::<Gamepad>();
                let s = gp.state();
                (s.just_pressed.clone(), s.exit_requested, s.left_stick)
            };

            if !just_pressed.is_empty() {
                // Error cards stay until the user presses a button.
                this.dismiss_error_notices();
            }
            let mut keys: Vec<&'static str> = Vec::new();
            for btn in &just_pressed {
                match btn {
                    Button::DPadUp => keys.push("up"),
                    Button::DPadDown => keys.push("down"),
                    Button::DPadLeft => keys.push("left"),
                    Button::DPadRight => keys.push("right"),
                    Button::South => keys.push("enter"),
                    Button::Start => keys.push("start"),
                    Button::East => keys.push("escape"),
                    Button::West => keys.push("x"),
                    Button::North => keys.push("y"),
                    Button::Select => keys.push("menu"),
                    Button::Mode => keys.push("guide"),
                    Button::LeftTrigger => keys.push("lb"),
                    Button::RightTrigger => keys.push("rb"),
                    Button::LeftTrigger2 => keys.push("tab_prev"),
                    Button::RightTrigger2 => keys.push("tab_next"),
                    _ => {}
                }
            }
            let stick = if left_stick.1 < -STICK_DEADZONE {
                Some(StickDir::Up)
            } else if left_stick.1 > STICK_DEADZONE {
                Some(StickDir::Down)
            } else if left_stick.0 < -STICK_DEADZONE {
                Some(StickDir::Left)
            } else if left_stick.0 > STICK_DEADZONE {
                Some(StickDir::Right)
            } else {
                None
            };
            if stick.is_some() && stick != this.stick_dir {
                keys.push(match stick {
                    Some(StickDir::Up) => "up",
                    Some(StickDir::Down) => "down",
                    Some(StickDir::Left) => "left",
                    _ => "right",
                });
            }
            this.stick_dir = stick;

            // While an emulator runs it owns the controller: only the exit chord counts.
            if this.launching.is_none() {
                for key in keys {
                    this.handle_key(key, cx);
                }
            }

            if exit_requested {
                if this.launch_handle.is_some() {
                    this.stop_emulator();
                } else {
                    cx.quit();
                }
            }

            cx.notify();
        });

        let text_scale = if config.lock().map(|c| c.large_text).unwrap_or(false) { 1.25 } else { 1.0 };
        let mut shell = Self {
            theme_engine,
            theme,
            config,
            db,
            data_dir,
            focus: cx.focus_handle(),
            all_games: all_games.clone(),
            library_generation: 1,
            games,
            focused: 0,
            home_focus: FocusNav::new(Vec::new()),
            ribbon: 0,
            nav: NavStack::from(View::Home),
            settings_state,
            quick_menu_state,
            rom_manager_state,
            emulators_state: EmulatorsState::default(),
            saves_state: SavesState::default(),
            cloud_login_state: CloudLoginState::default(),
            login_result: Arc::new(Mutex::new(None)),
            grid_scroll: ScrollHandle::new(),
            job_result: Arc::new(Mutex::new(None)),
            sync_result: Arc::new(Mutex::new(None)),
            sync_conflicts: Arc::new(Mutex::new(Vec::new())),
            active_conflicts: Vec::new(),
            conflict_focus: 2,
            syncing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            last_sync_at: None,
            pending_launch: None,
            closing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pending_refocus: false,
            watch_flag: None,
            presence: crate::discord::Presence::new(),
            images: components::image_lru::LruImageCache::new(cx),
            discord_state: Default::default(),
            notifications: Vec::new(),
            show_guide: false,
            in_game_menu: None,
            app_window: None,
            game_menu_status: String::new(),
            launch_started: None,
            win_w: 1280.0,
            win_h: 800.0,
            library_cols: 5,
            hub_focus: 0,
            quick_menu_opened: None,
            context_menu: None,
            context_menu_focus: 0,
            rawg_picker: None,
            ra_username_draft: String::new(),
            ra_key_draft: String::new(),
            ra_progress: std::collections::HashMap::new(),
            ra_lists: Arc::new(Mutex::new(std::collections::HashMap::new())),
            ra_pending: Arc::new(Mutex::new(None)),
            grid_cols: 6,
            shelf_scroll: ScrollHandle::new(),
            home_scroll: ScrollHandle::new(),
            library_scroll: gpui_kit::UniformListScrollHandle::new(),
            library_scrolled_to: None,
            shelf_drag: None,
            library_drag: None,
            drag_ended: None,
            text_scale,
            scrolled_to: None,
            progress: Arc::new(Mutex::new(Default::default())),
            picked_paths: Arc::new(Mutex::new(None)),
            add_report: Arc::new(Mutex::new(None)),
            notice: String::new(),
            last_view: None,
            view_shown_at: None,
            notice_seen: None,
            page_status_seen: None,
            launching: None,
            launch_handle: None,
            launch_verifying: None,
            play_started_at: None,
            current_game: None,
            stick_dir: None,
            ui_scale: 1.0,
            library_state: LibraryState::default(),
            file_browser_state: FileBrowserState::default(),
            keyboard_state: None,
            keyboard_edit: None,
            clock_minute: chrono::Local::now().timestamp() / 60,
            clock_label: chrono::Local::now().format("%-I:%M %p").to_string(),
            boot_started: Some(crate::ui::components::busy::anim_ms()),
            hero_art: None,
            hero_art_game_id: None,
            hero_prev_art: None,
            hero_pending_since: None,
            hero_fade_start: None,
            library_art: None,
            library_art_game_id: None,
            library_pending_game_id: None,
            library_pending_since: None,
            news_items: Vec::new(),
            news_pending: Arc::new(Mutex::new(None)),
            art_backfill_pending: None,
            subscription,
        };
        let initial = if THEMES.contains(&config_ref.theme.as_str()) {
            config_ref.theme.clone()
        } else {
            THEMES[0].to_string()
        };
        shell.apply_theme(&initial, cx);
        shell.settings_state.status.clear();
        shell.apply_discord_config();
        crate::rom::rawg::set_download_covers(config_ref.download_covers);
        // Fill in covers and info for games that never got them, once the window is up.
        if config_ref.auto_scan {
            shell.scan_missing(cx);
        }
        // Boot chime, played once at startup.
        let audio = cx.global::<AudioPlayer>();
        audio.play_boot();
        // Seed the library view with all games (its own filter/sort applies on top).
        shell.library_state.ensure_cached(&shell.all_games, shell.library_generation);
        // Covers and banners saved by older versions get small copies, off the UI thread.
        let covers: Vec<String> = shell.games.iter().filter_map(|g| g.cover_path.clone()).collect();
        let banners: Vec<String> = shell.games.iter().filter_map(|g| g.backdrop_path.clone()).collect();
        if !covers.is_empty() || !banners.is_empty() {
            let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let done_thread = done.clone();
            shell.art_backfill_pending = Some(done);
            thread::spawn(move || {
                crate::rom::thumbs::backfill(covers, banners);
                done_thread.store(true, std::sync::atomic::Ordering::Release);
            });
        }
        // Fetch up to 4 gaming RSS headlines once in the background when enabled (no polling loop).
        if config_ref.show_news {
            shell_news::spawn_fetch(
                shell.news_pending.clone(),
                shell_news::NewsRegion::from_config(&config_ref.news_region),
                shell.data_dir.join("cache").join("news"),
            );
        }
        // Background results are checked 60x/s while animating, 5x/s while active, and ~1.6x/s while idle.
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let mut wait_ms = 200u64;
                let mut was_animating = false;
                loop {
                    app.background_executor().timer(Duration::from_millis(wait_ms)).await;
                    let step = this.update(&mut app, |this, cx| {
                        let changed = this.tick_background(cx);
                        let animating = this.is_animating();
                        let active = this.is_busy()
                            || this.launch_handle.is_some()
                            || !this.notifications.is_empty()
                            || this.notice_is_fresh()
                            || this.page_status_fresh();
                        if changed || animating || was_animating {
                            cx.notify();
                        }
                        let hero_wait = this
                            .hero_debounce_remaining_ms()
                            .into_iter()
                            .chain(this.library_debounce_remaining_ms())
                            .min();
                        (animating, active, hero_wait)
                    });
                    match step {
                        Ok((animating, active, hero_wait)) => {
                            was_animating = animating;
                            wait_ms = if animating {
                                16
                            } else if let Some(rem) = hero_wait {
                                rem.clamp(16, 120)
                            } else if active {
                                200
                            } else {
                                600
                            };
                        }
                        Err(_) => break,
                    }
                }
            }
        })
        .detach();
        shell
    }
}
