//! Top-level GPUI Render implementation for NanoShell.

use super::*;

impl Render for NanoShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.focus(&self.focus, cx);
        self.app_window = Some(window.window_handle());
        self.sync_page_status(std::time::Instant::now());
        // Every text size in the app is in rems, so one value scales all of them.
        window.set_rem_size(px(16. * self.text_scale));
        let c = self.theme.colors.clone();
        // Cards are 180 wide with 16 gaps and 32 padding on each side.
        let width: f32 = window.viewport_size().width.into();
        let height: f32 = window.viewport_size().height.into();
        // UI scale: 1.0 at 800p handheld, rising to 2.0 at 4K.
        self.ui_scale = (height / 800.0).clamp(1.0, 2.0);
        self.win_w = width;
        self.win_h = height;
        self.grid_cols = (((width - 64. + 16.) / (180. * self.ui_scale + 16.)).floor() as usize).max(1);
        if self.nav.current() == Some(&View::Home) && !self.games.is_empty() {
            // Games first, then the two utility tiles (Library, Add games).
            let n = self.games.len() + 2;
            if self.home_focus.len() != n || self.home_focus.focused() >= n {
                let items: Vec<FocusItem> = (0..n)
                    .map(|i| FocusItem {
                        id: i,
                        col: i as i32,
                        row: 0,
                    })
                    .collect();
                self.home_focus.set_items(items);
                self.home_focus.set_focused(0);
            }
            self.focused = self.home_focus.focused();
        }
        if self.nav.current() == Some(&View::Home) && self.scrolled_to != Some(self.focused) {
            // Minimal scroll: the focused card is always fully on screen, and the shelf
            // only moves when focus would otherwise leave the viewport.
            self.scroll_shelf_to_focus();
            self.scrolled_to = Some(self.focused);
        }

        // Fade the screen body in when the view changes (the Quick Menu overlay does not count).
        let view_now = self.nav.current().cloned();
        if view_now != self.last_view {
            let overlay = matches!(view_now, Some(View::QuickMenu))
                || matches!(self.last_view, Some(View::QuickMenu));
            if self.last_view.is_some() && !overlay {
                self.view_shown_at = Some(crate::ui::components::busy::anim_ms());
            }
            self.last_view = view_now;
        }
        // New screens fade in and drift up ~10 px into place (Switch/PS5 crisp cadence).
        let (body_opacity, body_lift) = match self.view_shown_at {
            Some(start) if !crate::ui::components::busy::reduce_motion() => {
                let t = (crate::ui::components::busy::anim_ms().saturating_sub(start) as f32 / 140.0).clamp(0.0, 1.0);
                if t >= 1.0 {
                    self.view_shown_at = None;
                }
                let eased = 1.0 - (1.0 - t) * (1.0 - t);
                (0.45 + 0.55 * eased, (1.0 - eased) * 10.0)
            }
            Some(_) => {
                self.view_shown_at = None;
                (1.0, 0.0)
            }
            None => (1.0, 0.0),
        };
        let body: AnyElement = match self.nav.current() {
            Some(View::Home) | Some(View::QuickMenu) => self.render_home(cx, &c),
            Some(View::GameHub) => {
                if let Some(ref game) = self.current_game {
                    let achievements = self.ra_progress.get(&game.id).and_then(|v| v.clone());
                    crate::ui::views::game_detail::game_detail_view(
                        &crate::ui::views::game_detail::GameDetailProps {
                            game: game.clone(),
                            focused: self.hub_focus,
                            achievements,
                            win_w: self.win_w,
                            win_h: window.viewport_size().height.into(),
                        },
                        &c,
                        cx,
                    )
                    .into_any_element()
                } else {
                    div().into_any_element()
                }
            }
            Some(View::Library) => self.library_view(&c, cx).into_any_element(),
            Some(View::Settings) => settings_view(&self.settings_state, self.win_w, self.text_scale, &c, cx).into_any_element(),
            Some(View::RomManager) => rom_manager_view(&self.rom_manager_state, &c, cx).into_any_element(),
            Some(View::Emulators) => emulators_view(&self.emulators_state, self.win_w, self.text_scale, &c, cx).into_any_element(),
            Some(View::Saves) => saves_view(&self.saves_state, self.win_w, self.text_scale, window.viewport_size().height.into(), &c, cx).into_any_element(),
            Some(View::CloudLogin) => cloud_login_view(&self.cloud_login_state, &c, cx).into_any_element(),
            Some(View::Discord) => crate::ui::views::discord_setup::discord_view(&self.discord_state, &c, cx).into_any_element(),
            Some(View::FileBrowser) => file_browser_view(&self.file_browser_state, &c, cx).into_any_element(),
            None => div().into_any_element(),
        };

        // Per-screen controller hints shown in the bottom action bar (SteamOS/PS5 style).
        let hints: &[(&str, &str)] = match self.nav.current() {
            Some(View::Home) => &[("A", "Open"), ("Y", "Favorite"), ("LB RB", "Tabs"), ("LT RT", "Sections"), ("≡", "Menu")],
            Some(View::GameHub) => &[("A", "Play / Select"), ("B", "Back")],
            Some(View::Library) => &[("LB RB", "Filter"), ("X", "Search"), ("Y", "Sort"), ("A", "Open"), ("B", "Back")],
            Some(View::QuickMenu) => &[("↑ ↓", "Move"), ("A", "Select"), ("B", "Close")],
            Some(View::Settings) => &[("↑ ↓", "Move"), ("← →", "Pane"), ("A", "Change"), ("B", "Back")],
            Some(View::Emulators) => &[("↑ ↓", "Move"), ("A", "Install / Use"), ("B", "Back")],
            Some(View::Saves) => &[("↑ ↓ ← →", "Move"), ("A / Y", "Options"), ("B", "Back")],
            Some(View::RomManager) => &[("↑ ↓", "Move"), ("← →", "Pane"), ("LB RB", "Filter"), ("A", "Run"), ("B", "Back")],
            Some(View::FileBrowser) => &[("↑ ↓", "Move"), ("A", "Pick"), ("Start", "Add"), ("X", "All"), ("Y", "Select"), ("B", "Back")],
            Some(View::CloudLogin) | Some(View::Discord) => &[("↑ ↓", "Move"), ("X", "Keyboard"), ("A", "Confirm"), ("B", "Back")],
            None => &[],
        };
        // Show the glyphs of the connected controller (PlayStation, Nintendo, Xbox).
        let pad_type = components::glyphs::current_type(cx.global::<Gamepad>().state());
        let hint_glyphs: Vec<(String, &str)> = hints
            .iter()
            .map(|(key, text)| (components::glyphs::hint_key_glyph(key, pad_type), *text))
            .collect();
        let hint_pairs_all: Vec<(&str, &str)> =
            hint_glyphs.iter().map(|(g, t)| (g.as_str(), *t)).collect();
        // Narrow windows (handhelds): smaller hints and at most four, so the bar never overflows.
        let compact_hints = self.win_w < 1100.0;
        let hint_pairs: Vec<(&str, &str)> = if compact_hints && hint_pairs_all.len() > 4 {
            hint_pairs_all[..4].to_vec()
        } else {
            hint_pairs_all
        };

        let sync_label = if self.syncing.load(std::sync::atomic::Ordering::Relaxed) {
            "Syncing…".to_string()
        } else if let Some(ts) = self.last_sync_at {
            chrono::DateTime::from_timestamp(ts, 0)
                .map(|dt| format!("Last sync {}", dt.with_timezone(&chrono::Local).format("%b %-d, %-I:%M %p")))
                .unwrap_or_else(|| "Last sync: Never".to_string())
        } else {
            "Last sync: Never".to_string()
        };
        let working = self.is_busy();
        let width: f32 = window.viewport_size().width.into();
        let mut root = div()
            .image_cache(components::image_lru::LruProvider(self.images.clone()))
            .id("nano-shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .relative()
            .bg(hex(&c.bg_base))
            .text_color(hex(&c.text_primary))
            .font_family(self.ui_font.clone())
            .flex()
            .flex_col()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_paths(paths.paths().to_vec());
                cx.notify();
            }))
            .child(components::title_strip(
                match self.nav.current() {
                    Some(View::GameHub) => "Game",
                    Some(View::QuickMenu) => "Quick Menu",
                    Some(View::RomManager) => "ROM Manager",
                    Some(View::CloudLogin) => "Cloud Sign-In",
                    Some(View::Discord) => "Discord",
                    Some(View::FileBrowser) => "Add games",
                    _ => "",
                },
                self.active_tab(),
                self.win_w < 1150.0,
                &self.clock_label,
                &sync_label,
                self.syncing.load(std::sync::atomic::Ordering::Relaxed),
                self.launching.as_ref().map(|g| g.title.as_str()),
                &c,
                cx,
            ))
            .child(div().h(px(3.)).w_full().child(if working {
                components::busy::global_busy_bar(width, &c).into_any_element()
            } else {
                div().into_any_element()
            }))
            .child(div().flex_1().w_full().overflow_hidden().opacity(body_opacity).relative().top(px(body_lift)).child(body))
            .child(components::action_bar(
                &hint_pairs,
                compact_hints,
                self.nav.current() != Some(&View::Library),
                &c,
                cx,
            ));

        if self.nav.current() == Some(&View::QuickMenu) {
            let slide = self.quick_menu_offset();
            root = root.child(quick_menu_view(&self.quick_menu_state, &c, slide, self.ui_scale, cx));
        }
        if let Some((index, pos)) = self.context_menu {
            let in_hub = self.nav.current() == Some(&View::GameHub) && self.current_game.is_some();
            if in_hub {
                root = root.child(self.detail_context_menu(pos, &c, cx));
            } else if self.games.get(index).is_some() && self.nav.current() == Some(&View::Home) {
                root = root.child(self.card_menu(index, pos, &c, cx));
            } else {
                self.context_menu = None;
            }
        }
        let now = std::time::Instant::now();
        self.notifications.retain(|n| n.expires_at > now);
        // The status toast hides itself 6 s after its text last changed.
        if self.notice_seen.as_ref().map(|(t, _)| t != &self.notice).unwrap_or(true) {
            self.notice_seen = Some((self.notice.clone(), now));
        }
        let notice_fresh = self
            .notice_seen
            .as_ref()
            .map(|(_, at)| now.duration_since(*at) < std::time::Duration::from_secs(6))
            .unwrap_or(false)
            || self.is_busy();
        let shown_notice = if notice_fresh
            && !self.notifications.iter().any(|n| n.body.as_deref() == Some(self.notice.as_str()) || n.title == self.notice)
        {
            self.notice.as_str()
        } else {
            ""
        };
        if !self.notifications.is_empty() || !shown_notice.is_empty() {
            root = root.child(components::notification_stack(&self.notifications, shown_notice, &c, cx));
        }
        let job = self.progress.lock().ok().map(|p| p.clone()).filter(|p| p.active);
        if let Some(job) = job {
            root = root.child(components::progress_panel(&job, &c));
        }
        if let Some(title) = self.launching.as_ref().map(|g| g.title.clone()) {
            if let Some(started) = self.launch_started.filter(|_| self.launch_zoom_running()) {
                let cover = self
                    .launching
                    .as_ref()
                    .and_then(|g| g.cover_path.clone())
                    .filter(|p| crate::rom::thumbs::media_exists(p))
                    .map(|p| crate::rom::thumbs::card_image(&p));
                root = root.child(components::launch_zoom(&title, started, cover, &c));
            }
        }
        if let Some(index) = self.in_game_menu {
            let title = self.launching.as_ref().map(|g| g.title.clone()).unwrap_or_default();
            root = root.child(components::in_game_menu(index, &title, &self.game_menu_status, &c, cx));
        }
        if self.show_guide {
            let controller = components::glyphs::current_type(cx.global::<Gamepad>().state());
            root = root.child(
                div()
                    .id("guide-dismiss-wrap")
                    .size_full()
                    .absolute()
                    .top_0()
                    .left_0()
                    .child(components::guide_overlay(controller, &c))
                    .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.show_guide = false;
                        cx.notify();
                    })),
            );
        }

        // Boot splash: centered logo that fades in over the first second, skippable by any button.
        if let Some(started) = self.boot_started {
            let now = crate::ui::components::busy::anim_ms();
            let elapsed = now.saturating_sub(started);
            if elapsed < 1100 {
                // Overlay fades from opaque (bg_base) to transparent over 1s.
                let t = (elapsed as f32 / 1000.0).clamp(0.0, 1.0);
                let alpha = ((1.0 - t) * 255.0) as u8;
                root = root.child(
                    div()
                        .id("boot-splash")
                        .size_full()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bg(hex(&format!("{}{:02X}", &c.bg_base[1..7], alpha)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_col()
                        .child(
                            div()
                                .text_size(gpui_kit::rems(64. / 16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.accent_secondary))
                                .child("Nano"),
                        )
                        .child(
                            div()
                                .text_size(gpui_kit::rems(18. / 16.))
                                .text_color(hex(&c.text_secondary))
                                .mt(px(8.))
                                .child("Press any button to continue"),
                        ),
                );
            } else {
                self.boot_started = None;
            }
        }

        if self.rawg_picker.is_some() {
            root = root.child(self.rawg_picker_view(&c, cx));
        }

        if let Some(conflict) = self.active_conflicts.first() {
            let props = components::ConflictModalProps {
                game_id: conflict.key.clone(),
                local_status: crate::core::models::SyncStatus::Conflict,
                cloud_status: crate::core::models::SyncStatus::Conflict,
                local_updated: conflict.local_modified,
                cloud_updated: conflict.cloud_modified,
                cloud_device: if conflict.cloud_device.is_empty() {
                    None
                } else {
                    Some(conflict.cloud_device.clone())
                },
                remaining: self.active_conflicts.len(),
                focused: self.conflict_focus,
            };
            root = root.child(components::conflict_modal(&props, &c, cx));
        }

        // On-screen keyboard overlay when a text field is active.
        if let Some(ref kb) = self.keyboard_state {
            let target = self.keyboard_edit.map(|e| e.target);
            let (title, text) = match target {
                Some(KeyboardTarget::LibrarySearch) => ("Search library", self.library_state.query.clone()),
                Some(KeyboardTarget::RawgQuery) => (
                    "Search game info",
                    self.rawg_picker
                        .as_ref()
                        .map(|p| p.query.clone())
                        .unwrap_or_else(|| kb.text.clone()),
                ),
                Some(KeyboardTarget::CloudServer) => ("Server address", kb.text.clone()),
                Some(KeyboardTarget::CloudUsername) => ("Username", kb.text.clone()),
                Some(KeyboardTarget::CloudPassword) => ("Password", kb.text.clone()),
                Some(KeyboardTarget::DiscordId) => ("Discord Application ID", self.discord_state.id.clone()),
                Some(KeyboardTarget::RaUsername) => ("RetroAchievements username", self.ra_username_draft.clone()),
                Some(KeyboardTarget::RaApiKey) => ("RetroAchievements Web API key", self.ra_key_draft.clone()),
                None => ("Type", kb.text.clone()),
            };
            root = root.child(keyboard_view(kb, title, &text, &c, cx));
        }

        // Real motion follows the display; everything slower is left to the timed check.
        if self.is_moving() {
            window.request_animation_frame();
        }
        self.schedule_tick(cx);

        root
    }
}
