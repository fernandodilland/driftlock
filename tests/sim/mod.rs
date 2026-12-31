//! Two devices that are not real, so what the clocks do is known exactly.

#![allow(dead_code, reason = "each test and example uses a part of it")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "all these numbers are small"
)]

use driftlock::{Clock, Control, Step};
use std::{f64::consts::TAU, time::Duration};

/// Two devices and how late the program sees their blocks.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// What the devices say, in frames per second.
    pub rates: [f64; 2],
    /// How much faster they are, in parts per million.
    pub ppm: [f64; 2],
    /// How much the first one goes up and down with the temperature, in parts per million, every 10 minutes.
    pub wander: f64,
    pub blocks: [u32; 2],
    /// If each block has any size from half to one and a half of that.
    pub is_variable: bool,
    /// How late a block is on average, in seconds, and up to how much more is one of each hundred.
    pub late: [f64; 2],
    /// The delay, in frames of the input, more than the two blocks.
    pub margin: f64,
    /// From when to look, and until when, in seconds.
    pub from: f64,
    pub until: f64,
    /// When a device stops, and for how long, in seconds.
    pub stops: [Option<(f64, f64)>; 2],
    pub seed: u64,
}

impl Default for Case {
    fn default() -> Self {
        Self {
            rates: [48_000.0, 48_000.0],
            ppm: [80.0, -60.0],
            wander: 0.0,
            blocks: [512, 480],
            is_variable: false,
            late: [0.0004, 0.004],
            margin: 480.0,
            from: 20.0,
            until: 120.0,
            stops: [None; 2],
            seed: 1,
        }
    }
}

/// What happened.
#[derive(Clone, Copy, Debug, Default)]
pub struct Found {
    /// The ratio against the real one, in parts per million: its mean, its standard deviation and the furthest.
    pub mean: f64,
    pub deviation: f64,
    pub worst: f64,
    /// From the shortest to the longest delay, and the last one, in frames of the input.
    pub moved: f64,
    pub delay: f64,
    /// How many times the queue did not have enough frames, and how many were skipped after the start.
    pub empty: u32,
    pub skipped: u64,
}

/// How to know the ratio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// With the clocks: this crate.
    Clocks,
    /// With how many frames the queue has, as is usual: a PI control over the mean of 8 blocks.
    Queue,
}

struct Random(u64);

impl Random {
    /// From 0 to 1, without the 1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn late(&mut self, [mean, peak]: [f64; 2]) -> f64 {
        let late = -mean * (1.0 - self.next()).ln();
        let is_peak = self.next() < 0.01;
        late + if is_peak { peak * self.next() } else { 0.0 }
    }
}

/// One block: when the program sees it, of which device it is, its frames, and when it really was.
type Block = (f64, usize, u32, f64);

impl Case {
    /// The first device is late by this many seconds because of the temperature, and how fast that changes.
    fn warm(&self, time: f64) -> (f64, f64) {
        let turn = TAU / 600.0;
        let most = self.wander * 1e-6;
        (
            most / turn * (1.0 - (turn * time).cos()),
            most * (turn * time).sin(),
        )
    }
}

