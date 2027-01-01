# FEATURE_PARITY — Funktionsparität Linux/Windows

Stand: Session 2026-12-29, Original-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269` (appVersion 14.2.1).
**Gesamtstatus: Inventar vollständig (8 Bereiche, `docs/inventory/`), Implementierung noch nicht begonnen — außer Workspace-Skelett und Basis-Domänenmodellen.**

Status-Legende: ✅ implementiert + verifiziert · 🟡 Skelett/teilweise · ❌ nicht begonnen · ⚠️ blockiert/Klärungsbedarf

## 1. UI, Navigation, Theme, Icons, Ressourcen (Beleg: `docs/inventory/navigation.md`, `theme.md`)

| Funktion | Status | Nachweis/Anmerkung |
|---|---|---|
| Workspace-Skelett mit Slint-Fenster (1280×800) | 🟡 | `crates/ui/ui/app-window.slint`, `crates/app/src/main.rs`; kompiliert, noch kein Original-Layout |
| Domänenbasis-Modelle (Track, RepeatMode, PlayerStatus) + Tests | 🟡 | `crates/core/src/model.rs` (4 Tests grün); Abgleich mit `SongItem` (35+ Felder) ausstehend |
| Alle 44 Routen aus `Screen.kt` (31 Objects + 13 Data Classes) | ❌ | Liste in `navigation.md`; inkl. Saved-State-Persistenz-Vertrag |
| Desktop-Tabs Home/Library/History/Statistics/Listen Together: Reihenfolge, Icons (Outlined/Selected), Sichtbarkeit, Sidebar-Editor (Drag-Reorder + Checkboxen) | ❌ | `navigation.md` (Icons/Strings exakt dokumentiert) |
| Search, Player (Bottom/Focused/Fullscreen), Miniplayer (eigenes Fenster), Queue-Pane, Lyrics-Pane, Settings-Overlay | ❌ | Desktop nutzt Overlays statt Routen — Paradigmen-Entscheidung offen (`ARCHITECTURE.md`) |
| Back/Forward/Refresh, Menüleiste, Shortcuts-Overlay, dockbare Panes mit Resize | ❌ | `navigation.md` |
| Material 3 Expressive: Dynamic Color (material-kolor SPEC_2025, 9 Paletten-Stile), Artwork-Seed-Farben | ⚠️ | Größter Theme-Block: material-color-utilities-Port fehlt (`theme.md`) |
| Light/Dark/**Pure Black** (Transformation), Legibility-Fallback (4.0/2.5) | ❌ | Spezifikation in `theme.md` |
| Typografie (15 Styles, exakte Werte), Shapes (16/20/24/28/32dp + expressive, ComponentShapes), MdSpacing (4/8/16/24/32/48) | ❌ | Werte in `theme.md` dokumentiert |
| Motion (MotionScheme.expressive, 8-Step-Farbanimation, Reduced Motion), ExpressiveMiniPlayer (64dp, Squircle-Shape, Wavy-Progress) | ❌ | `theme.md` |
| Icons: 209 ImageVectors (Filled 73/Outlined 85/Rounded 16/Brand 7/AutoMirrored 24/SongStatus 4), 960-Viewport, Y-Flip, RTL-autoMirror | ❌ | Generator `scripts/generate_material_symbols.py` als Quelle |
| Lokalisierung: 3166 Strings, 50 Plurals, 61 Locales, Legacy-Codes, `translatable="false"`, Format-Args | ❌ | CLDR-Plural-Engine + BCP-47-Mapping nötig (`theme.md`) |
| Adaptive Navigation (Breakpoints, Rail/Floating/Slim/Short), Predictive Back, Shared-Element-Transitions | ⚠️ | Keine Slint-Entsprechung für Morphs/Predictive Back |

## 2. Modelle, Datenbank, Settings, Backup, Import (Beleg: `docs/inventory/data.md`)

| Funktion | Status | Nachweis/Anmerkung |
|---|---|---|
| Datenbank: 27 Entities, 3 Views, DAOs, `DATABASE_VERSION=73` | 🟡 | Datenbank: 27 Entities, 3 Views, DAOs, `DATABASE_VERSION=73` | 🟡 | **Migrationen 36→73 vollstaendig portiert und verifiziert**: Schema-Parser (`schema.rs`), alle 37 Schritte mit 139 SQL-Statements byte-identisch (`migrations_data.rs`), Kotlin-Logik der 4 Sonder schritte (`migration_logic.rs`, Subagent impl-miglogic: normalizeLegacySpeedDial, Spalten-Guards, No-op) und transaktionaler Runner (`migrate.rs`) — **Echtdaten-Test: komplette Kette 36→73 auf einer aus 36.json gebauten DB, migrierte Tabellenmenge == 73.json-Entity-Menge exakt** (1 Test). Offen: DAOs, Legacy-Konvertierung <36, Spalten-/Index-Detailabgleich ueber Tabellennamen hinaus |
| Migrationen 36→73 (37 Stück, SQL + Kotlin-Logik, Recovery-Tabellen) | ❌ | 15 Desktop-Migrationstests + `HistoricalDatabaseFixture` als Spezifikation |
| Downgrade-Schutz, Backup-Restore ab Version 1 oder 36..73 | 🟡 | **Teil implementiert + getestet**: Versions-Gate (`check_database_version`, `require_supported_backup_database_version`), `PRAGMA user_version` + Room-Identity-Hash lesen (`crates/db/src/version.rs`, 7 Tests mit In-Memory-DBs). Offen: eigentliche Migrationen 36→73 |
| Settings: ~250 Keys, ~465 Delegates, Typ-Registry, Ordinal-Enums | ❌ | `PreferenceKeys.kt`-Inventar in `data.md` |
| Settings-Persistenz: `settings.properties` (Properties-Semantik), Blobs, atomare Writes, XDG-/Windows-Pfade, Portable Mode | 🟡 | **Teil implementiert + getestet**: XDG-/Portable-Pfadauflösung (`paths.rs`), `java.util.Properties`-kompatibles Load/Store (`properties.rs`) und typisierter `SettingsStore` mit den Original-Semantiken (alles als String, lenient Getter mit Default-Fallback, Blob-Key-Routing nach `settings-blobs/`, atomare Writes, `apply_batch` mit Secret-Partitionierung) (`store.rs`, 22 Tests in settings). Secret-Key-Registry (`keys.rs`, 31 Keys) und **Public-Key-Registry** (`keys_public.rs`, **255 Keys** aus `PreferenceKeys.kt` + 4 Delegate-Keys, ohne Secret-Überschneidung, Subagent impl-keys) portiert. **Delegate-Keys nachgezogen** (`keys_delegate.rs`, Subagent impl-keys Follow-up: 187 Keys aus allen 465 Delegate-Call-Sites in `Settings.kt`, ohne Überschneidung mit Secret-/Public-Registries, 4 Tests). **Secret-Store-Vertrag + Fallback** (`settings/src/secret_store.rs`, Subagent impl-secretstore): `SecretStore`-Trait (get/put/remove/contains/keys/flush), `FileSecretStore` (Properties-Datei, atomar, 0600 unter Unix) und `MemorySecretStore`; 9 Tests. Offen: DPAPI-(Windows)-Implementierung, Routing in apply_batch (Linux-SecretStore siehe nächste Zeile) |
| Secret Stores: Windows DPAPI, Linux libsecret, (macOS MLSK1) | 🟡 | **Linux implementiert + getestet** (`settings/src/secret_store_secret_service.rs`, Subagent impl-secretstore): `SecretServiceStore` über D-Bus Secret Service (secret-service 4.0.0, zbus, pure-Rust-Krypto, kein OpenSSL), Attribut-Schema 1:1 aus `PlatformSettings.desktop.kt` (service=`com.metrolist.desktop`, schema=`metrolist-settings`, account=`desktop-secrets`, portable `desktop-secrets-portable-<id>`), Payload `#metrolist-base64:`+Base64 der Properties-Serialisierung aller Paare, Clear-Marker `__metrolist_clear__`; 12 Tests (Attribut-Mapping, Base64-Vektoren, Buffering/Flush über Fake-Backend). Read-only-Probe auf dem Session-Bus bestätigte ein bestehendes Item des Kotlin-Originals mit exakt diesem Attribut-Set. Nicht live verifiziert: get/set gegen realen Keyring (Side-effect-Verbot). Offen: Windows DPAPI, macOS, Routing in `apply_batch`, Unlock-Prompt-State-Machine |
| Legacy-Settings-Migrationen (Aliase, DataStore, `preferences_pb`) | ❌ | `LegacySettingsMigrationTest` als Spezifikation |
| Backup: ZIP v2 (Manifest/Settings/DB), Limits, Validierung (integrity_check, Identity-Hash, Trigger-Whitelist) | 🟡 | **Teil implementiert + getestet**: Modelle/Validierung, ZIP-Lesen mit Limits (`manifest.rs` + `archive.rs`) und **Restore-Anwendung** `apply_portable_settings` auf den `SettingsStore` inkl. **Migrations-Fixture-Test ohne Datenverlust** (bestehende Keys bleiben, entfernte Keys weg, Secrets landen nicht im Public Store) (`portable.rs`, 25 Tests in backup). **Schreiben von Backups** `write_backup_archive` mit Validierung/Limits und Roundtrip-Test gegen den Reader (`writer.rs`, 6 Tests). **DB-Validierung** `validate_database_file` (PRAGMA integrity_check + foreign_key_check, inkl. Truncated-DB-Ablehnung) (`db/src/validate.rs`, 4 Tests). **Trigger-Whitelist** `check_trigger_whitelist` (15 Trigger mit exaktem SQL aus `HISTORY_EXCLUSION_TRIGGERS`, unbekannte/abweichende Trigger werden abgelehnt — `db/src/triggers.rs`, 5 Tests) und **End-to-End-Restore-Flow-Test** (`backup/tests/restore_flow.rs`: echte SQLite-DB → Backup-ZIP → lesen → DB validieren → Settings anwenden, ohne Datenverlust). **Legacy-Protobuf-Parser** `decode_legacy_preferences` (`backup/src/legacy_prefs.rs`, Port von `LegacyPreferencesProto.kt` inkl. aller Struktur-Checks; Legacy-Bytes werden beim ZIP-Lesen mitgefuehrt) — 11 Tests. **Restore-Validierung** `validate_restored_database` (`backup/src/validate.rs`): Versions-Gate + Integrity + Foreign-Keys + Trigger-Whitelist als ein Report mit `is_acceptable()` — 7 Tests. **Settings-Export** `export_portable_settings` (`backup/src/export.rs`) mit Type-Resolver und Secret-Ausschluss inkl. **Export→JSON→Apply-Roundtrip-Test** (alle Werte/Typen bleiben erhalten) — 2 Tests. Dokumentierte Abweichung: alle Secret-Keys werden ausgeschlossen (Original exportiert credential Keys teils mit). **Legacy-Konvertierung <36** (`backup/src/legacy_convert.rs`, Subagent impl-legacy): copy_legacy_tables mit dynamischer Spalten-Intersection, Bool-CASE-Konvertierung (<59), speed_dial-Index-Berechnung, cached_audio-Kind, v1-Import (5 Statements), legacy_data_migrations je Version, require_supported_backup_database_tables; 15 Tests inkl. android-v1.sql-Fixture. Dokumentierte Abweichungen: zwei Connections statt ATTACH, eigener LegacyConvertError, Ziel-Tabelle wird vor Quell-Pruefung geleert (Original-Verhalten gepinnt). Offen: Transaktions-Wrapper, PROTECT_LEGACY_LYRICS_SQL, Secret-Store-Routing, Identity-Hash-Abgleich gegen Zielschema, vollstaendige Typ-Registry |
| Backup-Restore-Manager Desktop (Staging, Credential-Rollback, Auto-Backup max 10 ZIPs) | ❌ | `desktop.md` |
| Fremdimporte: InnerTune/ViMusic/Kreate/SimpMusic/Prism/BitChord | ❌ | inkl. XXE-Härtung (`data.md`) |
| Playlist-Import: Universal-Parser (JSON/M3U/CSV/Text/YT-URLs), Provider-URL-Importer (Spotify/Apple/Deezer/Tidal/Amazon), Auth-Library-Importer | ❌ | `data.md`; Spotify-hartcodierte Client-ID rechtlich prüfen |
| Modelle: `YTItem`-Hierarchie, `SongItem` (35+ Felder), Lyrics-Modelle, VideoType | 🟡 | Basis in `core` angelegt, vollständiger Abgleich ausstehend |

