# BandWurm

![Version](https://img.shields.io/badge/version-0.4.0-blue?style=flat)

A factorio inspired factory building game.

## Framework

Dieses Spiel basiert auf **Bevy Engine (ECS, 2D & 3D)**.

## Steuerung & Features

- **WASD / Pfeiltasten:** Spielerfigur bewegen
- **Mausrad:** Zoomen
- **1 bis 5:** Gebäude wählen, dieselbe Taste oder ESC legt es wieder weg
- **Linksklick / Rechtsklick:** Bauen / Abreißen (gedrückt halten für mehrere Felder)
- **R:** Gewähltes Gebäude drehen, ohne Auswahl das Gebäude unter der Maus
- **F11:** Vollbildmodus umschalten (Toggle zwischen Fenster- und Vollbildmodus)
- **ESC:** Auswahl aufheben, ohne Auswahl Spiel beenden
- **Entkoppelte Spiellogik:** Die Simulation in `crates/sim` läuft ohne Bevy mit 60 festen Ticks pro Sekunde

## Schnellstart

Voraussetzungen: [Rust & Cargo](https://rustup.rs/)

- Spiel starten:

```bash
cargo run
```

- Eine bestimmte Karte über ihren Startwert laden (er steht im Spiel oben links):

```bash
cargo run -- 1234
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
│   ├── main.rs            # Fenster, Schrift & Hilfetext
│   ├── simulation.rs      # Fester Takt & Befehle an die Simulation
│   ├── world_view.rs      # Boden, Gebäude, Spielfigur & Kamera
│   ├── build_menu.rs      # Gebäude wählen, bauen, drehen & abreißen
│   └── placeholder_art.rs # Im Code erzeugte Platzhalter-Texturen
├── Cargo.toml
└── README.md
```
