# Baseline-Screenshots des Originals

Erfasst am 2026-12-30 (Session-Zeitzone CET) am Original-Commit
`37b42e293d8c0d0b697ca0c9ff589d97c93f9269` (appVersion 14.2.1, Titel
"Metrolist Debug" da Debug-Build via `:desktopApp:run`).

## Capture-Bedingungen (für beide Screenshots identisch)

| Bedingung | Wert |
|---|---|
| Build | `./gradlew :desktopApp:assemble` → BUILD SUCCESSFUL; Start via `./gradlew :desktopApp:run` |
| Java | Temurin **25.0.5.1+2**, von Gradle automatisch nach `~/.gradle/jdks` geladen (Daemon-Toolchain gemäß `gradle/gradle-daemon-jvm.properties`); Client-JVM JDK 21 |
| Submodule | `metroproto` musste initialisiert werden (`git submodule update --init metroproto`), sonst schlug `:shared:compileKotlinDesktop` mit UNRESOLVED_IMPORT fehl |
| Profil | **Isoliert**: `XDG_CONFIG_HOME/DATA_HOME/STATE_HOME/CACHE_HOME` auf `/tmp/metro-baseline/{config,data,state,cache}` — keine echten Nutzerdaten berührt |
| Locale | `LANG/LC_ALL=en_US.UTF-8` (fest) |
| Session | **Anonym** (kein Cookie, `hasVisitorData=true`); Home-Inhalte laden erfolgreich (`Home browse status=200`) |
| Display | Native Wayland-Session, KDE Plasma; Fenstergröße wie vom Compositor vergeben (Capture 1331×965 px inkl. Dekoration) — **nicht** exakt 1280×800/1920×1080 (WAYland erlaubt keine Client-seitige Positionierung/Größe; xdotool/wmctrl nicht vorhanden) |
| Werkzeug | `spectacle -b -n -a` (aktives Fenster, Hintergrundmodus) |
| Theme | Dark (Systemdefault der Session) |

## Screenshots

| Datei | Screen | Besonderheit |
|---|---|---|
| `onboarding-welcome-dark-01.png` | Onboarding „Welcome to Metrolist" (Frischprofil) | Statischer Screen, gut als Referenz geeignet |
| `home-dark-anonymous-01.png` | **Home-Hauptbildschirm** nach Onboarding-Übersprung | Zeigt die Desktop-Navigation (Home/Library/History/Statistics/Together mit Icons), Top-Bar (Zurück/Vor/Refresh, Suche „Ctrl+K"), Chip-Reihe und „Speed dial"-Raster |
| `home-light-anonymous-01.png` | **Home-Hauptbildschirm in Light Mode** | Gleicher Screen wie der Dark-Capture, helles Theme; Theme ueber `themeMode=0` geseedet (siehe Hinweis unten) |

**Theme-Seeding (wichtig):** Enums werden im Original als **Ordinal-Int** gespeichert (`SettingEnums.kt`): `ThemeMode { LIGHT=0, DARK=1, AUTO=2, PURE_BLACK=3 }`. Der Light-Capture wurde mit `themeMode=0` in der isolierten `settings.properties` erzeugt; ein String-Seed wie `themeMode=LIGHT` ist ungueltig (Parse-Fehler, Fallback auf Default) und wird von der App beim Shutdown zum Ordinal normalisiert. Captures koennen danebengehen, wenn das App-Fenster nicht den Fokus hat (dann zeigt das Bild ein anderes Fenster) - solche Captures verwerfen und nicht committen.

Onboarding-Übersprung für `home-dark-anonymous-01.png`: in das isolierte
`settings.properties` wurde bei **gestoppter** App
`desktopOnboardingComplete=true` eingetragen (Schlüssel aus
`Settings.kt:1231`); die App übernahm den Wert und schrieb ihn beim
Beenden zurück. Wichtig: Der Eintrag muss bei gestoppter App erfolgen —
eine laufende Instanz überschreibt die Datei beim Shutdown aus ihrem
In-Memory-Stand.

## Bekannte Einschränkungen / Maskierungsbedarf für spätere Diffs

- **Dynamische Inhalte** in `home-dark-anonymous-01.png`: Speed-dial-Artwork
  (Live-Inhalte von YouTube, anonyme Session), Chip-Reihe und Sektionen
  können je nach Abruf variieren → für Vergleiche maskieren.
- Fenstergröße entspricht nicht den geforderten 1280×800/1920×1080.
- Light Mode ist seit 2026-12-30 erfasst (`home-light-anonymous-01.png`); Pure Black fehlt noch.
- Weitere Screens (Library, History, Statistics, Search, Player, Queue,
  Lyrics, Settings) sind noch nicht erfasst — Navigation dorthin erfordert
  Eingabe-Automation (xdotool/ydotool nicht installiert, Wayland).
- Vollbild-Captures (`spectacle -f`) wurden **verworfen**: Sie enthielten
  fremde Fensterinhalte anderer Sitzungen auf dem Desktop und dürfen nicht
  committet werden. Nur Active-Window-Captures werden abgelegt.
