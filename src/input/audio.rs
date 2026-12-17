//! Non-blocking rodio UI sound effects player (focus.wav, select.wav, back.wav).
//! Generates sine-wave beeps programmatically so no audio asset files are needed.

use gpui_kit::Global;
use rodio::{OutputStream, Sink};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A generated sine-wave tone source for rodio.
struct Tone {
    sample_rate: u32,
    frequency: f32,
    duration_secs: f32,
    position: f32,
}

impl Iterator for Tone {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let total_samples = (self.sample_rate as f32 * self.duration_secs) as usize;
        if self.position as usize >= total_samples {
            return None;
        }
        let t = self.position / self.sample_rate as f32;
        let sample = (2.0 * std::f32::consts::PI * self.frequency * t).sin() * 0.15;
        // Simple envelope: fade out over last 20% to avoid clicks
        let env = if t > self.duration_secs * 0.8 {
            (1.0 - (t - self.duration_secs * 0.8) / (self.duration_secs * 0.2)).max(0.0)
        } else {
            1.0
        };
        self.position += 1.0;
        Some(sample * env)
    }
}

impl rodio::Source for Tone {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs_f32(self.duration_secs))
    }
}

/// Global UI audio player. Plays short beeps for navigation and actions.
pub struct AudioPlayer {
    stream: Option<OutputStream>,
    sink: Option<Arc<Sink>>,
    enabled: Arc<AtomicBool>,
}

impl AudioPlayer {
    /// Create a new audio player. Always succeeds; if no audio device is
    /// available, all play methods become no-ops.
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => match Sink::try_new(&handle) {
                Ok(sink) => {
                    sink.set_volume(0.4);
                    Self {
                        stream: Some(stream),
                        sink: Some(Arc::new(sink)),
                        enabled: Arc::new(AtomicBool::new(true)),
                    }
                }
                Err(_) => Self {
                    stream: None,
                    sink: None,
                    enabled: Arc::new(AtomicBool::new(true)),
                },
            },
            Err(_) => Self {
                stream: None,
                sink: None,
                enabled: Arc::new(AtomicBool::new(true)),
            },
        }
    }

    /// Enable or disable all UI sounds.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Play a navigate beep (short, medium-high pitch). At most one per 40 ms, so held
    /// D-pad repeat does not pile up beeps.
    pub fn play_navigate(&self) {
        if !self.enabled.load(Ordering::Relaxed) || self.sink.is_none() {
            return;
        }
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        // Stored as ms since START plus one, so 0 means "never played".
        static LAST_TICK_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
        let last = LAST_TICK_MS.load(Ordering::Relaxed);
        if last != 0 && now.saturating_sub(last) < 40 {
            return;
        }
        LAST_TICK_MS.store(now, Ordering::Relaxed);
        let tone = Tone {
            sample_rate: 44100,
            frequency: 800.0,
            duration_secs: 0.08,
            position: 0.0,
        };
        let _ = self.sink.as_ref().unwrap().append(tone);
    }

    /// Play a select/confirm beep (longer, higher pitch).
    pub fn play_select(&self) {
        if !self.enabled.load(Ordering::Relaxed) || self.sink.is_none() {
            return;
        }
        let tone = Tone {
            sample_rate: 44100,
            frequency: 1200.0,
            duration_secs: 0.12,
            position: 0.0,
        };
        let _ = self.sink.as_ref().unwrap().append(tone);
    }

    /// Play a back/cancel beep (longer, lower pitch).
    pub fn play_back(&self) {
        if !self.enabled.load(Ordering::Relaxed) || self.sink.is_none() {
            return;
        }
        let tone = Tone {
            sample_rate: 44100,
            frequency: 400.0,
            duration_secs: 0.15,
            position: 0.0,
        };
        let _ = self.sink.as_ref().unwrap().append(tone);
    }

    /// Play the boot chime: a short ascending two-note arpeggio.
    pub fn play_boot(&self) {
        if !self.enabled.load(Ordering::Relaxed) || self.sink.is_none() {
            return;
        }
        for freq in [600.0, 900.0] {
            let tone = Tone {
                sample_rate: 44100,
                frequency: freq,
                duration_secs: 0.12,
                position: 0.0,
            };
            let _ = self.sink.as_ref().unwrap().append(tone);
        }
    }
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Global for AudioPlayer {}
