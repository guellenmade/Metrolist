# ARCHITECTURE — Metrolist Rust/Slint Rewrite

Stand: Session 2026-12-29, Basis-Commit des Originals `37b42e293d8c0d0b697ca0c9ff589d97c93f9269` (appVersion 14.2.1).
Status: **Architektur-Definition + kompilierendes Skelett. Implementierung der Fachfunktionen hat nicht begonnen.**

## 1. Ziele und Constraints

- Eigenständige App in `rust-app/`: gesamte Anwendungslogik in Rust, UI in Slint (`.slint`).
- Zielsysteme: Linux x86_64, Linux ARM64, Windows x86_64, Windows ARM64.
- Kein Kotlin/JVM/WebView-Frontend/Tauri/Electron/Wrapper. Native Bibliotheken und FFI sind erlaubt (Dokumentationspflicht in `DEPENDENCIES.md`).
- GPLv3-Projekt: Lizenz- und Attribution-Hinweise vollständig erhalten (LICENSE, NOTICE-Dateien unter `composeResources/files/licenses/`).
- Feature-Parität mit dem Kotlin-Original für Linux/Windows; kein Redesign, keine neuen Features.

## 2. Crate-Grenzen (Workspace `rust-app/`)

| Crate | Vertrag (Scope) | Entsprechung im Original |
|---|---|---|
| `metrolist-core` | Plattformunabhaengige Domänenmodelle und gemeinsame Typen/Contracts | `shared/.../model/` (`YTItem`, `SongItem`, `RepeatMode`, `VideoType`, `Lyrics`-Modelle) |
| `metrolist-settings` | Typisierter Zugriff auf alle Preference-Keys, Persistenz an denselben Pfaden, verlustfreie Migration | `shared/.../settings/`, `constants/PreferenceKeys.kt`, `desktopMain/settings/PlatformSettings.desktop.kt` |
| `metrolist-db` | Lokale Persistenz (Library, History, Playlists, Queue-State, Statistics) inkl. Schema-Migrationen 36→73 | `shared/.../db/` (Room 3, `DATABASE_VERSION = 73`), `shared/schemas/*.json` |
| `metrolist-backup` | Backup/Restore (ZIP-Format v2) und Playlist-/Fremd-Importe, fixture-getestet | `shared/.../backup/`, `playlistimport/`, `*import/`, `desktopApp/.../backup/` |
| `metrolist-youtube` | InnerTube-Client-Contract (Trait) + anonyme Implementierung, Lyrics-Provider, Recognition | `shared/.../api/`, `youtube/`, `network/`, `auth/`, `recognition/` (Nutzung von InnerTubeX) |
| `metrolist-playback` | Player-Engine-Abstraktion, Queue, Sleep Timer, Crossfade, Equalizer, Downloads, Casting | `shared/.../playback/`, `equalizer/`, `cast/`, `desktopMain/playback/` (FFmpeg-Pipeline) |
| `metrolist-ui` | Slint-Theme (Material 3 Expressive) und alle Screens/Komponenten | `shared/.../ui/theme/`, `ui/screens/`, `ui/navigation/`, `desktopApp/.../ui/` |
| `metrolist-app` | Binary-Einstieg, Wiring, Fenster-Lebenszyklus | `desktopApp/.../Main.kt` |

Geplante Erweiterungen (noch nicht angelegt, Grenzen hiermit vordefiniert):

| Crate (geplant) | Vertrag |
|---|---|
| `metrolist-social` | Listen Together, Scrobbling, Discord Presence, Device Connect, Remote API/MCP |
| `metrolist-theme` | Material-Color-Utilities-Port (HCT/CAM16, Score, 9 Paletten-Stile, SPEC_2025), Pure-Black-Transformation, Legibility |
| `metrolist-platform` | OS-Integration: Tray, MPRIS/SMTC, Single Instance, URL-Schemes, Secret Stores (DPAPI/libsecret), Update-Client |
| `metrolist-localization` | Strings-Katalog (3166 Keys/50 Plurals/61 Locales), CLDR-Plural-Engine, BCP-47-Mapping |

## 3. Gemeinsame Verträge (Definitionsprinzipien)

1. **Traits statt Konkretionen**: Netzwerk (InnerTube), Playback-Engine, Secret Store, Lyrics-Provider und Cast-Sessions werden als Rust-Traits definiert, damit Tests Mocks/Fixtures nutzen können. Authentifizierte Funktionen werden ausschließlich mit Mocks/Fixtures getestet und als "nicht live verifiziert" markiert.
2. **Persistenz-Kompatibilität ist Vertrag**: Settings (`settings.properties`-Properties-Semantik, Blobs, Ordinal-Enums), Datenbank (Room-Schemas 36–73 als JSON, `PRAGMA user_version`, Identity-Hash), Backup-ZIP (Manifest v2, Limits, Validierung) und Secret-Store-Formate (DPAPI-Entropy `MetrolistDesktopSecretsV1`, libsecret-Attribute, `#metrolist-base64:`, `MLSK1`) müssen Bestandsdaten verlustfrei lesen.
3. **Wire-Kompatibilität ist Vertrag**: Listen-Together-Protobuf (aus `PortableMessageCodec.kt` + Hex-Testvektoren rekonstruiert), Device-Connect-Krypto (eigene HKDF-Variante, AAD-Format, SAS), Sendspin (Noise/CPace/FLAC), DLNA/Google-Cast/FCAST-Protokolle, Discord-Gateway-Presence, Remote-API/MCP.
4. **Pfad-Vertrag**: XDG-Base-Dirs auf Linux und Windows (`%USERPROFILE%\.config` etc. laut `docs/desktop.md`), Portable Mode (`portable.txt` → `.metrolist/`), dokumentierte `%LOCALAPPDATA%/Metrolist`-Ausnahmen (WebView2-Profil, Artwork-Cache-Fallback).
5. **Test-Isolation**: Tests nutzen temporaere XDG-Verzeichnisse und gemockte Secret Stores (Vorbild: Root-Build leitet `XDG_*` auf `build/test-data/<task>` um).
6. **Zeit**: Monotonic (`Instant`) vs. Wall-Clock (`SystemTime`) strikt trennen (Scrobble-Timestamps, Drift-Korrektur).

