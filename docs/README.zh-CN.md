# driftlock

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · **简体中文**

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

让两个时钟走得不一样快的音频设备保持同步：它为重采样器给出精确的比率。

麦克风和扬声器都说自己每秒有 48,000 帧，但它们各有各的时钟，其中一个会稍微快一点。几分钟后，两者之间的队列就会变空或变满，并发出“咔”的一声。解决办法是始终用一个几乎等于 1 的比率来转换音频。本 crate 根据各个音频块到达的时间，告诉你该用哪个比率。

## 用法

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

（“两边各自最大的块，再加 10 毫秒”，“当麦克风给出 512 帧时：把它们放进队列，并把这个发送给扬声器的线程”，“当扬声器要 480 帧时”，“播放静音”，“从队列中取出 `skip` 帧，不要使用它们；它几乎总是 0”，以及“从队列中取出这些帧，并进行转换”）

`Timing` 就是 `tick` 给出的结果，是一个很小的 `Copy` 值。使用 `rubato` 时，请选用 `FixedAsync::Output`，并把 `Control::MOST` 作为最大的相对比率。

它不分配内存，不等待，也不查询时间，所以可以在音频线程中使用。它支持 `no_std`，没有依赖项。

## 只看队列不够吗？

这是常见的做法：如果队列里的帧太多，就稍微快一点。但这个数字会随着每个块跳动，而且取决于程序是在什么时刻运行的。下面拿来与本 crate 比较的，是一个根据 8 个块的平均值进行控制的方法，用的是 16 对常数中最好的一对。两个设备是模拟的，彼此相差百万分之 140（ppm）。先运行两分钟，再观察 100 秒：

| | 比率的变化：队列 | driftlock | 延迟的变动：队列 | driftlock |
|---|--:|--:|--:|--:|
| 块不晚到 | 18.5 ppm | 0.0 ppm | 25 帧 | 0 帧 |
| 晚到 0.05 ms，有些最多再晚 0.5 ms | 18.5 ppm | 0.4 ppm | 25 帧 | 1 帧 |
| 晚到 0.4 ms，有些最多再晚 4 ms | 21.2 ppm | 3.0 ppm | 26 帧 | 4 帧 |
| 晚到 2 ms，有些最多再晚 10 ms | 24.6 ppm | 15.3 ppm | 115 帧 | 22 帧 |
| 从 44.1 到 48 kHz，晚到 0.4 ms | 13.2 ppm | 2.7 ppm | 43 帧 | 4 帧 |
| 任意大小的块，晚到 0.4 ms | 21.3 ppm | 3.3 ppm | 50 帧 | 4 帧 |

这是 [devices.rs](../examples/devices.rs) 的输出。换用其他常数时，队列也能给出变化更小的比率，但那样延迟的变动会更大，反过来也一样。

配合 [rubato](https://crates.io/crates/rubato) 使用，块晚到 0.01 ms 时，1 kHz 的纯音在 30 秒内移动 0.24 度，而纯音以外的所有成分都比它低 80 dB。

方法出自 Fons Adriaensen：[时间的处理](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf)（2005 年）和[控制](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf)（2012 年）。

## 它不做什么

- 它不转换音频，也没有队列。它也不打开设备。
- 它需要几秒钟：块晚到 0.4 ms 时，从第 5 秒起，比率的误差最多为 134 ppm，从第 10 秒起最多为 21 ppm。
- 如果队列时不时变空，说明延迟太短。本 crate 不会自行改变延迟。也可能是系统把几个块一起交了出来：设定延迟时，请把它们当作一个块。
- 它适用于快慢相近的时钟，例如两个设备的时钟。比率的变化绝不会超过 0.5%。
- 两个设备的时间必须来自同一个时钟。在 `cpal` 中，两个流的时间戳可能没有相同的起点，所以请用一个 `Instant` 为两者计时。
- 如果两个设备共用一个时钟，例如同一块声卡的输入和输出，你就不需要它。

## 它是如何检验的

- 处理时间的控制环路，与 Fons Adriaensen 论文中的 C 程序逐个数字对比；它在六个频率上能让多少信号通过，则与论文中的公式对比。
- 16 次带有停顿的一分钟模拟，与一个 Python 模型对比：每个块的比率都相同，精确到小数点后 10 位。
- 在模拟的设备中，真实的比率是已知的：块不晚到时，对于 16 组采样率和块大小，它求出的比率误差小于 0.01 ppm。在模拟的一整天里，延迟保持不变。
- 设备停顿 0.03 到 2 秒之后，会在不到半秒内以相同的延迟重新播放。
- 如果程序晚了 0.11 到 0.9 秒，然后一次收到所有这些块，那么从那时起，延迟与应有的位置相差不到 300 帧。这是用另一个模拟器做 16 次模拟的结果。

以上全都使用模拟的设备。它还没有在真实的设备上试过。

## 最低支持的 Rust 版本

Rust 1.88。它没有依赖项。

## 参与贡献

欢迎提交 bug 报告、想法和 pull request。请先阅读 [CONTRIBUTING.md](../CONTRIBUTING.md)，有问题请到 [Discussions](https://github.com/fernandodilland/driftlock/discussions) 提问。

## 许可证

[driftlock](https://github.com/fernandodilland/driftlock) 基于 [MIT 许可证](../LICENSE)发布。Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland)。