## 3. YouTube/InnerTube, Lyrics, Music Recognition (Beleg: `docs/inventory/youtube.md`)

| Funktion | Status | Nachweis/Anmerkung |
|---|---|---|
| InnerTube-Client (Suche, Browse, Player/Streams, Library, History, Playlists, Likes, Uploads, Radio, Tracking) | 🟡 Vertrags-Schicht implementiert (`youtube/src/client.rs`: `HttpTransport`-Port, Request/Response-Typen mit den Original-Limits 2/4/16 MiB, Innertube-Konstanten WEB_REMIX, `InnerTubeClient` Request-Builder/Executor mit Mock-Transport, 8 Tests). **Erster Endpunkt-Parser** (`youtube/src/parse.rs`, Subagent impl-ytparse): `parse_playlist_header` extrahiert Titel/Owner/Song-Anzahl aus den echten `playlist-header-*.json`-Fixtures (Werte gegen `PlaylistHeaderTest.kt` verifiziert: album/curated/large/user/visitor), 9 Tests. **Album-Header-/Availability-Parser** (`youtube/src/parse_album.rs`, Subagent impl-ytparse2): `parse_album_header` (Titel/Artist/Jahr, gegen `greyed-album.json`/`GreyedAlbumTest.kt` verifiziert) und `parse_availability` (Header-Signal + Greyed-Row-Titel als Grund, gegen `unavailable-playlist*.json`/`UnavailablePlaylistTest.kt`), 14 Tests. **Artist-Audience-Parser** (`youtube/src/parse_artist.rs`, Subagent impl-ytaudience): Subscriber-/Monthly-Listener-Zahlen inkl. locale-aware Kompaktzahlen, gegen alle 27 Locale-Fixtures aus `ArtistAudienceFixturesTest.kt` verifiziert, 46 Tests. Dokumentiert nicht portiert: musicDetailHeaderRenderer-Legacy, Microformat-Fallback, Collaborator-Label. **Echte HTTP-Implementierung** (`youtube/src/transport_ureq.rs`, Subagent impl-ureq): `UreqTransport` (ureq 3.6.1, rustls) implementiert `HttpTransport` sync/blocking mit `http_status_as_error(false)` (Statusprüfung bleibt beim Client), Bounded-Response-Strategie 1:1 aus `BoundedResponse.kt` (Fast-Fail bei Content-Length > Limit, sonst max. limit+1 Bytes lesen), konfigurierbare Timeouts; 7 Tests gegen Loopback-Server. **Search-Parser** (`youtube/src/parse_search.rs`, Subagent impl-searchparse): `parse_search_results` gegen anonym capturtes Live-Fixture `fixtures/search-daft-punk.json` (33 Items: Songs/Videos/Alben/Playlists/Artists/Episoden/Podcasts inkl. Interpreten-IDs, Dauern, Play-Counts, Jahre), Mapping-Semantik aus `YouTubeSearchOperations.kt`, 14 Tests inkl. Differential-Check gegen unabhängige Python-Referenz. **Home-/Browse-Parser** (`youtube/src/parse_browse.rs`, Subagent impl-browseparse): `parse_home_shelves` gegen anonym capturtes Live-Fixture `fixtures/browse-home.json` (3 Carousels, 28 Items) inkl. eingebautem `FEmusic_library*`-Filter (Desktop-Home-Regel), Mapping aus `YouTubeBrowseOperations.kt`, 9 Tests. Fixtures anonym am 2027-01-01 capturt (Bedingungen in `fixtures/README.md`). Offen: Player-/Streaming-Parser (anonym UNPLAYABLE ohne PoToken, siehe `fixtures/player-anon.json`), Continuations/Chips, Auth | **InnerTubeX-Nachbau nötig** (extern, Commit-gepinnt `9470423…`); Remote-Cipher-Konfig (`faraday`) |
| Anonyme Nutzung (signed-out, Visitor-Data) | ❌ | Fixtures vorhanden (`resources/youtube/*.json`); Live-Tests nur opt-in |
| Cookie-Auth (SAPISID/visitorData/dataSyncId, Session-Maschine, Brand-Accounts) | ❌ | NIEMALS als live verifiziert darstellen; Mock/Fixture-Tests Pflicht |
| PoToken/BotGuard (WebView-Minting) | ⚠️ | **Konflikt mit "kein WebView"-Constraint — Klärungsbedarf** (`ARCHITECTURE.md` §5.2) |
| Stream-Resolution (HLS, Client-Fallback, Cooldowns, SABR) | ⚠️ | SABR proprietär in InnerTubeX |
| Lyrics: 12 Provider, MLX-Format (Parser/Builder/Editor/Retimer), LRC/TTML, Romanisierung | ❌ | Parser-Tests als Spezifikation; Scope-Entscheidung Provider-Umfang offen |
| Lyrics-KI-Übersetzung (~15 Provider) | ❌ | `youtube.md` |
| Music Recognition (Shazam, eigener FFT-Signatur-Generator) | ❌ | Signatur-Generator gut portierbar, Test vorhanden |
| Scrobble-APIs: Last.fm (signiert), ListenBrainz, Sonosphere, Teal.fm | ❌ | `youtube.md`/`social.md` |
| Netzwerk-Härtung: Offline-Guard, Bounded Responses, SSRF-DNS-Schutz, Windows-Trust-Store/NTLM-Proxy | ❌ | `youtube.md` |
| Animated Artwork (iTunes/Apple-HLS), Music-Video-Matching | ❌ | `youtube.md` |

