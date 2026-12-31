# driftlock

[English](../README.md) · [Español](README.es.md) · **Português** · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

Mantém juntos dois dispositivos de áudio cujos relógios não andam igual: dá o fator exato para um conversor de taxa
de amostragem.

Um microfone e um alto-falante dizem que têm 48.000 quadros por segundo, mas cada um tem o seu próprio relógio, e um
deles é um pouco mais rápido. Depois de alguns minutos, a fila entre os dois fica vazia ou cheia, e se ouve um
estalo. A solução é converter o áudio o tempo inteiro, com um fator que é quase 1. Este crate diz qual, a partir dos
instantes em que os blocos chegam.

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

(“O maior bloco de cada um, e mais 10 milissegundos”, “quando o microfone entrega 512 quadros: coloque-os na fila e
mande isto para a thread do alto-falante”, “quando o alto-falante pede 480 quadros”, “toque silêncio”, “tire `skip`
quadros da fila e não os use; quase sempre é 0”, e “tire estes da fila e converta-os”)

`Timing`, que é o que `tick` dá, é um valor pequeno e `Copy`. Com o `rubato`, use `FixedAsync::Output` e
`Control::MOST` como o maior fator relativo.

Ele não aloca memória, não espera e não pergunta a hora, então pode ser usado na thread do áudio. É `no_std` e não
tem dependências.

## Não basta olhar a fila?

É o jeito habitual: se a fila tem quadros demais, ir um pouco mais rápido. Mas esse número salta a cada bloco, e
depende de quando o programa rodou. Aqui está um controle sobre a média de 8 blocos, com o melhor de 16 pares de
constantes, contra este crate. Os dois dispositivos são simulados e diferem em 140 partes por milhão (ppm). Depois de
dois minutos, durante 100 segundos:

| | O fator varia: fila | driftlock | A latência muda: fila | driftlock |
|---|--:|--:|--:|--:|
| Os blocos não se atrasam | 18,5 ppm | 0,0 ppm | 25 quadros | 0 quadros |
| Atrasos de 0,05 ms, alguns com até 0,5 ms a mais | 18,5 ppm | 0,4 ppm | 25 quadros | 1 quadro |
| Atrasos de 0,4 ms, alguns com até 4 ms a mais | 21,2 ppm | 3,0 ppm | 26 quadros | 4 quadros |
| Atrasos de 2 ms, alguns com até 10 ms a mais | 24,6 ppm | 15,3 ppm | 115 quadros | 22 quadros |
| De 44,1 a 48 kHz, atrasos de 0,4 ms | 13,2 ppm | 2,7 ppm | 43 quadros | 4 quadros |
| Blocos de qualquer tamanho, atrasos de 0,4 ms | 21,3 ppm | 3,3 ppm | 50 quadros | 4 quadros |

É a saída de [devices.rs](../examples/devices.rs). Com outras constantes, a fila pode dar um fator que varia menos,
mas então a latência muda mais, ou o contrário.

Com o [rubato](https://crates.io/crates/rubato) e blocos atrasados em 0,01 ms, um tom de 1 kHz se desloca 0,24 grau
em 30 segundos, e o que não é o tom fica 80 dB abaixo dele.

O método é de Fons Adriaensen: [o dos horários](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf) (2005) e [o do controle](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf) (2012).

## O que ele não faz

- Ele não converte o áudio nem tem uma fila. Também não abre dispositivos.
- Ele precisa de alguns segundos: com blocos atrasados em 0,4 ms, o fator erra em até 134 ppm a partir dos
  5 segundos, e em até 21 ppm a partir dos 10 segundos.
- Se a fila fica vazia de vez em quando, a latência é curta demais. Este crate não a muda por conta própria. Pode ser
  que o sistema entregue alguns blocos juntos: para a latência, conte-os como um só.
- É para relógios parecidos, como os de dois dispositivos. O fator nunca muda mais de 0,5%.
- Os dois dispositivos precisam do mesmo relógio para medir os instantes. No `cpal`, as marcas de tempo de dois
  streams podem não ter a mesma origem, então use um `Instant` para os dois.
- Se os dois dispositivos compartilham um relógio, como a entrada e a saída de uma mesma placa de som, você não
  precisa dele.

## Como foi verificado

- A malha de controle dos instantes, contra o programa em C do artigo de Fons Adriaensen, número por número, e o
  quanto ela deixa passar em seis frequências, contra a sua fórmula.
- 16 simulações de um minuto com pausas, contra um modelo em Python: o mesmo fator em cada bloco, até 10 casas
  decimais.
- Nos dispositivos simulados se conhece o fator real: com blocos que não se atrasam, ele o encontra com um erro menor
  que 0,01 ppm, em 16 pares de taxas e tamanhos. Em um dia simulado, a latência continua a mesma.
- Um dispositivo que para de 0,03 a 2 segundos volta a tocar com a mesma latência em menos de meio segundo.
- Se o programa se atrasa de 0,11 a 0,9 segundo e depois recebe todos esses blocos juntos, a partir daí a latência
  fica a menos de 300 quadros do seu lugar, em 16 simulações com outro simulador.

Tudo isso é com dispositivos simulados. Ele não foi testado com dispositivos reais.

## Versão mínima de Rust suportada

Rust 1.88. Ele não tem dependências.

## Como contribuir

Relatos de bugs, ideias e pull requests são bem-vindos. Leia primeiro o
[CONTRIBUTING.md](../CONTRIBUTING.md) e use as
[Discussions](https://github.com/fernandodilland/driftlock/discussions) para perguntas.

## Licença

O [driftlock](https://github.com/fernandodilland/driftlock) é distribuído sob a [licença MIT](../LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).
