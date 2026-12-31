//! How fast to convert, so that the delay between the two devices stays the same.

use crate::{Error, SQRT_2, Timing, angular, difference, is_possible};

/// How much faster is the filter of the error than the loop, so that it does not change how the loop moves.
const FILTER: f64 = 20.0;

/// Says how to convert from a device that records to one that plays, and when to wait or skip.
///
/// It is for the function that gives its blocks to the device that plays, which takes the frames from a queue and gives them
/// to a resampler.
#[derive(Clone, Debug)]
pub struct Control {
    /// Input frames for each output frame, if the two clocks were exact.
    nominal: f64,
    output: f64,
    target: f64,
    /// How many frames came out of the queue.
    taken: u64,
    /// How much more of the input than that is in what was played. It is a part of a frame.
    ahead: f64,
    is_playing: bool,
    /// Since it started to play, in seconds.
    seconds: f64,
    /// The error of the delay, after one and two filters.
    error: [f64; 2],
    /// What the clocks need, in input frames for each output frame, more than the nominal.
    correction: f64,
    now: f64,
}

/// What to do for one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Play silence, and do not take anything from the queue. There are not enough frames for the delay yet, or the device
    /// that records stopped.
    Wait,
    /// Convert.
    Play {
        /// Before that, take this many frames out of the queue, and do not use them. It is almost always 0, except the first
        /// time, or if a device stopped. They are always there.
        skip: u64,
        /// The output rate divided by the input rate, as `rubato` and others ask for it. It is always from the nominal one
        /// divided by [`Control::MOST`] to the nominal one multiplied by it.
        ratio: f64,
    },
}

impl Control {
    /// How much the ratio can change from the nominal one. The clocks of real devices are ten times closer than this.
    ///
    /// It is what `rubato` asks for as `max_resample_ratio_relative`.
    pub const MOST: f64 = 1.005;

    /// For two devices with these rates, in frames per second, and a delay in frames of the input.
    ///
    /// The delay is from when a frame is recorded until it goes into the resampler. It cannot be less than the largest block
    /// of the input, and the largest one of the output in frames of the input, together. To that, add how late a block can
    /// arrive: 10 milliseconds is usually enough. If the queue runs out of frames from time to time, it needs more. If the
    /// system gives some blocks together, count them as only one.
    ///
    /// # Errors
    ///
    /// If a rate or the delay are not possible.
    pub fn new(input: f64, output: f64, delay: f64) -> Result<Self, Error> {
        if !is_possible(input) || !is_possible(output) {
            return Err(Error::Rate);
        }
        if !is_possible(delay) {
            return Err(Error::Delay);
        }
        Ok(Self {
            nominal: input / output,
            output,
            target: delay,
            taken: 0,
            ahead: 0.0,
            is_playing: false,
            seconds: 0.0,
            error: [0.0; 2],
            correction: 0.0,
            now: input / output,
        })
    }

    /// Call it for each block that has to be played, which has `frames` frames, before taking anything from the queue.
    ///
    /// `input` is the last [`Timing`] of the device that records, whose frames have to be already in the queue, and `output`
    /// the one of this block.
    pub fn update(&mut self, input: &Timing, output: &Timing, frames: u32) -> Step {
        // The resampler takes whole frames, and what it plays goes little by little.
        self.ahead = self.ahead.clamp(-1.0, 1.0);
        let mut error = input.since(self.taken, output.time) - self.ahead - self.target;
        self.is_playing &= error >= -self.target / 2.0;
        if !self.is_playing && error < 0.0 {
            return Step::Wait;
        }
        let mut skip = 0;
        if !self.is_playing || error > self.target / 2.0 {
            skip = nearest(error);
            // The clock of the input goes on, but there are no more frames: the device stopped.
            if skip > input.frame.saturating_sub(self.taken) {
                self.is_playing = false;
                return Step::Wait;
            }
            self.taken += skip;
            error -= difference(skip, 0);
            self.error = [error; 2];
        }
        if !self.is_playing {
            self.is_playing = true;
            self.seconds = 0.0;
        }
        if frames > 0 {
            self.correct(error, f64::from(frames));
        }
        Step::Play {
            skip,
            ratio: 1.0 / self.now,
        }
    }

    /// The loop of the paper of 2012.
    fn correct(&mut self, error: f64, frames: f64) {
        self.seconds += frames / self.output;
        let angular = angular(self.output, self.seconds, frames);
        let speed = FILTER * angular * frames;
        let [first, second] = &mut self.error;
        *first += (error - *first) * speed / (1.0 + speed);
        *second += (*first - *second) * speed / (1.0 + speed);
        let error = *second;

        let (least, most) = (1.0 / Self::MOST - 1.0, Self::MOST - 1.0);
        let possible = |change: f64| change.clamp(least * self.nominal, most * self.nominal);
        self.correction = possible(self.correction + angular * angular * frames * error);
        self.now = self.nominal + possible(self.correction + SQRT_2 * angular * error);
        self.ahead += self.now * frames;
    }

    /// Call it after converting, with the frames that came out of the queue for this block.
    ///
    /// Do not count the ones of [`Step::Play::skip`], nor the silence that you had to put if the queue did not have enough.
    pub fn took(&mut self, frames: u32) {
        self.taken += u64::from(frames);
        self.ahead -= f64::from(frames);
    }

    /// The delay that there is now, in frames of the input.
    #[must_use]
    pub const fn delay(&self) -> f64 {
        self.target + self.error[1]
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is not negative, and `as` stops at the most"
)]
const fn nearest(frames: f64) -> u64 {
    (frames + 0.5) as u64
}
