//! Two devices with clocks that are not the same, and blocks that arrive late.

#![allow(clippy::cast_precision_loss, reason = "all these numbers are small")]

mod sim;

use driftlock::{Clock, Control, Error, Step, Timing};
use proptest::prelude::*;
use sim::{By, Case, Found};
use std::time::Duration;

fn play(case: &Case) -> Found {
    sim::play(case, By::Clocks, |_, _, _, _| ())
}

/// If no block is late, all is exact.
#[test]
fn exact() {
    for blocks in [[512, 480], [441, 512], [1024, 64], [37, 1009]] {
        for rates in [
            [48_000.0, 48_000.0],
            [44_100.0, 48_000.0],
            [48_000.0, 44_100.0],
            [16_000.0, 96_000.0],
        ] {
            let case = Case {
                blocks,
                rates,
                late: [0.0; 2],
                from: 60.0,
                ..Case::default()
            };
            let found = play(&case);
            assert!(
                found.worst < 0.01 && found.moved < 0.01,
                "{case:?} {found:?}"
            );
            let blocks = f64::from(blocks[0]) + f64::from(blocks[1]) * rates[0] / rates[1];
            assert!(
                (found.delay - blocks - case.margin).abs() < 0.01,
                "{case:?} {found:?}"
            );
            assert_eq!((found.empty, found.skipped), (0, 0));
        }
    }
}

#[test]
fn late_blocks() {
    let usual = Case::default();
    let network = Case {
        late: [0.002, 0.01],
        margin: 1_440.0,
        ..usual
    };
    let quiet = Case {
        late: [0.000_05, 0.0005],
        ..usual
    };
    let other = Case {
        rates: [48_000.0, 44_100.0],
        blocks: [1024, 256],
        ..usual
    };
    let variable = Case {
        is_variable: true,
        ..usual
    };
    let far = Case {
        ppm: [-900.0, 900.0],
        ..usual
    };
    // The case, the most that the ratio can vary, in parts per million, and the most that the delay can move, in frames.
    for (case, deviation, moved) in [
        (usual, 6.0, 8.0),
        (network, 25.0, 40.0),
        (quiet, 1.0, 2.0),
        (other, 6.0, 8.0),
        (variable, 6.0, 9.0),
        (far, 6.0, 8.0),
    ] {
        for seed in 1..=4 {
            let case = Case { seed, ..case };
            let found = play(&case);
            // In 100 seconds there are 4.8 million frames. What it converted of more or less is in the delay.
            assert!(
                found.mean.abs() * 4.8 < found.moved + 2.0,
                "{case:?} {found:?}"
            );
            assert!(
                found.deviation < deviation && found.moved < moved,
                "{case:?} {found:?}"
            );
            assert_eq!((found.empty, found.skipped), (0, 0), "{case:?}");
        }
    }
}

/// It takes a few seconds to be near.
#[test]
fn start() {
    for (from, most) in [(5.0, 150.0), (10.0, 80.0)] {
        let mut worst = 0.0_f64;
        for seed in 1..=8 {
            let found = play(&Case {
                seed,
                from,
                until: from + 10.0,
                ..Case::default()
            });
            assert!(found.moved < 30.0 && found.empty == 0, "{found:?}");
            worst = worst.max(found.worst);
        }
        println!("from second {from}, at most {worst:.0} ppm");
        assert!(worst < most, "{worst}");
    }
}

/// The rate of a clock changes slowly with the temperature: here, 20 parts per million up and down every 10 minutes.
#[test]
fn temperature() {
    for late in [[0.0; 2], [0.0004, 0.004]] {
        let found = play(&Case {
            wander: 20.0,
            late,
            until: 1_300.0,
            ..Case::default()
        });
        assert!(
            found.worst < 25.0 && found.moved < 15.0 && found.empty == 0,
            "{found:?}"
        );
    }
}

