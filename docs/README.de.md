# driftlock

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · **Deutsch** · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

Hält zwei Audiogeräte im Gleichlauf, deren Uhren nicht gleich schnell gehen: Es liefert den exakten Faktor für
einen Resampler.

Ein Mikrofon und ein Lautsprecher sagen, dass sie 48.000 Frames pro Sekunde haben, aber jedes Gerät hat seine
eigene Uhr, und eine geht etwas schneller. Nach ein paar Minuten ist der Puffer zwischen ihnen leer oder voll,
und es knackt. Die Lösung ist, den Ton ständig umzurechnen, mit einem Faktor, der fast 1 ist. Dieses Crate sagt,
mit welchem, anhand der Zeiten, zu denen die Blöcke ankommen.

## Verwendung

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

(„Der größte Block jedes Geräts und 10 Millisekunden mehr“, „wenn das Mikrofon 512 Frames liefert: Lege sie in
den Puffer und schicke das hier an den Thread des Lautsprechers“, „wenn der Lautsprecher 480 Frames anfordert“,
„spiele Stille ab“, „nimm `skip` Frames aus dem Puffer und benutze sie nicht; es ist fast immer 0“ und „nimm
diese aus dem Puffer und rechne sie um“)

`Timing`, das Ergebnis von `tick`, ist ein kleiner Wert, der `Copy` ist. Mit `rubato` nimmst du
`FixedAsync::Output` und `Control::MOST` als größten relativen Faktor.

Es fordert keinen Speicher an, wartet nicht und fragt nicht nach der Uhrzeit, kann also im Audio-Thread benutzt
werden. Es ist `no_std` und hat keine Abhängigkeiten.

## Reicht es nicht, auf den Puffer zu schauen?

So macht man es üblicherweise: Sind zu viele Frames im Puffer, geht man etwas schneller. Aber diese Zahl springt
mit jedem Block, und sie hängt davon ab, wann das Programm lief. Zum Vergleich mit diesem Crate dient hier eine
Regelung über den Mittelwert von 8 Blöcken, mit dem besten von 16 Konstantenpaaren. Die zwei Geräte sind
simuliert und weichen um 140 Teile pro Million (ppm) voneinander ab. Gemessen wird nach zwei Minuten, 100
Sekunden lang:

| | Der Faktor schwankt: Puffer | driftlock | Die Verzögerung bewegt sich: Puffer | driftlock |
|---|--:|--:|--:|--:|
| Blöcke kommen nicht zu spät | 18,5 ppm | 0,0 ppm | 25 Frames | 0 Frames |
| 0,05 ms zu spät, manche bis zu 0,5 ms mehr | 18,5 ppm | 0,4 ppm | 25 Frames | 1 Frame |
| 0,4 ms zu spät, manche bis zu 4 ms mehr | 21,2 ppm | 3,0 ppm | 26 Frames | 4 Frames |
| 2 ms zu spät, manche bis zu 10 ms mehr | 24,6 ppm | 15,3 ppm | 115 Frames | 22 Frames |
| Von 44,1 auf 48 kHz, 0,4 ms zu spät | 13,2 ppm | 2,7 ppm | 43 Frames | 4 Frames |
| Blöcke beliebiger Größe, 0,4 ms zu spät | 21,3 ppm | 3,3 ppm | 50 Frames | 4 Frames |

Das ist die Ausgabe von [devices.rs](../examples/devices.rs). Mit anderen Konstanten kann der Puffer einen
Faktor liefern, der weniger schwankt, aber dann bewegt sich die Verzögerung mehr, oder umgekehrt.

Mit [rubato](https://crates.io/crates/rubato) und Blöcken, die 0,01 ms zu spät kommen, verschiebt sich ein Ton
von 1 kHz in 30 Sekunden um 0,24 Grad, und alles, was nicht zu diesem Ton gehört, liegt 80 dB darunter.

Das Verfahren stammt von Fons Adriaensen: [das für die Zeiten](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf) (2005) und [das für die Regelung](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf) (2012).

## Was es nicht macht

- Es rechnet den Ton nicht um und hat keinen Puffer. Geräte öffnet es auch nicht.
- Es braucht ein paar Sekunden: Bei Blöcken, die 0,4 ms zu spät kommen, liegt der Faktor ab Sekunde 5 um bis zu
  134 ppm daneben und ab Sekunde 10 um bis zu 21 ppm.
- Ist der Puffer ab und zu leer, ist die Verzögerung zu kurz. Dieses Crate ändert sie nicht von selbst. Es kann
  sein, dass das System mehrere Blöcke auf einmal liefert: Zähle sie für die Verzögerung als einen einzigen.
- Es ist für Uhren, die fast gleich gehen, wie die von zwei Geräten. Der Faktor ändert sich nie um mehr als
  0,5 %.
- Die Zeiten beider Geräte müssen von derselben Uhr stammen. In `cpal` haben die Zeitstempel zweier Streams
  womöglich nicht denselben Ursprung, also nimm für beide einen `Instant`.
- Haben die beiden Geräte eine gemeinsame Uhr, wie der Eingang und der Ausgang einer einzigen Soundkarte,
  brauchst du dieses Crate nicht.

## Wie es geprüft wurde

- Der Regelkreis für die Zeiten, gegen das C-Programm aus dem Artikel von Fons Adriaensen, Zahl für Zahl, und
  wie viel er bei sechs Frequenzen durchlässt, gegen dessen Formel.
- 16 Simulationen von einer Minute mit Pausen, gegen ein Modell in Python: derselbe Faktor in jedem Block, auf
  10 Nachkommastellen.
- Bei den simulierten Geräten ist der wahre Faktor bekannt: Kommen die Blöcke nicht zu spät, findet es ihn mit
  einem Fehler von weniger als 0,01 ppm, bei 16 Paaren von Abtastraten und Blockgrößen. Über einen simulierten
  Tag bleibt die Verzögerung gleich.
- Ein Gerät, das 0,03 bis 2 Sekunden stehen bleibt, spielt in weniger als einer halben Sekunde wieder mit
  derselben Verzögerung.
- Verspätet sich das Programm um 0,11 bis 0,9 Sekunden und bekommt dann alle diese Blöcke auf einmal, liegt die
  Verzögerung von da an weniger als 300 Frames neben ihrem Platz, in 16 Simulationen mit einem anderen
  Simulator.

Das alles gilt für simulierte Geräte. Mit echten wurde es nicht ausprobiert.

## Minimal unterstützte Rust-Version

Rust 1.88. Es hat keine Abhängigkeiten.

## Mitwirken

Fehlerberichte, Ideen und Pull Requests sind willkommen. Lies zuerst [CONTRIBUTING.md](../CONTRIBUTING.md) und
nutze die [Discussions](https://github.com/fernandodilland/driftlock/discussions) für Fragen.

## Lizenz

[driftlock](https://github.com/fernandodilland/driftlock) wird unter der [MIT-Lizenz](../LICENSE)
veröffentlicht. Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).