## 4. Playback, Audio, Video, Downloads, Casting (Beleg: `docs/inventory/playback.md`)

| Funktion | Status | Nachweis/Anmerkung |
|---|---|---|
| Player-Engine (Desktop: eigene FFmpeg-Pipeline, Gapless, Preload, Recovery) | ⚠️ | Rust-Engine-Wahl offen (`ffmpeg-next`/Symphonia) |
| Queue (Shuffle, Undo, Snapshots, Checkpoint-Persistenz), Repeat/Sleep Timer (15 min, Fade, Live-Pause) | 🟡 | **Queue-Kern implementiert + getestet** (`playback/src/queue.rs`, Subagent impl-queue): `MusicQueue` mit Einfügen (add_last/add_next mit prevent_duplicates), Entfernen/Verschieben, Skip-Logik (skip_to/peek_next/skip_next/skip_previous/advance_naturally), Repeat-Modi, seeded Shuffle (SpreadShuffle-Port) + Unshuffle und Snapshot/Restore; `QueueEntry` reduziert auf key/song_id/title; 27 Tests. Dokumentierte Abweichungen im Moduldoc (u.a. RepeatMode One nur bei natural advance, shuffle re-shuffelt statt zu togglen). **Sleep Timer implementiert + getestet** (`playback/src/sleep_timer.rs`): `SleepTimerState`/`SleepTimerDefaults`, `SleepTimerDeadline` mit injizierbarer Clock, Fade-Out (`FadeOut`, 60 s) mit Gain-Rampe, Playlist-End- und Live-Checks inkl. Queue-Source-Klassifikation; 17 Tests. Offen: Engine-Anbindung, Undo, Checkpoint-Persistenz, Timer-Job-Control-Flow (Coroutines) |
| Crossfade (Equal-Power, 15s), LUFS-Normalisierung, Equalizer (RBJ-Biquads, 11 Presets, JSON-Persistenz, AutoEq-Import) | 🟡 | **Equalizer implementiert + getestet** (`playback/src/equalizer.rs`, Subagent impl-equalizer): RBJ-Biquad-Kette (PK/LSC/HSC/LPQ/HPQ) mit Preamp und Limiter (Peak-Hold, Sustained-Overload, Release, Soft-Clipper), Profil-Modell mit 0.5-dB-Rundung, 11 Presets mit exakten Gain-Tabellen, AutoEq/Equalizer-APO-Textparser; 22 Tests gegen unabhaengige RBJ-Referenzwerte inkl. Mutationstesting. Nicht portiert: Settings/JSON-Persistenz, AutoEqCatalog (Ktor). **Crossfade implementiert + getestet** (`playback/src/crossfade.rs`): `PlaybackCrossfadeController`-State-Machine (start/update/complete/cancel), Skip-Fade (300 ms Playing-Time), Equal-Power-Gain-Kurve mit Clamping, Output-Gain-Mischung; 22 Tests. Offen: LUFS-Normalisierung, Engine-Anbindung |
| Video-Wiedergabe (hwaccel, Farbräume, Stats), Animated Covers | ❌ | `playback.md` |
| Downloads (SABR-Download, Pre-Cache, DirectPlaybackCache, `$XDG_DATA_HOME/metrolist/downloads`) | ❌ | Speicherorte verifiziert |
| Casting: Google Cast (eigene OpenScreen-Impl.), DLNA/UPnP (eigene Impl., XML-gehärtet), FCAST, Sonos, **Sendspin** (Noise/CPace/eigener FLAC-Encoder), Cast-Proxy | ❌ | Protokolle durch `CastProtocolTest`/`DlnaXmlContract`/`SendspinCryptoTest`/`SendspinFlacTest` spezifiziert |
| SponsorBlock, Silence-Skip, Pause-on-Mute, Audio-Spektrum | ❌ | `playback.md` |
| Automix (Beat-matching, nur Linux Desktop) | ⚠️ | hängt an externem beatweave (ONNX) — Klärungsbedarf |
| Player-UI (PlayerScreen 3815 Z., QueueScreen 2093 Z., Fullscreen, Miniplayer) | ❌ | komplette Slint-Neuentwicklung |
| MPRIS/SMTC/Media-Keys, Tray, Single Instance | ❌ | liegen in `desktopApp` (`desktop.md`); Nucleus-Ersatz nötig |

