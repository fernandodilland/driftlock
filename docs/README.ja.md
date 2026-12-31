# driftlock

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **日本語** · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

時計の進み方が違う二つのオーディオ機器を、ずれないように保ちます。リサンプラーに渡す正確な比率を求めます。

マイクとスピーカーは、どちらも毎秒 48,000 フレームということになっています。しかし、それぞれに自分の時計があり、一方が少し速く進みます。数分たつと、間にあるキューが空になるか、いっぱいになって、プツッという音がします。解決するには、ほぼ 1 の比率で、音声をずっと変換し続けます。このクレートは、ブロックが届いた時刻から、その比率を求めます。

## 使い方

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

（「それぞれの最大のブロックに、10 ミリ秒分を足したもの」、「マイクが 512 フレームを渡したとき。それをキューに入れ、これをスピーカーのスレッドに送る」、「スピーカーが 480 フレームを求めたとき」、「無音を再生する」、「キューから `skip` フレームを取り出し、使わずに捨てる。ほとんどいつも 0」、「この分をキューから取り出して変換する」という意味です）

`tick` が返す `Timing` は、小さな `Copy` の値です。`rubato` では、`FixedAsync::Output` を使い、相対比率の最大値に `Control::MOST` を指定してください。

メモリの確保も、待つことも、時刻の取得もしないので、オーディオのスレッドで使えます。`no_std` で、依存クレートはありません。

## キューを見るだけでは足りないのか

それがよくある方法です。キューにフレームが多すぎたら、少し速くします。しかし、その数はブロックごとに跳ね、プログラムがいつ動いたかにも左右されます。次は、8 ブロックの平均を使い、16 組の定数のうち最も良いものを選んだ制御と、このクレートとの比較です。二つの機器はシミュレーションで、進み方が 140 ppm（百万分率）違います。二分たった後の、100 秒間の結果です。

| | 比率の変動: キュー | driftlock | 遅延の動き: キュー | driftlock |
|---|--:|--:|--:|--:|
| ブロックが遅れない | 18.5 ppm | 0.0 ppm | 25 フレーム | 0 フレーム |
| 0.05 ms 遅れ、一部はさらに最大 0.5 ms | 18.5 ppm | 0.4 ppm | 25 フレーム | 1 フレーム |
| 0.4 ms 遅れ、一部はさらに最大 4 ms | 21.2 ppm | 3.0 ppm | 26 フレーム | 4 フレーム |
| 2 ms 遅れ、一部はさらに最大 10 ms | 24.6 ppm | 15.3 ppm | 115 フレーム | 22 フレーム |
| 44.1 kHz から 48 kHz へ、0.4 ms 遅れ | 13.2 ppm | 2.7 ppm | 43 フレーム | 4 フレーム |
| さまざまな大きさのブロック、0.4 ms 遅れ | 21.3 ppm | 3.3 ppm | 50 フレーム | 4 フレーム |

[devices.rs](../examples/devices.rs) の出力です。定数を変えれば、キューを見る方法でも比率の変動を小さくできますが、そうすると遅延の動きが大きくなります。その逆も同じです。

[rubato](https://crates.io/crates/rubato) を使い、ブロックが 0.01 ms 遅れるとき、1 kHz の純音のずれは 30 秒で 0.24 度です。純音以外の成分は、すべて純音より 80 dB 低くなります。

手法は Fons Adriaensen によるものです。[時刻の扱い](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf)（2005 年）と[制御](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf)（2012 年）です。

## このクレートがしないこと

- 音声の変換はせず、キューも持ちません。機器を開くこともしません。
- 落ち着くまでに数秒かかります。ブロックが 0.4 ms 遅れる場合、比率の誤差は、5 秒目以降で最大 134 ppm、10 秒目以降で最大 21 ppm です。
- キューがときどき空になるなら、遅延が短すぎます。このクレートが自分で遅延を変えることはありません。システムがいくつかのブロックをまとめて渡していることもあります。遅延を決めるときは、それらを一つのブロックとして数えてください。
- 二つの機器の時計のように、進み方が近い時計のためのものです。比率が 0.5% を超えて変わることはありません。
- 二つの機器の時刻は、同じ時計で測る必要があります。`cpal` では、二つのストリームのタイムスタンプの起点が同じとは限らないので、両方に `Instant` を使ってください。
- 一枚のサウンドカードの入力と出力のように、二つの機器が同じ時計を使っているなら、このクレートは必要ありません。

## テスト方法

- 時刻を追う制御ループを、Fons Adriaensen の論文の C プログラムと、数値を一つずつ比べました。六つの周波数をどれだけ通すかも、論文の式と比べました。
- 停止を含む一分間のシミュレーション 16 件を、Python のモデルと比べました。どのブロックの比率も、小数点以下 10 桁まで同じでした。
- シミュレーション上の機器では、本当の比率が分かっています。ブロックが遅れなければ、レートとサイズの 16 通りの組み合わせで、誤差は 0.01 ppm 未満でした。一日分のシミュレーションでも、遅延は変わりませんでした。
- 0.03 から 2 秒止まった機器は、半秒もかからずに、同じ遅延での再生に戻ります。
- プログラムが 0.11 から 0.9 秒遅れ、その間のブロックをまとめて受け取っても、その後の遅延と本来の値との差は 300 フレーム未満でした。別のシミュレーターによる 16 件のシミュレーションの結果です。

これらはすべて、シミュレーション上の機器での結果です。実際の機器ではまだ試していません。

## サポートする最小の Rust バージョン

Rust 1.88 です。依存クレートはありません。

## コントリビューション

バグ報告、アイデア、プルリクエストを歓迎します。まず [CONTRIBUTING.md](../CONTRIBUTING.md) をお読みください。質問には [Discussions](https://github.com/fernandodilland/driftlock/discussions) をご利用ください。

## ライセンス

[driftlock](https://github.com/fernandodilland/driftlock) は [MIT ライセンス](../LICENSE)の下で公開されています。Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).
