# driftlock

[English](../README.md) · **Español** · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

Mantiene juntos dos aparatos de audio cuyos relojes no van igual: da el factor exacto para un convertidor de frecuencia.

Un micrófono y una bocina dicen que tienen 48,000 cuadros por segundo, pero cada uno tiene su propio reloj y uno va un poco más
rápido. En unos minutos, la cola entre los dos se vacía o se llena, y se oye un chasquido. La solución es convertir el audio
siempre, con un factor que es casi 1. Esta librería dice cuál, a partir de las horas a las que llegan los bloques.

## Uso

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

(«El bloque más grande de cada uno, y 10 milisegundos más», «cuando el micrófono da 512 cuadros: ponlos en la cola y manda
esto al hilo de la bocina», «cuando la bocina pide 480 cuadros», «silencio», «saca `skip` cuadros de la cola y no los uses;
casi siempre es 0», y «saca estos de la cola y conviértelos»)

`Timing`, que es lo que da `tick`, es un valor chico y `Copy`. Con `rubato`, usa `FixedAsync::Output` y `Control::MOST` como el
mayor factor relativo.

No reserva memoria, no espera y no pide la hora, así que sirve en el hilo del audio. Es `no_std` y no tiene dependencias.

## ¿No basta con ver la cola?

Es lo que se hace siempre: si la cola tiene muchos cuadros, ir un poco más rápido. Pero ese número salta con cada bloque, y
depende de cuándo corrió el programa. Aquí está un control sobre el promedio de 8 bloques, con las mejores de 16 parejas de
constantes, contra esta librería. Los dos aparatos son simulados y se separan 140 partes por millón (ppm). Después de dos
minutos, durante 100 segundos:

| | El factor varía: cola | driftlock | El retraso se mueve: cola | driftlock |
|---|--:|--:|--:|--:|
| Los bloques no se atrasan | 18.5 ppm | 0.0 ppm | 25 cuadros | 0 cuadros |
| Atrasos de 0.05 ms, algunos hasta 0.5 ms más | 18.5 ppm | 0.4 ppm | 25 cuadros | 1 cuadro |
| Atrasos de 0.4 ms, algunos hasta 4 ms más | 21.2 ppm | 3.0 ppm | 26 cuadros | 4 cuadros |
| Atrasos de 2 ms, algunos hasta 10 ms más | 24.6 ppm | 15.3 ppm | 115 cuadros | 22 cuadros |
| De 44.1 a 48 kHz, atrasos de 0.4 ms | 13.2 ppm | 2.7 ppm | 43 cuadros | 4 cuadros |
| Bloques de cualquier tamaño, atrasos de 0.4 ms | 21.3 ppm | 3.3 ppm | 50 cuadros | 4 cuadros |

Es lo que imprime [devices.rs](../examples/devices.rs). Con otras constantes, la cola puede dar un factor que varía menos,
pero entonces el retraso se mueve más, o al revés.

Con [rubato](https://crates.io/crates/rubato) y bloques 0.01 ms tarde, un tono de 1 kHz se mueve 0.24 grados en 30
segundos, y lo que no es el tono queda 80 dB por debajo.

El método es de Fons Adriaensen: [el de las horas](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf) (2005) y [el del control](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf) (2012).

## Qué no hace

- No convierte el audio ni tiene una cola. Tampoco abre aparatos.
- Necesita unos segundos: con bloques 0.4 ms tarde, el factor falla hasta 134 ppm desde el segundo 5, y hasta 21 ppm
  desde el segundo 10.
- Si la cola se vacía de vez en cuando, el retraso es muy corto. Esta librería no lo cambia por su cuenta. Puede ser que el
  sistema dé varios bloques juntos: para el retraso, cuéntalos como uno solo.
- Es para relojes parecidos, como los de dos aparatos. El factor nunca cambia más de 0.5 %.
- Los dos aparatos necesitan el mismo reloj para las horas. En `cpal`, las horas de dos flujos pueden no tener el mismo origen,
  así que usa un `Instant` para los dos.
- Si los dos aparatos comparten reloj, como la entrada y la salida de una misma tarjeta de sonido, no la necesitas.

## Cómo se comprobó

- El lazo de las horas, contra el programa en C del artículo de Fons Adriaensen, número por número, y cuánto deja pasar en seis
  frecuencias, contra su fórmula.
- 16 simulaciones de un minuto con pausas, contra un modelo en Python: el mismo factor en cada bloque, a 10 decimales.
- En los aparatos simulados se conoce el factor real: con bloques que no se atrasan, lo encuentra con un error menor a
  0.01 ppm, en 16 pares de ritmos y tamaños. En un día simulado, el retraso queda igual.
- Un aparato que se detiene de 0.03 a 2 segundos vuelve a sonar con el mismo retraso en menos de medio segundo.
- Si el programa se atrasa de 0.11 a 0.9 segundos y luego recibe juntos todos esos bloques, desde ahí el retraso queda a menos
  de 300 cuadros de su lugar, en 16 simulaciones con otro simulador.

Estas pruebas son con aparatos simulados. No se ha probado con reales.

## Versión mínima de Rust

Rust 1.88. No tiene dependencias.

## Cómo contribuir

Los reportes de errores, las ideas y los pull requests son bienvenidos. Primero lee
[CONTRIBUTING.md](../CONTRIBUTING.md), y usa
[Discussions](https://github.com/fernandodilland/driftlock/discussions) para las preguntas.

## Licencia

[driftlock](https://github.com/fernandodilland/driftlock) se publica bajo la [licencia MIT](../LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).
