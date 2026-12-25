//! Sound effects: short sounds for moves and results, made in code rather than loaded from
//! files.
//!
//! Games raise a [`Cue`] with [`cue`] wherever something happens, with no access to the
//! speaker needed; the app collects the cues once a frame with [`take_cues`] and plays them
//! through its [`Speaker`] when sound is on.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::num::NonZero;
use std::sync::LazyLock;

use crate::stats::Outcome;

/// Samples per second of every sound.
const SAMPLE_RATE: u32 = 44_100;
/// [`SAMPLE_RATE`] for arithmetic in seconds.
const SAMPLE_RATE_F32: f32 = 44_100.0;

/// A moment that has a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// A piece, disc or stone placed on a board: a short wooden knock.
    Piece,
    /// A card moved or played: a short papery snap.
    Card,
    /// The player won: a rising chime.
    Win,
    /// The player lost: a falling pair of notes.
    Loss,
    /// A draw: two level notes.
    Draw,
}

impl Cue {
    /// Every cue, in the order of their bits.
    const ALL: [Self; 5] = [Self::Piece, Self::Card, Self::Win, Self::Loss, Self::Draw];

    /// The cue's bit in the pending set. `as u8` reads the variant's position (0 to 4).
    const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The cue's sound as mono samples between -1 and 1, made the first time it is asked
    /// for and kept for the rest of the run.
    ///
    /// `LazyLock` is like a module-level value computed on first use (Python's
    /// `functools.cache` on a function with no arguments).
    fn samples(self) -> &'static [f32] {
        static PIECE: LazyLock<Vec<f32>> = LazyLock::new(knock);
        static CARD: LazyLock<Vec<f32>> = LazyLock::new(snap);
        static WIN: LazyLock<Vec<f32>> =
            LazyLock::new(|| melody(&[523.25, 659.25, 783.99, 1046.5], 0.1));
        static LOSS: LazyLock<Vec<f32>> = LazyLock::new(|| melody(&[392.0, 311.13, 261.63], 0.16));
        static DRAW: LazyLock<Vec<f32>> = LazyLock::new(|| melody(&[440.0, 440.0], 0.14));
        match self {
            Self::Piece => &PIECE,
            Self::Card => &CARD,
            Self::Win => &WIN,
            Self::Loss => &LOSS,
            Self::Draw => &DRAW,
        }
    }
}

impl From<Outcome> for Cue {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Won => Self::Win,
            Outcome::Lost => Self::Loss,
            Outcome::Drawn => Self::Draw,
        }
    }
}

thread_local! {
    /// Cues raised since the app last collected them, one bit each, so a cue raised twice
    /// in a frame plays once. Thread-local: the UI runs on one thread, and each test has
    /// its own.
    static PENDING: Cell<u8> = const { Cell::new(0) };
}

/// Ask for `cue`'s sound to play at the end of this frame (if sound is on).
pub fn cue(cue: Cue) {
    PENDING.with(|pending| pending.set(pending.get() | cue.bit()));
}

/// Raise `cue` if `result` is a success, passing `result` on, so a move's sound plays only
/// when the move was accepted: `on_ok(game.move_cards(from, to), Cue::Card)`.
pub fn on_ok<T, E>(result: Result<T, E>, cue: Cue) -> Result<T, E> {
    if result.is_ok() {
        self::cue(cue);
    }
    result
}

/// Take the cues raised since the last call.
pub fn take_cues() -> impl Iterator<Item = Cue> {
    let bits = PENDING.with(|pending| pending.replace(0));
    Cue::ALL
        .into_iter()
        .filter(move |cue| bits & cue.bit() != 0)
}

/// Seconds since the start of a sound for sample `index`.
#[allow(clippy::cast_precision_loss)] // sounds are a few thousand samples, exact in f32
fn seconds_at(index: usize) -> f32 {
    index as f32 / SAMPLE_RATE_F32
}

/// Samples in `seconds` of sound.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // short, positive spans
fn sample_count(seconds: f32) -> usize {
    (seconds * SAMPLE_RATE_F32) as usize
}

/// A knock: a low tone with a quieter overtone, dying away within a few hundredths of a
/// second.
fn knock() -> Vec<f32> {
    (0..sample_count(0.07))
        .map(seconds_at)
        .map(|t| {
            let tone = (TAU * 330.0 * t).sin() + 0.5 * (TAU * 990.0 * t).sin();
            0.3 * tone * (-t * 60.0).exp()
        })
        .collect()
}

