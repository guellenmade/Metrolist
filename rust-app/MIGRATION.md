# MIGRATION — Vorgehen, Befehle, Ergebnisse, offene Punkte

Stand: Session 2026-12-29 (einzelne Arbeitssession). Basis-Commit des Originals: `37b42e293d8c0d0b697ca0c9ff589d97c93f9269` (`fix(player): pause live streams when the sleep timer expires (#7085)`, 2026-12-29, appVersion 14.2.1).

## 1. Ausgangsstand und Scope-Lock

- Ausgangsrepo: `https://github.com/MetrolistGroup/Metrolist` (GPLv3, Default-Branch `main`).
- Erfasster Commit-SHA des Ausgangsstands: **`37b42e293d8c0d0b697ca0c9ff589d97c93f9269`**.
- Fork erstellt unter dem authentifizierten GitHub-Konto `guellenmade`: **`https://github.com/guellenmade/Metrolist`** (via `gh repo fork MetrolistGroup/Metrolist --clone=false`).
- Lokaler Klon in `/run/media/mailo/04c1c439-7ecc-47c2-84c4-aeb0a403b856/metrolistrustrevrite`, Branch **`feat/rust-rewrite`** (vom Fork-`main` abzweigend, identischer SHA).
- Remotes: `origin` = Fork (fetch/push), `upstream` = MetrolistGroup/Metrolist (fetch; **Push-URL lokal auf `DISABLED-never-push-upstream` gesetzt** als Schutz vor versehentlichem Upstream-Push).
- Geändert wurden ausschließlich neue Dateien unter `rust-app/**` und die neue Datei `.github/workflows/rust-ci.yml`. Keine bestehenden Dateien verändert oder gelöscht. Upstream-Repository unverändert (kein Push, kein PR).
- GitHub-Authentifizierung: `gh auth status` → eingeloggt als `guellenmade`, Scopes `repo`, `workflow`, `read:org`, `gist`.

## 2. Umgebungs-Befunde (vor Arbeitsbeginn geprüft)

| Prüfung | Ergebnis |
|---|---|
| `cargo --version` / `rustc --version` | 1.99.1 vorhanden |
| Java | **kein System-Java**; vorhanden: Temurin **JDK 21** unter `~/.local/share/jdk-21` |
| Gradle | Wrapper-Distribution `gradle-9.3.1-bin` in `~/.gradle/wrapper/dists` vorhanden; Original verlangt laut Build-Skripten aber **Java 25 ≥ 25.0.5.1** (CVE-2026-114938) |
| Display | Wayland-Session aktiv (`DISPLAY=:0`, `XDG_SESSION_TYPE=wayland`) |
| Hardware | 8 Cores, 17 GiB RAM, 357 GB frei |
| crates.io | erreichbar (`cargo search slint` → 1.19.1) |
| Hintergrundprozesse | **überleben nicht zwischen Werkzeug-Aufrufen** (getestet mit `nohup cargo ... &`: Prozess nach Aufruf-Ende beendet) — lange Builds nur inkrementell im Vordergrund möglich |
| Original-Umfang | 1634 Kotlin-Dateien, ~395.500 Zeilen in `shared`+`desktopApp` allein |

## 3. Durchgeführte Arbeiten und Befehle mit Ergebnissen

### 3.1 Inventar (8 lesende Subagenten, disjunkte Bereiche, strikt read-only)

Subagenten: `inv-nav`, `inv-theme`, `inv-data`, `inv-youtube`, `inv-playback`, `inv-social`, `inv-desktop`, `inv-test`. Jeder lieferte Funktionen, Dateipfade, Schnittstellen, Abhängigkeiten, Tests und Risiken; konsolidiert unter **`rust-app/docs/inventory/`** (8 Dateien). Keine schreibenden Subagenten eingesetzt (Implementierung nicht begonnen).

### 3.2 Rust-Workspace-Skelett angelegt

- `rust-app/Cargo.toml` (Workspace, 8 Crates, `license = "GPL-3.0-only"`, Edition 2021, rust-version 1.85)
- Crates: `metrolist-{app,core,ui,settings,db,backup,youtube,playback}` — Manifeste + Vertrags-Scopes in `lib.rs`-Doku; `core` mit Basis-Modellen (`Track`, `RepeatMode`, `PlayerStatus`, `formatted_duration`) und 4 Unit-Tests; `ui` mit Slint-Fenster (`app-window.slint`, 1280×800, Software-Renderer); `app` mit `main()`.
- `rust-app/.gitignore` (`/target`), `.github/workflows/rust-ci.yml` (fmt/clippy/test + Build-Matrix linux-x86_64, linux-arm64, windows-x86_64, windows-arm64).
- Doku: `ARCHITECTURE.md`, `DEPENDENCIES.md`, `FEATURE_PARITY.md`, `MIGRATION.md` (dieses Dokument), `VISUAL_DIFFS.md`, `docs/inventory/*.md`.

### 3.3 Verifikations-Pipeline (alle Befehle in `rust-app/`, Linux x86_64, lokal ausgeführt)

