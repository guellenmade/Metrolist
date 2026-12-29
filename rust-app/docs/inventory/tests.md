# Inventar: Tests, Fixtures, Build-Konfiguration, Dependencies (Querschnitt)

Read-only-Subagenten-Bericht (inv-test), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/{commonTest,jvmSharedTest,desktopTest}/`, `desktopApp/src/jvmTest/`, Build-Dateien, `gradle/libs.versions.toml`, `gradle.properties`, `docs/{checks,development,test-fixtures}.md`.

## Test-Uebersicht (Verhaltensspezifikation fuer den Rewrite)

**96 Kotlin-Testdateien, 869 `@Test`-Annotationen** in vier Source-Sets:

- `shared/src/commonTest/` — **34 Dateien, 348 @Test**: Parser (YouTubeItem/Account/JsonDecoder/Metadata/HomePage/Episode/NewPodcastEpisode), Lyrics (MlxParser, XmlParser-Haertung, LrcConversion, EnhancedLrcPrefix, LrcLib/Lrcred-Provider, GoogleRomanizationFailure), Backup (BackupFilename, BackupFormat), Cast/Sendspin-Krypto (RFC 7748/8439, CPace draft-21, Noise), DeviceConnect-Krypto + Pitch/Queue-Wire-Codec, ListenTogether PortableMessageCodec, Musiclink, WebmOpus, Playlist-Importer (AppleMusic/Deezer/JsonNull/EmptyJson), ShazamSignatureGenerator, LegacySettingsMigration, TokenLoginParsing, YouTubeUrlParsing. Helper: `HistoricalDatabaseFixture` (baut DBs aus Room-Schema-JSON).
- `shared/src/jvmSharedTest/` — **3 Dateien, 38 @Test**: ArtistAudienceFixturesTest (27 Locales), GlyphmindDictionaryWiringTest (MockEngine, SHA-256), `DlnaXmlContract` (abstrakte Vertragsklasse, 24 @Test).
- `shared/src/desktopTest/` — **54 Dateien, 437 @Test**: MessageCodecTest (JVM↔Portable), Parser-Fixture-Tests (GreyedAlbum, PlaylistHeader, UnavailablePlaylist, PlaylistCopyImport, MlxLyrics), Backup (BackupDatabaseValidation, ForeignLibraryImport, LegacyBackupConversion, LegacyBackupDataMigration, PrismBackupImport), Cast (CastProtocolTest ~20, DLNA-XML-Regression/XInclude, SendspinFlacTest), **db/ 15 Migrations-/Recovery-Tests**, DeviceConnect (Manager-Integration, LocalDeviceServer, Discovery-IPv6), ListenTogetherManagerLifecycle, AudioDecoderTest, Playlist-Importer (SpotifyUrl/Tidal×2/UniversalParser), RemoteApiServerTest, **Settings/Secret-Store-Tests** (CredentialPersistence, DesktopSecretStore, DesktopSettingsCorruption, DiscordPendingAuthSecretRegression, LinuxCredentialRecovery/Selection, MacOsKeychainSecretStore), SpotifyImportTest. Live/opt-in: LiveIosSabrAudioTest, LiveInnerTubeSuite (Helper).
- `desktopApp/src/jvmTest/` — **5 Dateien, 46 @Test**: DesktopBackupRestoreManagerTest, LegacyBackupSqlTest, HistoryRoomImportTest, LegacyHistoryMigrationTest, ProviderCredentialsTest.

## Fixture-Ressourcen (portabel, Provenienz in `docs/test-fixtures.md`)

- `desktopApp/src/jvmTest/resources/backup/android-v1.sql` (950 B, Legacy-SQL-Dump user_version=1)
- `shared/src/desktopTest/resources/backup/prism.sql` (1.815 B, synthetisch)
- `shared/src/desktopTest/resources/ffmpeg/` — opus-251.webm (39.458 B), aac-140.m4a, hls.m3u8 + hls-0/1/2.ts, canvas-source.mp4 (Medien mit FFmpeg n9.0.2 synthetisiert, **CC0-1.0**)
- `shared/src/desktopTest/resources/tidal/*.html` (reduzierte embed.tidal.com-Antworten)
- `shared/src/desktopTest/resources/youtube/*.json` (reduzierte signed-out WEB_REMIX-browse-Responses; Visitor-IDs/Tokens ersetzt, keine Cookies)
- `shared/src/jvmSharedTest/resources/glyphmind/` — core.gmd (Magic GMD1, SHA-256 gepinnt), mandarin.bin (MPY1)
- `shared/src/jvmSharedTest/resources/youtube/artist-counts/` — 27 JSON-Dateien je Locale
- Cast-Auth-Korpus: OpenScreen DeviceCertTest-Records (BSD, NOTICE unter `composeResources/files/licenses/openscreen/`)
- Generiert zur Build-Zeit: `HistoricalRoomSchemas.kt` (aus `shared/schemas/.../*.json`), `OpusTestFixture.kt`

## Zentrale Dependency-Versionen (`gradle/libs.versions.toml` / `gradle.properties`)

- Compose Multiplatform **1.13.0**, Material3 (JetBrains) **1.13.0** + androidx **1.6.0-alpha03**, androidx Compose **1.14.0-alpha03**, material3-adaptive 1.4.0-alpha01
- **InnerTubeX Commit-Pin `9470423464f7ed4de400810feb8bb3a42f2b7303`**
- Ktor **3.6.3**, OkHttp **5.5.1**, kotlinx-serialization **1.13.0**, Room **3.0.3**, Coroutines **1.11.0**, Koin **4.3.0-Beta1**, Coil **3.7.0**, material-kolor **6.1.0**
- JNA **5.19.1**, Nucleus **3.0.9**, bytedeco/ffmpeg **8.1.2-1.5.14** (+ JavaCV 1.5.14 test), Sentry **8.69.1**, jmdns **3.6.5**, protobuf-javalite **4.37.1**, multiplatform-settings **1.3.0**, reorderable **3.1.0**, glyphmind **0.3.0**, beatweave **0.10.0**, sqlite-jdbc **3.55.0.0**, media3 **1.12.0-rc02**, composewebview **1.0.0-beta-02**, Kotlin **2.5.0**, Gradle-Wrapper **9.9.4**
- `gradle.properties`: **appVersion=14.2.1**
- **BuildConfig-Secrets** (aus Gradle-Properties/Env, NICHT einchecken): `LASTFM_API_KEY`, `LASTFM_SECRET`, `LYPRIO_BASE_URL`, `LYPRIO_HMAC_KEY`, `SENTRY_DSN`

## Java-Version (kritisch fuer Original-Builds)

- Root `build.gradle.kts` verlangt zur Build-Zeit **Runtime Java 25 ≥ 25.0.5.1** (Begruendung: CVE-2026-114938); `jvmToolchain(25)`; `gradle/gradle-daemon-jvm.properties` toolchainVersion=25 (Temurin 25.0.5.1+2); Bytecode-Ziel JVM_21, Desktop-Laufzeit Java 25. **Lokale Umgebung hat nur JDK 21** (`~/.local/share/jdk-21`) → Original-App lokal nicht baubar ohne JDK-25-Installation.

## Check-Kommandos (`docs/checks.md`)

- Desktop/shared: `./gradlew :desktopApp:build :shared:desktopTest :shared:ktlintCheck :listenTogetherProto:ktlintCheck`
- Repo-Skripte: `python3 scripts/test_desktop_smoke.py`, `test_dmg_packaging.py`, `test_generate_material_symbols.py` u.a.; Hooks via `scripts/setup-hooks.sh` (pre-commit XML-Validierung, commit-msg Conventional Commits)
- Live-YouTube-Tests opt-in, nie in CI. Test-Isolation: Root-Build leitet `XDG_*`/`DBUS_SESSION_BUS_ADDRESS` auf `build/test-data/<task>` um.

## Risiken fuer Rust+Slint

1. **869 Tests als Spezifikation**: vor/during Rewrite nach Rust portieren (gleiche Fixtures via `include_bytes!`); viele sind Regressionstests fuer Randfälle.
2. Fixtures formatstabil und 1:1 uebernehmbar; **Provenienz-/Lizenzpflege (CC0, OpenScreen BSD, Prism-recherchiert GPL, glyphmind) und NOTICE-Dateien weiterfuehren**.
3. Room-Migrationskette kritisch: identische Migrationen + Backup-Validierung gegen Room-Identity-Hash nachbauen; `scripts/check_released_schemas.py` verbietet Aenderungen an released Schemas.
4. Krypto gut portierbar (RFC-Vektoren direkt gegen Rust-Crates testbar); Device-Connect-Transkript-Bindungen wire-kompatibel halten.
5. Protobuf-Wire-Kompatibilitaet (prost/tonic) exakt nachziehen.
6. Test-Isolation nachbauen (temporaere XDG-Verzeichnisse, gemockte Secret-Stores); OS-Keyring-Verhalten (Recovery, Fallback-Dateien) detailreich nachbilden.
7. Live-Tests als Env-gesteuerte, standardmaessig deaktivierte Tests abbilden; Token-Handling (Env/File, 1-MiB-Limit) uebernehmen.
8. JVM-spezifisches (reflection-freier Modus, Robolectric, JAR-Integrity) hat keine 1:1-Entsprechung — Paket-Integritaets-/Lizenz-Pruefungen neu definieren.
