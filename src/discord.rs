//! Discord Rich Presence: shows "Playing <game>" on your Discord profile, or "Idling in Nano"
//! while Nano is open with no game running.
//!
//! A background thread owns the connection to the Discord app (so the UI never waits) and
//! reconnects by itself when Discord is started later. Nano's own Discord application is
//! built in ([`DEFAULT_APP_ID`]); players may point it at their own application instead
//! (free at https://discord.com/developers/applications). The application's name is what
//! shows after "Playing".

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

/// Nano's built-in Discord Application ID. It is public (it is not a secret) and is built in,
/// and a build can override it with the `NANO_DISCORD_APP_ID` environment variable.
pub const DEFAULT_APP_ID: &str = match option_env!("NANO_DISCORD_APP_ID") {
    Some(id) => id,
    None => "1582946253635977289",
};

/// Is `id` shaped like a Discord Application ID (a long number)?
pub fn valid_app_id(id: &str) -> bool {
    id.len() >= 15 && id.len() <= 22 && id.chars().all(|c| c.is_ascii_digit())
}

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
            let started = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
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
                        if client.is_some() {
                            continue;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                apply(&id, &started, &mut client, &current);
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

fn apply(id: &str, started: &i64, client: &mut Option<DiscordIpcClient>, current: &Option<(String, String, i64)>) {
    if id.is_empty() {
        if let Some(mut c) = client.take() {
            let _ = c.close();
        }
        return;
    }
    if client.is_none() {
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
                .state(format!("{} · via {}", platform_name(platform), emulator_name(platform)))
                .timestamps(activity::Timestamps::new().start(*since))
                .assets(
                    activity::Assets::new()
                        .large_image("nano")
                        .large_text(format!("{title} on Nano"))
                        .small_image("nano")
                        .small_text(format!("Playing on {}", platform_name(platform))),
                )
                .buttons(vec![activity::Button::new("Get Nano", "https://github.com/ilhaammulia/nano")]),
        ),
        // Nano is open but no game is running.
        None => c.set_activity(
            activity::Activity::new()
                .details("Idling in Nano")
                .state("Browsing the game library")
                .timestamps(activity::Timestamps::new().start(*started))
                .assets(activity::Assets::new().large_image("nano").large_text("Nano game launcher"))
                .buttons(vec![activity::Button::new("Get Nano", "https://github.com/ilhaammulia/nano")]),
        ),
    };
    if result.is_err() {
        // Discord closed: drop the connection and reconnect next time.
        *client = None;
    }
}

/// Full console name for a platform tag, so friends see "PlayStation 2", not "PS2".
fn platform_name(platform: &str) -> String {
    match platform.to_uppercase().as_str() {
        "PS2" => "PlayStation 2".into(),
        "PSP" => "PlayStation Portable".into(),
        "3DS" => "Nintendo 3DS".into(),
        _ => platform.to_string(),
    }
}

fn emulator_name(platform: &str) -> &'static str {
    match platform.to_uppercase().as_str() {
        "PS2" => "PCSX2",
        "PSP" => "PPSSPP",
        "3DS" => "Azahar",
        _ => "Nano",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_id_is_a_valid_application_id() {
        assert!(valid_app_id(DEFAULT_APP_ID));
    }

    #[test]
    fn platforms_read_naturally() {
        assert_eq!(platform_name("PSP"), "PlayStation Portable");
        assert_eq!(emulator_name("PS2"), "PCSX2");
    }
}
