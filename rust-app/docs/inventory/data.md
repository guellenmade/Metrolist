# Inventar: Modelle, Datenbank, Settings, Backup, Import

Read-only-Subagenten-Bericht (inv-data), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/commonMain/kotlin/com/metrolist/shared/{model,db,settings,backup,playlistimport,*import,storage,playlist}/`, `constants/PreferenceKeys.kt`, dazu `jvmSharedMain`/`desktopMain`-Pendants.

## Datenbank

- Room **3.0.3** (androidx.room3) auf androidx.sqlite `SQLiteDriver`; Desktop: `JdbcSQLiteDriver` via org.xerial:sqlite-jdbc **3.55.0.0**; PRAGMAs busy_timeout=15000, cache_size=-512, mmap_size=0. **KEIN SQLCipher** (DB unverschluesselt).
- `MusicDatabase`: `DATABASE_VERSION = 73`, **27 Entities**, **3 Views**, exportSchema=true. Entities: song, artist, album, playlist, song_artist_map, song_album_map, album_artist_map, playlist_song_map, import_track_match, search_history, format, lyrics, event, history_snapshot, history_stat_exclusion, history_provenance, history_import_policy, related_song_map, set_video_id, **playCount** (camelCase!), recognition_history, speed_dial, podcast, cached_audio, pending_scrobble, song_analysis, mixing_transition. Views: sorted_song_artist_map, sorted_song_album_map, playlist_song_map_preview.
- DAOs: `DatabaseDao : SongDao` (943 Z., ~111 Queries), `PlaylistDao` (463), `HistoryDao` (290), `CacheDao` (417) + ImportTrackMatchDao, PendingScrobbleDao, SpeedDialDao.
- Migrationen: `DatabaseMigrations.kt`, MIGRATION_36_37…72_73 (**37 Stueck**) + SQL-Konstanten + Kotlin-Logik (normalizeLegacySpeedDial, tableColumns-Guards, Data-Migrationen, Recovery-Tabellen `metrolist_data_repairs`, LegacyUserLyricsRecovery, SongPlayTimeRecovery). **Schemas committet: `shared/schemas/com.metrolist.shared.db.MusicDatabase/36.json…73.json`** (Vorlage fuer Rust-Migrationstests via `HistoricalDatabaseFixture`).
- Desktop-DB-Pfad: `$XDG_DATA_HOME/metrolist/metrolist.db` (Default `~/.local/share/metrolist/metrolist.db`). Downgrade-Schutz: `DatabaseDowngradeException` wenn user_version > 73. Backup-Restore akzeptiert DB-Version **1 oder 36..73**.
- Converters: LocalDateTime ↔ **UTC-Epoch-Millis**; `event` zusaetzlich `utcOffsetMinutes`/`remoteDateLabel`/`remoteOrder`.

## Settings

- com.russhwolf:multiplatform-settings; `Settings.kt` 1803 Z., **~465 by-preference-Delegates**, **~250 Keys** in `constants/PreferenceKeys.kt`; `SettingType` STRING/BOOLEAN/INT/LONG/FLOAT; Enums als **Ordinal-Int**; `SecureSettingsKeys.kt` **~31 Secret-Keys** (innerTubeCookie, visitorData, dataSyncId, lastFmSession, listenBrainzToken, spotifySession …).
- Desktop: `DesktopFileSettings` (`PlatformSettings.desktop.kt` 1691 Z.), Single-Thread-Writer debounced, atomare Writes, POSIX-Rechte.
- Pfade Linux: `~/.config/metrolist/settings.properties` (+ `settings-blobs/<key>` fuer `largeSettingKeys`), `~/.local/state/metrolist/secrets.properties`. XDG config/state/data/cache aus Env, sonst Defaults. Portable Mode: `.metrolist` neben Launcher wenn `portable.txt` existiert (config/data/state/cache), `secrets-portable-<id>.properties`.
- Windows: in diesen Pfaden via XdgUtils (user.home-Fallback → `%USERPROFILE%\.config\metrolist` usw.); Ausnahmen mit `%LOCALAPPDATA%` siehe `desktop.md`.
- SecretStores: **Windows DPAPI** via JNA Crypt32Util (Entropy `"MetrolistDesktopSecretsV1"`); **Linux libsecret** via JNA (secret-1/glib-2.0/gio-2.0/gobject-2.0) + `secret-tool`-CLI, Attribute service=`com.metrolist.desktop`, schema=`metrolist-settings`, account=`desktop-secrets`, Base64-Praefix `#metrolist-base64:`; **macOS AES/GCM** Magic `"MLSK1"`+Nonce, Key in Keychain. Fallback `UnavailableSecretStore`.
- Legacy-Migrationen: `migrateLegacyPreferences` (java.util.prefs), `migratePublicSecrets`, `LegacySettingsMigration.kt` (674 Z., Aliase z.B. darkMode→themeMode), DataStore-Import (Metrolist ≤13), `settings.preferences_pb` (Protobuf).
- `PortableSettings` (Backup): formatVersion=1, entries `List<PortableSetting(key,type,value)>`; `exportBackupSettings()` exportiert **Credentials im Klartext** (`backupCredentialKeys`); Backup-ZIP unverschluesselt!

## Backup

