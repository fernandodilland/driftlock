# driftlock

**English** · [Español](docs/README.es.md) · [Português](docs/README.pt-BR.md) · [Français](docs/README.fr.md) · [Deutsch](docs/README.de.md) · [日本語](docs/README.ja.md) · [简体中文](docs/README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

Keeps two audio devices together when their clocks do not run the same: it gives the exact ratio for a resampler.

A microphone and a speaker say that they have 48,000 frames per second, but each one has its own clock, and one is a little
faster. After some minutes, the queue between them is empty or full, and there is a click. The solution is to convert the
audio all the time with a ratio that is almost 1. This crate says which one, from the times when the blocks arrive.

## Usage

```sh
cargo add driftlock rubato
```

```rust
let start = Instant::now();
let mut microphone = Clock::capture(48_000.0)?;
let mut speaker = Clock::playback(48_000.0)?;
// The largest block of each one, and 10 milliseconds more.
let mut control = Control::new(48_000.0, 48_000.0, 512.0 + 480.0 + 480.0)?;

// When the microphone gives 512 frames: put them in the queue, and send this to the thread of the speaker.
let recorded = microphone.tick(start.elapsed(), 512);

// When the speaker asks for 480 frames:
let playing = speaker.tick(start.elapsed(), 480);
match control.update(&recorded, &playing, 480) {
    Step::Wait => {} // Play silence.
    Step::Play { skip, ratio } => {
        // Take `skip` frames out of the queue, and do not use them. It is almost always 0.
        resampler.set_resample_ratio(ratio, false)?;
        let frames = resampler.input_frames_next();
        // Take these out of the queue, and convert them.
        control.took(frames as u32);
    }
}
```

`Timing`, which is what `tick` gives, is a small `Copy` value. With `rubato`, use `FixedAsync::Output` and `Control::MOST` as
the largest relative ratio.

It does not allocate memory, wait or ask for the time, so it can be used in the thread of the audio. It is `no_std` and has
no dependencies.

## Is it not enough to look at the queue?

That is the usual way: if the queue has too many frames, go a little faster. But that number jumps with each block, and it
depends on when the program ran. This is a control over the mean of 8 blocks, with the best of 16 pairs of constants, against
this crate. The two devices are simulated, and are 140 parts per million (ppm) apart. After two minutes, for 100 seconds:

| | The ratio varies: queue | driftlock | The delay moves: queue | driftlock |
|---|--:|--:|--:|--:|
| Blocks are not late | 18.5 ppm | 0.0 ppm | 25 frames | 0 frames |
| Late by 0.05 ms, some by up to 0.5 ms more | 18.5 ppm | 0.4 ppm | 25 frames | 1 frame |
| Late by 0.4 ms, some by up to 4 ms more | 21.2 ppm | 3.0 ppm | 26 frames | 4 frames |
| Late by 2 ms, some by up to 10 ms more | 24.6 ppm | 15.3 ppm | 115 frames | 22 frames |
| From 44.1 to 48 kHz, late by 0.4 ms | 13.2 ppm | 2.7 ppm | 43 frames | 4 frames |
| Blocks of any size, late by 0.4 ms | 21.3 ppm | 3.3 ppm | 50 frames | 4 frames |

It is the output of [devices.rs](examples/devices.rs). With other constants the queue can give a ratio that varies less, but
then the delay moves more, or the opposite.

With [rubato](https://crates.io/crates/rubato), and blocks late by 0.01 ms, a tone of 1 kHz moves by 0.24 degrees in 30
seconds, and all that is not the tone is 80 dB below it.

The method is by Fons Adriaensen: [the one of the times](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf) (2005) and [the one of the control](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf) (2012).

## What it does not do

- It does not convert the audio nor have a queue. It does not open devices either.
- It needs some seconds: with blocks late by 0.4 ms, the ratio is wrong by up to 134 ppm from second 5, and by up to 21 ppm
  from second 10.
- If the queue is empty from time to time, the delay is too short. This crate does not change it on its own. It can be that
  the system gives some blocks together: for the delay, count them as only one.
- It is for clocks that are close, such as the ones of two devices. The ratio never changes more than 0.5 %.
- The two devices need the same clock for the times. In `cpal`, the timestamps of two streams may not have the same origin,
  so use an `Instant` for the two.
- If the two devices share a clock, such as the input and the output of one sound card, you do not need this.

## How it was checked

- The loop of the times, against the C program of the paper of Fons Adriaensen, number by number, and how much it lets
  through at six frequencies, against its formula.
- 16 simulations of a minute with stops, against a model in Python: the same ratio in each block, to 10 decimals.
- In the simulated devices the real ratio is known: with blocks that are not late, it finds it with an error of less than
  0.01 ppm, for 16 pairs of rates and sizes. In a simulated day, the delay stays the same.
- A device that stops for 0.03 to 2 seconds plays again with the same delay in less than half a second.
- If the program is late by 0.11 to 0.9 seconds, and then receives all those blocks together, from then on the delay is less
  than 300 frames from its place, in 16 simulations with another simulator.

All of that is with simulated devices. It has not been tried with real ones.

## Minimum supported Rust version

Rust 1.88. It does not have dependencies.

## Contributing

Bug reports, ideas and pull requests are welcome. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first, and use
[Discussions](https://github.com/fernandodilland/driftlock/discussions) for questions.

## License

[driftlock](https://github.com/fernandodilland/driftlock) is released under the [MIT license](LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).
