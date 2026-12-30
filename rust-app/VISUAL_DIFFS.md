# VISUAL_DIFFS — Visueller Vergleich Original vs. Rust-Version

Stand: 2026-12-30. **Status: Baseline-Erfassung inzwischen teilweise möglich und begonnen (2 Screenshots, siehe `docs/baseline/README.md`); Rust-seitige Vergleiche noch nicht möglich, da die Rust-UI noch nicht implementiert ist.**

## 1. Erfasste Baselines (Original)

Siehe **`docs/baseline/README.md`** für die vollständigen Capture-Bedingungen.
Kurzfassung:

- `docs/baseline/onboarding-welcome-dark-01.png` — Onboarding (Frischprofil, Dark)
- `docs/baseline/home-dark-anonymous-01.png` — Home-Hauptbildschirm mit Desktop-Navigation (Home/Library/History/Statistics/Together), Top-Bar und Speed-dial-Raster; anonyme Session, Onboarding via `desktopOnboardingComplete=true` im isolierten Profil übersprungen
- `docs/baseline/home-light-anonymous-01.png` — derselbe Home-Screen in **Light Mode** (`themeMode=0`, Enum-Ordinal; Details in `docs/baseline/README.md`)

Voraussetzungen, die gelöst werden mussten (dokumentiert in `MIGRATION.md`):
Java 25 via Gradle-Auto-Download (Temurin 25.0.5.1+2), Initialisierung des
`metroproto`-Submodules (sonst UNRESOLVED_IMPORT in `:shared:compileKotlinDesktop`),
isolierte XDG-Profile, `spectacle -b -n -a` für Active-Window-Captures unter KDE/Wayland.

## 2. Verbleibende Lücken gegenüber dem Soll aus dem Auftrag

| Soll | Ist | Maßnahme |
|---|---|---|
| Jede Route/jeder Screen | 2 Screens (Onboarding, Home) | weitere Screens erfassen; Navigation Requires Eingabe-Automation (xdotool/ydotool fehlen, Wayland) — ggf. Installation nach Rückfrage |
| 1280×800 und 1920×1080 | Capture 1331×965 (Compositor-vergeben) | Fenstergröße unter Wayland nicht client-seitig setzbar; ggf. XWayland-Fallback (`NUCLEUS_TAO_LINUX_RENDERER=x11` laut App-Log) + wmctrl prüfen |
| Light und Dark Mode | Dark + Light erfasst; Pure Black fehlt | Pure-Black-Capture nachholen (`themeMode=3`) |
| Feste Locale | en_US.UTF-8 gesetzt | erledigt |
| Reproduzierbare Testdaten | Frischprofil + anonymer Live-Content | Speed-dial-Artwork ist live/dynamisch → maskieren; ggf. geseedete Profile mit Fixture-Daten |
| Masken für dynamische Bereiche | dokumentiert in `docs/baseline/README.md` | Masken-Dateien bei ersten echten Diffs anlegen |
| Rust-seitige Gegenstücke | nicht vorhanden | nach UI-Implementierung erfassen und vergleichen |

Vollbild-Captures werden nicht abgelegt (fremde Fensterinhalte anderer
Sitzungen auf dem Desktop); nur Active-Window-Captures.

## 3. Geplante Methodik (Soll aus dem Auftrag)

1. Original-App starten: `./gradlew :desktopApp:run` (erfordert Java 25 ≥ 25.0.5.1 gemäß Root-`build.gradle.kts`) — seit 2026-12-30 erfüllt, siehe Abschnitt 1.
2. Für **jeden Screen und jede Route** Baseline-Screenshots bei **1280×800** und **1920×1080**, in **Light und Dark Mode** (inkl. Pure Black), mit **fester Locale** und **reproduzierbaren Testdaten** (Fixture-Daten statt Nutzerdaten).
3. Ablage unter `rust-app/docs/baseline/` — begonnen (2 Screenshots), siehe Abschnitt 1.
4. **Masken für dynamische Bereiche** definieren (Artwork-Bilder, Uhrzeit/Relative Zeitangaben, Netzwerkinhalte, Scrollpositionen, Mauszeiger, Fensterdekoration) sowie Masken für **reine Font-Raster-Unterschiede** (Compose/Skia vs. Slint-Text-Rendering).
5. Vergleich Original vs. Rust unter identischen Bedingungen (gleiche Fenstergröße, Locale, Theme, Testdaten); statische Abweichungen (Tabs, Navigation, Komponenten, Farben, Abstände, Icons, Layouts) müssen übereinstimmen und werden korrigiert.
6. Ablage der Vergleiche unter `rust-app/docs/visual-diffs/` (Verzeichnis noch nicht befüllt).

Zu vergleichende Screens/Routen (Mindestumfang aus `docs/inventory/navigation.md`): Home, Library, History, Statistics, Search, Listen Together, Album, Artist, AboutArtist, Playlist, Podcast, Browse/HomeSection, AutoPlaylist (top100/downloaded/cached/uploaded/liked), Settings-Overlay (alle Seiten), Player (Bottom/Fullscreen), Miniplayer, Queue-Pane, Lyrics-Pane, Login-/Token-Dialoge, About, Updates, Backup/Restore, Playlist-Import, Devtools.