- **ZIP (unverschluesselt)**: `backup.json` (`BackupManifest` formatVersion=**2**, platform ANDROID/DESKTOP/IOS, databaseVersion), `song.db`, `settings.json`; Legacy-Eintrag `settings.preferences_pb`.
- Limits: DB 512MiB, Settings 10MiB, Manifest 64KiB, max 16 Entries, 600MiB total. Validierung: PRAGMA integrity_check, foreign_key_check, Trigger-Whitelist (`HISTORY_EXCLUSION_TRIGGERS`), wal_checkpoint(TRUNCATE), `room_master_table.identity_hash`, Tabellen-Sets je Version; `TRANSIENT_TABLES` = history_stat_exclusion, song_analysis, mixing_transition.
- **Fremdimporte** (`ForeignLibraryImport.kt` 1112 Z.): INNERTUNE, VIMUSIC, KREATE, SIMPMUSIC, PRISM, BITCHORD — Erkennung ueber Tabellen-/Spaltensignaturen; rohe SQLite oder ZIP (max 4096 Entries, Staging `import-*.tmp`, `.active`-FileLock, 24h-Stale-Cleanup); Prism: `.prism/files/library/prism.json` + `shared_prefs/artist_prefs.xml` (**XXE-gehaertet**); BitChord max 32MiB.
- AutoBackupSchedule: DAILY/WEEKLY/MONTHLY. BackupFilename: `<prefix>-yyyyMMdd-HHmmss` lokale TZ.
- Export/Restore-Manager in `desktopApp` — siehe `desktop.md`.

## Import

- `PlaylistImportManager` (883 Z.): `resolveImportTracks` via YouTube-Suche, `TrackResolution` Matched/Unmatched/Failed, Match-Cache-Tabelle `import_track_match`, Limits MAX_PLAYLIST_TRACKS/MAX_CSV_CHARACTERS.
- `UnifiedPlaylistImporter.detectSource`: SPOTIFY/APPLE_MUSIC/DEEZER/YOUTUBE/TIDAL/AMAZON/FILE_OR_TEXT. `UniversalPlaylistParser` (533 Z.): JSON, **M3U/M3U8** (inkl. `#METROLIST:`-Kommentare), CSV (`CsvColumnMapping.guessMapping`, Duration MILLISECONDS/SECONDS/CLOCK), Plain-Text, YouTube-URLs/IDs; `PlaylistTextReader`: BOM/Charset UTF-8/16, bounded.
- URL-Importer: Spotify (open.spotify.com + clienttoken.spotify.com/api-partner mit **hartcodierter Web-Client-ID** + Persisted-Query-Hash — Wert bewusst nicht hier wiederholt, steht im Upstream-Quelltext `SpotifyUrlPlaylistImporter.kt`; Übernahme rechtlich prüfen), Apple Music (media-user-token-Cookie), Deezer (api.deezer.com), Tidal, Amazon Music.
- Auth-Library-Importer: Spotify (`sp_dc` via glyphmind/spotlib `meow.nyx.spotlib`, JitPack), Deezer (`arl`), Tidal (sessionId/userId), Amazon (cookies). `IMPORT_USER_AGENT` = Desktop-Chrome/120.

## Models (`CM/model/`)

- `Models.kt` 686 Z.: `sealed class YTItem`; `SongItem` (35+ Felder: customTitle/customArtist/canonicalTitle/musicVideoType/playbackPositionMs …), AlbumItem, ArtistItem, PlaylistItem, PodcastItem, EpisodeItem, BrowseItem, HomeSection, Chip, SearchFilter; `Lyrics.kt` (WordTimestamp, LyricsEntry, AgentType, MlxMeta/MlxSong); `RepeatMode.kt`; `VideoType.kt` (MusicVideoType, isVideoType/isLiveType/isUploadedType); u.v.a.

## Tests & Fixtures (vorhanden!)

- commonTest: BackupFilenameTest, BackupFormatTest, `HistoricalDatabaseFixture` (baut historische DBs aus Schema-JSONs), playlistimport-Tests (AppleMusic/Deezer/JsonNull/EmptyJson), LegacySettingsMigrationTest.
- desktopTest: backup/{BackupDatabaseValidationTest, ForeignLibraryImportTest, LegacyBackupConversionTest, LegacyBackupDataMigrationTest, PrismBackupImportTest}; db/ **15 Migrations-/Recovery-Tests**; playlistimport/{SpotifyUrl, TidalCollection, TidalTrack, UniversalPlaylistParser}Test; settings/{CredentialPersistence, DesktopSecretStore, DesktopSettingsCorruption, DiscordPendingAuthSecretRegression, LinuxCredentialRecovery/Selection, LinuxSecretServiceProbe, MacOsKeychainSecretStore}Test; spotifyimport/SpotifyImportTest.
- Fixtures: `shared/src/desktopTest/resources/backup/prism.sql`, `.../tidal/*.html`, `shared/schemas/.../36-73.json`; `desktopApp/src/jvmTest/.../backup/DesktopBackupRestoreManagerTest.kt` + `resources/backup/android-v1.sql`.

## Risiken fuer Rust

1. Room-Schemas 36-73.json = direkte Vorlage fuer rusqlite-Migrationen; user_version=73, Downgrade-Schutz, playCount-Tabellenname, Views/Trigger 1:1; FK ON DELETE CASCADE.
2. Settings: java.util.Properties-Escape-Semantik, Blobs, typisierte Keys, Ordinal-Enums; **Bestandsdateien muessen lesbar bleiben** (DPAPI-Blobs, MLSK1, libsecret-Attribute, `#metrolist-base64:`).
3. Backup-ZIP-Format exakt nachbauen (Manifest v2, Limits, Validierung); Achtung: Settings-Backup enthaelt Credentials im Klartext.
4. Fremdimporte (6 Familien) aufwendig; XXE-Haertung uebernehmen.
5. Spotify-Import: proprietäre JitPack-Lib + hartcodierte Credentials → in Rust neu, ToS-Risiko pruefen.
6. Zeit-Semantik UTC-Epoch-Millis + utcOffsetMinutes; locale-abhaengiger History-Import.
7. Windows-Pfade klaeren (XdgUtils vs. %LOCALAPPDATA% — siehe `desktop.md`).
