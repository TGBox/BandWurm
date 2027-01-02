# BandWurm

![Version](https://img.shields.io/badge/version-0.14.1-blue?style=flat)

A factorio inspired factory building game.

## Framework

Dieses Spiel basiert auf **Bevy Engine (ECS, 2D & 3D)**.

## Steuerung & Features

- **WASD / Pfeiltasten:** Spielerfigur bewegen
- **Mausrad:** Zoomen
- **1 bis 9, 0 oder Mausklick:** Gebäude wählen, dieselbe Taste oder ESC legt es wieder weg
- **Linksklick:** Bauen, ohne Auswahl ein Gebäude öffnen und zum Beispiel sein Rezept wählen
- **Rechtsklick:** Gebäude abreißen oder Erz von Hand abbauen (gedrückt halten)
- **F:** Fertige Gegenstände aus einem Gebäude oder von einem Band nehmen
- **Klick auf einen Gegenstand im Inventar:** In die Hand nehmen, Linksklick legt ihn auf ein Band oder in ein Gebäude
- **R:** Gewähltes Gebäude drehen, ohne Auswahl das Gebäude unter der Maus
- **F11:** Vollbildmodus umschalten (Toggle zwischen Fenster- und Vollbildmodus)
- **T:** Forschung ansehen und auswählen
- **P:** Produktion der letzten Minute ansehen
- **M:** Ton aus- und einschalten
- **F1:** Steuerung anzeigen
- **F5 / F9:** Spiel speichern / laden
- **ESC:** Auswahl aufheben, ohne Auswahl das Menü öffnen (das Spiel steht dabei still)
- **Entkoppelte Spiellogik:** Die Simulation in `crates/sim` läuft ohne Bevy mit 60 festen Ticks pro Sekunde

Ziel des Spiels ist es, fünf Bandwurm-Kerne herzustellen. Dafür braucht es Strom, Forschungspakete und mehrere Technologien.

Alle fünf Minuten und beim Beenden speichert das Spiel automatisch. Die Spielstände liegen unter Windows in `%APPDATA%\BandWurm`, unter Linux in `~/.local/share/BandWurm`.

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

- Leistung der Förderbänder messen:

```bash
cargo run --release -p bandwurm_sim --example belt_benchmark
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

Die Datei `target/release/BandWurm.exe` läuft ohne weitere Dateien. Liegt daneben `assets/data/content.ron`, verwendet das Spiel diese Inhalte.

## Projektstruktur

```text
BandWurm/
├── assets/
│   ├── data/         # Gegenstände, Rezepte, Forschung und Baukosten (content.ron)
│   ├── audio/        # Sound-Effekte und Musik
│   ├── fonts/        # Schriftarten (.ttf, .otf)
│   └── sprites/      # Texturen und Sprites
├── crates/
│   └── sim/          # Deterministische Spiellogik ohne Bevy & Unit-Tests
├── src/
│   ├── main.rs            # Fenster, Schrift & Hilfetext
│   ├── simulation.rs      # Fester Takt & Befehle an die Simulation
│   ├── world_view.rs      # Boden, Gebäude, Spielfigur & Kamera
│   ├── build_menu.rs      # Werkzeug wählen, bauen, drehen & abreißen
│   ├── building_panel.rs  # Fenster mit Inhalt und Rezept eines Gebäudes
│   ├── content_loader.rs  # Spielinhalte laden & Fehler erklären
│   ├── game_menu.rs       # Menü, automatisches Speichern & Hinweise
│   ├── research_view.rs   # Forschung auswählen & Spielziel anzeigen
│   ├── save_files.rs      # Spielstände sicher schreiben & lesen
│   ├── item_view.rs       # Gegenstände auf Förderbändern und in Greifern
│   ├── inventory_view.rs  # Inventar der Spielfigur
│   ├── sounds.rs          # Im Code erzeugte Töne
│   ├── statistics_view.rs # Übersicht der Produktion
│   ├── tutorial.rs        # Erste Schritte & Steuerung
│   ├── ui.rs              # Gemeinsame Bausteine der Oberfläche
│   └── placeholder_art.rs # Im Code erzeugte Platzhalter-Texturen
├── Cargo.toml
└── README.md
```
