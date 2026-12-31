//! The clock of a device, from the times when its blocks arrive.

use crate::{Error, SQRT_2, angular, difference, is_possible};
use core::time::Duration;

/// If a block is this late or this early, in seconds, the device stopped, and the clock starts again.
const STOPPED: f64 = 0.1;

/// It also starts again if all the blocks are late, or early, by more than this. It is because some frames were lost.
const MOVED: f64 = 0.005;

/// For how many blocks in a row, and for how many seconds, to know that it is not the program that was late.
const IN_A_ROW: i32 = 16;
const FOR_SECONDS: f64 = 0.25;

/// The clock of one device: it finds how fast it goes, and when each frame was, from the times of its blocks.
///
/// Those times are never exact, because the program runs some time after the block is ready. It is one of these for each
/// device, in the thread or the function that receives its blocks.
#[derive(Clone, Debug)]
pub struct Clock {
    nominal: f64,
    is_capture: bool,
    /// All the frames of the blocks that there were.
    frames: u64,
    timing: Option<Timing>,
    /// Since it started, in seconds of the device.
    seconds: f64,
    /// How late or early the blocks usually are, in seconds.
    usual: f64,
    /// How many of the last blocks were very late, or very early if it is negative.
    in_a_row: i32,
    /// If the last block was very late, and it is not known yet if the next ones are waiting to arrive all together.
    is_behind: bool,
}

/// When was, or will be, each frame of a device.
///
/// It is small and [`Copy`], to send it to the thread of the other device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// The last block: the first frame that was not yet there, and when, in seconds.
    pub(crate) frame: u64,
    pub(crate) time: f64,
    /// The seconds of a frame until the next block, so that there are no jumps between one block and the next.
    pub(crate) step: f64,
    /// The seconds of a frame.
    period: f64,
}

impl Clock {
    /// For a device that records. `rate` is the one that it says that it has, in frames per second.
    ///
    /// # Errors
    ///
    /// If the rate is not possible.
    pub fn capture(rate: f64) -> Result<Self, Error> {
        Self::new(rate, true)
    }

    /// For a device that plays. `rate` is the one that it says that it has, in frames per second.
    ///
    /// # Errors
    ///
    /// If the rate is not possible.
    pub fn playback(rate: f64) -> Result<Self, Error> {
        Self::new(rate, false)
    }

    fn new(nominal: f64, is_capture: bool) -> Result<Self, Error> {
        if !is_possible(nominal) {
            return Err(Error::Rate);
        }
        Ok(Self {
            nominal,
            is_capture,
            frames: 0,
            timing: None,
            seconds: 0.0,
            usual: 0.0,
            in_a_row: 0,
            is_behind: false,
        })
    }

    /// Call it for each block, with the time and the frames that it has. They can be different in each block.
    ///
    /// `now` is the time since any moment, which has to be the same for the two devices. Read a clock that does not go back,
    /// such as `Instant`, before doing anything else. If the system says when the block was ready, that is better, but only
    /// if it is the same clock for the two devices.
    ///
    /// If the frames of a block cannot be put in the queue, because it is full, do not call it for that block.
    pub fn tick(&mut self, now: Duration, frames: u32) -> Timing {
        let now = now.as_secs_f64();
        let before = self.frames;
        self.frames += u64::from(frames);
        // What was recorded is already here, and what will be played is not.
        let frame = if self.is_capture { self.frames } else { before };
        let timing = match self.timing {
            Some(last) if last.frame == frame => last,
            Some(last) => self.next(last, now, frame),
            None => Timing {
                frame,
                time: now,
                step: 1.0 / self.nominal,
                period: 1.0 / self.nominal,
            },
        };
        self.timing = Some(timing);
        timing
    }

    fn next(&mut self, last: Timing, now: f64, frame: u64) -> Timing {
        let passed = difference(frame, last.frame);
        let time = last.time + passed * last.step;
        let error = now - time;
        // The device went on while the program was late. A block cannot arrive before it is ready, so the time was wrong.
        let is_behind = self.is_behind && error < -MOVED;
        self.is_behind = is_behind || error > STOPPED;
        if self.is_behind || error < -STOPPED || self.is_moved(error, passed) {
            self.seconds = 0.0;
            self.usual = 0.0;
            self.in_a_row = 0;
            return Timing {
                frame,
                time: now,
                step: last.period,
                period: last.period,
            };
        }
        self.seconds += passed / self.nominal;
        let error = self.without_the_very_late(error, passed);
        let angular = angular(self.nominal, self.seconds, passed);
        let (step, period) = correct(last.period, error, angular, passed);
        let possible = |step: f64, least: f64, most: f64| {
            step.clamp(least / self.nominal, most / self.nominal)
        };
        Timing {
            frame,
            time,
            step: possible(step, 0.5, 1.5),
            period: possible(period, 0.95, 1.05),
        }
    }

