# DEPENDENCIES — Rust-Abhängigkeiten des Rewrites

Stand: Session 2026-12-29. Pflicht laut Auftrag: Jede native Bibliothek/FFI und jede neue Abhängigkeit mit **Zweck, Pflegezustand, Zielplattformen und GPLv3-Kompatibilität** dokumentieren.

## 1. Aktuell eingebundene Abhängigkeiten (Workspace-Skelett)

| Paket | Version | Zweck | Lizenz | Plattformen | GPLv3-kompatibel | Pflegezustand |
|---|---|---|---|---|---|---|
| `slint` | 1.19.1 | UI-Toolkit (Runtime, winit-Backend, Software-Renderer) | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` — wir nutzen die **GPL-3.0-only**-Option | Linux x86_64/ARM64, Windows x86_64/ARM64, macOS | **Ja** (GPL-3.0-only-Option) | Aktiv gepflegt (Releases 2026) |
| `slint-build` | 1.19.1 | Compile-Zeit: `.slint`→Rust-Codegenerierung | wie `slint` | alle | **Ja** | Aktiv gepflegt |
| `rusqlite` | 0.44 (Feature `bundled`) | SQLite-Zugriff für DB-Crate (Versions-Gate, spätere Migrationen); gebündeltes SQLite, kein System-SQLite nötig | MIT | alle vier | **Ja** | Aktiv gepflegt |
| `serde` | 1.x (derive) | Serialisierung der Backup-/Settings-Modelle | MIT OR Apache-2.0 | alle vier | **Ja** | Aktiv gepflegt |
| `serde_json` | 1.0.157 | JSON-Parsing von `backup.json`/`settings.json` | MIT OR Apache-2.0 | alle vier | **Ja** | Aktiv gepflegt |
| `zip` | 7.3.0 | ZIP-Container für Backups (Lesen mit Limits); Achtung: der Reader kollabiert doppelte Namen intern — Duplikat-Erkennung erfolgt daher über einen eigenen Central-Directory-Scan in `archive.rs` | MIT | alle vier | **Ja** | Aktiv gepflegt |
| `ureq` | 3.6.1 (Workspace-Eintrag `3.5`) | Blocking-HTTP-Transport für den InnerTube-Client (`UreqTransport` implementiert `HttpTransport` in `youtube/src/transport_ureq.rs`); Default-Features rustls (ring) + gzip. **Entscheidung gegen `reqwest`** (2027-01-01): Das `HttpTransport`-Trait ist synchron — ureq passt ohne Async-Runtime-Baum (reqwest/blocking zieht tokio mit), kleinerer Dep-Tree, schnellere Builds; reqwest bleibt Kandidat für WebSocket (Abschnitt 2) | MIT/Apache-2.0 | alle vier | **Ja** | Aktiv gepflegt |
| `secret-service` | 4.0.0 (`default-features = false`, Feature `rt-async-io-crypto-rust`) | Linux-`SecretStore` (`SecretServiceStore` in `settings/src/secret_store_secret_service.rs`) über D-Bus Secret Service, libsecret-kompatibel (Attribute 1:1 aus `PlatformSettings.desktop.kt` portiert); pure-Rust-Krypto (aes/cbc/sha2/hkdf), **kein OpenSSL**; zbus 4.4 läuft dabei neben slints zbus 5.19 im Baum | MIT | Linux | **Ja** | Aktiv gepflegt |
| `ffmpeg-next` | 9.1.0 (zieht `ffmpeg-sys-next` 9.1.1, dynamisches Linken via pkg-config gegen System-FFmpeg) | Audio-Demux/-Decode (`decode_audio_file` in `playback/src/decoder.rs`): erster Audio-Stream → interleaved f32-PCM via libswresample; Engine-Entscheidung 2027-01-01 (gegen symphonia, siehe Abschnitt 2). Achtung Versionskopplung: ffmpeg-next 8.x scheitert an FFmpeg-9.1-Headern, Major 9 nötig; beide Crates nutzen edition 2024 → effektive Mindest-rustc 1.85 = Workspace-MSRV (kein Spielraum nach unten) | MIT/Apache-2.0 (Bindings); das gelinkte FFmpeg selbst je nach Distro-Build LGPL/GPL (nie GPLv2-only) — dynamisches Linken für GPLv3-Projekt kompatibel | alle vier (sofern System-FFmpegDev-Libs vorhanden) | **Ja** (dynamisch) | Aktiv gepflegt |
| `cpal` | 0.18.2 (Default-Features; unter Linux pure-Rust-`alsa` 0.11, WASAPI unter Windows) | Audio-Out (`playback/src/audio_out.rs`): Device-Enumeration, Stream-Konfig-Verhandlung, `play_buffer` mit `PlaybackHandle`; Entscheidung 2027-01-01 als portable Basis (Abschnitt 2) | Apache-2.0/MIT | Linux/Windows | **Ja** | Aktiv gepflegt |

Features von `slint`: `std`, `backend-winit`, `renderer-software` (tiny-skia, pure Rust — keine GPU/System-GL-Abhängigkeit, CI-freundlich), `compat-1-18` (von Slint 1.19 zwingend verlangt).

Transitive Abhängigkeiten (Auszug, vollständiger Baum via `cargo tree`): `i-slint-core`, `i-slint-backend-winit`, `i-slint-renderer-software`, `winit`, `tiny-skia`, `fontdb`, `rustls`/`webpki` (via winit-abhängige Crates), `windows-sys` (Windows-Ziel). **Vor produktiver Nutzung ist ein vollständiges Lizenz-Audit des transitiven Baums nötig** (Werkzeug-Empfehlung: `cargo deny` mit `advisories`/`licenses`-Konfiguration; noch nicht eingerichtet — offener Punkt).

Eigene Crates: `metrolist-{app,core,ui,settings,db,backup,youtube,playback}` — GPL-3.0-only (wie das Gesamtprojekt), `license = "GPL-3.0-only"` in allen Manifesten.

## 2. Geplante Abhängigkeiten (noch nicht eingebunden — Vorab-Bewertung)

Jede Aufnahme erfolgt erst nach Prüfung von Zweck, Pflegezustand, Zielplattformen und Lizenz. Vorab-Recherche ( ohne verbindliche Zusage):

| Bedürfnis (Beleg) | Kandidaten | Lizenz (typisch) | Plattformen | Anmerkung |
|---|---|---|---|---|
| SQLite mit Migrationen (`data.md`) | `rusqlite` (bundled) **— inzwischen eingebunden, siehe Abschnitt 1** | MIT | alle vier | Room-Schemas 36–73 nachbauen |
| HTTP/WS-Client (`youtube.md`, `social.md`) | `reqwest` + `tokio-tungstenite` | MIT/Apache-2.0 | alle vier | **HTTP inzwischen durch `ureq` ersetzt (Abschnitt 1, Entscheidung dort dokumentiert)**; reqwest/tokio-tungstenite bleibt Kandidat für WebSocket (Social/Listen Together) |
| JSON (`tests.md`) | `serde`/`serde_json` **— inzwischen eingebunden, siehe Abschnitt 1** | MIT/Apache-2.0 | alle vier | kotlinx-serialization-Ersatz |
| Async-Runtime | `tokio` | MIT | alle vier | Coroutines-Ersatz |
| Secret Store Linux (`data.md`) | `secret-service` (D-Bus, zbus) **— inzwischen eingebunden, siehe Abschnitt 1** | MIT | Linux | libsecret-Kompatibilität über Attribute 1:1 portiert und per Read-only-Probe gegen ein Bestands-Item des Originals bestätigt |
| Secret Store Windows (`data.md`) | `windows`-Crate (DPAPI `CryptProtectData`) | MIT | Windows | Entropy `MetrolistDesktopSecretsV1` exakt |
| MPRIS (`desktop.md`) | `zbus` + eigene MPRIS-Implementierung | MIT | Linux | dbusName `org.mpris.MediaPlayer2.metrolist` |
| Tray (`desktop.md`) | `tray-icon` oder `ksni` | MIT/Apache-2.0 | Linux/Windows | Nucleus-Ersatz |
| Audio-Out (`playback.md`) | **`cpal` — inzwischen eingebunden, siehe Abschnitt 1** (Entscheidung 2027-01-01 dort dokumentiert) | Apache-2.0/MIT | Linux/Windows | Eine API für beide Zielplattformen (ALSA unter Linux — direkt oder über PipeWires ALSA-Kompatibilität, WASAPI unter Windows) statt nativer PipeWire-Direktansteuerung wie im Original; native `pipewire`-Crate für Device-Monitor-/Low-Latency-Parität bleibt spätere Option |
| Audio/Video-Dekode (`playback.md`) | **`ffmpeg-next` — inzwischen eingebunden, siehe Abschnitt 1** (Entscheidung 2027-01-01 dort dokumentiert) | FFmpeg je nach Build LGPL/GPL (nie GPLv2-only) | alle vier | Entscheidung gegen `symphonia`: Parität braucht HLS, Opus/WebM, M4A/AAC und später Video/hwaccel — das Original ist FFmpeg-basiert (JavaCPP, `playback.md`). Dynamisches Linken gegen System-FFmpeg ist für das GPLv3-Projekt in allen Distro-Varianten kompatibel. Audio-Out: `cpal` entschieden (nächste Zeile) |
| Opus (`playback.md`) | `opus`/`audiopus` (libopus, BSD) | BSD-2-Clause | alle vier | ersetzt Android-opusDecoder |
| Krypto Device Connect/Sendspin (`social.md`) | `p256`, `aes-gcm`, `chacha20poly1305`, `x25519-dalek`, `hkdf`, `sha2`, `hmac`, `subtle` | MIT/Apache-2.0 | alle vier | Achtung: eigene HKDF-Variante des Originals nachbauen |
| FLAC-Encoder Sendspin (`playback.md`) | eigener Port nach RFC 9639 (Original-Logik) | — | alle vier | durch `SendspinFlacTest` spezifiziert |
| mDNS (`social.md`, `playback.md`) | `mdns-sd` | MIT/Apache-2.0 | alle vier | Service-Typen exakt |
| Material Color Utilities (`theme.md`) | **eigener Port** von material-color-utilities (Apache-2.0) | Apache-2.0 | alle vier | HCT/CAM16/Score/SPEC_2025; kein fertiges Rust-Crate mit SPEC_2025 bekannt — Recherche offen |
| Lokalisierung/CLDR-Plurale (`theme.md`) | `icu` (ICU4X, Unicode-Lizenz) | Unicode-3.0 | alle vier | Plural-Kategorien für 50 Plurals |
| ZIP Backup (`data.md`) | `zip` | MIT | alle vier | Limits/Validierung selbst |

## 3. Native Systembibliotheken (Build-/Laufzeit)

| Bibliothek | Zweck | Lizenz | Plattformen | GPLv3-kompatibel | Beleg |
|---|---|---|---|---|---|
| `fontconfig` (+ `pkg-config`) | Systemvoraussetzung für `yeslogic-fontconfig-sys` (via `fontdb`): Font-Discovery für Slint-Text-Rendering unter Linux. Auf Debian/Ubuntu: Paket `libfontconfig-dev`. Fehlt sie, schlägt der Build fehl (in CI-Lauf 52594020952 beobachteter und behobener Fehler). | fontconfig-Lizenz (permissiv, MIT/X11-artig) | Linux | Ja | `rust-ci.yml` (apt-Schritt), CI-Log |

## 4. Native Bibliotheken des Originals, die Äquivalente brauchen

| Original (Beleg) | Zweck | Rust-Plan |
|---|---|---|
| bytedeco/FFmpeg 8.1.2-1.5.14 (`playback.md`) | Audio/Video-Dekode Desktop | `ffmpeg-next` oder Symphonia — offen |
| libpipewire-0.3.so.0 via JNA (`desktop.md`) | Linux-Audio-Out | pipewire-Crate/cpal — offen |
| libsecret/glib/gio/gobject via JNA (`data.md`) | Linux-Secrets | secret-service (D-Bus) |
| Crypt32 DPAPI via JNA (`data.md`) | Windows-Secrets | `windows`-Crate |
| WebKitGTK 4.1 / WebView2 / wry (`desktop.md`) | Login + PoToken | **Konflikt mit "kein WebView"-Constraint — Klärungsbedarf, siehe `ARCHITECTURE.md` §5.2** |
| Nucleus-Natives (`desktop.md`) | Tray/MPRIS/SMTC/Wayland/Taskbar | einzelne Crates — offen |
| Skiko (`tests.md`) | Compose-Rendering | entfällt (Slint) |
| sqlite-jdbc-Natives (`data.md`) | DB | rusqlite bundled |

## 5. Secrets und Attribution

- **Niemals committen**: `LASTFM_API_KEY`, `LASTFM_SECRET`, `LYPRIO_HMAC_KEY`, `SENTRY_DSN` (Original: BuildConfig aus Gradle-Properties), Spotify-Web-Client-ID aus dem URL-Importer ist im Original-Quelltext hartcodiert (`data.md`) — Übernahme rechtlich prüfen.
- **Weiterzuführen**: `LICENSE` (GPLv3), `shared/src/commonMain/composeResources/files/licenses/{beatweave,glyphmind,google-sans-flex,openscreen,opus}/` (MIT, Apache-2.0, CC-BY-2.0-FR, CC-BY-SA-4.0, OFL u.a.), OpenScreen-NOTICE (BSD), Fixture-Provenienz aus `docs/test-fixtures.md` (CC0-Medien, Prism-recherchiert GPL-3.0-or-later).
