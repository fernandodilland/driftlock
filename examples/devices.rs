//! A microphone and a speaker whose clocks are 140 parts per million apart, for some minutes.
//!
//! It compares this crate with the usual way, which is to look at how full the queue is.

#![allow(clippy::pedantic, reason = "the simulator is of the tests")]

#[path = "../tests/sim/mod.rs"]
mod sim;

use sim::{By, Case, play};

fn main() {
    let usual = Case {
        from: 120.0,
        until: 220.0,
        ..Case::default()
    };
    let cases = [
        (
            "Blocks are not late",
            Case {
                late: [0.0; 2],
                ..usual
            },
        ),
        (
            "0.05 ms late, up to 0.5 more",
            Case {
                late: [0.000_05, 0.0005],
                ..usual
            },
        ),
        ("0.4 ms late, up to 4 more", usual),
        (
            "2 ms late, up to 10 more",
            Case {
                late: [0.002, 0.01],
                margin: 1_440.0,
                ..usual
            },
        ),
        (
            "From 44.1 to 48 kHz",
            Case {
                rates: [44_100.0, 48_000.0],
                ..usual
            },
        ),
        (
            "Blocks of any size",
            Case {
                is_variable: true,
                ..usual
            },
        ),
    ];
    println!(
        "{:<30}{:>26}{:>26}",
        "", "the ratio varies", "the delay moves"
    );
    println!(
        "{:<30}{:>13}{:>13}{:>13}{:>13}",
        "", "queue", "driftlock", "queue", "driftlock"
    );
    for (name, case) in cases {
        let [queue, clocks] = [By::Queue, By::Clocks].map(|by| {
            let all = [1, 2, 3].map(|seed| play(&Case { seed, ..case }, by, |_, _, _, _| ()));
            let mean = all.iter().map(|found| found.deviation).sum::<f64>() / 3.0;
            (
                mean,
                all.iter()
                    .fold(0.0, |most: f64, found| most.max(found.moved)),
            )
        });
        println!(
            "{name:<30}{:>9.1} ppm{:>9.1} ppm{:>6.0} frames{:>6.0} frames",
            queue.0, clocks.0, queue.1, clocks.1
        );
    }
}