/// A device stops for a moment, and soon after that it plays again with the same delay.
#[test]
fn stops() {
    for (long, soon) in [(0.03, 0.4), (0.09, 0.4), (0.3, 0.15), (2.0, 0.15)] {
        for device in [0, 1] {
            for from in [30.0 + long + soon, 60.0] {
                let mut stops = [None; 2];
                stops[device] = Some((30.0, long));
                let case = Case {
                    from,
                    stops,
                    ..Case::default()
                };
                let found = play(&case);
                let target = 512.0 + 480.0 + case.margin;
                assert_eq!((found.empty, found.skipped), (0, 0), "{case:?}");
                assert!((found.delay - target).abs() < 20.0, "{case:?} {found:?}");
                let most = if from > 50.0 { 10.0 } else { 100.0 };
                assert!(found.moved < most, "{case:?} {found:?}");
            }
        }
    }
}

/// While the first device does not record, there is nothing to play, and nothing is asked for.
#[test]
fn silence() {
    let mut input = Clock::capture(48_000.0).unwrap();
    let mut output = Clock::playback(48_000.0).unwrap();
    let mut control = Control::new(48_000.0, 48_000.0, 1_500.0).unwrap();
    let at = |block: u32| Duration::from_millis(10) * block;
    let mut recorded = input.tick(at(1), 480);
    let mut steps = Vec::new();
    for block in 2..400 {
        if !(100..300).contains(&block) {
            recorded = input.tick(at(block), 480);
        }
        let playing = output.tick(at(block), 480);
        let step = control.update(&recorded, &playing, 480);
        if let Step::Play { .. } = step {
            control.took(if (103..300).contains(&block) { 0 } else { 480 });
        }
        steps.push((block, step));
    }
    let waits: Vec<u32> = steps
        .iter()
        .filter(|(_, step)| *step == Step::Wait)
        .map(|&(block, _)| block)
        .collect();
    println!("{waits:?}");
    // Three blocks at the start, and after the stop, the time to have the delay again.
    assert!(waits.contains(&2) && !waits.contains(&5) && !waits.contains(&99));
    assert!((106..300).all(|block| waits.contains(&block)));
    assert!((305..400).all(|block| !waits.contains(&block)));
}

/// A day, where the smallest error that is added each time would be seen.
#[test]
fn a_day() {
    let found = play(&Case {
        blocks: [4096; 2],
        until: 86_400.0,
        ..Case::default()
    });
    assert!(
        found.moved < 40.0 && found.mean.abs() < 0.01 && found.empty == 0,
        "{found:?}"
    );
}

/// Each step, against the model in Python.
#[test]
fn model() {
    for text in [
        include_str!("data/steps-1.txt"),
        include_str!("data/steps-2.txt"),
    ] {
        steps(text);
    }
    if let Some(folder) = std::env::var_os("DRIFTLOCK_STEPS") {
        for file in std::fs::read_dir(folder).unwrap() {
            steps(&std::fs::read_to_string(file.unwrap().path()).unwrap());
        }
    }
}

fn steps(text: &str) {
    let mut lines = text.lines().skip(1);
    let start: Vec<f64> = lines
        .next()
        .unwrap()
        .split(' ')
        .map(|number| number.parse().unwrap())
        .collect();
    let mut input = Clock::capture(start[0]).unwrap();
    let mut output = Clock::playback(start[1]).unwrap();
    let mut control = Control::new(start[0], start[1], start[2]).unwrap();
    let mut recorded: Option<Timing> = None;
    let mut count = 0;
    for line in lines {
        let fields: Vec<&str> = line.split(' ').collect();
        let (seconds, nanos) = fields[1].split_once('.').unwrap();
        let now = Duration::new(seconds.parse().unwrap(), nanos.parse().unwrap());
        let frames = fields[2].parse().unwrap();
        if fields[0] == "c" {
            recorded = Some(input.tick(now, frames));
            continue;
        }
        let playing = output.tick(now, frames);
        let step = recorded.map(|recorded| control.update(&recorded, &playing, frames));
        match (step, &fields[3..]) {
            (None, ["none"]) | (Some(Step::Wait), ["w"]) => {}
            (Some(Step::Play { skip, ratio }), &[expected_skip, expected, took]) => {
                assert_eq!(skip, expected_skip.parse().unwrap(), "{line}");
                let expected: f64 = expected.parse().unwrap();
                assert!((ratio - expected).abs() < 1e-10, "{line} {ratio}");
                control.took(took.parse().unwrap());
            }
            other => panic!("{line} {other:?}"),
        }
        count += 1;
    }
    assert!(count > 400);
}