## 4. Kotlin→Rust-Mapping (Orientierung)

| Original (Kotlin) | Rust-Ziel |
|---|---|
| `StateFlow`/`mutableStateOf`-Singletons (`PlayerState`, `UiState`) | Tokio-Tasks + `watch`/`broadcast`-Channels, Slint-Property-Bindings |
| Koin-DI | explizites Wiring in `metrolist-app` (Constructor Injection) |
| Room + `JdbcSQLiteDriver` | `rusqlite` (bundled) + Migrationen aus `shared/schemas/*.json` |
| multiplatform-settings / `DesktopFileSettings` | eigener Properties-Parser + Atomare Writes |
| JavaCPP/FFmpeg-Pipeline | `ffmpeg-next` (System-FFmpeg) oder Symphonia + eigener Renderer — **Entscheidung offen** |
| JNA (DPAPI/libsecret/PipeWire/User32) | `windows`-Crate / `secret-service` (D-Bus) / `libloading` |
| Nucleus (Tray/MPRIS/SMTC/Wayland) | `tray-icon`/`ksni`, `zbus` (MPRIS), SMTC via `windows`-Crate — **Evaluierung offen** |
| Compose Material 3 Expressive | Slint-Theme-Crate nach `docs/inventory/theme.md` (Radien, Typografie, Abstände, Motion) |
| InnerTubeX (extern, Commit-gepinnt) | eigener InnerTube-Client in `metrolist-youtube` — **größter Einzelblock** |

## 5. Bekannte Architektur-Risiken (mit Beleg in `docs/inventory/`)

1. **InnerTubeX-Nachbau** (`youtube.md`): Endpunkte, Client-Konstanten, SAPISIDHASH, Cipher/NSIG, SABR stecken in der externen Library; Remote-Cipher-Konfig kommt aus `MetrolistGroup/faraday`.
2. **PoToken/BotGuard** (`youtube.md`, `desktop.md`): Original minted Tokens in versteckter WebView (WebView2/WebKitGTK). **Entschieden (Nutzer-Freigabe 2026-12-29):** Eine native Hilfs-WebView (wry/WebView2 unter Windows, WebKitGTK unter Linux) darf **ausschließlich für Login und PoToken-Minting** eingesetzt werden; die gesamte App-UI bleibt Slint. BotGuard-JavaScript wird von Google geladen und ausgeführt (keine eigenen JS-Dateien). Dies überschreibt die ursprünglichen WebView-/JS-Grenzen des Auftrags ausdrücklich und ist hiermit als verbindliche Architekturentscheidung dokumentiert. Offene Folgepunkte: genaue Crate-Wahl (wry vs. WebView2-COM vs. webkitgtk), Cookie-Übergabe an den InnerTube-Client, Windows-ARM64-Support der WebView2-Runtime.
3. **Material-Color-Utilities-Port** (`theme.md`): HCT/CAM16/Score/SPEC_2025 für Dynamic Color fehlt in Slint komplett.
4. **FFmpeg-Pipeline** (`playback.md`): 4500+ Zeilen Gapless/Seek/Automix-Logik; Rust-Engine-Wahl offen.
5. **Expressive-Look** (`theme.md`, `navigation.md`): MotionScheme, Shape-Morphing, Wavy-Progress, Shared-Element-Transitions, Predictive Back haben keine Slint-Entsprechung.
6. **Nucleus-Integration** (`desktop.md`): Tray/MPRIS/SMTC/Wayland-Window/Taskbar komplett neu.
7. **Sendspin/Device-Connect-Krypto** (`social.md`, `playback.md`): eigene Protokolle mit Krypto-Vektoren — aufwendig, aber testgetrieben portierbar.

## 6.CI

`.github/workflows/rust-ci.yml` (neu, nur diese Datei im Workflow-Verzeichnis geändert): fmt/clippy/test auf ubuntu-24.04; Release-Build + Test-Matrix auf ubuntu-24.04 (x86_64), ubuntu-24.04-arm (ARM64), windows-2025 (x86_64), windows-11-arm (ARM64). Trigger: Push/PR auf `feat/rust-rewrite` mit Pfadfilter `rust-app/**`.
