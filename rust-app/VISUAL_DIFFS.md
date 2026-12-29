# VISUAL_DIFFS — Visueller Vergleich Original vs. Rust-Version

Stand: Session 2026-12-29. **Status: Methodik definiert, aber keine Vergleiche möglich — Blocker dokumentiert (Stop-Condition). Es werden keine Baseline-Screenshots und keine Diff-Ergebnisse vorgetäuscht.**

## 1. Geplante Methodik (aus dem Auftrag, hier als Arbeitsgrundlage fixiert)

1. Original-App starten: `./gradlew :desktopApp:run` (erfordert Java 25 ≥ 25.0.5.1 gemäß Root-`build.gradle.kts`).
2. Für **jeden Screen und jede Route** Baseline-Screenshots bei **1280×800** und **1920×1080**, in **Light und Dark Mode** (inkl. Pure Black), mit **fester Locale** und **reproduzierbaren Testdaten** (Fixture-Daten statt Nutzerdaten).
3. Ablage unter `rust-app/docs/baseline/` (Verzeichnis noch nicht befüllt — siehe Blocker).
4. **Masken für dynamische Bereiche** definieren (Artwork-Bilder, Uhrzeit/Relative Zeitangaben, Netzwerkinhalte, Scrollpositionen, Mauszeiger, Fensterdekoration) sowie Masken für **reine Font-Raster-Unterschiede** (Compose/Skia vs. Slint-Text-Rendering).
5. Vergleich Original vs. Rust unter identischen Bedingungen (gleiche Fenstergröße, Locale, Theme, Testdaten); statische Abweichungen (Tabs, Navigation, Komponenten, Farben, Abstände, Icons, Layouts) müssen übereinstimmen und werden korrigiert.
6. Ablage der Vergleiche unter `rust-app/docs/visual-diffs/` (Verzeichnis noch nicht befüllt).

Zu vergleichende Screens/Routen (Mindestumfang aus `docs/inventory/navigation.md`): Home, Library, History, Statistics, Search, Listen Together, Album, Artist, AboutArtist, Playlist, Podcast, Browse/HomeSection, AutoPlaylist (top100/downloaded/cached/uploaded/liked), Settings-Overlay (alle Seiten), Player (Bottom/Fullscreen), Miniplayer, Queue-Pane, Lyrics-Pane, Login-/Token-Dialoge, About, Updates, Backup/Restore, Playlist-Import, Devtools.

## 2. Blocker (warum in dieser Session keine Screenshots entstanden)

| # | Blocker | Beleg |
|---|---|---|
| 1 | **Java 25 fehlt**: Original-Build verlangt `Runtime.version().feature() == 25 && >= 25.0.5.1` (CVE-2026-114938), `jvmToolchain(25)`, Daemon-Toolchain Temurin 25.0.5.1+2. Lokal vorhanden ist nur **Temurin JDK 21** (`~/.local/share/jdk-21`). Installation von JDK 25 = Systeminstallation außerhalb des Workspace → laut Auftrags-Stop-Conditions vorherige Rückfrage erforderlich. | `docs/inventory/tests.md` (Abschnitt Java-Version), `MIGRATION.md` §2 |
| 2 | **Werkzeug-Laufzeitbegrenzung**: 300 s pro Shell-Aufruf; Hintergrundprozesse überleben das Aufruf-Ende nicht (experimentell verifiziert). Der Erst-Build (Dependency-Downloads + Kompilierung von ~395.500 Zeilen Kotlin/Compose) und ein anschließender laufender App-Prozess für Screenshots sind damit in einer Session nicht abschließbar. | `MIGRATION.md` §2 |
| 3 | **Screenshot-Erfassung unter Wayland** ist zusätzlich zu klären (Portal/`grim`/`gnome-screenshot`-Verfügbarkeit nicht geprüft), sobald Punkt 1/2 gelöst ist. | offen |

## 3. Was stattdessen geliefert wurde

- Vollständige **Screen-/Routen-Inventur** mit exakten UI-Vorgaben (Icons, Selected-Icons, Strings, Reihenfolge, Sichtbarkeit, Overlay-Paradigma) in `docs/inventory/navigation.md` und `theme.md` — die Spezifikation, gegen die spätere Screenshot-Vergleiche prüfen müssen.
- Exakte **Theme-Werte** (Farben, Typografie-Skala, Shape-Radien, Abstände, Motion, Pure-Black-Transformation, Legibility-Schwellen) in `docs/inventory/theme.md` als statischer Vergleichsmaßstab (ersetzt vorerst keine Screenshot-Pflicht).
- Rust-Seite: kompilierendes Slint-Fenster (1280×800) als Startpunkt; **noch kein Original-Layout, daher nichts Vergleichbares**.

## 4. Bedingung zum Fortsetzen

Sobald (a) Java 25 verfügbar ist (nach Rückfrage/Freigabe) und (b) ein langlaufender Build-/Screenshot-Workflow möglich ist (z. B. interaktive Session oder CI-Runner mit Screenshot-Artefakten), ist Abschnitt 1 abzuarbeiten. Bis dahin gilt: **keine visuelle Parität behauptet, keine Diff-Ergebnisse erfunden**.