#[test]
fn when_is_each_frame() {
    let mut clock = Clock::playback(1_000.0).unwrap();
    // It really has 1,000.1 frames per second.
    let time = |frame: u64| Duration::from_secs_f64(5.0 + frame as f64 / 1_000.1);
    let mut last = clock.tick(time(0), 100);
    for block in 1..1_000 {
        let timing = clock.tick(time(block * 100), 100);
        // Where a block ends is where the next one starts.
        let (before, after) = (last.time_of(block * 100), timing.time_of(block * 100));
        assert!(before.abs_diff(after) < Duration::from_nanos(2));
        last = timing;
    }
    assert!((last.rate() - 1_000.1).abs() < 1e-3, "{}", last.rate());
    assert!((last.frame_at(time(99_950)) - 99_950.0).abs() < 1e-2);
    assert!(last.time_of(99_950).abs_diff(time(99_950)) < Duration::from_micros(10));
    assert_eq!(last.time_of(0).as_secs(), 5);
    // Its first frame was before the time 0.
    let mut capture = Clock::capture(1_000.0).unwrap();
    let first = capture.tick(Duration::from_secs(1), 5_000);
    assert_eq!(first.time_of(0), Duration::ZERO);
    assert!((first.frame_at(Duration::from_secs(1)) - 5_000.0).abs() < 1e-9);
}

/// After a pause the loop is wide again, so in six seconds the delay is the one that was asked for.
#[test]
fn after_a_pause() {
    for seed in 1..=10 {
        for long in [0.09, 0.3] {
            let case = Case {
                seed,
                stops: [Some((30.0, long)), None],
                from: 30.4 + long,
                until: 33.0 + long,
                ..Case::default()
            };
            let found = play(&case);
            let moved = found.delay - (512.0 + 480.0 + case.margin);
            assert!(moved.abs() < 12.0, "{seed} {long} {moved}");
        }
    }
}

/// The device that records stops for some blocks of 10 ms. It gives how many times it waits after that, and the shortest delay.
fn pause(blocks: u64) -> (u32, f64) {
    let mut input = Clock::capture(48_000.0).unwrap();
    let mut output = Clock::playback(48_000.0).unwrap();
    let mut control = Control::new(48_000.0, 48_000.0, 2_880.0).unwrap();
    let at = |block: u64, more| Duration::from_micros(1_000_000 + block * 10_000 + more);
    let mut recorded = input.tick(at(0, 0), 480);
    let (mut there, mut taken, mut waits, mut least) = (480, 0, 0, f64::INFINITY);
    for block in 1..700 {
        if !(300..300 + blocks).contains(&block) {
            recorded = input.tick(at(block, 0), 480);
            there += 480;
        }
        let playing = output.tick(at(block, 5_000), 480);
        // A block without frames has the same answer, also if it is the first one.
        let empty = control.clone().update(&recorded, &playing, 0);
        match control.update(&recorded, &playing, 480) {
            Step::Wait => {
                assert_eq!(empty, Step::Wait);
                waits += u32::from(block >= 300);
            }
            Step::Play { skip, .. } => {
                assert!(
                    matches!(empty, Step::Play { skip: same, ratio } if same == skip && (ratio - 1.0).abs() < 0.0051)
                );
                taken += skip + 480;
                control.took(480);
                assert!(taken <= there, "{block}");
            }
        }
        assert!(block >= 300 || (control.delay() - 2_880.0).abs() < 0.01);
        least = least.min(control.delay());
    }
    (waits, least)
}