## 5. Listen Together, Scrobbling, Discord, Device Connect, Updates, Remote API, Packaging (Beleg: `docs/inventory/social.md`, `desktop.md`)

| Funktion | Status | Nachweis/Anmerkung |
|---|---|---|
| Listen Together (WebSocket, Protobuf-Codec, Host/Guest, Playback-Sync, Uhr-Sync/Drift, Buffer-Barrieren, Suggestions, Reconnect, Moderation, Invite-Links) | ❌ | Wire-Format aus `PortableMessageCodec.kt` + Hex-Vektoren rekonstruierbar; `.proto`-Submodule leer |
| Scrobbling (4 Provider, Schwellen, Now Playing, Offline-Pending + Retry-Backoff, Last.fm-Fehler-9-Logik) | ❌ | **keine Original-Tests** → Golden-Tests nötig |
| Discord Presence (Gateway-WebSocket, OAuth2-PKCE, OP-Codes, Activity-Templates, External-Assets, 5s-Intervall) | ❌ | User-Token-Gateway (kein RPC-IPC); URL-Scheme `metrolist-auth://` weiter nötig |
| Device Connect (LAN-Protokoll, ECDH/AES-GCM/eigene HKDF-Variante, SAS-Pairing, mDNS, Playback-Sync, Scrobble-Handoff) | ❌ | Krypto-Vektoren vorhanden; wire-kompatibel bleiben |
| Musiclink (Spotify/Apple-Link-Parsing + anonymer Resolver) | ❌ | `social.md` |
| Updates (GitHub Releases, Semver, Nightly-Digest; Windows-In-App-Installation via externem MetrolistManager, SHA-256) | ❌ | Registry-/install.json-Vertrag einhalten oder eigenen Updater bauen; **keine Signaturprüfung im Original-shared-Code erkennbar** |
| Remote API + MCP (Port 8765, ~37 Operationen, Bearer-Hash-Auth, Origin-Ablehnung) | ❌ | sicherheitsrelevant exakt portieren |
| Packaging (AppImage+zsync, Windows ZIP/Installer, Flatpak, AUR, Nix, brew, winget) | ❌ | auf native Binaries umstellen; Templates wiederverwendbar |
| CI (23 Original-Workflows) | 🟡 | `rust-ci.yml` neu angelegt (fmt/clippy/test + 4-Ziel-Build-Matrix); Original-Workflows unangetastet |

