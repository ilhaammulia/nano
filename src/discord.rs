//! Discord Rich Presence: shows "Playing <game>" on your Discord profile.
//!
//! A background thread owns the connection to the Discord app (so the UI never waits) and
//! reconnects by itself when Discord is started later. It needs the Application ID of a
//! Discord application (free at https://discord.com/developers/applications); the app's name
//! is what shows after "Playing".

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

enum Msg {
    SetId(String),
    Play { title: String, platform: String, since: i64 },
    Clear,
}

/// Handle to the presence worker. Cheap to keep around; every call returns immediately.
pub struct Presence {
    tx: Sender<Msg>,
}

impl Presence {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Msg>();
        thread::spawn(move || {
            let mut id = String::new();
            let mut client: Option<DiscordIpcClient> = None;
            let mut current: Option<(String, String, i64)> = None;
            loop {
                match rx.recv_timeout(Duration::from_secs(15)) {
                    Ok(Msg::SetId(new)) => {
                        if new != id {
                            if let Some(mut c) = client.take() {
                                let _ = c.close();
                            }
                            id = new;
                        }
                    }
                    Ok(Msg::Play { title, platform, since }) => current = Some((title, platform, since)),
                    Ok(Msg::Clear) => current = None,
                    // Timeout: retry below in case Discord was started after the game.
                    Err(RecvTimeoutError::Timeout) => {
                        if client.is_some() || current.is_none() {
                            continue;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                apply(&id, &mut client, &current);
            }
        });
        Self { tx }
    }

    /// Use this Discord Application ID (empty turns presence off).
    pub fn set_client_id(&self, id: &str) {
        let _ = self.tx.send(Msg::SetId(id.trim().to_string()));
    }

    pub fn play(&self, title: &str, platform: &str, since_unix: i64) {
        let _ = self.tx.send(Msg::Play { title: title.into(), platform: platform.into(), since: since_unix });
    }

    pub fn clear(&self) {
        let _ = self.tx.send(Msg::Clear);
    }
}

fn apply(id: &str, client: &mut Option<DiscordIpcClient>, current: &Option<(String, String, i64)>) {
    if id.is_empty() {
        if let Some(mut c) = client.take() {
            let _ = c.close();
        }
        return;
    }
    if client.is_none() {
        // Nothing to show yet: do not bother Discord until a game starts.
        if current.is_none() {
            return;
        }
        let mut c = DiscordIpcClient::new(id);
        if c.connect().is_err() {
            return; // Discord is not running; try again on the next tick.
        }
        *client = Some(c);
    }
    let Some(c) = client.as_mut() else { return };
    let result = match current {
        Some((title, platform, since)) => c.set_activity(
            activity::Activity::new()
                .details(title.as_str())
                .state(format!("on {platform}"))
                .timestamps(activity::Timestamps::new().start(*since))
                .assets(activity::Assets::new().large_image("nano").large_text("Nano")),
        ),
        None => c.clear_activity(),
    };
    if result.is_err() {
        // Discord closed: drop the connection and reconnect next time.
        *client = None;
    }
}