/// There are still frames in the queue. If the delay is less than half of the one that was asked for, it waits until it is
/// the same again. If not, it goes on, and it says that it is shorter.
#[test]
fn short_pauses() {
    for (blocks, waits, least) in [
        (1, 0, 2_401.0),
        (2, 0, 1_921.0),
        (3, 0, 1_441.0),
        (4, 4, 2_810.0),
    ] {
        let found = pause(blocks);
        assert_eq!(found.0, waits, "{blocks} {found:?}");
        assert!((found.1 - least).abs() < 2.0, "{blocks} {found:?}");
    }
}

#[test]
fn not_possible() {
    for rate in [0.0, -1.0, 0.5, 1e9, f64::NAN, f64::INFINITY] {
        assert_eq!(Clock::capture(rate).unwrap_err(), Error::Rate);
        assert_eq!(Clock::playback(rate).unwrap_err(), Error::Rate);
        assert_eq!(
            Control::new(rate, 48_000.0, 500.0).unwrap_err(),
            Error::Rate
        );
        assert_eq!(
            Control::new(48_000.0, rate, 500.0).unwrap_err(),
            Error::Rate
        );
        assert_eq!(
            Control::new(48_000.0, 48_000.0, rate).unwrap_err(),
            Error::Delay
        );
    }
    assert!(Error::Rate.to_string().contains("rate") && Error::Delay.to_string().contains("delay"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    /// With any times and any sizes, the ratio is always one that a resampler accepts.
    #[test]
    fn any_times(blocks in proptest::collection::vec((0..4_u8, 0..3_000_000_u32, 0..5_000_u32, 0..6_000_u32), 1..200)) {
        let mut input = Clock::capture(44_100.0).unwrap();
        let mut output = Clock::playback(48_000.0).unwrap();
        let mut control = Control::new(44_100.0, 48_000.0, 1_000.0).unwrap();
        let mut now = Duration::from_secs(9);
        let mut recorded = input.tick(now, 0);
        for (kind, micros, frames, took) in blocks {
            // Sometimes the time does not move, or it goes back.
            match kind {
                0 => now = now.saturating_sub(Duration::from_micros(micros.into())),
                1 => {}
                _ => now += Duration::from_micros((micros / 100).into()),
            }
            recorded = input.tick(now, frames / 2);
            let playing = output.tick(now, frames);
            prop_assert!((playing.rate() / 48_000.0 - 1.0).abs() < 0.053);
            if let Step::Play { ratio, .. } = control.update(&recorded, &playing, frames) {
                let change = ratio / (48_000.0 / 44_100.0);
                prop_assert!((1.0 / Control::MOST - 1e-12..=Control::MOST + 1e-12).contains(&change), "{}", change);
                control.took(took);
            }
            prop_assert!(control.delay().is_finite());
        }
        let _ = recorded;
    }
}

/// The program stops for 0.3 seconds, and then receives all together the blocks of that time. The device did not stop, so its
/// frames are still where they were.
#[test]
fn all_the_late_blocks_together() {
    let mut clock = Clock::capture(48_000.0).unwrap();
    for block in 1..=2_000_u32 {
        let ready = f64::from(block) * 0.01;
        let now = if (1_000..=1_030).contains(&block) {
            10.3 + f64::from(block) * 1e-8
        } else {
            ready
        };
        let timing = clock.tick(Duration::from_secs_f64(now), 480);
        if !(1_000..1_030).contains(&block) {
            let frame = timing.frame_at(Duration::from_secs_f64(ready));
            assert!((frame - ready * 48_000.0).abs() < 48.0, "{block}: {frame}");
        }
    }
}