| Befehl | Ergebnis |
|---|---|
| `cargo fetch` | OK (Slint-1.19.1-Abhängigkeiten geladen) |
| `cargo check --workspace --all-targets` | **grün** (nach zwei Fixes: Slint-Feature `compat-1-18` ergänzt; `ComponentHandle`-Import in `main.rs`) |
| `cargo fmt --all -- --check` | **grün** (`FMT_CHECK_GREEN`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **grün** (Exit 0) |
| `cargo test --workspace` | **grün** — 4 Tests in `metrolist-core` bestanden, 0 fehlgeschlagen |
| `cargo build --workspace --release` | **grün** (Exit 0, „Finished `release` profile"; erster Lauf nach 300-s-Timeout inkrementell fortgesetzt, zweiter Lauf 1m22s) |

Nicht ausgeführt/nicht möglich in dieser Session: Builds auf Linux ARM64, Windows x86_64, Windows ARM64 (keine lokalen Zielsysteme; CI-Matrix in `rust-ci.yml` deckt sie nach Push ab — Ergebnis zum Session-Zeitpunkt noch offen, siehe Bericht). App-Start der Rust-Binary mit Fenster wurde nicht verifiziert (Wayland-Session, kein Screenshot-Workflow etabliert).

### 3.4 CI-Lauf auf dem Fork (Run `52594020952`, Commit `e7668c43b`)

| Job | Ergebnis | Anmerkung |
|---|---|---|
| fmt / clippy / test (ubuntu-24.04) | ❌ failure | `yeslogic-fontconfig-sys`: Systembibliothek `fontconfig` (`fontconfig.pc`) fehlt auf dem Runner |
| build (x86_64-unknown-linux-gnu, ubuntu-24.04) | ❌ failure | gleicher Grund (fontconfig) |
| build (aarch64-unknown-linux-gnu, ubuntu-24.04-arm) | ❌ failure | gleicher Grund (fontconfig) — ARM64-Runner verfügbar und angesprungen |
| build (x86_64-pc-windows-msvc, windows-2025) | ✅ success | Release-Build + `cargo test` grün |
| build (aarch64-pc-windows-msvc, windows-11-arm) | ✅ success | Release-Build + `cargo test` grün — Windows-ARM64-Runner verfügbar |

Fix in Commit `117f111a7`: apt-Schritt `pkg-config libfontconfig-dev` für Linux-Jobs in `rust-ci.yml` ergänzt; `fontconfig` als native Systemabhängigkeit in `DEPENDENCIES.md` dokumentiert.

### 3.5 Original-App gebaut, gestartet und erste Baseline-Screenshots erfasst (2026-12-30)

Nach der Nutzer-Entscheidung „Gradle-Auto-Download" für Java 25:

| Schritt | Befehl | Ergebnis |
|---|---|---|
| Gradle-Wrapper | `JAVA_HOME=~/.local/share/jdk-21 ./gradlew --version` | Gradle 9.9.4 geladen, Daemon-Toolchain Java 25 registriert |
| Projekt-Konfiguration | `./gradlew help` | BUILD SUCCESSFUL (3m49s); **Temurin 25.0.5.1+2 automatisch nach `~/.gradle/jdks` geladen** |
| Erster Build-Versuch | `./gradlew :desktopApp:assemble` | FAIL: `UNRESOLVED_IMPORT 'music'` in `MessageCodec.kt` — **`metroproto`-Submodule war nicht initialisiert** |
| Submodule | `git submodule update --init metroproto` | `listentogether.proto` ausgecheckt (Commit c65557e) |
| Build | `./gradlew :desktopApp:assemble` (inkrementell über mehrere 280-s-Aufrufe) | **BUILD SUCCESSFUL** (`:shared:compileKotlinDesktop`, `:desktopApp:jvmJar` u.a.) |
| Start | `./gradlew :desktopApp:run` mit isolierten XDG-Profilen (`/tmp/metro-baseline/...`), `LANG=en_US.UTF-8` | App läuft nativ unter Wayland, **anonyme Session**, `Home browse status=200` |
| Screenshots | `spectacle -b -n -a` | **2 Baselines gespeichert** unter `rust-app/docs/baseline/` (Onboarding + Home mit Navigation); Details und Einschränkungen in `docs/baseline/README.md` und `VISUAL_DIFFS.md` |

Erkenntnis für reproduzierbare Captures: Das Onboarding wird über
`desktopOnboardingComplete=true` in der isolierten `settings.properties`
übersprungen — der Eintrag muss bei **gestoppter** App erfolgen, da die App
die Datei beim Shutdown aus ihrem In-Memory-Stand überschreibt.
Vollbild-Captures wurden verworfen (fremde Fensterinhalte anderer Sitzungen).

Offen geblieben: exakte Auflösungen 1280×800/1920×1080 (Wayland vergibt
Fenstergröße), Light Mode, weitere Screens (Eingabe-Automation fehlt),
Rust-seitige Vergleichsaufnahmen.

### 3.6 CI-Lauf nach Fix (Run `52595823049`, Commit `117f111a7`) — alle Jobs grün

| Job | Ergebnis |
|---|---|
| fmt / clippy / test (ubuntu-24.04, x86_64) | ✅ success |
| build (x86_64-unknown-linux-gnu) — Release-Build + `cargo test` | ✅ success |
| build (aarch64-unknown-linux-gnu, ubuntu-24.04-arm) — Release-Build + `cargo test` | ✅ success |
| build (x86_64-pc-windows-msvc, windows-2025) — Release-Build + `cargo test` | ✅ success |
| build (aarch64-pc-windows-msvc, windows-11-arm) — Release-Build + `cargo test` | ✅ success |

Damit sind **alle vier Zielsysteme (Linux x86_64, Linux ARM64, Windows x86_64, Windows ARM64) für den Workspace-Stand tatsächlich gebaut und getestet** — allerdings nur für das Skelett, nicht für eine funktionsfähige App. Die GitHub-gehosteten ARM-Runner (ubuntu-24.04-arm, windows-11-arm) waren auf dem öffentlichen Fork verfügbar.

### 3.7 SettingsStore und Backup-Restore-Anwendung (2026-12-30)

Fünfter und sechster Slice, an die Original-Semantiken aus
`PlatformSettings.desktop.kt` angelehnt (vorher per grep verifiziert:
alles wird als String gespeichert, typisierte Getter fallen bei
Parse-Fehler auf den Default zurück, Blob-Keys liegen in
`settings-blobs/`):

| Slice | Inhalt | Tests |
|---|---|---|
| `settings/src/store.rs` | `SettingsStore`: lenient/stricte typisierte Getter, Setter mit Java-Float-Formatierung, Blob-Key-Routing, atomare Writes (Temp+Rename), `apply_batch` mit Secret-Partitionierung | 7 neue (22 in settings) |
| `backup/src/portable.rs` | `apply_portable_settings`: validiertes Anwenden eines `settings.json`-Backups auf den Store inkl. **Migrations-Fixture-Test ohne Datenverlust** (Legacy-Keys bleiben, Remove-Keys weg, Secrets nie im Public Store/auf Disk) | 2 neue (25 in backup) |

Gesamtstand danach: **58 Tests**, fmt/clippy grün. Ein Clippy-Fund
(`bool_assert_comparison`) wurde behoben.

### 3.8 Secret-Key-Registry und Backup-Schreiber (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `settings/src/keys.rs` | `SECRET_SETTING_KEYS`: alle 31 Secret-Keys aus `SecureSettingsKeys.kt` portiert (Konstantenwerte aus `PreferenceKeys.kt` aufgelöst), `is_secret_key()` für das Secret-Routing in `apply_batch` | 3 neue (25 in settings) |
| `backup/src/writer.rs` | `write_backup_archive`: schreibt `backup.json`/`settings.json`/`song.db` als deflatetes ZIP mit Format-Validierung und Limits vor dem Schreiben; **Roundtrip-Test** gegen `read_backup_archive` | 6 neue (31 in backup) |

Gesamtstand danach: **67 Tests**, fmt/clippy grün.

### 3.9 DB-Validierung fuer Backups (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `db/src/validate.rs` | `validate_connection`/`validate_database_file`: `PRAGMA integrity_check` (ok genau bei einer `ok`-Zeile) und `PRAGMA foreign_key_check` mit strukturierten Violations; Read-only-Oeffnung | 4 neue (11 in db) |

Tests decken ab: valide DB besteht beide Checks, Foreign-Key-Verletzung wird
strukturiert gemeldet, **abgeschnittene DB-Datei wird abgelehnt** (Err oder
integrity_ok=false), fehlende Datei ist ein Fehler. Offen: Trigger-Whitelist
(`HISTORY_EXCLUSION_TRIGGERS`) und Identity-Hash-Abgleich gegen das
erwartete Schema beim Restore.

Gesamtstand danach: **71 Tests**, fmt/clippy grün.

### 3.10 Parallele Subagenten-Slices und Integration (2026-12-30)

Auf Nutzerwunsch („baue am besten mit subagents") wurden zwei Schreib-Subagenten
mit disjunkten Pfaden eingesetzt (je nur eine neue Datei, keine Manifest-/
lib.rs-Edits, Verifikation durch den Hauptagenten im Workspace):

| Subagent | Datei | Ergebnis |
|---|---|---|
| impl-keys | `settings/src/keys_public.rs` | 255 öffentliche Keys aus `PreferenceKeys.kt` (+4 Delegate-Keys), sortiert, ohne Duplikate/Secret-Überschneidung; 4 Tests grün im Workspace. Abweichung dokumentiert: ~220 weitere Delegate-Property-Keys aus `Settings.kt` nicht enthalten (Follow-up) |
| impl-schema | `db/src/schema.rs` | Room-Schema-JSON-Parser (`parse_schema`/`load_schema`/`available_versions`, `RoomSchema` mit Entities/Fields/PKs/Views/Identity-Hash); 5 Tests grün im Workspace (27 Entities/3 Views in 73.json, alle Versionen 36–73 parsbar) |

Eigene Slices in derselben Runde: `backup/tests/restore_flow.rs`
(End-to-End-Restore-Flow: echte SQLite-DB → Backup schreiben → lesen →
DB validieren → Settings anwenden, ohne Datenverlust; 2 Tests) und
`db/src/triggers.rs` (Trigger-Whitelist mit exaktem SQL, 5 Tests).

Gesamtstand danach: **87 Tests**, fmt/clippy grün.

### 3.11 Legacy-Preferences-Protobuf-Parser (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `backup/src/legacy_prefs.rs` | `decode_legacy_preferences`: vollstaendiger Port von `LegacyPreferencesProto.kt` (162 Zeilen Kotlin gelesen und 1:1 uebertragen) — alle 8 Werttypen (bool/float/int/long/string/string-set/double/bytes), Varint-Limit (10 Bytes, 10. Byte nur 0/1), Offset-Checks, Duplikat-/Pflichtfeld-Pruefungen, strictes UTF-8; Unknown-Fields werden uebersprungen | 11 neue (42 in backup) |
| `backup/src/archive.rs` | Legacy-Eintrag `settings.preferences_pb` wird nun beim ZIP-Lesen **mit seinen Bytes** in `BackupArchive.legacy_settings` mitgefuehrt (vorher nur Praesenz-Flag) | bestehender Legacy-Test erweitert |

Gesamtstand danach: **98 Tests**, fmt/clippy grün (4 `unnecessary_cast`-Lints behoben).

### 3.12 Delegate-Keys-Verdrahtung und Restore-Validierung (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `settings/src/keys_delegate.rs` (Subagent impl-keys Follow-up; Datei war durch einen zu breiten `git add` vor der Review committed worden — hier nachgeholt verdrahtet und verifiziert) | 187 Delegate-Keys aus allen 465 `by preference`/`by blobPreference`-Call-Sites in `Settings.kt` (Balanced-Parentheses-Extraktion des Subagenten), ohne Überschneidung mit Secret-/Public-Registries; in `lib.rs` verdrahtet | 4 (33 in settings) |
| `backup/src/validate.rs` | `validate_restored_database`: kombiniert Versions-Gate, Identity-Hash-Lesen, Integrity-/FK-Checks und Trigger-Whitelist zu einem `RestoredDatabaseReport` mit `is_acceptable()`; Temp-Datei wird aufgeraeumt | 7 neue (49 in backup) |

Gesamtstand danach: **109 Tests**, fmt/clippy grün. `rusqlite` ist jetzt auch
eine direkte Dependency der backup-Crate (fuer die Restore-Validierung).

### 3.13 Gesamt-Backup-Validierung (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `backup/src/validate.rs` (Erweiterung) | `validate_backup_archive`: Ein-Aufruf-Report fuer ein komplettes Backup-Archiv — Container lesen, DB validieren (Versions-Gate/Integrity/FK/Trigger), Legacy-Protobuf dekodieren; `BackupValidationReport::is_restorable()` | 3 neue (52 in backup) |

Gesamtstand danach: **112 Tests**, fmt/clippy grün. Der Backup-Pfad ist
damit vollstaendig prüfbar: Archiv → Manifest → DB → Settings → Legacy.

### 3.14 Migrationsdaten, Runner und VideoType (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `db/src/migrations_data.rs` (Subagent impl-migrations; durch breites `git add` vor Review committed, hier verdrahtet+verifiziert) | Alle **37 Migrationsschritte 36→73** mit **139 SQL-Statements**, per Parser-Skript byte-identisch aus `MusicDatabase.kt`/`DatabaseMigrations.kt`/`BooleanDefaultsMigration.kt`/`LegacyUserLyricsRecovery.kt` extrahiert; 4 Schritte mit `has_kotlin_logic` (36→37, 37→38 No-op, 38→39, 46→47) dokumentiert | 6 (in db) |
| `db/src/migrate.rs` | Transaktionaler Runner: Upfront-Planung (Kontiguitaet, Erreichbarkeit, Kotlin-Logic-Pruefung **bevor** irgendetwas angewendet wird), pro Schritt eine Transaktion inkl. `PRAGMA user_version`, Rollback bei Fehler; strikter Modus lehnt Kotlin-Logic-Schritte ab, Lenient-Modus wendet SQL an und meldet die Luecken | 9 synthetische + 2 **Echtdaten**-Tests |
| `db/src/schema.rs` (Erweiterung) | `create_sql` je Entity aus den Room-Schema-JSONs (fuer das Bauen historischer DB-Formen in Tests) | bestehende 5 weiter gruen |
| `core/src/video_type.rs` | `MusicVideoType` + `parse_music_video_type`/`is_video_type`/`is_live_type`/`is_official_video_type`/`is_uploaded_type` — 1:1-Port von `model/VideoType.kt` inkl. Marker-Reihenfolge | 5 |

**Echtdaten-Befund (empirisch, als Test festgenagelt):** Auf einer aus
`36.json` gebauten DB laufen im Lenient-Modus die Schritte 36→37 und
37→38 durch (user_version 38); 38→39 schlaegt fehl (`no such table:
speed_dial`), weil die Kotlin-Guard-Logik nicht portiert ist. Im
strikten Modus wird die echte Kette bereits bei 36→37 abgelehnt, ohne
dass etwas angewendet wird. Quelle <36 wird abgelehnt (Legacy-
Konvertierung nicht portiert).

Gesamtstand danach: **135 Tests**, fmt/clippy grün (2 `needless_borrow`-Lints behoben).

### 3.15 Settings-Export und Roundtrip (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `backup/src/export.rs` | `export_portable_settings`: exportiert die oeffentlichen Store-Eintraege als `PortableSettings` (v1) mit Type-Resolver-Callback (unbekannte Keys → STRING, verlustfrei da alles Strings sind) und Secret-Ausschluss; dokumentierte Abweichung: Original exportiert credential Keys teils mit | 2 inkl. **Export→JSON→Parse→Apply-Roundtrip** (alle Werte und Typen bleiben erhalten) |

Damit ist der Settings-Backup-Kreis geschlossen: Store → Export → ZIP schreiben → ZIP lesen → Validieren → Anwenden. Gesamtstand: **137 Tests**, fmt/clippy grün.

### 3.16 YouTube-Vertragsschicht (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `youtube/src/client.rs` | `HttpTransport`-Port (bewusst ohne HTTP-Bibliothek, Entscheidung offen), `HttpRequest`/`HttpResponse` mit `body_text_limited` (Original-Limits 2/4/16 MiB aus `BoundedResponse.kt`/`YouTubeRepository.kt`), Innertube-Konstanten (WEB_REMIX), `InnerTubeClient` mit `browse_request`/`execute`/`browse` gegen Mock-Transport | 8 |

Gesamtstand danach: **145 Tests**, fmt/clippy grün. Die YouTube-Crate hat
damit ihre Vertragsschicht; echte HTTP-Anbindung (reqwest/ureq —
Entscheidung offen) und Endpunkt-Parser folgen.

### 3.17 Kotlin-Migrationslogik integriert — Kette 36→73 laeuft komplett (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `db/src/migration_logic.rs` (Subagent impl-miglogic, im Workspace verifiziert) | `apply_kotlin_logic(conn, from, to)`: portiert `normalizeLegacySpeedDial` (Merge/Rename + `index`-Spalte), die Spalten-Guards (38→39: subtitleIds/albumId/albumName; 46→47: musicVideoType) und den No-op 37→38; Guards via sqlite_master/pragma_table_info; Drift-Test prueft Byte-Identitaet des generierten 38→39-SQL mit migrations_data.rs | 15 (in db) |
| `db/src/migrate.rs` (überarbeitet) | Runner ruft bei `has_kotlin_logic`-Schritten `apply_kotlin_logic` **statt** `sql_statements` auf (Doppel-Ausfuehrung vermeidet z.B. "duplicate column"); unbekannte markierte Schritte → `KotlinLogicRequired` mit Rollback; Parameter `allow_kotlin_logic_gaps` entfaellt (Logik ist jetzt portiert) | Runner-Tests angepasst |
| Echtdaten-Test (neu) | **Komplette Kette 36→73 laeuft durch**: 37 Schritte, user_version 73, alle 4 Logik-Schritte ausgefuehrt; zusaetzlich **Tabellenmengen-Abgleich**: migrierte DB == Entity-Menge der originalen `73.json` exakt | 1 |

**Wichtige Korrektur unterwegs:** Der frueher dokumentierte "Lenient-Modus scheitert bei 38→39"-Befund war ein **Test-Artefakt**: Rooms Schema-JSON speichert `createSql` mit `${TABLE_NAME}`-Placeholder, den der Test nicht substituierte (alle Tabellen hiessen literal `${TABLE_NAME}`). Nach Fix der Substitution laeuft die Kette komplett. Die fruehere Boundary-Doku in 3.14 ist damit ueberholt.

Gesamtstand danach: **159 Tests**, fmt/clippy grün (1 Doc-Lint im Subagenten-File behoben).

### 3.18 Legacy-Konvertierung <36 und Light-Baseline (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `backup/src/legacy_convert.rs` (Subagent impl-legacy, im Workspace verifiziert) | Port von `copyLegacyBackupTables`/`legacyBackupDataMigrations`: dynamische Spalten-Intersection, Bool-CASE-Konvertierung (<59), speed_dial←speed_dial_item mit berechnetem Index, cached_audio-'CACHE'-Kind, Required-Columns-Check, v1-importVersionOne (5 Statements), `legacy_data_migrations(version)` (6 Statements <45, 3 fuer 45, 2 fuer 46–50, leer ab 51), `require_supported_backup_database_tables` | 15 inkl. **android-v1.sql-Fixture** |
| Baseline | `home-light-anonymous-01.png` (Light Mode, themeMode=0-Ordinal-Seed) + Doku zu Ordinal-Seeding und Fokus-Problem der Captures | — |

Dokumentierte Abweichungen des Subagenten: zwei Connections statt ATTACH (zeilenweise
Übertragung), eigener `LegacyConvertError`, Ziel-Tabelle wird vor der Quell-Prüfung
geleert (Original-Verhalten per Test gepinnt). Nicht portiert (Caller-To-do im Moduldoc):
Transaktions-Wrapper, PROTECT_LEGACY_LYRICS_SQL, recoverLegacyUserLyrics,
removeLegacyOrphans, invalidateSongPlayTimeRepair.

Gesamtstand danach: **174 Tests**, fmt/clippy grün.

### 3.19 Identity-Hash-Pruefung (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `db/src/schema.rs` (Erweiterung) | `identity_hash_matches(conn, schema)`: vergleicht `room_master_table.identity_hash` einer DB mit dem `identityHash` des Schema-Exports (der Check, den das Original bei Backup-Validierung macht); `Ok(None)` ohne room_master_table | 4 (alle 38 Schema-Versionen haben nicht-leere Hashes) |

Gesamtstand: **180 Tests**, fmt/clippy grün. Backup-Integrationsseite (Report-Feld) als Caller-Entscheidung offen dokumentiert.

### 3.20 Secret-Store-Vertrag und Non-BMP-Fix (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `settings/src/secret_store.rs` (Subagent impl-secretstore, im Workspace verifiziert) | `SecretStore`-Trait, `FileSecretStore` (Properties-Codec, atomar Temp+Rename, 0600 unter Unix, `open` legt Pfad an) und `MemorySecretStore`; dokumentierte Abweichungen: `contains` statt hasKey, `remove` -> bool, `keys()` sortiert, `flush` schreibt immer, `open` bei unlesbarer Datei = Err statt Recovery | 9 (43 in settings) |
| `settings/src/properties.rs` (Bugfix) | **Non-BMP-Fix**: Der Subagent fand, dass Emoji als `\u1f600` (5 Hex-Ziffern) escaped wurden und nicht roundtrippten. Java escaped UTF-16-Surrogatpaare (`\ud83d\ude00`); escape() schreibt jetzt Paare, unescape() kombiniert sie; Lone-Surrogate bleiben literal | 1 neuer Test (Emoji-Roundtrip, Java-Format-Dekodierung, Lone-Surrogate) |

Gesamtstand danach: **190 Tests**, fmt/clippy grün.

### 3.21 YouTube-Fixture-Parser (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `youtube/src/parse.rs` (Subagent impl-ytparse, im Workspace verifiziert) | `parse_playlist_header` portiert die Kotlin-Logik aus `YouTubePlaylistParser.kt`/`YouTubeResponseParser.kt` gegen die echten Fixtures in `shared/src/desktopTest/resources/youtube/`: Titel/Owner/Song-Anzahl fuer album/curated/large/user/visitor (Assert-Werte deckungsgleich mit `PlaylistHeaderTest.kt`), Visitor-`first`-Wrapper rekursiv, fehlende Header/Titel als Fehler | 9 (17 in youtube) |

Dokumentiert nicht portiert: `musicDetailHeaderRenderer`-Legacy-Header, Microformat-Titel-Fallback,
Collaborator-Panel-Label, Legacy-Subtitle-Fallback. Gesamtstand: **199 Tests**, fmt/clippy grün.

### 3.22 Queue-Kern und Album-/Availability-Parser (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `playback/src/queue.rs` (Subagent impl-queue, im Workspace verifiziert) | `MusicQueue`-Port aus `MusicQueue.kt`/`QueueEnqueue.kt`/`QueueSource.kt`/`SpreadShuffle.kt`: `QueueEntry { key, song_id, title }` (Reduktion von `MusicQueueEntry(key, song)`, da das volle Song-Modell noch nicht portiert ist), `QueueSnapshot`, `MusicQueue` mit `new/len/is_empty/current/current_index/current_key/add_last/add_next(prevent_duplicates)/remove/move/clear/skip_to/peek_next/skip_next/skip_previous/advance_naturally/shuffle(seed)/unshuffle/set_repeat_mode/snapshot/restore`; eigener SplitMix64-PRNG; SpreadShuffle-Port (GAP_JITTER=0.4, SWAP_DISTANCE=16); nutzt `metrolist_core::RepeatMode` | 27 (27 in playback) |
| `youtube/src/parse_album.rs` (Subagent impl-ytparse2, im Workspace verifiziert) | `parse_album_header` -> `AlbumHeader { title, artist, year }` aus `greyed-album.json` ("4 Your Eyez Only"/"J. Cole"/"2016", Werte gegen `GreyedAlbumTest.kt` verifiziert) und `parse_availability` -> `AvailabilityInfo { is_available, unavailable_reason }` aus `unavailable-playlist.json` (false/"Interpol - Obstacle 1 (Extended Version)") und `unavailable-playlist-continuation.json` (gegen `UnavailablePlaylistTest.kt`); wiederverwendet `ParseError` aus `crate::parse` | 14 (31 in youtube) |

Dokumentierte Abweichungen (jeweils im Moduldoc): Queue — RepeatMode `One` wirkt nur in
`advance_naturally`, manueller Skip wrappt nur bei `All`; `shuffle` re-shuffelt statt zu
togglen; `remove` folgt `removeAt`-Semantik; Snapshot ohne repeat_mode; Queue-Source-
Partitionierungen (Empfehlungen/promoted suggestions) und Unavailable-Filter sind nicht
modelliert. Parser — fehlender Titel wird als Err statt "" gemeldet; nur der erste Artist;
Header-Suche descendiert ins ganze Dokument; Continuation-Fixtures sind konstruktionsbedingt
`is_available=false`.

Gesamtstand: **241 Tests**, fmt/clippy grün.

### 3.23 Artist-Audience-Parser mit 27 Locale-Fixtures (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `youtube/src/parse_artist.rs` (Subagent impl-ytaudience, im Workspace verifiziert) | Port von `YouTubeArtistParser.kt` (parseSubscriberCount/parseMonthlyListenerCount) und `FormatUtils.kt` (parseAudienceCount/monthlyListenersCount/monthlyAudienceText mit `AudienceCount`): locale-aware Kompaktzahlen ("59.3M", "59,3 Mio.", "5.93 क॰", "5930万"/"2.4億", arabisch "٢٫٤"), Subscriber-Anzeige mit LongOnly-Fallback, `parse_artist_audience` als neue Response-Ebenen-API mit `ParseError` aus `crate::parse`. Verifiziert gegen alle 27 Locale-Fixtures aus `shared/src/jvmSharedTest/resources/youtube/artist-counts/` mit den exakten Erwartungswerten aus `ArtistAudienceFixturesTest.kt` (1:1-Tabellenport inkl. LongOnly-Variante und Label-Checks) | 46 (77 in youtube) |

Dokumentierte Abweichungen (im Moduldoc): keine regex-Crate, daher drei Kotlin-Regexes von
Hand portiert; `\p{Nd}`/`\p{Zs}`/`\p{Cf}` als exakte Tabellen (Unicode 16, dasselbe JDK wie
das Original), `\p{L}`/`\p{M}`/`Char.isLetter` approximiert durch `char::is_alphabetic`
(Divergenz vermessen: im Fixture-Material keine lookahead-entscheidende Position betroffen);
`IGNORE_CASE` = nur ASCII-Folding (JVM-Semantik, gegen kotlin-stdlib 2.5.0 verifiziert);
Kotlin-Whitespace exakt portiert; Nullability als `Option`; Header-Suche descendiert ins
gesamte Dokument. Verifikationsmethodik des Subagenten: Java-Replica der Kotlin-Regexes
(JDK 25) als Ground Truth fuer alle Erwartungswerte plus codepoint-genaue Rueckverifikation
der Literale gegen die Kotlin-Quellen; der Kotlin-Test selbst wurde nicht ausgefuehrt.

Gesamtstand: **287 Tests**, fmt/clippy grün.

### 3.24 Equalizer-DSP und Presets (2026-12-30)

| Slice | Inhalt | Tests |
|---|---|---|
| `playback/src/equalizer.rs` (Subagent impl-equalizer, im Workspace verifiziert) | Port von `ParametricEqualizer.kt` (RBJ-Biquad-Kette PK/LSC/HSC/LPQ/HPQ, Preamp, Limiter mit Peak-Hold/Sustained-Overload/Release, Soft-Clipper) und `EqualizerProfiles.kt` (`FilterType`, `ParametricEqBand`, `EqualizerProfile`, Gain-Rundung auf 0.5-dB-Schritte ties-to-even, `create_equalizer_bands`, **11 Presets** mit exakten Gain-Tabellen, AutoEq/Equalizer-APO-Textparser `parse_parametric_eq`). Nur std, keine neuen Dependencies | 22 (49 in playback) |

Dokumentierte Abweichungen (im Moduldoc): Settings/JSON-Persistenz des `EqualizerProfiles`-
Objekts und `AutoEqCatalog.kt` (Ktor/Coroutines) nicht portiert; Kotlin-Exceptions -> `EqualizerError`/`None`; `update` vergleicht wertbasiert statt referenzbasiert; panic-freie Index-Guards; Rundung `round_ties_even` + eigener `roundToInt`-Helper; Rust-Enum-Casing (Originalnamen via `kotlin_name()`). Verifikation des Subagenten: Koeffizienten/Frequenzgaenge gegen unabhaengig per Python (RBJ-Cookbook) nachgerechnete Referenzwerte, Impulsantworten gegen Referenz-Rekurrenz, Limiter-Uebergaenge gegen unabhaengige Simulation, **Mutationstesting: 6 realistische Regressionen alle von den Tests gefangen**. Hinweis: einzelne Tests vergleichen bit-exakt (i16-Impulsantwort, Limiter-Steady-State 31519); auf dieser Maschine stabil, andere libm-Versionen (CI-Ziele) koennten ULPs abweichen — CI-Beobachtung offen.

Gesamtstand: **309 Tests**, fmt/clippy grün.

### 3.25 Crossfade und Sleep Timer (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `playback/src/crossfade.rs` (Subagenten-Datei, im Workspace integriert und verifiziert) | Port von `Crossfade.kt`: `PlaybackCrossfadeState<T>`/`PlaybackCrossfadeController<T>` (start/update/complete/cancel als synchrone Feldmutation statt StateFlow), `PlaybackCrossfadeSkip` mit `PLAYBACK_CROSSFADE_SKIP_MS` (300 ms), Equal-Power-Gain-Kurve `playback_crossfade_gains` mit Clamping und nextDown-Kante, `playback_crossfade_progress`, `should_start_playback_crossfade`, `playback_crossfade_duration_ms`, `playback_output_gain`, `playback_instance_id_for_current_player`. Nur std, keine neuen Dependencies | 22 |
| `playback/src/sleep_timer.rs` (Subagenten-Datei, im Workspace integriert und verifiziert) | Port von `SleepTimerController.kt`, `SleepTimerDefaults.kt`, `QueueSource.kt` (Queue-Source-Klassifikation) und desktop `SleepTimerDeadline.kt`/`DesktopQueueTransitions.kt`: `SleepTimerState`, `SleepTimerDefaults`, `SleepTimerDeadline` mit injizierbarer Clock, `remaining_output_ms`, `end_of_song_sleep_timer_progress`, `current_track_remaining_ms`, `FadeOut` mit `FADE_DURATION_MS` (60 s), `sleep_timer_phase`/`SleepTimerPhase`/`deadline_fade_gain`, `is_at_playlist_end` mit Queue-Source-Konstanten, `is_live_for_sleep_timer` mit `LivePlaybackResource`. Nur std, keine neuen Dependencies | 17 (88 in playback) |

Dokumentierte Abweichungen (im Moduldoc): Coroutines/StateFlow/Flow nicht portiert (Zustaende als plain fields, pollen statt collecten; Controller-Job-Control-Flow und `SleepTimerPlayer`-Interface bleiben Engine-Layer); Kotlin-Default-Argumente als explizite Parameter; `Long`-Overflow wrappt via `wrapping_*` wie die JVM; `Float.toLong()` -> `as i64` (gleiche Semantik); sin/cos nativ auf f32 statt f64-gerundet, Tests gegen Referenzwerte mit Toleranz statt bit-exakt; `coerceIn` als NaN-propagierende Helper; `1f.nextDown()` als privater `just_below_one()`-Helper ueber die Bitdarstellung, weil `f32::next_down` erst ab Rust 1.86 stabil ist und die Workspace-MSRV 1.85 betraegt (Clippy `incompatible_msrv`; Fix beim Integration im Hauptagenten, fuer 1.0 bit-identisch). Nicht portiert: `songsShareAlbum`/`playbackNormalizationGain` (brauchen Song-Modell bzw. Settings), Settings-Persistenz des Sleep Timers; `is_at_playlist_end` nimmt Queue-Source-Titel direkt entgegen statt an `MusicQueue` verdrahtet zu sein (Verdrahtung bleibt Player-Layer).

Gesamtstand: **348 Tests**, fmt/clippy grün.

### 3.26 HTTP-Transport (ureq) und Linux-SecretStore (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `youtube/src/transport_ureq.rs` (Subagent impl-ureq, im Workspace verifiziert) | `UreqTransport` implementiert `client::HttpTransport` mit ureq 3.6.1 (rustls/ring + gzip, Default-Features): sync/blocking passend zum Trait, `http_status_as_error(false)` (jeder HTTP-Status als `Ok(HttpResponse)`, Statusprüfung bleibt beim `InnerTubeClient`), Bounded-Response-Strategie 1:1 aus `BoundedResponse.kt` (Fast-Fail bei deklariertem Content-Length > Limit, sonst Lesen von max. limit+1 Bytes via `take`), konfigurierbare Connect-/Overall-Timeouts (Default 30 s), Connection-Pooling via ureq-`Agent`. Entscheidung **ureq statt reqwest**: sync-Trait ohne Async-Runtime-Baum, kleinerer Dep-Tree; in DEPENDENCIES.md dokumentiert | 7 (Loopback-Server: Roundtrip, GET, 404 als Ok, Connect-Fehler, Limit-Fast-Fail, Limit beim Lesen, Timeout) |
| `settings/src/secret_store_secret_service.rs` (Subagent impl-secretstore, im Workspace verifiziert) | `SecretServiceStore` implementiert `secret_store::SecretStore` auf Linux via secret-service 4.0.0 (`default-features = false`, `rt-async-io-crypto-rust`: zbus 4.4 + pure-Rust-Krypto aes/cbc/sha2/hkdf, kein OpenSSL; zbus 4.4 läuft neben slints zbus 5.19). Port aus `LinuxSecretServiceWriter.kt`/`PlatformSettings.desktop.kt`: ein Keyring-Item für den ganzen Store, Attribute service=`com.metrolist.desktop`/schema=`metrolist-settings`/account=`desktop-secrets` (portable `desktop-secrets-portable-<id>`), Label `Metrolist Desktop Secrets`, Payload `#metrolist-base64:`+Base64 (RFC 4648, Java-kompatibel inkl. unpadded) der Properties-Serialisierung aller Paare, Clear-Marker `__metrolist_clear__`, Record-Selection `maxBy(hasValues, modified, path)`. Sync über das `blocking`-Modul von secret-service (kein eigener Executor). Buffering/Flush wie `FileSecretStore` | 12 (Attribut-Mapping gegen Kotlin, Base64-Vektoren, Payload-Roundtrips, Buffering/Flush über Fake-Backend, Clear-Marker, Legacy ohne Präfix, Record-Selection, Debug-Redaction) |

Dokumentierte Abweichungen (im Moduldoc): keine Unlock-Prompt-State-Machine (unlesbare Items -> `connect`-Fehler, Caller fällt auf `FileSecretStore` zurück); kein Pending-Journal/`recover()`; Payload ohne `#comment`/`#timestamp`-Header (beide Seiten ignorieren Kommentare beim Laden); flush updated das bei `connect` selektierte Item statt neu zu selektieren; eigener Base64-Codec statt `base64`-Crate; `Debug` redigiert Values. **Verifikation**: Read-only-Probe auf dem Session-Bus des Entwicklungsrechners bestätigte ein bestehendes Item des Kotlin-Originals mit exakt dem portierten Attribut-Set (Attribut-Zuordnung empirisch bestätigt; keine Secret-Werte gelesen, nichts geschrieben/gelöscht). Nicht live verifiziert: `get_secret`/`set_secret` gegen einen realen Keyring (Side-effect-Verbot) — nachholen mit Nutzer-Freigabe. ureq wurde im Workspace gegen die aufgelöste Version 3.6.1 getestet (Subagent-Scratch gegen 3.5.2), Clippy `incompatible_msrv` (MSRV 1.85) sauber.

Gesamtstand: **367 Tests**, fmt/clippy grün.

### 3.27 Search- und Home-Parser gegen anonyme Live-Fixtures (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `youtube/fixtures/` (Hauptagent) | Anonym capturte echte WEB_REMIX-Responses (2027-01-01, kein Cookie/Auth/Visitor-Data, oeffentlicher Web-Key aus ytcfg): `search-daft-punk.json` (/search, query="Daft Punk", 33 Items), `browse-home.json` (/browse FEmusic_home, 3 Carousels/28 Items), `player-anon.json` (/player: anonym UNPLAYABLE mit videoDetails, ohne streamingData — dokumentiert die PoToken-Blockade). Capture-Bedingungen in `fixtures/README.md` | — |
| `youtube/src/parse_search.rs` (Subagent impl-searchparse, im Workspace verifiziert) | `parse_search_results` -> `SearchResults`/`SearchResultItem`/`SearchResultKind` (Song/Video/Artist/Album/Playlist/Episode/Podcast/Browse) mit Titeln, Interpreten inkl. Browse-IDs, video_id/browse_id, Dauer, Play-Counts, Jahr, type_label. Mapping-Semantik aus `YouTubeSearchOperations.kt` (Flex-Column-Runs, VideoType-Marker ATV/OMV/UGC, Fallback-Artists, extractYear-Pass). `ParseError` aus `crate::parse` wiederverwendet | 14 (Fixture-Werte per Python vorverifiziert; zusaetzlich Differential-Check: alle 33 Items feldidentisch mit unabhaengiger Python-Referenzimplementierung) |
| `youtube/src/parse_browse.rs` (Subagent impl-browseparse, im Workspace verifiziert) | `parse_home_shelves` -> `BrowseShelf`/`BrowseItem`/`BrowseItemType` aus `singleColumnBrowseResultsRenderer` -> `musicCarouselShelfRenderer` -> `musicTwoRowItemRenderer` (Titel, Subtitle, browse_id/params/video_id/playlist_id, Thumbnail, Typ-Ableitung). **Eingebauter `FEmusic_library*`-Filter** (`is_library_browse_id`) als Desktop-Home-Projekt-Regel — verwirft Shelves und Items mit Library-Browse-IDs. Mapping aus `YouTubeBrowseOperations.kt` | 9 (Fixture-Werte per Python vorverifiziert; Library-Filter gegen synthetische Mini-JSONs; Fehlerfälle ohne Panic) |

Dokumentierte Abweichungen (in den Moduldocs): Search — abgeflachtes Model statt `YTItem`-Hierarchie, erweitertes Type-Label-Set (Original quirk: "Artist"/"Episode"-Labels wurden zu Fallback-Artist-Namen), keine Continuations/Chips/Operation-Level-Features (Top-Result-Lookup, Card-Artist-Completion, Blocked-Content-Filter gehoeren in die App-Schicht). Browse — nur `musicTwoRowItemRenderer`, keine Chips/Continuation-Token/List-Style-Shelves, Titel ungetrimmt wie Kotlin `firstRunText`, `playlist_id` als Ergaenzung ueber das Original hinaus. Clippy-Nacharbeit beim Integration: 3x `map_or(false, ..)` -> `is_some_and(..)` in parse_search.rs (Subagent-Scratch lief nur `cargo test`, nicht Clippy). **Nicht moeglich/geplant**: Player-/Streaming-Parser — anonyme /player-Antwort ist UNPLAYABLE ohne PoToken (WebView-Minting ist ein spaeterer, separat freigegebener Block).

Gesamtstand: **390 Tests**, fmt/clippy grün.

### 3.28 FFmpeg-Decoder-Slice und Audio-Out-Entscheidung (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `playback/src/decoder.rs` (Subagent impl-decoder, im Workspace verifiziert) | `decode_audio_file` auf Basis **ffmpeg-next 9.1.0** (ffmpeg-sys-next 9.1.1, dynamisches Linken via pkg-config gegen System-FFmpeg n9.1): Demuxer öffnet lokale Datei oder HLS-Playlist, erster Audio-Stream, alle Frames dekodiert, libswresample konvertiert zu interleaved f32 bei nativer Rate/Kanalzahl (1:1, nur Format-/Planar-Konvertierung). `DecodedAudio { sample_rate, channels, samples }` mit `frames()`/`rms()`, `DecodeError` (Io/Init/Demux/NoAudioStream/Decode/Resample) mit Display+Error. `ffmpeg_next::init()` einmal pro Prozess via OnceLock. Semantische Referenz: Kotlin `AudioDecoder.kt`/`FFmpegFrameGrabber.kt`/`AudioPlayer.kt` (nur Decode-Semantik, nicht die JavaCPP-Maschinerie) | 6 (aac-140.m4a: 44100 Hz/2ch/88200 Frames exakt = 2,0 s; opus-251.webm: 48000 Hz/2ch/96000 Frames; hls.m3u8 über 3 .ts-Segmente: 44100 Hz/2ch/90112 Frames; **bit-exakter Abgleich gegen ffmpeg-CLI-Referenz über alle 176400 Samples** (Differenz 0); Fehlerfälle ohne Panic) |
| DEPENDENCIES.md (Hauptagent) | Audio-Out-Entscheidung: **cpal als portable Basis** (ALSA unter Linux, WASAPI unter Windows; cpal 0.18.2 baut auf dem Entwicklungsrechner gegen ALSA verifiziert) statt nativer PipeWire-Direktansteuerung wie im Original — eine API für beide Zielplattformen; native pipewire-Crate für Device-Monitor-/Low-Latency-Parität bleibt spätere Option. Einbindung folgt im Audio-Out-Slice | — |

Dokumentierte Abweichungen (im Moduldoc): ganzer File → ein `Vec<f32>` statt Streaming; f32 statt S16 (passt zum Equalizer/Crossfade-DSP); keine Netzwerk-Optionen, kein Video, kein Requested-Output-Format; Resampler lazy aus dem ersten Frame, konstantes Format vorausgesetzt (Mid-Stream-Change → `Resample`-Fehler); Encoder-Delay-Trimming wie libavformat/libavcodec-Default (= ffmpeg-CLI-Verhalten, gegen das getestet wird). **Versionskopplung**: ffmpeg-next 8.x kompiliert nicht gegen FFmpeg-9.1-Header (16 Fehler), Major 9 nötig; ffmpeg-next/ffmpeg-sys-next 9.x nutzen edition 2024 → effektive Mindest-rustc 1.85 = exakt die Workspace-MSRV (kein Spielraum nach unten; verifiziert mit rustc 1.97.1, ein Build mit exakt 1.85 war mangels installierter Toolchain nicht möglich — offen). MSRV des Dep-Baums: keine Crate deklariert rust-version > 1.85.

Gesamtstand: **396 Tests**, fmt/clippy grün.

### 3.29 Audio-Out (cpal) und DSP-Player-Kette (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `playback/src/audio_out.rs` (Subagent impl-audioout, im Workspace verifiziert) | Audio-Out auf Basis **cpal 0.18.2** (Entscheidung aus 3.28): `list_output_devices` (Enumeration über default_host, ausfallende Geräte werden übersprungen), hardware-unabhängige `ConfigRange`/`SampleFormatInfo`-Repräsentation mit dünnen cpal-Adaptern, reine Verhandlungslogik `choose_output_config` (Kanäle exakt, Rate geclampt/nächstgelegene, Ties: f32>f64>i32>i16>u16 dann höhere Rate), `play_buffer` spielt einen f32-Puffer genau einmal auf dem Default-Device (Sample-Konvertierung f32→i16/u16/i32/f64 mit Clipping/Rundung, Callback nur Atomics+Condvar, `PlaybackHandle::wait_until_done`/`stop`), `AudioOutError` mit Display+Error | 18 grün + 1 `#[ignore]` (Verhandlung 9, Konvertierung 4, Callback-Mechanik 3, Input-Validierung, Enumerations-Smoke in beiden Fällen grün) |
| `playback/src/player.rs` (Subagent impl-playerchain, im Workspace verifiziert) | Reine DSP-Kette ohne Audio-Hardware: `PlaybackGains { volume, sleep_timer_gain, transition_gain, normalization_gain }` (Default 1.0) mit `output_gain()` via `crossfade::playback_output_gain`; `process_buffer`/`process_file`: dekodiertes PCM → optional `ParametricEqualizer` (`process_pcm_float`, Config-Preamp als output_gain_db gemäß Kotlin `AudioRenderer.kt`, Kette Biquads→Profil-Preamp→Config-Preamp→Limiter) → Output-Gain pro Sample. `PlayerError` (Decode/Equalizer) | 7 (Identity bit-exakt, volume=0.5 exakt, volume=0 Stille, BASS-Preset messbar, Reihenfolge EQ→Gain doppelt nachgewiesen inkl. Limiter-Engagement bei ±0.95-Vollpegel+12 dB, process_file-Erfolg, Fehlerfall ohne Panic) |

Dokumentierte Abweichungen/Ehrlichkeit: **Live-Wiedergabe ungetestet** — der Sinus-Test (`plays_sine_on_default_device`) ist `#[ignore]` und wurde bewusst nicht ausgeführt (hörbarer Ton auf dem Rechner des Nutzers = Side-Effect); ALSA meldet in der Build-Umgebung kein nutzbares Default-Device, der Enumerations-Smoke-Test ist in beiden Fällen grün. Manueller Nachhol-Test auf dem Desktop: `cargo test -p metrolist-playback -- --ignored`. Kein Resampling im Audio-Out (Rate-Mismatch → Pitch-Shift, späterer Slice); `#[ignore = "Grund"]` erst ab Rust 1.88 → plain `#[ignore]` mit Doc-Begründung (MSRV 1.85). Player-Kette: frischer Equalizer pro `process_buffer` (One-Shot; Streaming-Player sollen die Instanz halten), Output-Gain als Sample-Multiplikation statt Line-Volume (äquivalent für lineare Stufe nach EQ).

Gesamtstand: **421 Tests** (+1 ignored Live-Test), fmt/clippy grün.

### 3.30 Theme-Port Slice 1: HCT/CAM16-Farbkern und Theme-Daten (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `ui/src/theme/color.rs` (Subagent impl-themecolor, im Workspace verifiziert) | Port des material-color-utilities-Farbkerns aus der Upstream-Java-Revision **bd811e4ca2ab94c4ce3cadc89c19b1820b9704b3** (die MaterialKolor 6.1.0 pinnt, `gradle/mcu-upstream.lock.json`): `MathUtils`, `ColorUtils` (inkl. hinzugefügtem `luminance`), `Contrast` (aus java/contrast/Contrast.java), `ViewingConditions` (Default = Java DEFAULT: D65/200 lx/L*50/Surround 2.0), `Cam16`, `HctSolver` (inkl. maschinell extrahierter CRITICAL_PLANES[255]), `Hct`. ARGB durchgehend u32. Java-Math-Semantik exakt nachgebildet: `signum` (±0.0), NaN-propagierendes `max`, wrappende `(int)`-Narrowing-Casts (entscheidend für Out-of-Gamut/Inf-Fälle), Java-Operationsreihenfolge bei rad/deg | 27 (Golden Vectors: vollpräzise Dumps aus der gepinnten Java-Referenz via javac 25 — nie aus dem Rust-Code berechnet — plus literale Goldens aus den Upstream-TS/Swift-Testsuiten derselben Revision: CAM16-Primärfarben, 512-Farben-HCT-Roundtrip exakt, 924-Kombinations-Property-Loop, 12 Color-Relativity-Fälle, differenceDegrees-Gitter, Kanal-Roundtrips 256 Werte; NaN/±Inf-Robustheit Java-identisch; läuft auf rustc 1.97.1 UND 1.85, Clippy auf beiden sauber) |
| `ui/src/theme/data.rs` (Subagent impl-themedata, im Workspace verifiziert) | Metrolist-eigene Theme-Daten und reine Logik aus `shared/.../ui/theme/`: `spacing` (4/8/16/24/32/48), `METROLIST_SHAPE_RADII` (16 Felder: 5 MetrolistShapes + 10 ComponentShapes + grid_cell), `GRID_CELL_INSET` (4), `METROLIST_TYPOGRAPHY` (15 Styles mit fontSize/lineHeight/letterSpacing/weight, FontWeight 400/500/600/700), `ThemePaletteStyle`/`PaletteStyle` (je 9) + `resolve_palette_style` (inkl. DYNAMIC-Artwork-Zweige) + `dynamic_artwork_palette_style(chroma, is_fallback_seed)` (Schwellen 24/48, Fallback 0xFF4285F4 → Monochrome), `PURE_BLACK_ROLES` (exakt 10 Rollen) + `pure_black()`, `ColorSchemeRoles` (19 Rollen) mit `is_legible` (12 Rollen, 4.0/2.5, Luminanz-Ordering, eigene sRGB-EOTF-Linearisierung gegen androidx-Quellen verifiziert) + `or_if_illegible`, `validate_seed` (Default 0xFF6750A4), `sanitize_contrast` (coerceIn 0..1, nicht-finit → 0), eigene `Color { argb: u32 }` mit `luminance`/`contrast_ratio` | 26 (Golden Values per grep gegen die Kotlin-Dateien verifiziert; Luminanz/Kontrast-Goldens unabhängig per python3 nach dem androidx-Algorithmus nachgerechnet — ein zunächst falsch hardcodierter Wert wurde dadurch korrigiert; resolve_palette_style alle 9 Styles inkl. Chroma-Grenzen 23.9/24.0/47.9/48.0; pureBlack exakt 10 Rollen/9 unangetastet; isLegible-Grenzfälle; läuft auf rustc 1.97.1 UND 1.85) |
| `ui/src/theme/mod.rs` + `ui/src/lib.rs` (Hauptagent) | Verdrahtung: `pub mod theme` mit `color` + `data` und Re-Exports (alle Namen vor Pipeline per grep verifiziert) | — |

Dokumentierte Abweichungen/Grenzen (in den Moduldocs): color.rs — Clippy-Allows mit Begründung (excessive_precision für Vollpräzisions-Golden-Literale, manual_range_contains um NaN-Semantik zu erhalten, unused_assignments für Java-Definite-Assignment); `viewed`/`xyz_in_viewing_conditions` pub statt package-private (für Folgeslices); TS-Contrast-Tests bewusst nicht übernommen (TS-Port clamped Tones, gepinnte Java-Revision nicht — Goldens stattdessen aus Java gedumpt). data.rs — u32-ARGB kann nicht-finit nicht darstellen (Default-Seed-Fallback in validate_seed defensiv/unerreichbar, stattdessen alpha<1-Retry getestet); exakte 4.0/2.5-Kontrastgrenzen mit 8-bit-sRGB nicht konstruierbar (nächstgelegene konstruierbare Verhältnisse 3.9992/4.0585 bzw. 2.4843/2.5237 gepinnt, gilt auch fürs Kotlin-Original); `largeIncreased`-Shape-Varianten nicht portiert (M3-Bibliotheks-Defaults); morphSafe() entfällt (Compose-Workaround); Typografie nur Metriken (FontFamily/Locale = Compose-Runtime); dynamicArtworkPaletteStyle über chroma-Parameter entkoppelt (Hct.fromInt kommt aus color.rs, Verdrahtung in Folgeslice). Nicht portiert (Folgeslices): TonalPalette, Score, Quantizer, DynamicScheme/ColorSpec (Scheme-Generierung — Golden Role Data liegt schon unter /tmp/MaterialKolor/.../UpstreamRoleGoldenData.kt, 518 Zeilen), Artwork-Seed-Extraction, parseThemeSeedColor.

Gesamtstand: **474 Tests** (+1 ignored Live-Test), fmt/clippy grün.

### 3.31 Theme-Port Slice 2: Paletten, Score, Quantizer und Scheme-Generierung (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `ui/src/theme/palette.rs` (Subagent impl-themepalette, im Workspace verifiziert) | Port aus Upstream-Java bd811e4: `TonalPalette` (from_int/from_hct/from_hue_and_chroma/tone/hct inkl. Key-Color-Binary-Search, Cache hinter Mutex, Yellow-T99-Averaging, `Clone` für den Scheme-Slice), `CorePalette` (of/from_hct/content_of, error-Palette hue 25/chroma 84), `Score` (score/score_with, insertion-ordered Slides statt Map — Reihenfolge ist tie-break-relevant), `QuantizerCelebi` — das in dieser Revision intern **QuantizerWu + QuantizerWsmeans** nutzt, beide voll mitportiert inkl. **bit-exaktem java.util.Random(0x42688)**, stabiler Sortierung (total_cmp) und wrapping i32-Arithmetik | 12 neue (43 im Scratch inkl. color.rs-Tests; auf rustc 1.85 UND 1.97 grün, Clippy auf beiden sauber) |
| `ui/src/theme/scheme.rs` (Subagent impl-themescheme, im Workspace verifiziert) | Port aus Upstream-Java bd811e4: `Variant`/`TonePolarity`/`ContrastCurve`/`DeltaConstraint`/`ToneDeltaPair`/`SpecVersion`/`Platform`, `Role`-Enum mit exakt den **59 Rollen** aus UpstreamRoleGoldenData.kt, `MaterialDynamicColors::all_dynamic_colors`, `DynamicScheme` (pub Felder, `new` mit Fallback + Error-Default from_hue_and_chroma(25,84), `with_mode`, 9 Varianten-Konstruktoren tonal_spot/neutral/vibrant/expressive/fidelity/content/rainbow/fruit_salad/monochrome, `role_argb`/`role_hct`/`role_tone` + 59 benannte Getter via Macro), `DislikeAnalyzer` + `TemperatureCache` (für FIDELITY/CONTENT-Pfade). **Nur SPEC_2025 portiert** (Metrolist nutzt exklusiv SPEC_2025; SPEC_2026-Anfrage panikt mit klarer Meldung, SchemeCmf nicht portiert — Metrolist nutzt Cmf nicht) | 14 neue + Fuzz-Test (54 Lib-Tests im Scratch) |
| `ui/src/theme/mod.rs` (Hauptagent) | Verdrahtung `pub mod palette; pub mod scheme;` + Re-Exports (Namen vor Pipeline per grep verifiziert); Tests selbst-enthalten (keine /tmp-Zugriffe zur Laufzeit — per grep verifiziert) | — |

Verifikation (beide Slices): **72 Golden-Fälle × 59 Rollen = 4248 Werte bit-exakt** — 6 SPEC_2025- und 6 SPEC_2021-Fixture-Zeilen wörtlich aus `UpstreamRoleGoldenData.kt`, die übrigen 60 Fälle aus javac-Dumps der gepinnten Java-Revision (vorher cross-validiert: Dumps == Fixture auf allen 12 Zeilen, 0 Mismatches) — plus **differenzieller Fuzz: 2000 Zufallsfälle (Variante, 1–2 Seeds, dark/light, Kontrast −1..1, PHONE/WATCH, SPEC_2021/2025) = 118.000 Rollenwerte bit-exakt, 0 Mismatches** gegen die Java-Referenz. Quantizer gegen `UpstreamQuantizerGoldenData.kt` (96 Pixel → 8 Entries) verifiziert; Java-Dump reproduziert die Golden-Einträge bit-for-bit (Cross-Check der Quellen).

Wichtiger Befund (im Moduldoc dokumentiert): Fixture-Zeilen mit Label `Fidelity|SPEC_2025`/`FruitSalad|SPEC_2025` lösen dank `maybeFallbackSpecVersion` **effektiv mit SPEC_2021** auf (Paletten aus den angefragten SPEC_2025-Gettern) — der Port repliziert dieses Hybrid-Verhalten exakt, die Fixture-Werte bestätigen es. Weitere dokumentierte Deviations: Role-Enum statt DynamicColor-Closure-Graph (inkl. 2025-Extensions, die Felder auch durch null ersetzen; die 4 `*Dim`-Rollen sind bei ColorSpec2025 frische Farben ohne extendSpecVersion und gelten bei jeder effektiven Spec); deprecated scheme/Scheme.java nicht portiert (superseded); Android-only-Rollen nicht portiert (nicht in den 59); Java-Math-Semantik repliziert; atan2/hypot/pow/cos auf Rust-f64-Methoden (~1-ulp-Risiko durch HotSpot-Intrinsics, in 2000 Fuzz-Fällen inkl. aller TemperatureCache-Pfade nicht aufgetreten). Wsmeans-Quirks der Revision 1:1 portiert (u.a. Skip-Check liest sortierte Distanzzeile, Kandidat gegen clusters[j] — sieht nach Upstream-Bug aus, ist gepinntes Verhalten, durch Golden-Tests verifiziert; max_colors==0 panikt wie Java AIOOBE).

Gesamtstand: **501 Tests** (+1 ignored Live-Test), fmt/clippy grün.

### 3.32 Theme-Port Slice 3: End-to-End-Verdrahtung und Artwork-Seed (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `ui/src/theme/apply.rs` (Hauptagent, im Workspace verifiziert) | `generated_color_scheme`: Port von MaterialKolor `Color.toDynamicScheme` (ktx/DynamicScheme.kt) — mapping aller 9 `PaletteStyle`-Werte auf die Scheme-Varianten-Konstruktoren mit SPEC_2025 (Metrolist `generatedColorScheme`) und Platform PHONE (upstream `DynamicScheme.DEFAULT_PLATFORM`). `theme_color_scheme`: Port von CommonTheme.kt `themeColorScheme` — `validate_seed` (isOpaqueAndFinite → alpha=1-Retry), `sanitize_contrast` (coerceIn 0..1, nicht-finit → 0), `resolve_palette_style` mit aus `Hct::from_int(seed).chroma()` berechneter Chroma für den DYNAMIC+Artwork-Zweig (Kotlin: `Hct.fromInt(seedColor.toArgb()).chroma()`), Scheme-Generierung und Legibility-Fallback auf den Default-Seed (`seed == DefaultThemeColor || scheme.isLegible(isDark)`). `scheme_roles`: 19-Rollen-View (`ColorSchemeRoles`) aus einem `DynamicScheme` via `role_argb`. `select_artwork_seed_color`: Port von CommonTheme.kt — Bounded-Sampling auf max. 128x128 (`x = (index % sampleWidth) * width / sampleWidth`, `y = (index / sampleWidth) * height / sampleHeight` in Kotlin-Int-Arithmetik), Alpha < 128 Skip (`pixel ushr 24 < 128`), Opaque-Forcing (`pixel or 0xFF000000`), First-Seen-Order-Counts, `Score::score_with(&counts, 4, ARTWORK_FALLBACK_SEED_COLOR, true)[0]` (MaterialKolor-Transformer-Defaults desired=4/fallback=0xff4285f4/filter=true, Kotlin `.first()`); width/height <= 0 → DefaultThemeColor, keine validen Pixel → ArtworkFallbackSeedColor | 14 (Style-Mapping aller 9 Varianten gegen Direkt-Konstruktoren über alle 59 Rollen; theme_color_scheme == Direkt-Konstruktor für fixe Styles × light/dark; DYNAMIC ohne Artwork = TonalSpot; Chroma-Schwellen high→Vibrant, low→Neutral, mid→TonalSpot, Fallback-Seed→Monochrome; Legibility-Fallback-Entscheidung als extrahierte reine Funktion `needs_default_seed_fallback` mit synthetischen illegible Rollen + Default-Seed-Shortcircuit + Real-Scheme-Sanity; Sampling-Gitter (256x256→128x128=16384 Requests mit exakten Koordinaten (0,0)/(2,0)/(0,2)/(254,254); 100x50→5000); Alpha-Grenze 127→Skip/128→Keep+Opaque-Forcing; 2x2-Bild First-Seen-Counts [(A,2),(B,1),(C,1)] + Score-Konsistenz; Dimensionen <= 0; alle transparent → Fallback) |

Dokumentierte Abweichungen (im Moduldoc): Rueckgabe ist das portierte `DynamicScheme` (59 Rollen) statt Compose-`ColorScheme`; `scheme_roles` extrahiert die 19-Rollen-View; mit u32-ARGB ist der Kotlin-Pfad `seed == null → DefaultThemeColor` unerreichbar (jedes u32 ist finit; alpha<1-Retry gelingt immer) — `validate_seed` spiegelt das, der `seed == DefaultThemeColor`-Shortcircuit bleibt exakt erhalten; die Kotlin-Open-Addressing-Hashtabelle von `selectArtworkSeedColor` ist Implementierungsdetail — der Port hält das beobachtbare Verhalten (First-Seen-Reihenfolge + Counts) mit HashMap+Vec; `rememberArtworkSeedColor` (Compose/Coil-Bildladung) und `getGradientColors` (HSV-Helper) nicht portiert (UI-Runtime). Die Legibility-Fallback-Entscheidung ist als reine Funktion `needs_default_seed_fallback` extrahiert, damit der Zweig ohne natürlich illegibles generiertes Scheme testbar ist.

**Dynamic Color ist damit funktional komplett** (Farbkern → Paletten/Score/Quantizer → Scheme-Generierung → End-to-End-Verdrahtung inkl. Artwork-Seed).

Gesamtstand: **515 Tests** (+1 ignored Live-Test), fmt/clippy grün.

### 3.33 UI Slice 1: App-Shell mit 5-Tab-Navigation und Dynamic-Color-Theme (2027-01-01)

| Slice | Inhalt | Tests |
|---|---|---|
| `ui/ui/app-window.slint` (Hauptagent, erweitert) | App-Shell statt leerem Fenster: `NavTab`-Komponente (M3-Selektionspille 56x32/16px Radius mit geometrischem Icon-Platzhalter, Label 12px, selected/unselected-Farben) + Fenster mit 96px-Navigationsrail (`surface_container`) und den 5 Desktop-Tabs aus dem navigation.md-Inventar in Original-Reihenfolge, 1px-`outline_variant`-Trennlinie, Inhaltsplatzhalter mit aktuellem Tab-Label; Theme-Farben als `in property <color>` mit Dark-Baseline-Defaults (Rust setzt sie), `current-tab` als internes Property + `tab-selected(int)`-Callback | — (Slint; Projekt-Regel: keine kodierten UI-Tests) |
| `ui/src/shell.rs` (Hauptagent, neu) | `TabInfo { id, label_key, icon_outlined, icon_selected }` + `DESKTOP_TABS` (5 Tabs mit IDs HOME/LIBRARY/HISTORY/STATISTICS/LISTEN_TOGETHER, String-Keys home/filter_library/menu_history/statistics/desktop_navigation_together, Outlined/Selected-Icon-Namen exakt aus navigation.md); `apply_theme(window, seed, is_dark, palette_style)` — generiert das Scheme über `theme_color_scheme` (inkl. Legibility-Fallback) und setzt die 7 Shell-Farben (background, surface_container, secondary_container, on_secondary_container, on_surface, on_surface_variant, outline_variant) aus `role_argb`; `slint_color`-ARGB→slint::Color-Konvertierung | 3 (Tab-Metadaten gegen Inventar, ARGB-Kanalreihenfolge der Slint-Konvertierung, Default-Seed 0xFF6750A4) |
| `ui/src/lib.rs` + `app/src/main.rs` (Hauptagent, erweitert) | `pub mod shell;`; main startet das Fenster und wendet das Theme an (Default-Seed, TonalSpot, dark-Default wie das bisherige Skeleton — System-Theme-Folgen kommt mit der Settings-Slice) | — |

Dokumentierte Platzhalter/Grenzen (in den Dateien kommentiert): englische Tab-Labels als Platzhalter bis zur Lokalisierungs-Slice (String-Keys in `DESKTOP_TABS` erhalten); geometrische Icon-Platzhalter bis zur Icons-Slice (Icon-Namen in `DESKTOP_TABS` erhalten); Screen-Inhalte Platzhalter bis zu den Screen-Slices; persistierte Tab-Reihenfolge/Sichtbarkeit/`listenTogetherEnabled` und Sidebar-Editor sind Settings-Slices; das Fenster wurde nicht gestartet (hörbarer/sichtbarer Side-Effect auf dem Desktop des Nutzers) — verifiziert ist Build + Clippy + Tests. Slint-Lektion: intern zugewiesene Properties muessen plain `property` statt `in property` sein ("Assignment on an 'in' property").

Gesamtstand: **518 Tests** (+1 ignored Live-Test), fmt/clippy grün, App-Binary baut.

### 3.34 UI Slice 2: Home-Screen mit live anonymen Innertube-Daten + JSON-Bugfix (2027-01-20)

| Slice | Inhalt | Tests |
|---|---|---|
| `ui/src/locale.rs` (Hauptagent, neu) | Content-Locale-Ableitung (`hl`/`gl`) aus der System-Locale (`LC_ALL` → `LC_MESSAGES` → `LANG`, Standard-C-Bibliotheks-Priorität): `parse_locale_env` strippt Codeset/Modifier, validiert Sprachsegment (2–3 alphanumerisch, lowercased) und Länder segment (2 alpha uppercased oder 3 Ziffern M49); nicht ableitbar → `("", "")` und die Request-Builder lassen `hl`/`gl` **weg** (Server-Default) statt Englisch hardcodiert (Projekt-Regel). Ergebnis ist JSON-sicher (nur ASCII-alphanumerisch) | 4 (Formen de_DE.UTF-8/en_US/fr/sr_RS@latin/de-DE/es_419; C/POSIX/leer/ungültig → leer; ungültiges Land wird weggelassen statt geraten; JSON-Sicherheit inkl. Injection-Versuch) |
| `ui/src/home.rs` (Hauptagent, neu) | `fetch_home_shelves()`: anonymer Live-Fetch über `UreqTransport` + `InnerTubeClient::browse("FEmusic_home")` mit abgeleiteter Locale, geparst mit `parse_home_shelves` (Library-Filter inklusive); öffentliche WEB_REMIX-Keys/Version als dokumentierte Konstanten (öffentliche Client-Kennung aus ytcfg, kein Secret); `flatten_shelves` → `HomeRowData` (Header-Zeile pro Shelf + Item-Zeilen, Slint hat keine verschachtelten Models); `to_slint_rows` → generiertes `HomeRow`; `load_home(window)`: Hintergrund-Thread + `Weak::upgrade_in_event_loop`, setzt `home-rows`-Model/`home-state`/`home-error-detail`; `HomeError` (Transport/Parse) | 3 + 1 ignored live (Fixture-Flatten: 3 Header + 28 Items = 31 Zeilen, Header-Positionen [0,11,21], erster Shelf „Party music“, erstes Item „Hip-Hop Classics“; Slint-Konvertierung; leer; **Live-Test manuell grün: echter anonymer Fetch liefert Shelves mit Items**) |
| `ui/ui/home-view.slint` + `ui/ui/app-window.slint` (Hauptagent) | `HomeView`-Komponente (Loading/Ready/Error-Zustände, `ListView` über das abgeflachte Row-Model, Shelf-Header hervorgehoben in `primary`, Item-Karten in `surface_container` mit Titel/Subtitle) — importiert über `std-widgets.slint` (ListView ist Std-Widget); AppWindow enthält HomeView für Tab 0, Platzhalter für die anderen Tabs; neue Properties `home-rows`/`home-state`/`home-error-detail`/`color-primary` | — (Slint; keine kodierten UI-Tests laut Projekt-Regel) |
| `youtube/src/client.rs` (Hauptagent, **Bugfix**) | **Latenter JSON-Konstruktionsfehler in `browse_request` gefixt**: die format!-basierte Klammerzählung platzierte `browseId` außerhalb des Root-Objekts und hängte überzählige schließende Klammern an — die Mock-Tests prüften nur Substrings und blieben grün, der echte Server antwortete mit HTTP 400. Konstruktion jetzt mit explizitem `push_str` (`client_context_fields_json` liefert die inneren Felder ohne Klammern; `context_json` = `{"context":{"client":{...}}}` mit 3 opens/3 closes; `browse_request` = `{"context":{"client":{...}},"browseId":"..."[,"params":"..."]}`). Zusätzlich: leere Locale-Werte werden als Felder weggelassen (`locale_json`) statt als leere Strings gesendet | 4 neu (2 Locale-Omission + **2 Struktur-Tests, die das Body/context-JSON wirklich parsen** und clientName/clientVersion/hl/gl/browseId/params auf Struktur prüfen — Substring-Tests allein hatten den Bug nicht gefangen) |
| `ui/src/lib.rs`, `ui/Cargo.toml`, `ui/src/shell.rs`, `app/src/main.rs` (Hauptagent) | `pub mod home; pub mod locale;`; `metrolist-youtube`-Dependency für die UI-Crate; `apply_theme` setzt zusätzlich `color-primary`; main ruft nach `apply_theme` `load_home(&window)` auf (Home ist Default-Tab) | — |

**Live-Verifikation (anonym, read-only, laut Projektregeln erlaubt)**: `cargo test -p metrolist-ui -- --ignored home_live` → grün (0,55 s): der Fetch mit der auf dieser Maschine abgeleiteten Locale (LANG=de_CH.UTF-8 → hl=de, gl=CH) liefert echte Home-Shelves mit Items. Der erste Lauf schlug mit HTTP 400 fehl und deckte dadurch den JSON-Bug auf; nach dem Fix erfolgreich. Slint-Lektionen: `ListView` ist ein Std-Widget und braucht `import { ListView } from "std-widgets.slint"`; `#[ignore = "Grund"]` erst ab Rust 1.88 → plain `#[ignore]` (MSRV 1.85); Model-Setter-Pattern `ModelRc::new(VecModel::from(rows))`, Thread→UI über `Weak::upgrade_in_event_loop`.

Gesamtstand: **529 Tests** (+2 ignored Live-Tests: Audio + Home), fmt/clippy grün, App-Binary baut, Live-Home-Fetch verifiziert.

### 3.35 UI Slice 3: Search-Screen mit live anonymer Suche (2027-01-20)

| Slice | Inhalt | Tests |
|---|---|---|
| `youtube/src/client.rs` (Hauptagent, erweitert) | `push_json_string` (JSON-Escaping für User-Input: `"`, `\`, Kontrollezeichen als `\u00xx`, UTF-8 passthrough), `search_request(query)` — Body `{"context":{"client":{<fields>}},"query":"..."}` mit escaptem Query, Endpunkt `/search?key=...`, Content-Type-Header; `search(query)` — execute + `body_text_limited(SMALL_RESPONSE_LIMIT)` (2-MiB-Kategorie des Originals) | 3 (Escape-Roundtrip: Query mit `"` `\` Newline Tab wird als valides JSON geparst und round-trippt unverändert; Transport-Ausführung + URL; Response-Limit → `ResponseTooLarge` bei 2 MiB + 1) |
| `ui/src/search.rs` (Hauptagent, neu) | `fetch_search(query)` (anonym, Locale aus `content_locale`, öffentliche Key/Version-Konstanten aus home.rs wiederverwendet), `flatten_results` (Kind-Label aus `type_label` oder Kind-Name; Subtitle = Artists + optional Jahr + Play-Count, mit „ • “ verbunden), `to_slint_rows`, `load_search(window, query)` (Hintergrund-Thread + `upgrade_in_event_loop`, leerer Query wird ignoriert, Zustände idle/loading/ready/error) | 3 + 1 ignored live (Flatten mit/ohne type_label, Subtitle-Zusammenbau, Slint-Konvertierung; **Live-Test manuell grün**: „Daft Punk“ liefert Ergebnisse, 0,49 s) |
| `ui/ui/search-view.slint` + `ui/ui/app-window.slint` (Hauptagent) | `SearchView` (Query-Anzeige, Zurück-Button `←` → `close-requested`, Loading/Error-Zustände, `ListView` über `SearchRow`-Model mit Kind-Label in `primary`, Titel, Subtitle) + AppWindow: immer sichtbare Suchleiste über dem Content (`search_input := TextInput` — Slint-ID-Syntax `name := Element`, kein `id:`-Property; Enter → `view = 1` + `search-requested(self.text)`; Placeholder-Text als Overlay-Text, da TextInput in Slint 1.19 kein `hint`/`placeholder` hat, sichtbar bei leerem/unfokussiertem Feld), `view`-Property (0 Tabs / 1 Suche), `SearchView` für view 1 mit `close-requested` → view 0 | — (Slint; keine kodierten UI-Tests laut Projekt-Regel) |
| `ui/src/lib.rs` + `app/src/main.rs` (Hauptagent) | `pub mod search;`; main verdrahtet `on_search_requested` → `load_search` über `Weak::upgrade` | — |

Dokumentierte Abweichungen/Grenzen: Suchleiste als Inline-Leiste über dem Content statt Original-TitleBar-Suchleiste + FloatingSearchOverlay (Overlay-Paradigma wird später endgültig aufgelöst); Suchergebnisse als abgeflachte vertikale Liste statt Original-Layout; Artwork/Dauer-Anzeige in Resultaten als spätere Polish-Slices; Status-Texte englische Platzhalter bis Lokalisierungs-Slice. Slint-Lektionen: Element-IDs als `name := Element { … }` (kein `id:`-Property, keine Bindestriche), TextInput hat in 1.19 kein `hint`/`placeholder` (Overlay-Text-Workaround), `self.text` im `accepted`-Handler referenziert das eigene Element. Edit-Lektion: beim Erweitern von Testblöcken Anker nicht mit der folgenden Funktionssignatur enden lassen (ein Edit entfernte kurz den Header von `browse_executes_through_transport_and_returns_body` — sofort erkannt und restauriert).

Gesamtstand: **535 Tests** (+3 ignored Live-Tests: Audio, Home, Search — Home und Search manuell grün verifiziert), fmt/clippy grün, App-Binary baut.

### 3.36 UI Slice 4: Bottom-Player-Bar mit erstem hörbaren End-to-End-Pfad (2027-01-20)

| Slice | Inhalt | Tests |
|---|---|---|
| `ui/src/player_bar.rs` (Hauptagent, neu) | `play_demo(window)`: decodiert die Original-AAC-Fixture (`demo_fixture_path()` → `shared/src/desktopTest/resources/ffmpeg/aac-140.m4a`) auf einem Hintergrund-Thread über `decode_audio_file` → `process_buffer` (keine EQ, `PlaybackGains::default()`) und startet auf dem Event-Loop `play_buffer` (Stream-Erzeugung auf dem UI-Thread); Handle in `thread_local!` `CURRENT_PLAYBACK` (vermeidet Send-Anforderungen an cpal::Stream); Completion-Rückkehr zu Idle nach Puffer-Dauer + 250 ms mit **Generations-Guard** (`PLAYBACK_GENERATION` AtomicU64 — stale Sleeper dürfen kein neueres Playback zurücksetzen); `stop_playback(window)` consumt das Handle (`handle.stop()`), invalidiert Sleeper und setzt Idle; `PlayerBarError` (Decode/Process/Output) | 2 (Fixture decodiert durch die komplette DSP-Kette: 44100 Hz/2ch, nicht leer, RMS > 0.001 — **kein Audio-Output in Tests**; Pfad zeigt in die Original-Resources und existiert) |
| `ui/ui/player-view.slint` + `ui/ui/app-window.slint` (Hauptagent) | `BottomPlayer`-Komponente (72px, `surface_container`, Top-Divider `outline_variant`, Titel + Zustandstext + Error-Detail, Play-Button als `primary`-Pille mit `on_primary`-Text (deaktiviert während Playing), Stop-Button als Outline-Pille) + AppWindow: Root-Layout in `VerticalLayout` gewrappt (HorizontalLayout mit `vertical-stretch: 1` + BottomPlayer unten), neue Properties `player-state`/`player-track-title`/`player-error-detail`/`color-on-primary` + Callbacks `play-requested`/`stop-requested` | — (Slint; keine kodierten UI-Tests laut Projekt-Regel) |
| `ui/src/lib.rs`, `ui/Cargo.toml`, `ui/src/shell.rs`, `app/src/main.rs` (Hauptagent) | `pub mod player_bar;`; `metrolist-playback`-Dependency für die UI-Crate (Cargo.lock geändert — mitcommitted); `apply_theme` setzt zusätzlich `color_on_primary` (Role::OnPrimary); main verdrahtet `on_play_requested` → `play_demo` und `on_stop_requested` → `stop_playback` über `Weak::upgrade` | — |

**Ehrlichkeit zur Verifikation**: Ton wird ausschließlich auf expliziten Nutzer-Klick erzeugt („Play demo“); ich habe nichts abgespielt (Side-Effect auf dem Rechner des Nutzers). Verifiziert sind Build, Clippy, Tests und die Dekodier-/DSP-Kette per Test; das tatsächliche Hörbar-Sein und das Device-Rate-Matching (Pitch-Shift bei Rate-Mismatch, dokumentierte `audio_out`-Grenze) muss der Nutzer durch Klicken prüfen. Pause/Seek gibt es mit dem One-Shot-`play_buffer` nicht (Streaming-Player-Slice).

Gesamtstand: **537 Tests** (+3 ignored Live-Tests), fmt/clippy grün, App-Binary baut.

## 4. Baseline-Screenshots des Originals — Status

Schritt 5 des Auftrags ist **teilweise erfüllt** (Details in Abschnitt 3.5,
`VISUAL_DIFFS.md` und `docs/baseline/README.md`): Der Original-Build lief nach
Bereitstellung von Java 25 via Gradle-Auto-Download und Initialisierung des
`metroproto`-Submodules erfolgreich durch; die App startet anonym unter
Wayland; zwei Baseline-Screenshots (Onboarding, Home mit Navigation) sind
unter `rust-app/docs/baseline/` abgelegt.

Nicht erreicht: exakte Auflösungen 1280×800/1920×1080 (Wayland vergibt die
Fenstergröße, keine Fenster-Automation installiert), Light Mode, alle übrigen
Screens (Eingabe-Automation fehlt), Maskendateien, Rust-seitige
Vergleichsaufnahmen (Rust-UI nicht implementiert). Die ursprünglichen
Blocker (Java 25 fehlte, Submodule fehlte) sind behoben und oben
dokumentiert.

## 5. Annahmen (getroffen, nicht verifiziert)

1. Fork-Name `Metrolist` unter `guellenmade` war frei (vor Anlage via `gh repo view` verifiziert: nicht vorhanden).
2. Branch-Name `feat/rust-rewrite` gemäß Auftrag (weicht von der Repo-AGENTS.md-Konvention `<type>/<kebab-case>` nicht ab).
3. Slint-Lizenzwahl: GPL-3.0-only-Option der Dual-Lizenz (kompatibel zum GPLv3-Projekt).
4. Software-Renderer für Slint gewählt (CI-tauglich, keine GPU-Abhängigkeit); produktive Renderer-Wahl offen.
5. Die Inventar-Berichte der Subagenten wurden stichprobenartig gegengeprüft (Dateipfade, Versionen via `libs.versions.toml`, `Screen.kt`-Routenzahl), aber nicht jede Einzelbehauptung verifiziert.

## 6. Offene Punkte / Klärungsbedarf (priorisiert)

Erledigt seit dem ersten Stand: PoToken/WebView-Entscheidung (Nutzer-Freigabe
für Hilfs-WebView nur für Login/PoToken, dokumentiert in `ARCHITECTURE.md`
§5.2), Java 25 via Gradle-Auto-Download (Abschnitt 3.5), CI-Ergebnisse aller
vier Zielsysteme (Abschnitt 3.6), erste Baseline-Screenshots (Abschnitt 3.5).

Offen:

1. **FFmpeg-Engine-Wahl** für Rust-Playback (Lizenzmodus LGPL/GPL beachten).
2. **Automix/beatweave** (externe ONNX-Bibliothek) — Übernehmen/Ersetzen/Weglassen?
3. **Umfang Lyrics-Provider** (12) und **KI-Übersetzung** (~15 Provider) — volle Parität oder reduzierter Scope?
4. **Vollständiges Lizenz-Audit** des transitiven Rust-Abhängigkeitsbaums (z. B. `cargo deny`) — noch nicht eingerichtet.
5. **Baseline-Lücken** (Abschnitt 4): exakte Auflösungen, Light Mode, weitere Screens (Eingabe-Automation fehlt — Installation von xdotool/ydotool wäre ein Systemeingriff und braucht Freigabe).
6. **Implementierungsfortsetzung** gemäß Reihenfolge in Abschnitt 7: Settings-Key-Registry (~250 Keys) → DB-Migrationen 36→73 aus `shared/schemas/*.json` → Backup-Schreiben/DB-Validierung → InnerTube-Client (anonym) → Playback-Basis → Theme-Port → Screens.

## 7. Fortsetzbarkeit

Der Stand ist buildfähig und fortsetzbar: Fork + Branch existieren, Workspace kompiliert mit grüner fmt/clippy/test/release-Pipeline auf Linux x86_64, vollständige Inventar-Dokumentation unter `rust-app/docs/inventory/`, Architektur- und Abhängigkeitsentscheidungen in `ARCHITECTURE.md`/`DEPENDENCIES.md`, Feature-Status in `FEATURE_PARITY.md`. Nächste Session: Klon des Forks, Branch `feat/rust-rewrite` auschecken, `cd rust-app && cargo test --workspace` zur Verifikation, dann Punkt 6 abarbeiten.

**Es wird keine Fertigstellung behauptet.** Definition-of-Done-Punkte, die in dieser Session nicht erfüllt wurden, sind im Abschlussbericht explizit als offen markiert.
