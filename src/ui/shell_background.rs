//! Background polling, animation timers, status notices, and progress helpers for NanoShell.

use super::*;

impl NanoShell {
    /// Commit the focused game's hero backdrop art after the debounce window settles.
    /// Returns true if the displayed backdrop art changed.
    pub(crate) fn commit_hero_art(&mut self) -> bool {
        let Some(game) = self.games.get(self.focused) else {
            return false;
        };
        let next_art = components::console::game_art(game);
        let next_id = Some(game.id.clone());
        if next_art == self.hero_art && next_id == self.hero_art_game_id {
            return false;
        }
        let reduce = crate::ui::components::busy::reduce_motion();
        self.hero_prev_art = if reduce { None } else { self.hero_art.take() };
        self.hero_art = next_art;
        self.hero_art_game_id = next_id;
        self.hero_fade_start = if reduce || self.hero_prev_art.is_none() {
            None
        } else {
            Some(crate::ui::components::busy::anim_ms())
        };
        true
    }

    /// True while a background job is using the shared progress card.
    pub(crate) fn progress_busy(&self) -> bool {
        self.progress.lock().map(|p| p.active).unwrap_or(false)
    }

    /// True while something on screen really moves (fades, slides, focus settling, boot
    /// splash). `render` then asks for the next display frame, so motion starts at once
    /// and runs at the screen's own rate.
    pub(crate) fn is_moving(&self) -> bool {
        self.launch_zoom_running()
            || self.quick_menu_running()
            || self.view_fade_running()
            || self.hero_fade_running()
            || self.boot_started.is_some()
            || crate::ui::components::motion::focus_anim_running()
    }

    /// True while a toast or status line is up: its dots cycle and it closes on its own.
    fn has_timed_text(&self) -> bool {
        !self.notifications.is_empty() || self.page_status_fresh() || self.notice_is_fresh()
    }

    /// How long until the next background check. An idle Nano wakes rarely and draws
    /// nothing; the busy bar needs a steady but modest rate.
    fn next_tick_ms(&self) -> u64 {
        let steady = if self.is_busy() && !crate::ui::components::busy::reduce_motion() {
            33
        } else if self.is_busy() || self.launch_handle.is_some() || self.has_timed_text() {
            200
        } else {
            600
        };
        self.hero_debounce_remaining_ms()
            .into_iter()
            .chain(self.library_debounce_remaining_ms())
            .fold(steady, u64::min)
            .max(1)
    }

