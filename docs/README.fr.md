# driftlock

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · **Français** · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![crates.io downloads](https://img.shields.io/crates/d/driftlock?style=social&logo=rust)](https://crates.io/crates/driftlock)
[![docs.rs](https://img.shields.io/docsrs/driftlock?style=social&logo=docsdotrs)](https://docs.rs/driftlock)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/driftlock/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/driftlock/actions/workflows/ci.yml)

Garde ensemble deux appareils audio dont les horloges ne vont pas à la même vitesse : il donne le rapport exact pour
un rééchantillonneur.

Un micro et un haut-parleur disent avoir 48 000 trames par seconde, mais chacun a sa propre horloge, et l'une est un
peu plus rapide. Au bout de quelques minutes, la file d'attente entre les deux est vide ou pleine, et on entend un
craquement. La solution est de convertir l'audio en permanence, avec un rapport qui vaut presque 1. Ce crate dit
lequel, d'après les instants où les blocs arrivent.

## Utilisation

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

(« Le plus grand bloc de chacun, et 10 millisecondes de plus », « quand le micro donne 512 trames : mettez-les dans
la file et envoyez ceci au thread du haut-parleur », « quand le haut-parleur demande 480 trames », « jouez du
silence », « retirez `skip` trames de la file et ne les utilisez pas ; c'est presque toujours 0 », et « retirez
celles-ci de la file et convertissez-les »)

`Timing`, ce que donne `tick`, est une petite valeur `Copy`. Avec `rubato`, utilisez `FixedAsync::Output`, et
`Control::MOST` comme plus grand rapport relatif.

Il n'alloue pas de mémoire, n'attend pas et ne demande pas l'heure : on peut donc l'utiliser dans le thread audio. Il
est `no_std` et n'a aucune dépendance.

## Ne suffit-il pas de regarder la file ?

C'est la méthode habituelle : si la file contient trop de trames, aller un peu plus vite. Mais ce nombre saute à
chaque bloc, et il dépend du moment où le programme s'est exécuté. Voici un contrôle sur la moyenne de 8 blocs, avec
la meilleure de 16 paires de constantes, face à ce crate. Les deux appareils sont simulés, avec un écart de
140 parties par million (ppm). Après deux minutes, pendant 100 secondes :

| | Le rapport varie : file | driftlock | La latence bouge : file | driftlock |
|---|--:|--:|--:|--:|
| Les blocs ne sont pas en retard | 18,5 ppm | 0,0 ppm | 25 trames | 0 trame |
| Retards de 0,05 ms, parfois jusqu'à 0,5 ms de plus | 18,5 ppm | 0,4 ppm | 25 trames | 1 trame |
| Retards de 0,4 ms, parfois jusqu'à 4 ms de plus | 21,2 ppm | 3,0 ppm | 26 trames | 4 trames |
| Retards de 2 ms, parfois jusqu'à 10 ms de plus | 24,6 ppm | 15,3 ppm | 115 trames | 22 trames |
| De 44,1 à 48 kHz, retards de 0,4 ms | 13,2 ppm | 2,7 ppm | 43 trames | 4 trames |
| Blocs de n'importe quelle taille, retards de 0,4 ms | 21,3 ppm | 3,3 ppm | 50 trames | 4 trames |

C'est la sortie de [devices.rs](../examples/devices.rs). Avec d'autres constantes, la file peut donner un rapport qui
varie moins, mais alors la latence bouge plus, ou l'inverse.

Avec [rubato](https://crates.io/crates/rubato) et des blocs en retard de 0,01 ms, un son pur de 1 kHz se décale de
0,24 degré en 30 secondes, et tout ce qui n'est pas ce son est 80 dB en dessous.

La méthode est de Fons Adriaensen : [celle des heures d'arrivée](https://kokkinizita.linuxaudio.org/papers/usingdll.pdf) (2005) et [celle du contrôle](https://kokkinizita.linuxaudio.org/papers/adapt-resamp.pdf) (2012).

## Ce qu'il ne fait pas

- Il ne convertit pas l'audio et n'a pas de file d'attente. Il n'ouvre pas non plus les appareils.
- Il lui faut quelques secondes : avec des blocs en retard de 0,4 ms, l'erreur du rapport va jusqu'à 134 ppm après
  5 secondes, et jusqu'à 21 ppm après 10 secondes.
- Si la file se vide de temps en temps, la latence est trop courte. Ce crate ne la change pas de lui-même. Il se peut
  que le système donne plusieurs blocs ensemble : pour la latence, comptez-les comme un seul.
- Il est fait pour des horloges proches, comme celles de deux appareils. Le rapport ne change jamais de plus de
  0,5 %.
- Les deux appareils ont besoin de la même horloge pour les instants. Dans `cpal`, les horodatages de deux flux n'ont
  pas forcément la même origine : utilisez donc un `Instant` pour les deux.
- Si les deux appareils partagent une horloge, comme l'entrée et la sortie d'une même carte son, vous n'en avez pas
  besoin.

## Comment il a été vérifié

- La boucle d'asservissement des instants, par rapport au programme en C de l'article de Fons Adriaensen, nombre par
  nombre, et ce qu'elle laisse passer à six fréquences, par rapport à sa formule.
- 16 simulations d'une minute avec des pauses, par rapport à un modèle en Python : le même rapport à chaque bloc, à
  10 décimales près.
- Avec les appareils simulés, on connaît le vrai rapport : avec des blocs qui ne sont pas en retard, il le trouve
  avec une erreur de moins de 0,01 ppm, pour 16 paires de fréquences et de tailles. Sur une journée simulée, la
  latence reste la même.
- Un appareil qui s'arrête de 0,03 à 2 secondes rejoue avec la même latence en moins d'une demi-seconde.
- Si le programme prend de 0,11 à 0,9 seconde de retard, puis reçoit tous ces blocs ensemble, la latence reste
  ensuite à moins de 300 trames de sa place, dans 16 simulations avec un autre simulateur.

Tout cela, c'est avec des appareils simulés. Il n'a pas été essayé avec de vrais appareils.

## Version minimale de Rust prise en charge

Rust 1.88. Il n'a aucune dépendance.

## Contribuer

Les signalements de bugs, les idées et les pull requests sont les bienvenus. Lisez d'abord
[CONTRIBUTING.md](../CONTRIBUTING.md), et utilisez les
[Discussions](https://github.com/fernandodilland/driftlock/discussions) pour vos questions.

## Licence

[driftlock](https://github.com/fernandodilland/driftlock) est distribué sous la [licence MIT](../LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).