/// A snap: a burst of noise that dies away faster than the knock.
fn snap() -> Vec<f32> {
    // A xorshift generator: repeatable noise without a random-number crate.
    let mut state: u32 = 0x9E37_79B9;
    (0..sample_count(0.045))
        .map(seconds_at)
        .map(|t| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            // The top 24 bits as a fraction in 0..1, then moved to -1..1.
            #[allow(clippy::cast_precision_loss)] // 24 bits fit an f32 exactly
            let noise = (state >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
            0.25 * noise * (-t * 90.0).exp()
        })
        .collect()
}

/// `notes` (frequencies in hertz) one after another, each lasting `seconds`, with a soft
/// start so no note clicks and a fade so each rings out.
fn melody(notes: &[f32], seconds: f32) -> Vec<f32> {
    let per_note = sample_count(seconds);
    let mut samples = Vec::with_capacity(per_note * notes.len());
    for &frequency in notes {
        samples.extend((0..per_note).map(seconds_at).map(|t| {
            let attack = (t / 0.005).min(1.0);
            let tone = (TAU * frequency * t).sin() + 0.3 * (TAU * 2.0 * frequency * t).sin();
            0.2 * tone * attack * (-t * 12.0).exp()
        }));
    }
    samples
}

/// The computer's sound output, opened the first time a sound plays.
#[derive(Default)]
pub struct Speaker {
    device: Device,
}

/// Where the speaker stands with the sound device.
#[derive(Default)]
enum Device {
    /// Not tried yet.
    #[default]
    Unopened,
    /// Open: sounds play through its mixer. Dropping it closes the device.
    #[cfg_attr(test, allow(dead_code))] // tests never open the device
    Open(rodio::MixerDeviceSink),
    /// There is no sound device, or it would not open; sounds are skipped.
    Unavailable,
}

impl std::fmt::Debug for Speaker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = match self.device {
            Device::Unopened => "unopened",
            Device::Open(_) => "open",
            Device::Unavailable => "unavailable",
        };
        formatter
            .debug_struct("Speaker")
            .field("device", &state)
            .finish()
    }
}

impl Speaker {
    /// Play `cue`'s sound, mixed over any sound still playing. Does nothing when there is
    /// no sound device.
    pub fn play(&mut self, cue: Cue) {
        if matches!(self.device, Device::Unopened) {
            self.device = open_device();
        }
        if let Device::Open(sink) = &self.device {
            let mono = NonZero::<u16>::MIN;
            let rate = NonZero::new(SAMPLE_RATE).expect("the sample rate is not zero");
            sink.mixer()
                .add(rodio::static_buffer::StaticSamplesBuffer::new(
                    mono,
                    rate,
                    cue.samples(),
                ));
        }
    }
}

/// Open the default sound device.
#[cfg(not(test))]
fn open_device() -> Device {
    match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(mut sink) => {
            // Closing the device at exit is expected; rodio would otherwise say so.
            sink.log_on_drop(false);
            Device::Open(sink)
        }
        Err(_) => Device::Unavailable,
    }
}

/// Tests never touch the sound device.
#[cfg(test)]
fn open_device() -> Device {
    Device::Unavailable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_are_taken_once_each() {
        cue(Cue::Win);
        cue(Cue::Card);
        cue(Cue::Card);

        assert_eq!(take_cues().collect::<Vec<_>>(), [Cue::Card, Cue::Win]);
        assert_eq!(take_cues().count(), 0);
    }

    #[test]
    fn every_sound_is_short_and_within_range() {
        for cue in Cue::ALL {
            let samples = cue.samples();
            assert!(!samples.is_empty(), "{cue:?} makes a sound");
            assert!(
                samples.len() < sample_count(1.0),
                "{cue:?} lasts under a second"
            );
            assert!(
                samples.iter().all(|sample| sample.abs() <= 1.0),
                "{cue:?} does not clip"
            );
        }
    }

    #[test]
    fn results_have_their_own_sounds() {
        assert_eq!(Cue::from(Outcome::Won), Cue::Win);
        assert_eq!(Cue::from(Outcome::Lost), Cue::Loss);
        assert_eq!(Cue::from(Outcome::Drawn), Cue::Draw);
    }

    #[test]
    fn a_speaker_without_a_device_skips_sounds() {
        let mut speaker = Speaker::default();

        speaker.play(Cue::Piece);

        assert!(matches!(speaker.device, Device::Unavailable));
    }
}