fn blocks(case: &Case) -> Vec<Block> {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ case.seed.wrapping_mul(0xD6E8_FEB8_6659_FD93));
    let mut all = Vec::new();
    for device in [0, 1] {
        let rate = case.rates[device] * (1.0 + case.ppm[device] * 1e-6);
        let (mut frames, mut before) = (0.0, 0.0);
        loop {
            let block = f64::from(case.blocks[device]);
            let size = if case.is_variable {
                (block * (0.5 + random.next())).floor()
            } else {
                block
            };
            // A recorded block is there when its last frame is, and a block to play is asked for its first one.
            let time = if device == 0 {
                let ideal = (frames + size) / rate;
                1.0 + ideal + case.warm(ideal).0
            } else {
                1.0031 + frames / rate
            };
            if time > case.until {
                break;
            }
            frames += size;
            if case.stops[device].is_some_and(|(at, long)| (at..at + long).contains(&time)) {
                continue;
            }
            before = f64::max(before + 1e-6, time + random.late(case.late));
            all.push((before, device, size as u32, time));
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// Plays all, and gives each block to `heard`: when it is played, its frames, the ratio, and which frame of the input is the
/// first one.
pub fn play(case: &Case, by: By, mut heard: impl FnMut(f64, u32, f64, f64)) -> Found {
    let rate = |device: usize| case.rates[device] * (1.0 + case.ppm[device] * 1e-6);
    let nominal = case.rates[0] / case.rates[1];
    let largest = if case.is_variable { 1.5 } else { 1.0 };
    let target =
        (f64::from(case.blocks[0]) + f64::from(case.blocks[1]) * nominal) * largest + case.margin;
    let mut input = Clock::capture(case.rates[0]).unwrap();
    let mut output = Clock::playback(case.rates[1]).unwrap();
    let mut control = Control::new(case.rates[0], case.rates[1], target).unwrap();
    let mut usual = Usual::new(nominal, target);
    let mut recorded = None;
    // All the frames that were recorded, and when it was the last one.
    let (mut written, mut until) = (0.0, 0.0);
    let (mut queue, mut position) = (0_i64, 0.0_f64);
    let (mut ratios, mut delays) = (Vec::new(), Vec::new());
    let mut found = Found::default();
    for (now, device, frames, time) in blocks(case) {
        let is_looking = time > case.from;
        if device == 0 {
            queue += i64::from(frames);
            written += f64::from(frames);
            until = time;
            recorded = Some(input.tick(Duration::from_secs_f64(now), frames));
            continue;
        }
        let playing = output.tick(Duration::from_secs_f64(now), frames);
        let Some(recorded) = &recorded else { continue };
        let step = match by {
            By::Clocks => control.update(recorded, &playing, frames),
            By::Queue => usual.update(queue),
        };
        let Step::Play { skip, ratio } = step else {
            found.empty += u32::from(is_looking);
            continue;
        };
        queue -= skip as i64;
        assert!(queue >= 0, "those frames are not there");
        position += skip as f64;
        if is_looking {
            let real = rate(1) / rate(0) * (1.0 + case.warm(time - 1.0).1);
            ratios.push((ratio / real - 1.0) * 1e6);
            delays.push(written + (time - until) * rate(0) - position);
            found.skipped += skip;
        }
        heard(time, frames, ratio, position);
        let before = position.floor();
        position += f64::from(frames) / ratio;
        let mut needed = (position.floor() - before) as i64;
        if needed > queue {
            found.empty += u32::from(is_looking);
            position -= (needed - queue) as f64;
            needed = queue;
        }
        queue -= needed;
        control.took(needed as u32);
    }
    let count = ratios.len() as f64;
    found.mean = ratios.iter().sum::<f64>() / count;
    found.deviation = (ratios
        .iter()
        .map(|ratio| (ratio - found.mean).powi(2))
        .sum::<f64>()
        / count)
        .sqrt();
    found.worst = ratios
        .iter()
        .fold(0.0, |worst, ratio| worst.max(ratio.abs()));
    let (least, most) = delays
        .iter()
        .fold((f64::MAX, f64::MIN), |(least, most), &delay| {
            (least.min(delay), most.max(delay))
        });
    found.moved = most - least;
    found.delay = delays.last().copied().unwrap_or_default();
    found
}

struct Usual {
    target: f64,
    nominal: f64,
    now: f64,
    last: [f64; 8],
    at: usize,
    sum: f64,
    is_playing: bool,
}

impl Usual {
    fn new(nominal: f64, target: f64) -> Self {
        Self {
            target,
            nominal,
            now: nominal,
            last: [target; 8],
            at: 0,
            sum: 0.0,
            is_playing: false,
        }
    }

    fn update(&mut self, queue: i64) -> Step {
        self.is_playing |= queue as f64 >= self.target;
        if !self.is_playing {
            return Step::Wait;
        }
        let error = self.last.iter().sum::<f64>() / 8.0 / (2.0 * self.target) - 0.5;
        self.sum += error;
        // The best of 16 pairs of constants.
        let change = 0.003 * error + 0.000_001 * self.sum;
        self.now += 0.1 * (self.nominal * change.clamp(-0.2, 0.2).exp2() - self.now);
        self.last[self.at % 8] = queue as f64;
        self.at += 1;
        Step::Play {
            skip: 0,
            ratio: 1.0 / self.now,
        }
    }
}