    /// Make sure a background check is due soon enough for what is going on now. Called
    /// after every render and every check, so a key press that starts a job or a backdrop
    /// change never waits for a slow idle timer.
    pub(crate) fn schedule_tick(&mut self, cx: &mut Context<Self>) {
        let wait = Duration::from_millis(self.next_tick_ms());
        let due = std::time::Instant::now() + wait;
        if self.tick_task.as_ref().is_some_and(|(at, _)| *at <= due) {
            return;
        }
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                this.tick_task = None;
                let changed = this.tick_background(cx);
                let active = this.is_busy() || this.has_timed_text();
                if changed || active || this.was_active {
                    cx.notify();
                }
                this.was_active = active;
                this.schedule_tick(cx);
            });
        });
        self.tick_task = Some((due, task));
    }

    /// Milliseconds remaining before the debounced Home hero backdrop swap fires.
    pub(crate) fn hero_debounce_remaining_ms(&self) -> Option<u64> {
        let since = self.hero_pending_since?;
        let elapsed = crate::ui::components::busy::anim_ms().saturating_sub(since);
        Some(HERO_DEBOUNCE_MS.saturating_sub(elapsed) as u64)
    }

    /// Milliseconds remaining before the debounced Library backdrop swap fires.
    pub(crate) fn library_debounce_remaining_ms(&self) -> Option<u64> {
        let since = self.library_pending_since?;
        let elapsed = crate::ui::components::busy::anim_ms().saturating_sub(since);
        Some(HERO_DEBOUNCE_MS.saturating_sub(elapsed) as u64)
    }

    /// True while a debounced Home hero backdrop cross-fade is still settling.
    pub(crate) fn hero_fade_running(&self) -> bool {
        if crate::ui::components::busy::reduce_motion() {
            return false;
        }
        self.hero_fade_start
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < HERO_FADE_MS)
    }

    /// True while the fallback status notice (`self.notice`) is still within its 6s window.
    pub(crate) fn notice_is_fresh(&self) -> bool {
        !self.notice.is_empty()
            && self
                .notice_seen
                .as_ref()
                .map(|(t, at)| {
                    t == &self.notice
                        && std::time::Instant::now().duration_since(*at)
                            < std::time::Duration::from_secs(6)
                })
                .unwrap_or(false)
    }

    /// True for the first 140 ms after the screen changes, while the new screen fades in.
    pub(crate) fn view_fade_running(&self) -> bool {
        if crate::ui::components::busy::reduce_motion() {
            return false;
        }
        self.view_shown_at
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < 170)
    }

    /// True during the first 160ms after the quick menu opens, while its panel slides in.
    pub(crate) fn quick_menu_running(&self) -> bool {
        if crate::ui::components::busy::reduce_motion() {
            return false;
        }
        self.quick_menu_opened
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < 160)
    }

    /// Horizontal offset of the quick menu panel: 620px off to the right, easing to 0.
    pub(crate) fn quick_menu_offset(&self) -> f32 {
        self.quick_menu_opened
            .map_or(0.0, |s| crate::ui::components::motion::ease_out(620.0, 0.0, s, 160))
    }

    /// True during the first 600ms after a launch, while the cover zooms in.
    pub(crate) fn launch_zoom_running(&self) -> bool {
        if crate::ui::components::busy::reduce_motion() {
            return false;
        }
        self.launch_started
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < 600)
    }

    /// Error notifications can be cleared early by pressing any controller button.
    /// They also auto-close after their TTL and close when clicked.
    /// Returns true if one was on screen.
    pub(crate) fn dismiss_error_notices(&mut self) -> bool {
        let before = self.notifications.len();
        self.notifications.retain(|n| n.kind != components::NotificationKind::Error);
        self.notifications.len() != before
    }

    /// Close one notification card (clicked by the mouse or touch).
    pub(crate) fn dismiss_notification(&mut self, id: u64) {
        self.notifications.retain(|n| n.id != id);
    }

    /// Close the fallback status toast.
    pub(crate) fn dismiss_notice(&mut self) {
        self.notice.clear();
        self.notice_seen = None;
    }

    /// Close the current screen's own status toast (clicked by the mouse or touch).
    pub(crate) fn dismiss_page_status(&mut self) {
        self.clear_current_page_status();
    }

    pub(crate) fn current_page_status(&self) -> &str {
        match self.nav.current() {
            Some(View::Settings) => self.settings_state.status.as_str(),
            Some(View::RomManager) => self.rom_manager_state.status.as_str(),
            Some(View::Saves) => self.saves_state.status.as_str(),
            Some(View::CloudLogin) => self.cloud_login_state.status.as_str(),
            Some(View::Discord) => self.discord_state.status.as_str(),
            Some(View::Emulators) => self.emulators_state.status.as_str(),
            _ => "",
        }
    }

    pub(crate) fn clear_current_page_status(&mut self) {
        match self.nav.current() {
            Some(View::Settings) => self.settings_state.status.clear(),
            Some(View::RomManager) => self.rom_manager_state.status.clear(),
            Some(View::Saves) => self.saves_state.status.clear(),
            Some(View::CloudLogin) => self.cloud_login_state.status.clear(),
            Some(View::Discord) => self.discord_state.status.clear(),
            Some(View::Emulators) => self.emulators_state.status.clear(),
            _ => {}
        }
        self.page_status_seen = None;
    }

    /// Remember when the current screen's status appeared and clear it once it has
    /// been visible for its full TTL. Clicking the toast clears it sooner.
    pub(crate) fn sync_page_status(&mut self, now: std::time::Instant) {
        let text = self.current_page_status();
        if text.trim().is_empty() {
            self.page_status_seen = None;
            return;
        }
        let ttl = components::notifications::ttl(components::notifications::infer_kind(text));
        let expired = match &self.page_status_seen {
            Some((seen, at)) if seen == text => now.duration_since(*at) >= ttl,
            _ => {
                self.page_status_seen = Some((text.to_string(), now));
                false
            }
        };
        if expired {
            self.clear_current_page_status();
        }
    }

    pub(crate) fn page_status_fresh(&self) -> bool {
        let text = self.current_page_status();
        if text.trim().is_empty() {
            return false;
        }
        let ttl = components::notifications::ttl(components::notifications::infer_kind(text));
        self.page_status_seen
            .as_ref()
            .map(|(seen, at)| seen == text && at.elapsed() < ttl)
            .unwrap_or(false)
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.syncing.load(std::sync::atomic::Ordering::Relaxed)
            || self.cloud_login_state.busy
            || self.pending_launch.is_some()
            || self.progress.lock().map(|p| p.active).unwrap_or(false)
            || self.saves_job
            || installer::any_busy()
            || crate::updater::is_busy()
    }

    /// Runs on a timer: collects results of background jobs and reaps a finished emulator.
    /// Returns true when the screen needs a repaint.
    pub(crate) fn tick_background(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = self.poll_background(cx);
        if let Some(done) = &self.art_backfill_pending {
            if done.load(std::sync::atomic::Ordering::Acquire) {
                self.art_backfill_pending = None;
                changed = true;
            }
        }
        if let Some((game_id, label)) = self.ra_pending.lock().ok().and_then(|mut slot| slot.take()) {
            self.ra_progress.insert(game_id, label);
            changed = true;
        }
        if let Some(items) = self.news_pending.lock().ok().and_then(|mut slot| slot.take()) {
            if self.settings_state.show_news {
                self.news_items = items;
                changed = true;
            }
        }
        // Auto-close expired notifications and screen status toasts even while idle.
        let now = std::time::Instant::now();
        let before = self.notifications.len();
        self.notifications.retain(|n| n.expires_at > now);
        if self.notifications.len() != before {
            changed = true;
        }
        let had_page_status = !self.current_page_status().trim().is_empty();
        self.sync_page_status(now);
        if had_page_status && self.current_page_status().trim().is_empty() {
            changed = true;
        }
        // The title bar clock shows minutes, so repaint once each minute turns over.
        let now_local = chrono::Local::now();
        let minute = now_local.timestamp() / 60;
        if minute != self.clock_minute {
            self.clock_minute = minute;
            self.clock_label = now_local.format("%-I:%M %p").to_string();
            changed = true;
        }
        // Apply debounced Home hero backdrop swap once focus settles.
        if let Some(since) = self.hero_pending_since {
            if crate::ui::components::busy::anim_ms().saturating_sub(since) >= HERO_DEBOUNCE_MS {
                self.hero_pending_since = None;
                if self.commit_hero_art() {
                    changed = true;
                }
            }
        }
        // Apply debounced Library background art swap once focus settles.
        if let Some(since) = self.library_pending_since {
            if crate::ui::components::busy::anim_ms().saturating_sub(since) >= HERO_DEBOUNCE_MS {
                self.library_pending_since = None;
                if let Some(game) = self
                    .library_state
                    .game_at(&self.all_games, self.library_state.focused)
                {
                    let next_art = components::console::game_art(game);
                    let next_id = Some(game.id.clone());
                    if next_art != self.library_art || next_id != self.library_art_game_id {
                        self.library_art = next_art;
                        self.library_art_game_id = next_id;
                        changed = true;
                    }
                } else if self.library_art.take().is_some() {
                    self.library_art_game_id = None;
                    changed = true;
                }
                self.library_pending_game_id = None;
            }
        }
        // Wait briefly after spawning an emulator before committing to play mode.
        if let Some(started_at) = self.launch_verifying {
            let early_exit = self.launch_handle.as_mut().and_then(|h| h.try_wait());
            if let Some(status) = early_exit {
                let title = self
                    .launching
                    .take()
                    .map(|g| g.title)
                    .unwrap_or_else(|| "Game".into());
                self.launch_handle = None;
                self.launch_started = None;
                self.launch_verifying = None;
                let detail = match status {
                    Ok(s) => format!("exit code {}", s.code().map(|c| c.to_string()).unwrap_or_else(|| "unknown".into())),
                    Err(e) => e.to_string(),
                };
                self.announce(&format!("Failed to launch {title} ({detail})"));
                return true;
            }
            if started_at.elapsed() >= Duration::from_millis(900) {
                self.confirm_play_started();
                changed = true;
            }
        }
        // Esc inside the emulator: save a state, close it and come back to Nano.
        let esc = self.launch_handle.as_mut().map(|h| h.esc_pressed()).unwrap_or(false);
        if esc {
            self.stop_emulator();
            changed = true;
        }
        let exited = self
            .launch_handle
            .as_mut()
            .map(|h| h.try_wait().is_some())
            .unwrap_or(false);
        if exited {
            self.pending_refocus = true;
            self.launch_handle = None;
            self.in_game_menu = None;
            self.finish_play_session();
            self.end_play();
            self.start_cloud_sync(2, None);
            changed = true;
        }
        if self.pending_refocus && !self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            self.pending_refocus = false;
            self.focus_nano(cx);
            changed = true;
        }
        changed
    }

    /// Bring the Nano window back to the front, un-minimizing it if needed.
    pub(crate) fn focus_nano(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.app_window {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        cx.activate(true);
    }

    pub(crate) fn poll_background(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let picked = self.picked_paths.lock().ok().and_then(|mut s| s.take());
        if let Some(paths) = picked {
            changed = true;
            self.add_paths(paths);
        }
        let finished = self.job_result.lock().ok().and_then(|mut s| s.take());
        if let Some(text) = finished {
            changed = true;
            self.announce(&text);
            self.after_library_change();
        }
        let login = self.login_result.lock().ok().and_then(|mut s| s.take());
        if let Some(result) = login {
            changed = true;
            self.finish_cloud_login(result, cx);
        }
        let new_conflicts: Vec<crate::sync::cloud::SaveConflict> = self
            .sync_conflicts
            .lock()
            .ok()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        if !new_conflicts.is_empty() {
            changed = true;
            let count = new_conflicts.len();
            self.active_conflicts.extend(new_conflicts);
            self.conflict_focus = 2;
            self.announce(&format!(
                "Save conflict: {count} save(s) changed on two devices. Choose which copy to keep."
            ));
        }
        let synced = self.sync_result.lock().ok().and_then(|mut s| s.take());
        if let Some(text) = synced {
            changed = true;
            if !text.to_lowercase().contains("fail") && !text.to_lowercase().contains("could not") {
                self.last_sync_at = Some(chrono::Utc::now().timestamp());
            }
            // Stay quiet when nothing changed, unless the user asked for the sync.
            if !text.starts_with("Saves are up to date") || self.nav.current() == Some(&View::Saves) {
                self.announce(&text);
            }
            if self.nav.current() == Some(&View::Saves) {
                self.saves_state.status = text;
                self.refresh_saves(cx);
            }
            if self.active_conflicts.is_empty() {
                if let Some(game) = self.pending_launch.take() {
                    self.launch_game(game);
                }
            }
        }
        let report = self.add_report.lock().ok().and_then(|mut s| s.take());
        if let Some(report) = report {
            changed = true;
            if let Ok(mut p) = self.progress.lock() {
                p.active = false;
            }
            let text = report.summary();
            self.announce(&text);
            self.after_library_change();
            if !report.added_ids.is_empty() && self.cfg().auto_scan {
                self.fetch_metadata(report.added_ids.clone(), cx);
            }
        }
        changed
    }

    // ----- emulators -----------------------------------------------------

}

/// Reserve the shared progress panel for one worker. Returns false when another
/// job already owns it, so a late dialog result never steals or hides its progress.
pub(crate) fn claim_progress(progress: &Arc<Mutex<crate::rom::library::ProgressState>>) -> bool {
    match progress.lock() {
        Ok(mut p) if !p.active => {
            p.active = true;
            true
        }
        _ => false,
    }
}

/// Update the shared progress panel (called from worker threads and futures).
pub(crate) fn set_progress(
    progress: &Arc<Mutex<crate::rom::library::ProgressState>>,
    title: &str,
    done: usize,
    total: usize,
    detail: &str,
) {
    if let Ok(mut p) = progress.lock() {
        p.active = true;
        p.title = title.to_string();
        p.done = done;
        p.total = total;
        p.detail = detail.to_string();
    }
}