## 6. Querschnitt (Beleg: `docs/inventory/tests.md`)

| Funktion | Status | Nachweis/Anmerkung |
|---|---|---|
| Test-Suite des Originals als Spezifikation (96 Dateien, 869 @Test) | ❌ | schrittweise nach Rust portieren (gleiche Fixtures) |
| Fixtures (SQL/JSON/HTML/WebM/M4A/TS/gmd) inkl. Provenienz | ❌ | 1:1 übernehmbar; NOTICE/CC0-Pflege weiterführen |
| Test-Isolation (temporaere XDG-Verzeichnisse, gemockte Secret Stores) | ❌ | nachbauen |
| Live-Tests (InnerTube/SABR/Spotify/Lyrics) | ❌ | als Env-gesteuerte, default-deaktivierte Tests; niemals in CI |

##summary

- **Implementiert und verifiziert**: nur Workspace-Skelett (8 Crates), Slint-Fenster, Basis-Modelle mit 4 Unit-Tests, CI-Workflow. fmt/clippy/test/release-build auf Linux x86_64 grün (Befehle in `MIGRATION.md`).
- **Alles andere**: ❌ nicht begonnen oder ⚠️ blockiert/Klärungsbedarf. Kein Feature wird als fertig dargestellt.
- **Klärungsbedarf vor Weiterimplementierung**: (1) PoToken/WebView-Konflikt, (2) Baseline-Screenshots des Originals (Java 25 fehlt, siehe `VISUAL_DIFFS.md`), (3) FFmpeg-Engine-Wahl, (4) Automix/beatweave, (5) Umfang Lyrics-Provider und KI-Übersetzung.
