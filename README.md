# BandWurm

![Version](https://img.shields.io/badge/version-0.2.0-blue?style=flat)

A factorio inspired factory building game.

## Framework

Dieses Spiel basiert auf **Bevy Engine (ECS, 2D & 3D)**.

## Steuerung & Features

- **WASD / Pfeiltasten:** Spielerfigur bewegen
- **F11:** Vollbildmodus umschalten (Toggle zwischen Fenster- und Vollbildmodus)
- **ESC:** Spiel beenden
- **Entkoppelte Spiellogik:** Die Simulation in `crates/sim` läuft ohne Bevy mit 60 festen Ticks pro Sekunde

## Schnellstart

Voraussetzungen: [Rust & Cargo](https://rustup.rs/)

- Spiel starten:

```bash
cargo run
```

- Nur die Simulation testen (schnell, ohne Bevy):

```bash
cargo test -p bandwurm_sim
```

- Alle Tests ausführen:

```bash
cargo test --workspace
```

- Code formatieren & prüfen:

```bash
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
```

- Release-Build erstellen:

```bash
cargo build --release
```

## Projektstruktur

```text
BandWurm/
├── assets/
│   ├── audio/        # Sound-Effekte und Musik
│   ├── fonts/        # Schriftarten (.ttf, .otf)
│   └── sprites/      # Texturen und Sprites
├── crates/
│   └── sim/          # Deterministische Spiellogik ohne Bevy & Unit-Tests
├── src/
│   ├── main.rs       # Fenster, Kamera & Oberfläche
│   └── simulation.rs # Fester Takt, Eingabe & Darstellung der Simulation
├── Cargo.toml
└── README.md
```
