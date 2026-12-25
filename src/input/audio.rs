//! Non-blocking rodio UI sound effects player.
//! The clips are lossless FLAC and embedded in the binary, so the portable exe needs no loose files.

use gpui_kit::Global;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Source};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Current sound: its id (for per-clip rate limiting), bytes, gain and minimum gap (ms, 0 = no limit).
macro_rules! clip {
    ($id:expr, $name:literal, $gain:expr, $gap:expr) => {
        ($id, include_bytes!(concat!("../../assets/sounds/", $name, ".flac")) as &'static [u8], $gain, $gap)
    };
}

/// Every UI clip, mapped to the action that plays it.
const NAVIGATE: (usize, &[u8], f32, u64) = clip!(0, "navigate", 2.2, 40);
const SELECT: (usize, &[u8], f32, u64) = clip!(1, "select", 1.2, 0);
const BACK: (usize, &[u8], f32, u64) = clip!(2, "back", 1.0, 0);
const TOGGLE_ON: (usize, &[u8], f32, u64) = clip!(3, "toggle_on", 1.2, 0);
const TOGGLE_OFF: (usize, &[u8], f32, u64) = clip!(4, "toggle_off", 1.2, 0);
const MODAL_OPEN: (usize, &[u8], f32, u64) = clip!(5, "modal_open", 1.5, 0);
const MODAL_CLOSE: (usize, &[u8], f32, u64) = clip!(6, "modal_close", 1.6, 0);
const SIDE_MENU_OPEN: (usize, &[u8], f32, u64) = clip!(7, "side_menu_open", 1.5, 0);
const SIDE_MENU_CLOSE: (usize, &[u8], f32, u64) = clip!(8, "side_menu_close", 1.4, 0);
const LAUNCH: (usize, &[u8], f32, u64) = clip!(9, "launch", 1.5, 0);
const TAB: (usize, &[u8], f32, u64) = clip!(10, "tab", 2.2, 50);
const TYPING: (usize, &[u8], f32, u64) = clip!(11, "typing", 1.6, 30);
const BOOT: (usize, &[u8], f32, u64) = clip!(12, "boot", 1.0, 0);

/// Global UI audio player. Plays short clips immediately on the mixer thread
/// so rapid D-pad navigation never queues up or lags behind.
pub struct AudioPlayer {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    enabled: Arc<AtomicBool>,
    /// True when an output device was opened and clips can actually be heard.
    available: bool,
}

impl AudioPlayer {
    /// Create a new audio player. Always succeeds; if no audio device is
    /// available, all play methods become no-ops.
    pub fn new() -> Self {
        // At boot the default output device can still be waking up, so try a few times
        // before giving up. A silent failure here used to leave the app mute for good.
        let mut opened = None;
        for attempt in 0..4 {
            if let Ok((stream, handle)) = OutputStream::try_default() {
                opened = Some((stream, handle));
                break;
            }
            if attempt < 3 {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        }
        match opened {
            Some((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
                enabled: Arc::new(AtomicBool::new(true)),
                available: true,
            },
            None => Self {
                _stream: None,
                handle: None,
                enabled: Arc::new(AtomicBool::new(true)),
                available: false,
            },
        }
    }

    /// Whether an audio output device is open. False means UI sounds are on but silent.
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// Enable or disable all UI sounds.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Decode and play one embedded clip immediately on the mixer thread (no queuing).
    /// `gap_ms` rate-limits repeats per clip so held D-pad or fast typing stays crisp.
    fn play(&self, clip: (usize, &'static [u8], f32, u64)) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        let Some(handle) = self.handle.as_ref() else { return };
        let (id, bytes, gain, gap_ms) = clip;
        if gap_ms > 0 {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            // Per-clip timestamp stored as ms since START plus one (0 = never played).
            static LAST_MS: [AtomicU64; 13] = [const { AtomicU64::new(0) }; 13];
            let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
            let slot = &LAST_MS[id];
            let last = slot.load(Ordering::Relaxed);
            if last != 0 && now.saturating_sub(last) < gap_ms {
                return;
            }
            slot.store(now, Ordering::Relaxed);
        }
        if let Ok(decoder) = Decoder::new(Cursor::new(bytes)) {
            let _ = handle.play_raw(decoder.amplify(gain).convert_samples());
        }
    }

    /// Focus moved between items (D-pad, stick, arrows, tab chips).
    pub fn play_navigate(&self) {
        self.play(NAVIGATE);
    }

    /// Confirm / activate the focused item.
    pub fn play_select(&self) {
        self.play(SELECT);
    }

    /// Go back or cancel.
    pub fn play_back(&self) {
        self.play(BACK);
    }

    /// A setting was switched; different clip for on and off.
    pub fn play_toggle(&self, on: bool) {
        self.play(if on { TOGGLE_ON } else { TOGGLE_OFF });
    }

    /// A dialog opened or closed.
    pub fn play_modal(&self, open: bool) {
        self.play(if open { MODAL_OPEN } else { MODAL_CLOSE });
    }

    /// The Quick Access side panel slid in or out.
    pub fn play_side_menu(&self, open: bool) {
        self.play(if open { SIDE_MENU_OPEN } else { SIDE_MENU_CLOSE });
    }

    /// A game is being launched.
    pub fn play_launch(&self) {
        self.play(LAUNCH);
    }

    /// Switched tabs, filters, shelves or pages.
    pub fn play_tab(&self) {
        self.play(TAB);
    }

    /// A key on the on-screen keyboard was pressed.
    pub fn play_typing(&self) {
        self.play(TYPING);
    }

    /// Startup chime.
    pub fn play_boot(&self) {
        self.play(BOOT);
    }
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Global for AudioPlayer {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_clip_decodes() {
        let clips = [
            NAVIGATE, SELECT, BACK, TOGGLE_ON, TOGGLE_OFF, MODAL_OPEN, MODAL_CLOSE, SIDE_MENU_OPEN,
            SIDE_MENU_CLOSE, LAUNCH, TAB, TYPING, BOOT,
        ];
        for (id, bytes, ..) in clips {
            let clip = Decoder::new(Cursor::new(bytes)).unwrap_or_else(|e| panic!("clip {id}: {e}"));
            let (rate, channels) = (clip.sample_rate(), clip.channels());
            assert_eq!(channels, 2, "clip {id}");
            let seconds = clip.count() as f32 / (rate * channels as u32) as f32;
            assert!((0.4..4.0).contains(&seconds), "clip {id} lasts {seconds}s");
        }
    }
}
