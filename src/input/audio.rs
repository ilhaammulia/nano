//! Non-blocking rodio UI sound effects player.
//! The WAV clips are embedded in the binary, so the portable exe needs no loose files.

use gpui_kit::Global;
use rodio::{Decoder, OutputStream, Sink, Source};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Current sound: its name, gain and minimum gap between repeats (ms, 0 = no limit).
macro_rules! clip {
    ($name:literal, $gain:expr, $gap:expr) => {
        (include_bytes!(concat!("../../assets/sounds/", $name, ".wav")) as &'static [u8], $gain, $gap)
    };
}

/// Every UI clip, mapped to the action that plays it.
const NAVIGATE: (&[u8], f32, u64) = clip!("navigate", 2.2, 45);
const SELECT: (&[u8], f32, u64) = clip!("select", 1.2, 0);
const BACK: (&[u8], f32, u64) = clip!("back", 1.0, 0);
const TOGGLE_ON: (&[u8], f32, u64) = clip!("toggle_on", 1.2, 0);
const TOGGLE_OFF: (&[u8], f32, u64) = clip!("toggle_off", 1.2, 0);
const MODAL_OPEN: (&[u8], f32, u64) = clip!("modal_open", 1.5, 0);
const MODAL_CLOSE: (&[u8], f32, u64) = clip!("modal_close", 1.6, 0);
const SIDE_MENU_OPEN: (&[u8], f32, u64) = clip!("side_menu_open", 1.5, 0);
const SIDE_MENU_CLOSE: (&[u8], f32, u64) = clip!("side_menu_close", 1.4, 0);
const LAUNCH: (&[u8], f32, u64) = clip!("launch", 1.5, 0);
const TAB: (&[u8], f32, u64) = clip!("tab", 2.2, 60);
const TYPING: (&[u8], f32, u64) = clip!("typing", 1.6, 35);
const BOOT: (&[u8], f32, u64) = clip!("boot", 1.0, 0);

/// Global UI audio player. Plays short clips for navigation and actions.
pub struct AudioPlayer {
    stream: Option<OutputStream>,
    sink: Option<Arc<Sink>>,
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
                if let Ok(sink) = Sink::try_new(&handle) {
                    sink.set_volume(1.0);
                    opened = Some((stream, sink));
                    break;
                }
            }
            if attempt < 3 {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        }
        match opened {
            Some((stream, sink)) => Self {
                stream: Some(stream),
                sink: Some(Arc::new(sink)),
                enabled: Arc::new(AtomicBool::new(true)),
                available: true,
            },
            None => Self {
                stream: None,
                sink: None,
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

    /// Decode and queue one embedded clip. `gap_ms` rate-limits repeats so held D-pad
    /// or fast typing does not pile up overlapping copies.
    fn play(&self, clip: (&'static [u8], f32, u64)) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        let Some(sink) = self.sink.as_ref() else { return };
        let (bytes, gain, gap_ms) = clip;
        if gap_ms > 0 {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            // Stored as ms since START plus one, so 0 means "never played".
            static LAST_MS: AtomicU64 = AtomicU64::new(0);
            let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
            let last = LAST_MS.load(Ordering::Relaxed);
            if last != 0 && now.saturating_sub(last) < gap_ms {
                return;
            }
            LAST_MS.store(now, Ordering::Relaxed);
        }
        if let Ok(decoder) = Decoder::new(Cursor::new(bytes)) {
            let _ = sink.append(decoder.amplify(gain));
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