    /// If a block is late, the next ones are not. If frames were lost, all of them are.
    fn is_moved(&mut self, error: f64, passed: f64) -> bool {
        self.in_a_row = if error.abs() <= MOVED.max(2.0 * self.usual) {
            0
        } else if error > 0.0 {
            self.in_a_row.max(0) + 1
        } else {
            self.in_a_row.min(0) - 1
        };
        let blocks = self.in_a_row.abs();
        blocks >= IN_A_ROW && f64::from(blocks) * passed >= FOR_SECONDS * self.nominal
    }

    /// A block that is much later than usual says the same as one that is only late.
    fn without_the_very_late(&mut self, error: f64, passed: f64) -> f64 {
        // Before it counts as usual.
        let most = 2.0 * self.usual;
        let blocks = self.seconds * self.nominal / passed;
        self.usual += (error.abs() - self.usual) * (1.0 / (1.0 + blocks)).max(0.01);
        // At the start all the errors are large, because the rate is not known.
        if self.seconds > 1.0 {
            error.clamp(-most, most)
        } else {
            error
        }
    }
}

/// The second order loop of the paper of 2005, but by frame and not by block, so the blocks can have any size.
fn correct(period: f64, error: f64, angular: f64, passed: f64) -> (f64, f64) {
    let step = period + SQRT_2 * angular * error;
    (step, period + angular * angular * passed * error)
}

impl Timing {
    /// The frames per second that the device really has.
    #[must_use]
    pub const fn rate(&self) -> f64 {
        1.0 / self.period
    }

    /// Which frame is at a time, with decimals, counting from 0 all the frames of the blocks.
    #[must_use]
    pub fn frame_at(&self, time: Duration) -> f64 {
        self.since(0, time.as_secs_f64())
    }

    /// When is a frame.
    #[must_use]
    pub fn time_of(&self, frame: u64) -> Duration {
        let time = self.time + difference(frame, self.frame) * self.step;
        Duration::try_from_secs_f64(time.max(0.0)).unwrap_or(Duration::MAX)
    }

