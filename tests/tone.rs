//! A tone goes from a device to the other through `rubato`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "all these numbers are small"
)]

mod sim;

use driftlock::Control;
use rubato::{
    Adjustable, Async, FixedAsync, Resampler, SincInterpolationParameters, SincInterpolationType,
    WindowFunction, audioadapter_buffers::direct::SequentialSliceOfVecs,
};
use sim::{By, Case};
use std::f64::consts::TAU;

/// How much its phase moves, in degrees, and how much there is that is not the tone.
fn phase(case: &Case) -> (f64, f64) {
    let rate = |device: usize| case.rates[device] * (1.0 + case.ppm[device] * 1e-6);
    let block = case.blocks[1] as usize;
    let parameters = SincInterpolationParameters {
        sinc_len: 128,
        f_cutoff: Some(0.95),
        interpolation: SincInterpolationType::Cubic,
        oversampling_factor: 256,
        window: WindowFunction::BlackmanHarris2,
    };
    let mut resampler = Async::<f64>::new_sinc(
        case.rates[1] / case.rates[0],
        Control::MOST,
        &parameters,
        block,
        1,
        FixedAsync::Output,
    )
    .unwrap();
    let tone = |frame: f64| (TAU * 1_000.0 * frame / rate(0)).sin();
    let mut taken = 0.0;
    let mut played = Vec::new();
    sim::play(case, By::Clocks, |time, _, ratio, position| {
        // A skip moves the input.
        if (position - taken).abs() > 2.0 {
            taken = position.floor();
        }
        resampler.set_resample_ratio(ratio, false).unwrap();
        let needed = resampler.input_frames_next();
        let input = vec![
            (0..needed)
                .map(|at| tone(taken + at as f64))
                .collect::<Vec<_>>(),
        ];
        taken += needed as f64;
        let input = SequentialSliceOfVecs::new(&input, 1, needed).unwrap();
        let output = resampler.process(&input, None).unwrap().take_data();
        if time > case.from {
            played.extend(
                output
                    .iter()
                    .enumerate()
                    .map(|(at, &sample)| (time + at as f64 / rate(1), sample)),
            );
        }
    });
    let mut phases: Vec<f64> = Vec::new();
    let mut rest = 0.0_f64;
    for second in played.chunks_exact(case.rates[1] as usize / 4) {
        let half = second.len() as f64 / 2.0;
        let sine: f64 = second
            .iter()
            .map(|(time, sample)| sample * (TAU * 1_000.0 * time).sin())
            .sum::<f64>()
            / half;
        let cosine: f64 = second
            .iter()
            .map(|(time, sample)| sample * (TAU * 1_000.0 * time).cos())
            .sum::<f64>()
            / half;
        phases.push(cosine.atan2(sine).to_degrees());
        let other: f64 = second
            .iter()
            .map(|(time, sample)| {
                (sample
                    - sine * (TAU * 1_000.0 * time).sin()
                    - cosine * (TAU * 1_000.0 * time).cos())
                .powi(2)
            })
            .sum();
        rest = rest.max((other / half).sqrt());
    }
    let first = phases[0];
    let turns = phases
        .iter()
        .map(|phase| (phase - first + 180.0).rem_euclid(360.0) - 180.0);
    let (least, most) = turns.fold((0.0_f64, 0.0_f64), |(least, most), phase| {
        (least.min(phase), most.max(phase))
    });
    println!(
        "{:?}: {:.3} degrees, {:.1} dB",
        case.late,
        most - least,
        20.0 * rest.log10()
    );
    (most - least, rest)
}

#[test]
fn tone() {
    let exact = Case {
        late: [0.0; 2],
        from: 40.0,
        until: 50.0,
        ..Case::default()
    };
    let (moved, rest) = phase(&exact);
    assert!(moved < 0.1 && rest < 1e-4, "{moved} {rest}");
    let quiet = Case {
        late: [0.000_01, 0.0001],
        from: 40.0,
        until: 70.0,
        ..Case::default()
    };
    let (moved, rest) = phase(&quiet);
    assert!(moved < 3.0 && rest < 1e-2, "{moved} {rest}");
}
