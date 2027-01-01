# Rust Game Development Richtlinien

1. **Entkopplung von Spiellogik & Engine**:
   - Halte die reine Spiellogik (Zustandsautomaten, Bewegung, Kollisionen, Punktestand) in der Crate `crates/sim` (`bandwurm_sim`). Sie darf weder Bevy noch andere Render- oder Window-Abhängigkeiten haben.
   - Die App ändert den Spielzustand nur über Befehle (`Command`) und liest ihn zum Zeichnen aus.
   - Verwende `src/` für Engine-Initialisierung, Event-Handling und Rendering.

2. **Feste Ticks und Delta-Time (`dt`)**:
   - Die Simulation läuft mit festen Ticks (60 pro Sekunde) und rechnet mit ganzen Zahlen, damit gleiche Befehle immer denselben Zustand ergeben. Sie verwendet kein `dt`.
   - Berechne alles außerhalb der Simulation (Kamera, Animationen, Effekte) zeitbasiert mit Delta-Time (`dt` in Sekunden) und niemals frameraten-abhängig.
   - Normalisiere diagonale Bewegungsvektoren vor der Skalierung mit der Geschwindigkeit.

3. **Fenster- und Vollbildmodus**:
   - Jedes Spiel muss sowohl im skalierbaren Fenstermodus als auch im Vollbildmodus (Toggle via `F11`) zuverlässig funktionieren.
   - Passe Spielfeldgrenzen und Layout dynamisch an die aktuelle Fenster- oder Bildschirmgröße an.

4. **Asset-Management & Fallbacks**:
   - Verwalte Ressourcen strukturiert unter `assets/audio/`, `assets/sprites/` und `assets/fonts/`.
   - Lade Assets beim Start oder in Ladezuständen – niemals pro Frame im Render-Loop – und stelle im Fehlerfall einen Graceful Fallback bereit.

5. **Headless-Tests & Code-Qualität**:
   - Teste Spiellogik headless mit `cargo test -p bandwurm_sim` ohne Grafiktreiber-Abhängigkeit.
   - Stelle sicher, dass `cargo fmt --all -- --check` und `cargo clippy --workspace --all-targets -- -D warnings` fehlerfrei durchlaufen.
