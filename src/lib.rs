//! Keeps two audio devices together when their clocks do not run the same.
//!
//! A microphone and a speaker say that they have 48,000 frames per second, but each one has its own clock, and one is a
//! little faster. After some minutes, the queue between them is empty or full, and there is a click. The solution is to
//! convert the audio all the time with a ratio that is almost 1. This crate says which one, from the times when the blocks
//! arrive. The conversion is for a resampler, such as `rubato`.
//!
//! ```
//! use driftlock::{Clock, Control, Step};
//! use std::time::Instant;
//!
//! let start = Instant::now();
//! let mut microphone = Clock::capture(48_000.0)?;
//! let mut speaker = Clock::playback(48_000.0)?;
//! // The largest block of each one, and 10 milliseconds more.
//! let mut control = Control::new(48_000.0, 48_000.0, 512.0 + 480.0 + 480.0)?;
//!
//! // When the microphone gives 512 frames: put them in the queue, and send this to the thread of the speaker.
//! let recorded = microphone.tick(start.elapsed(), 512);
//!
//! // When the speaker asks for 480 frames:
//! let playing = speaker.tick(start.elapsed(), 480);
//! match control.update(&recorded, &playing, 480) {
//!     Step::Wait => {} // Play silence.
//!     Step::Play { skip, ratio } => {
//!         // Take `skip` frames out of the queue. Then give `ratio` to the resampler, and convert.
//!         let frames = 480; // The ones that the resampler took out of the queue.
//!         control.took(frames);
//!     }
//! }
//! # Ok::<_, driftlock::Error>(())
//! ```
//!
//! # The method
//!
//! It is the one of Fons Adriaensen, with two parts:
//!
//! - [`Clock`]: a block never arrives at its exact time, because the program runs some time after. A loop finds the times
//!   that a device with a constant rate would have. It is the one of [Using a DLL to filter time][time] (2005), but it
//!   accepts blocks of any size.
//! - [`Control`]: with the two clocks it is known how many frames were recorded and played at the same moment, with
//!   decimals. Another loop finds the ratio that keeps that difference the same. It is the one of [Controlling adaptive
//!   resampling][control] (2012).
//!
//! The usual way is to look at how many frames the queue has. That number jumps with each block, so the ratio does too.
//!
//! It does not allocate memory, wait or ask for the time, so it can be used in the thread of the audio. It does not need the
//! standard library.
//!
//! [time]: https://kokkinizita.linuxaudio.org/papers/usingdll.pdf
//! [control]: https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf
#![no_std]

mod clock;
mod control;

pub use clock::{Clock, Timing};
pub use control::{Control, Step};

use core::{
    f64::consts::{SQRT_2, TAU},
    fmt,
};

/// The bandwidth of the loops, in hertz, when they have settled.
const BANDWIDTH: f64 = 0.02;

/// A loop starts wide, to find its place fast, and closes with the time: it is this number divided by the seconds.
///
/// With it, the loop changes at each moment almost as much as a straight line that fits all that was seen until then.
const OPENING: f64 = 0.45;

/// The angular frequency of a loop for each frame, `seconds` after it started.
fn angular(rate: f64, seconds: f64, frames: f64) -> f64 {
    let bandwidth = BANDWIDTH.max(OPENING / seconds);
    // With more than this in one step it would not be stable.
    (TAU * bandwidth / rate).min(0.5 / frames)
}

/// `a - b`. They are close, so no frame is lost.
#[expect(
    clippy::cast_precision_loss,
    reason = "the difference is far from 2^52 frames"
)]
const fn difference(a: u64, b: u64) -> f64 {
    if a >= b {
        (a - b) as f64
    } else {
        -((b - a) as f64)
    }
}

/// Why a clock or a control cannot be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A rate that is not between 1 and 100 million frames per second.
    Rate,
    /// A delay that is not between 1 and 100 million frames.
    Delay,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rate => "the rate has to be from 1 to 100 million frames per second",
            Self::Delay => "the delay has to be from 1 to 100 million frames",
        })
    }
}

impl core::error::Error for Error {}

fn is_possible(number: f64) -> bool {
    (1.0..=1e8).contains(&number)
}