    /// How many frames there are at a time, from one of them.
    pub(crate) fn since(&self, frame: u64, time: f64) -> f64 {
        difference(self.frame, frame) + (time - self.time) / self.step
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    /// Against the program in C of the paper, with blocks that arrive late at random.
    #[test]
    fn program_of_the_paper() {
        let mut lines = include_str!("../tests/data/paper.txt")
            .lines()
            .filter(|line| !line.starts_with('#'));
        let mut numbers = || -> Option<Vec<f64>> {
            Some(
                lines
                    .next()?
                    .split(' ')
                    .map(|number| number.parse().unwrap())
                    .collect(),
            )
        };
        let [rate, block, bandwidth] = numbers().unwrap()[..] else {
            panic!()
        };
        let first = numbers().unwrap();
        let (mut time, mut step, mut period) = (first[0], 1.0 / rate, 1.0 / rate);
        let mut count = 0;
        while let Some(line) = numbers() {
            let [now, start, next] = line[..] else {
                panic!()
            };
            time += block * step;
            (step, period) = correct(
                period,
                now - time,
                core::f64::consts::TAU * bandwidth / rate,
                block,
            );
            assert!(
                (time - start).abs() < 1e-11 && (time + block * step - next).abs() < 1e-11,
                "{line:?}"
            );
            count += 1;
        }
        assert_eq!(count, 400);
    }

    /// How much passes of a delay that goes up and down, against the formula of the loop.
    #[test]
    fn response() {
        let (rate, block, bandwidth) = (48_000.0, 480.0, 0.5);
        let angular = core::f64::consts::TAU * bandwidth / rate;
        for frequency in [0.05, 0.2, 0.5, 1.0, 3.0, 20.0] {
            let turn = core::f64::consts::TAU * frequency * block / rate;
            let (mut time, mut step, mut period) = (0.0, 1.0 / rate, 1.0 / rate);
            let (mut real, mut imaginary) = (0.0, 0.0);
            let blocks = 40_000;
            for at in 1..=2 * blocks {
                let angle = turn * f64::from(at);
                time += block * step;
                let ideal = f64::from(at) * block / rate;
                if at > blocks {
                    real += (time - ideal) * angle.cos();
                    imaginary += (time - ideal) * angle.sin();
                }
                (step, period) = correct(period, ideal + 1e-3 * angle.sin() - time, angular, block);
            }
            let gain = real.hypot(imaginary) * 2.0 / f64::from(blocks) / 1e-3;
            // H(z) = (b z + c - b) / (z² + (b - 2) z + 1 + c - b)
            let (b, c) = (SQRT_2 * angular * block, (angular * block).powi(2));
            let up = (b * turn.cos() + c - b).hypot(b * turn.sin());
            let down = ((2.0 * turn).cos() + (b - 2.0) * turn.cos() + 1.0 + c - b)
                .hypot((2.0 * turn).sin() + (b - 2.0) * turn.sin());
            assert!(
                (gain - up / down).abs() < 2e-4,
                "{frequency} Hz: {gain} {}",
                up / down
            );
        }
    }

    /// How many times it starts again, with blocks of `frames`. Each part is how many blocks, and how late they are, in
    /// microseconds: first the ones that are even and then the odd ones.
    fn starts(frames: u32, parts: &[(usize, [i64; 2])]) -> usize {
        let mut clock = Clock::capture(48_000.0).unwrap();
        let late = parts
            .iter()
            .flat_map(|&(blocks, late)| (0..blocks).map(move |block| late[block % 2]));
        let mut now = 1_000_000_i64;
        let mut count = 0;
        for late in late {
            clock.tick(
                Duration::from_micros((now + late).try_into().unwrap()),
                frames,
            );
            now += i64::from(frames) * 1_000_000 / 48_000;
            if clock.seconds <= 0.0 {
                count += 1;
                assert!(clock.usual <= 0.0, "it forgets how late they were");
            }
        }
        // The first block is also a start.
        count - 1
    }

    /// Only if many blocks in a row, and for some time, are much later than usual, or all of them earlier.
    #[test]
    fn starts_again() {
        let (exact, late, early) = ([0; 2], [8_000; 2], [-8_000; 2]);
        // These are 8 ms before or after the middle.
        let network = [0, 16_000];
        for (frames, parts, times) in [
            (480, [(500, exact), (40, [3_000; 2])].as_slice(), 0),
            (480, &[(500, exact), (40, late)], 1),
            (480, &[(500, exact), (40, early)], 1),
            (480, &[(500, network), (40, [16_000; 2])], 0),
            (480, &[(500, network), (40, [40_000; 2])], 1),
            // A program that did not run for 0.1 s, with small blocks, and one with only a few large ones.
            (48, &[(5_000, exact), (100, late), (40, exact)], 0),
            (4_800, &[(50, exact), (8, late), (10, exact)], 0),
            // The ones that are late do not count for the ones that are early.
            (480, &[(500, exact), (12, early), (30, late)], 1),
            (480, &[(500, exact), (12, late), (30, early)], 1),
            // Some frames were lost, and then others. The ones that were late before it started again do not count.
            (480, &[(500, exact), (25, late), (30, [16_000; 2])], 1),
        ] {
            assert_eq!(starts(frames, parts), times, "{frames} {parts:?}");
        }
    }

    /// Between two blocks a frame does not last much more, or much less, even if a block is very late or very early.
    #[test]
    fn one_very_late() {
        for (late, most) in [(90_000, 1.5), (-9_000, 0.5)] {
            let mut clock = Clock::capture(48_000.0).unwrap();
            clock.tick(Duration::from_secs(1), 480);
            let now = Duration::from_micros((1_010_000_i64 + late).try_into().unwrap());
            let step = clock.tick(now, 480).step * 48_000.0;
            assert!((step - most).abs() < 1e-9, "{step}");
        }
    }

    /// After a stop, it still knows the rate that the device really has.
    #[test]
    fn knows_the_rate() {
        let mut clock = Clock::capture(48_000.0).unwrap();
        let mut rate = 0.0;
        for block in 0..6_000 {
            let stop = if block < 5_999 { 0 } else { 300_000 };
            let now = Duration::from_micros(1_000_000 + block * 9_999 + stop);
            rate = clock.tick(now, 480).rate();
        }
        assert!(
            clock.seconds <= 0.0 && (rate - 48_004.8).abs() < 0.1,
            "{rate}"
        );
    }
}
