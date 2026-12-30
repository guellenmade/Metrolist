//! Database migration steps of the Kotlin original, extracted as pure data.
//!
//! Sources (GPL-3.0 Kotlin original,
//! `shared/src/commonMain/kotlin/com/metrolist/shared/db/`):
//! * `MusicDatabase.kt` - the SQL constants `MIGRATION_*_SQL`,
//! * `DatabaseMigrations.kt` - the migration objects `MIGRATION_36_37` ..
//!   `MIGRATION_72_73`, their registration order (`DATABASE_MIGRATIONS`) and
//!   the Kotlin-side logic (`normalizeLegacySpeedDial`, `tableColumns` guards),
//! * `BooleanDefaultsMigration.kt` - `MIGRATION_58_59_SQL`,
//! * `LegacyUserLyricsRecovery.kt` - `PROTECT_LEGACY_LYRICS_SQL`.
//!
//! The original registers exactly 37 migrations, 36 -> 37 through 72 -> 73,
//! leading the schema from version 36 to `DATABASE_VERSION = 73`. Statements
//! are stored exactly as the original executes them (no trailing semicolons;
//! multi-line statements keep the whitespace Kotlin `trimIndent()` produces).
//!
//! Steps whose original `migrate()` does more than run a fixed SQL list are
//! flagged with [`MigrationStep::has_kotlin_logic`]; the comment above each
//! step in [`MIGRATIONS`] describes the logic a Rust runner must reproduce.

/// One migration step of the original Room database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationStep {
    /// Schema version the step migrates from.
    pub from_version: u32,
    /// Schema version the step migrates to.
    pub to_version: u32,
    /// SQL statements of the step in execution order, exactly as in the
    /// original. Empty when the original step runs no fixed SQL (see
    /// [`MigrationStep::has_kotlin_logic`]).
    pub sql_statements: &'static [&'static str],
    /// `true` when the original `migrate()` contains Kotlin logic beyond
    /// executing [`MigrationStep::sql_statements`] (table/column guards,
    /// `normalizeLegacySpeedDial`, or a deliberate no-op); see the comment at
    /// the step in [`MIGRATIONS`].
    pub has_kotlin_logic: bool,
}

/// All migration steps of the original in registration order
/// (`DATABASE_MIGRATIONS` in `DatabaseMigrations.kt`): 36 -> 37 .. 72 -> 73,
/// 37 steps without gaps.
pub const MIGRATIONS: &[MigrationStep] = &[
    // 36 -> 37 (`MIGRATION_36_37`): the original defines no SQL constant for
    // this step. Kotlin logic a runner must reproduce (`normalizeLegacySpeedDial`
    // in DatabaseMigrations.kt): when table `speed_dial_item` exists, merge it
    // into `speed_dial` (INSERT OR IGNORE over the shared columns + DROP TABLE
    // when both tables exist, ALTER TABLE ... RENAME TO otherwise) and add column
    // `index` INTEGER NOT NULL DEFAULT 0 when missing. All of it conditional on
    // table/column existence (sqlite_master, PRAGMA table_info).
    MigrationStep {
        from_version: 36,
        to_version: 37,
        sql_statements: &[],
        has_kotlin_logic: true,
    },

    // 37 -> 38 (`MIGRATION_37_38`): deliberate no-op in the original
    // (`migrate() = Unit`) - no SQL and no logic, only the version bump. The flag
    // is set because the step has no SQL statements; a runner must advance the
    // version without executing anything.
    MigrationStep {
        from_version: 37,
        to_version: 38,
        sql_statements: &[],
        has_kotlin_logic: true,
    },

    // 38 -> 39 (`MIGRATION_38_39`): Kotlin logic beyond the SQL below:
    // `normalizeLegacySpeedDial(connection)` runs first (see 36 -> 37), and each
    // ALTER TABLE is executed only when the column is missing from
    // PRAGMA table_info(`speed_dial`) (tableColumns guard; the original comment:
    // "Legacy imports can already contain these columns at version 38").
    MigrationStep {
        from_version: 38,
        to_version: 39,
        sql_statements: &[
            "ALTER TABLE speed_dial ADD COLUMN `subtitleIds` TEXT",
            "ALTER TABLE speed_dial ADD COLUMN `albumId` TEXT",
            "ALTER TABLE speed_dial ADD COLUMN `albumName` TEXT",
        ],
        has_kotlin_logic: true,
    },

    // 39 -> 40 (`MIGRATION_39_40_SQL`): multi-line statement as the original
    // executes it after Kotlin `trimIndent()`.
    MigrationStep {
        from_version: 39,
        to_version: 40,
        sql_statements: &[
            r#"CREATE TABLE IF NOT EXISTS cached_audio (
    songId TEXT NOT NULL PRIMARY KEY,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT,
    thumbnailUrl TEXT,
    filePath TEXT NOT NULL,
    mimeType TEXT,
    fileSize INTEGER NOT NULL,
    cachedAt INTEGER NOT NULL,
    lastAccessedAt INTEGER NOT NULL,
    cacheLocation TEXT NOT NULL
)"#,
        ],
        has_kotlin_logic: false,
    },

    // 40 -> 41 (`MIGRATION_40_41_SQL`).
    MigrationStep {
        from_version: 40,
        to_version: 41,
        sql_statements: &[
            "ALTER TABLE cached_audio ADD COLUMN kind TEXT NOT NULL DEFAULT 'CACHE'",
        ],
        has_kotlin_logic: false,
    },

    // 41 -> 42 (`MIGRATION_41_42_SQL`).
    MigrationStep {
        from_version: 41,
        to_version: 42,
        sql_statements: &[
            "ALTER TABLE event ADD COLUMN source TEXT NOT NULL DEFAULT 'LOCAL'",
            "ALTER TABLE event ADD COLUMN remoteFeedbackToken TEXT",
            "ALTER TABLE event ADD COLUMN remoteSynced INTEGER NOT NULL DEFAULT 0",
            "CREATE UNIQUE INDEX IF NOT EXISTS index_event_remoteFeedbackToken ON event(remoteFeedbackToken)",
        ],
        has_kotlin_logic: false,
    },

    // 42 -> 43 (`MIGRATION_42_43_SQL`).
    MigrationStep {
        from_version: 42,
        to_version: 43,
        sql_statements: &[
            "ALTER TABLE lyrics ADD COLUMN translationSourceHash TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE lyrics ADD COLUMN translationConfigKey TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE lyrics ADD COLUMN translationNotNeeded INTEGER NOT NULL DEFAULT 0",
        ],
        has_kotlin_logic: false,
    },

    // 43 -> 44 (`MIGRATION_43_44_SQL`).
    MigrationStep {
        from_version: 43,
        to_version: 44,
        sql_statements: &[
            "ALTER TABLE playlist ADD COLUMN description TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 44 -> 45 (`MIGRATION_44_45_SQL` = ALTER TABLE + `MIGRATION_44_45_DATA_SQL`):
    // pure SQL data migration, no Kotlin logic in the original.
    MigrationStep {
        from_version: 44,
        to_version: 45,
        sql_statements: &[
            "ALTER TABLE lyrics ADD COLUMN offsetMs INTEGER NOT NULL DEFAULT 0",
            r#"UPDATE lyrics
SET offsetMs = COALESCE(
    (SELECT lyricsOffset FROM song WHERE song.id = lyrics.id),
    0
)"#,
            "UPDATE speed_dial SET type = 'PODCAST' WHERE type = 'PLAYLIST' AND id LIKE 'MPSP%'",
        ],
        has_kotlin_logic: false,
    },

    // 45 -> 46 (`MIGRATION_45_46_SQL`): multi-line statement as the original
    // executes it after Kotlin `trimIndent()`.
    MigrationStep {
        from_version: 45,
        to_version: 46,
        sql_statements: &[
            r#"DELETE FROM playlist
WHERE id GLOB 'LP????????'
  AND browseId IS NULL
  AND name = 'Playlist'
  AND isEditable = 0
  AND isLocal = 0
  AND remoteSongCount = 0
  AND thumbnailUrl IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM playlist_song_map WHERE playlistId = playlist.id
  )"#,
        ],
        has_kotlin_logic: false,
    },

    // 46 -> 47 (`MIGRATION_46_47`): tableColumns guard in the original: when
    // `musicVideoType` already exists in PRAGMA table_info(`speed_dial`),
    // migrate() returns without running the SQL below (original comment:
    // "Some version-46 databases in the field already have this column").
    MigrationStep {
        from_version: 46,
        to_version: 47,
        sql_statements: &[
            "ALTER TABLE speed_dial ADD COLUMN musicVideoType TEXT",
        ],
        has_kotlin_logic: true,
    },

    // 47 -> 48 (`MIGRATION_47_48_SQL`).
    MigrationStep {
        from_version: 47,
        to_version: 48,
        sql_statements: &[
            "ALTER TABLE song ADD COLUMN customTitle TEXT DEFAULT NULL",
            "ALTER TABLE song ADD COLUMN customArtist TEXT DEFAULT NULL",
        ],
        has_kotlin_logic: false,
    },

    // 48 -> 49 (`MIGRATION_48_49_SQL`).
    MigrationStep {
        from_version: 48,
        to_version: 49,
        sql_statements: &[
            "ALTER TABLE song ADD COLUMN explicitness INTEGER DEFAULT NULL",
            "ALTER TABLE speed_dial ADD COLUMN explicitness INTEGER",
        ],
        has_kotlin_logic: false,
    },

    // 49 -> 50 (`MIGRATION_49_50_SQL`).
    MigrationStep {
        from_version: 49,
        to_version: 50,
        sql_statements: &[
            "CREATE TABLE IF NOT EXISTS `import_track_match` (`playlistId` TEXT NOT NULL, `provider` TEXT NOT NULL, `trackKey` TEXT NOT NULL, `songId` TEXT NOT NULL, PRIMARY KEY(`playlistId`, `provider`, `trackKey`), FOREIGN KEY(`playlistId`) REFERENCES `playlist`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE, FOREIGN KEY(`songId`) REFERENCES `song`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE)",
            "CREATE INDEX IF NOT EXISTS `index_import_track_match_songId` ON `import_track_match` (`songId`)",
        ],
        has_kotlin_logic: false,
    },

    // 50 -> 51 (`MIGRATION_50_51_SQL`).
    MigrationStep {
        from_version: 50,
        to_version: 51,
        sql_statements: &[
            "ALTER TABLE event ADD COLUMN playTimeKnown INTEGER NOT NULL DEFAULT 1",
            "UPDATE event SET playTimeKnown = 0 WHERE source = 'YOUTUBE'",
            "CREATE TABLE IF NOT EXISTS `history_snapshot` (`eventId` INTEGER NOT NULL, `title` TEXT NOT NULL, `artists` TEXT NOT NULL, `album` TEXT, `duration` INTEGER, `thumbnailUrl` TEXT, `remoteFeedbackToken` TEXT, PRIMARY KEY(`eventId`), FOREIGN KEY(`eventId`) REFERENCES `event`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE)",
            "CREATE UNIQUE INDEX IF NOT EXISTS `index_history_snapshot_eventId` ON `history_snapshot` (`eventId`)",
            "CREATE TABLE IF NOT EXISTS `history_provenance` (`source` TEXT NOT NULL, `legacyId` INTEGER NOT NULL, `songId` TEXT NOT NULL, `playedAt` INTEGER NOT NULL, `remoteFeedbackToken` TEXT, `eventId` INTEGER, PRIMARY KEY(`source`, `legacyId`), FOREIGN KEY(`eventId`) REFERENCES `event`(`id`) ON UPDATE NO ACTION ON DELETE SET NULL)",
            "CREATE INDEX IF NOT EXISTS `index_history_provenance_eventId` ON `history_provenance` (`eventId`)",
            "CREATE TABLE IF NOT EXISTS `history_import_policy` (`id` INTEGER NOT NULL, `enabled` INTEGER NOT NULL, PRIMARY KEY(`id`))",
        ],
        has_kotlin_logic: false,
    },

    // 51 -> 52 (`MIGRATION_51_52_SQL`).
    MigrationStep {
        from_version: 51,
        to_version: 52,
        sql_statements: &[
            "ALTER TABLE history_snapshot ADD COLUMN artistNamesJson TEXT",
            "ALTER TABLE history_snapshot ADD COLUMN albumId TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 52 -> 53 (`MIGRATION_52_53_SQL`).
    MigrationStep {
        from_version: 52,
        to_version: 53,
        sql_statements: &[
            "CREATE INDEX IF NOT EXISTS `index_history_snapshot_remoteFeedbackToken` ON `history_snapshot` (`remoteFeedbackToken`)",
        ],
        has_kotlin_logic: false,
    },

    // 53 -> 54 (`MIGRATION_53_54_SQL`).
    MigrationStep {
        from_version: 53,
        to_version: 54,
        sql_statements: &[
            "ALTER TABLE playlist ADD COLUMN customThumbnailUrl TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 54 -> 55 (`MIGRATION_54_55_SQL`): original comment - adds the index in
    // place; a Room-generated rebuild of event would cascade-delete its children.
    MigrationStep {
        from_version: 54,
        to_version: 55,
        sql_statements: &[
            "CREATE INDEX IF NOT EXISTS index_event_timestamp ON event(timestamp)",
            "CREATE TABLE IF NOT EXISTS history_stat_exclusion (kind TEXT NOT NULL, value TEXT NOT NULL, encodedValue TEXT NOT NULL, PRIMARY KEY(kind, value))",
        ],
        has_kotlin_logic: false,
    },

    // 55 -> 56 (`MIGRATION_55_56_SQL`): original comment - add indexes in place:
    // Room's table rebuild would cascade-delete playlist membership.
    MigrationStep {
        from_version: 55,
        to_version: 56,
        sql_statements: &[
            "CREATE INDEX IF NOT EXISTS index_playlist_browseId ON playlist(browseId)",
            "CREATE INDEX IF NOT EXISTS index_history_provenance_legacyId_songId ON history_provenance(legacyId, songId)",
        ],
        has_kotlin_logic: false,
    },

    // 56 -> 57 (`MIGRATION_56_57_SQL`).
    MigrationStep {
        from_version: 56,
        to_version: 57,
        sql_statements: &[
            "ALTER TABLE lyrics ADD COLUMN isUserSelected INTEGER NOT NULL DEFAULT 0",
            "UPDATE lyrics SET isUserSelected = 1 WHERE provider IN ('METROLIST_LOCAL', 'Local')",
        ],
        has_kotlin_logic: false,
    },

    // 57 -> 58 (`MIGRATION_57_58_SQL`).
    MigrationStep {
        from_version: 57,
        to_version: 58,
        sql_statements: &[
            "CREATE TABLE IF NOT EXISTS `pending_scrobble` (`id` TEXT NOT NULL, `provider` TEXT NOT NULL, `account` TEXT NOT NULL, `track` TEXT NOT NULL, `artist` TEXT NOT NULL, `album` TEXT, `albumArtist` TEXT, `duration` INTEGER, `timestamp` INTEGER NOT NULL, `attemptCount` INTEGER NOT NULL, `nextAttemptAtMs` INTEGER NOT NULL, PRIMARY KEY(`id`))",
        ],
        has_kotlin_logic: false,
    },

    // 58 -> 59 (`MIGRATION_58_59_SQL`, defined in BooleanDefaultsMigration.kt):
    // table rebuild converting 'true'/'false' text booleans to 0/1. Original
    // comment: preserve dependent rows before rebuilding parents; foreign-key
    // actions remain enabled. Pure SQL, no Kotlin logic.
    MigrationStep {
        from_version: 58,
        to_version: 59,
        sql_statements: &[
            "CREATE TEMP TABLE boolean_defaults_song AS SELECT * FROM `song`",
            "CREATE TEMP TABLE boolean_defaults_artist AS SELECT * FROM `artist`",
            "CREATE TEMP TABLE boolean_defaults_album AS SELECT * FROM `album`",
            "CREATE TEMP TABLE boolean_defaults_playlist AS SELECT * FROM `playlist`",
            "CREATE TEMP TABLE boolean_defaults_lyrics AS SELECT * FROM `lyrics`",
            "CREATE TEMP TABLE boolean_defaults_event AS SELECT * FROM `event`",
            "CREATE TEMP TABLE boolean_defaults_song_artist_map AS SELECT * FROM `song_artist_map`",
            "CREATE TEMP TABLE boolean_defaults_song_album_map AS SELECT * FROM `song_album_map`",
            "CREATE TEMP TABLE boolean_defaults_album_artist_map AS SELECT * FROM `album_artist_map`",
            "CREATE TEMP TABLE boolean_defaults_playlist_song_map AS SELECT * FROM `playlist_song_map`",
            "CREATE TEMP TABLE boolean_defaults_import_track_match AS SELECT * FROM `import_track_match`",
            "CREATE TEMP TABLE boolean_defaults_related_song_map AS SELECT * FROM `related_song_map`",
            "CREATE TEMP TABLE boolean_defaults_history_snapshot AS SELECT * FROM `history_snapshot`",
            "CREATE TEMP TABLE boolean_defaults_history_provenance AS SELECT * FROM `history_provenance`",
            "CREATE TEMP TABLE boolean_defaults_sequence AS SELECT * FROM sqlite_sequence WHERE name = 'event'",
            "DELETE FROM `song_artist_map`",
            "DELETE FROM `song_album_map`",
            "DELETE FROM `album_artist_map`",
            "DELETE FROM `playlist_song_map`",
            "DELETE FROM `import_track_match`",
            "DELETE FROM `related_song_map`",
            "DELETE FROM `history_snapshot`",
            "DELETE FROM `history_provenance`",
            "DROP TABLE `song`",
            "CREATE TABLE IF NOT EXISTS `song` (`id` TEXT NOT NULL, `title` TEXT NOT NULL, `customTitle` TEXT DEFAULT NULL, `customArtist` TEXT DEFAULT NULL, `duration` INTEGER NOT NULL, `thumbnailUrl` TEXT, `albumId` TEXT, `albumName` TEXT, `explicit` INTEGER NOT NULL DEFAULT 0, `year` INTEGER, `date` INTEGER, `dateModified` INTEGER, `liked` INTEGER NOT NULL, `likedDate` INTEGER, `totalPlayTime` INTEGER NOT NULL, `inLibrary` INTEGER, `dateDownload` INTEGER, `isLocal` INTEGER NOT NULL DEFAULT 0, `libraryAddToken` TEXT, `libraryRemoveToken` TEXT, `lyricsOffset` INTEGER NOT NULL DEFAULT 0, `romanizeLyrics` INTEGER NOT NULL DEFAULT 1, `isDownloaded` INTEGER NOT NULL DEFAULT 0, `isUploaded` INTEGER NOT NULL DEFAULT 0, `isVideo` INTEGER NOT NULL DEFAULT 0, `isEpisode` INTEGER NOT NULL DEFAULT 0, `playbackPosition` INTEGER DEFAULT NULL, `uploadEntityId` TEXT DEFAULT NULL, `isCached` INTEGER NOT NULL DEFAULT 0, `explicitness` INTEGER DEFAULT NULL, PRIMARY KEY(`id`))",
            "INSERT INTO `song` (`id`, `title`, `customTitle`, `customArtist`, `duration`, `thumbnailUrl`, `albumId`, `albumName`, `explicit`, `year`, `date`, `dateModified`, `liked`, `likedDate`, `totalPlayTime`, `inLibrary`, `dateDownload`, `isLocal`, `libraryAddToken`, `libraryRemoveToken`, `lyricsOffset`, `romanizeLyrics`, `isDownloaded`, `isUploaded`, `isVideo`, `isEpisode`, `playbackPosition`, `uploadEntityId`, `isCached`, `explicitness`) SELECT `id`, `title`, `customTitle`, `customArtist`, `duration`, `thumbnailUrl`, `albumId`, `albumName`, CASE `explicit` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `explicit` END, `year`, `date`, `dateModified`, `liked`, `likedDate`, `totalPlayTime`, `inLibrary`, `dateDownload`, CASE `isLocal` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isLocal` END, `libraryAddToken`, `libraryRemoveToken`, `lyricsOffset`, CASE `romanizeLyrics` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `romanizeLyrics` END, CASE `isDownloaded` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isDownloaded` END, CASE `isUploaded` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isUploaded` END, CASE `isVideo` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isVideo` END, CASE `isEpisode` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isEpisode` END, `playbackPosition`, `uploadEntityId`, CASE `isCached` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isCached` END, `explicitness` FROM boolean_defaults_song",
            "CREATE INDEX IF NOT EXISTS `index_song_albumId` ON `song` (`albumId`)",
            "DROP TABLE `artist`",
            "CREATE TABLE IF NOT EXISTS `artist` (`id` TEXT NOT NULL, `name` TEXT NOT NULL, `thumbnailUrl` TEXT, `channelId` TEXT, `lastUpdateTime` INTEGER NOT NULL, `bookmarkedAt` INTEGER, `isLocal` INTEGER NOT NULL DEFAULT 0, `isPodcastChannel` INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(`id`))",
            "INSERT INTO `artist` (`id`, `name`, `thumbnailUrl`, `channelId`, `lastUpdateTime`, `bookmarkedAt`, `isLocal`, `isPodcastChannel`) SELECT `id`, `name`, `thumbnailUrl`, `channelId`, `lastUpdateTime`, `bookmarkedAt`, CASE `isLocal` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isLocal` END, CASE `isPodcastChannel` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isPodcastChannel` END FROM boolean_defaults_artist",
            "DROP TABLE `album`",
            "CREATE TABLE IF NOT EXISTS `album` (`id` TEXT NOT NULL, `playlistId` TEXT, `title` TEXT NOT NULL, `year` INTEGER, `thumbnailUrl` TEXT, `themeColor` INTEGER, `songCount` INTEGER NOT NULL, `duration` INTEGER NOT NULL, `explicit` INTEGER NOT NULL DEFAULT 0, `lastUpdateTime` INTEGER NOT NULL, `bookmarkedAt` INTEGER, `likedDate` INTEGER, `inLibrary` INTEGER, `isLocal` INTEGER NOT NULL DEFAULT 0, `isUploaded` INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(`id`))",
            "INSERT INTO `album` (`id`, `playlistId`, `title`, `year`, `thumbnailUrl`, `themeColor`, `songCount`, `duration`, `explicit`, `lastUpdateTime`, `bookmarkedAt`, `likedDate`, `inLibrary`, `isLocal`, `isUploaded`) SELECT `id`, `playlistId`, `title`, `year`, `thumbnailUrl`, `themeColor`, `songCount`, `duration`, CASE `explicit` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `explicit` END, `lastUpdateTime`, `bookmarkedAt`, `likedDate`, `inLibrary`, CASE `isLocal` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isLocal` END, CASE `isUploaded` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isUploaded` END FROM boolean_defaults_album",
            "DROP TABLE `playlist`",
            "CREATE TABLE IF NOT EXISTS `playlist` (`id` TEXT NOT NULL, `name` TEXT NOT NULL, `browseId` TEXT, `createdAt` INTEGER, `lastUpdateTime` INTEGER, `isEditable` INTEGER NOT NULL DEFAULT 1, `bookmarkedAt` INTEGER, `remoteSongCount` INTEGER, `playEndpointParams` TEXT, `thumbnailUrl` TEXT, `shuffleEndpointParams` TEXT, `radioEndpointParams` TEXT, `isLocal` INTEGER NOT NULL DEFAULT 0, `isAutoSync` INTEGER NOT NULL DEFAULT 0, `description` TEXT, `customThumbnailUrl` TEXT, PRIMARY KEY(`id`))",
            "INSERT INTO `playlist` (`id`, `name`, `browseId`, `createdAt`, `lastUpdateTime`, `isEditable`, `bookmarkedAt`, `remoteSongCount`, `playEndpointParams`, `thumbnailUrl`, `shuffleEndpointParams`, `radioEndpointParams`, `isLocal`, `isAutoSync`, `description`, `customThumbnailUrl`) SELECT `id`, `name`, `browseId`, `createdAt`, `lastUpdateTime`, CASE `isEditable` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isEditable` END, `bookmarkedAt`, `remoteSongCount`, `playEndpointParams`, `thumbnailUrl`, `shuffleEndpointParams`, `radioEndpointParams`, CASE `isLocal` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isLocal` END, CASE `isAutoSync` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isAutoSync` END, `description`, `customThumbnailUrl` FROM boolean_defaults_playlist",
            "CREATE INDEX IF NOT EXISTS `index_playlist_browseId` ON `playlist` (`browseId`)",
            "DROP TABLE `lyrics`",
            "CREATE TABLE IF NOT EXISTS `lyrics` (`id` TEXT NOT NULL, `lyrics` TEXT NOT NULL, `provider` TEXT NOT NULL DEFAULT 'Unknown', `translatedLyrics` TEXT NOT NULL DEFAULT '', `translationLanguage` TEXT NOT NULL DEFAULT '', `translationMode` TEXT NOT NULL DEFAULT '', `translationSourceHash` TEXT NOT NULL DEFAULT '', `translationConfigKey` TEXT NOT NULL DEFAULT '', `translationNotNeeded` INTEGER NOT NULL DEFAULT 0, `offsetMs` INTEGER NOT NULL DEFAULT 0, `isUserSelected` INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(`id`))",
            "INSERT INTO `lyrics` (`id`, `lyrics`, `provider`, `translatedLyrics`, `translationLanguage`, `translationMode`, `translationSourceHash`, `translationConfigKey`, `translationNotNeeded`, `offsetMs`, `isUserSelected`) SELECT `id`, `lyrics`, `provider`, `translatedLyrics`, `translationLanguage`, `translationMode`, `translationSourceHash`, `translationConfigKey`, CASE `translationNotNeeded` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `translationNotNeeded` END, `offsetMs`, CASE `isUserSelected` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `isUserSelected` END FROM boolean_defaults_lyrics",
            "DROP TABLE `event`",
            "CREATE TABLE IF NOT EXISTS `event` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, `songId` TEXT NOT NULL, `timestamp` INTEGER NOT NULL, `playTime` INTEGER NOT NULL, `playTimeKnown` INTEGER NOT NULL DEFAULT 1, `source` TEXT NOT NULL DEFAULT 'LOCAL', `remoteFeedbackToken` TEXT, `remoteSynced` INTEGER NOT NULL DEFAULT 0, FOREIGN KEY(`songId`) REFERENCES `song`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE )",
            "INSERT INTO `event` (`id`, `songId`, `timestamp`, `playTime`, `playTimeKnown`, `source`, `remoteFeedbackToken`, `remoteSynced`) SELECT `id`, `songId`, `timestamp`, `playTime`, `playTimeKnown`, `source`, `remoteFeedbackToken`, CASE `remoteSynced` WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE `remoteSynced` END FROM boolean_defaults_event",
            "CREATE UNIQUE INDEX IF NOT EXISTS `index_event_remoteFeedbackToken` ON `event` (`remoteFeedbackToken`)",
            "CREATE INDEX IF NOT EXISTS `index_event_timestamp` ON `event` (`timestamp`)",
            "CREATE INDEX IF NOT EXISTS `index_event_songId` ON `event` (`songId`)",
            "UPDATE sqlite_sequence SET seq = MAX(seq, COALESCE((SELECT seq FROM boolean_defaults_sequence), seq)) WHERE name = 'event'",
            "INSERT INTO `song_artist_map` SELECT * FROM boolean_defaults_song_artist_map",
            "INSERT INTO `song_album_map` SELECT * FROM boolean_defaults_song_album_map",
            "INSERT INTO `album_artist_map` SELECT * FROM boolean_defaults_album_artist_map",
            "INSERT INTO `playlist_song_map` SELECT * FROM boolean_defaults_playlist_song_map",
            "INSERT INTO `import_track_match` SELECT * FROM boolean_defaults_import_track_match",
            "INSERT INTO `related_song_map` SELECT * FROM boolean_defaults_related_song_map",
            "INSERT INTO `history_snapshot` SELECT * FROM boolean_defaults_history_snapshot",
            "INSERT INTO `history_provenance` SELECT * FROM boolean_defaults_history_provenance",
            "DROP TABLE boolean_defaults_song",
            "DROP TABLE boolean_defaults_artist",
            "DROP TABLE boolean_defaults_album",
            "DROP TABLE boolean_defaults_playlist",
            "DROP TABLE boolean_defaults_lyrics",
            "DROP TABLE boolean_defaults_event",
            "DROP TABLE boolean_defaults_song_artist_map",
            "DROP TABLE boolean_defaults_song_album_map",
            "DROP TABLE boolean_defaults_album_artist_map",
            "DROP TABLE boolean_defaults_playlist_song_map",
            "DROP TABLE boolean_defaults_import_track_match",
            "DROP TABLE boolean_defaults_related_song_map",
            "DROP TABLE boolean_defaults_history_snapshot",
            "DROP TABLE boolean_defaults_history_provenance",
            "DROP TABLE boolean_defaults_sequence",
        ],
        has_kotlin_logic: false,
    },

    // 59 -> 60 (`MIGRATION_59_60_SQL`).
    MigrationStep {
        from_version: 59,
        to_version: 60,
        sql_statements: &[
            "ALTER TABLE event ADD COLUMN remoteDateLabel TEXT",
            "ALTER TABLE event ADD COLUMN remoteOrder INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE lyrics ADD COLUMN missLookupKey TEXT",
            "ALTER TABLE lyrics ADD COLUMN missExpiresAt INTEGER",
        ],
        has_kotlin_logic: false,
    },

    // 60 -> 61 (`MIGRATION_60_61_SQL`).
    MigrationStep {
        from_version: 60,
        to_version: 61,
        sql_statements: &[
            "ALTER TABLE song ADD COLUMN isUnavailable INTEGER NOT NULL DEFAULT 0",
        ],
        has_kotlin_logic: false,
    },

    // 61 -> 62 (`MIGRATION_61_62_SQL`).
    MigrationStep {
        from_version: 61,
        to_version: 62,
        sql_statements: &[
            "ALTER TABLE event ADD COLUMN remoteAccountKey TEXT",
            "CREATE INDEX IF NOT EXISTS index_event_songId_timestamp_remoteOrder_id ON event(songId, timestamp, remoteOrder, id)",
        ],
        has_kotlin_logic: false,
    },

    // 62 -> 63 (`MIGRATION_62_63_SQL`).
    MigrationStep {
        from_version: 62,
        to_version: 63,
        sql_statements: &[
            "CREATE INDEX IF NOT EXISTS index_playlist_song_map_playlistId_position ON playlist_song_map(playlistId, position)",
            "CREATE INDEX IF NOT EXISTS index_song_inLibrary ON song(inLibrary)",
        ],
        has_kotlin_logic: false,
    },

    // 63 -> 64 (`MIGRATION_63_64_SQL`).
    MigrationStep {
        from_version: 63,
        to_version: 64,
        sql_statements: &[
            "ALTER TABLE lyrics ADD COLUMN userLyrics TEXT",
            "ALTER TABLE lyrics ADD COLUMN userLyricsDraft TEXT",
            "UPDATE lyrics SET userLyrics = lyrics, lyrics = '', provider = 'Unknown', isUserSelected = 0 WHERE provider IN ('METROLIST_LOCAL', 'Local')",
        ],
        has_kotlin_logic: false,
    },

    // 64 -> 65 (`MIGRATION_64_65_SQL`).
    MigrationStep {
        from_version: 64,
        to_version: 65,
        sql_statements: &[
            "ALTER TABLE lyrics ADD COLUMN stashedUserLyrics TEXT",
            "ALTER TABLE lyrics ADD COLUMN stashedUserLyricsDraft TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 65 -> 66 (`MIGRATION_65_66_SQL`): second statement is
    // `PROTECT_LEGACY_LYRICS_SQL` from LegacyUserLyricsRecovery.kt (original
    // comment: v13 did not record edits of provider lyrics, so protect every
    // surviving cache entry once). Multi-line, after Kotlin `trimIndent()`.
    MigrationStep {
        from_version: 65,
        to_version: 66,
        sql_statements: &[
            "ALTER TABLE lyrics ADD COLUMN isLegacyProtected INTEGER NOT NULL DEFAULT 0",
            r#"UPDATE lyrics SET isLegacyProtected = 1
WHERE trim(lyrics) != '' AND lyrics NOT IN ('LYRICS_NOT_FOUND', 'LYRICS_NOT_FOUND_V2')
  AND provider NOT IN ('LYRICS_NOT_FOUND', 'LYRICS_NOT_FOUND_V2')"#,
        ],
        has_kotlin_logic: false,
    },

    // 66 -> 67 (`MIGRATION_66_67_SQL`).
    MigrationStep {
        from_version: 66,
        to_version: 67,
        sql_statements: &[
            "ALTER TABLE playlist ADD COLUMN remoteHeader TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 67 -> 68 (`MIGRATION_67_68_SQL`).
    MigrationStep {
        from_version: 67,
        to_version: 68,
        sql_statements: &[
            "ALTER TABLE album ADD COLUMN description TEXT",
            "ALTER TABLE album ADD COLUMN otherVersions TEXT",
            "ALTER TABLE album ADD COLUMN tracksComplete INTEGER",
        ],
        has_kotlin_logic: false,
    },

    // 68 -> 69 (`MIGRATION_68_69_SQL`).
    MigrationStep {
        from_version: 68,
        to_version: 69,
        sql_statements: &[
            "ALTER TABLE playlist_song_map ADD COLUMN pendingAccountKey TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 69 -> 70 (`MIGRATION_69_70_SQL`).
    MigrationStep {
        from_version: 69,
        to_version: 70,
        sql_statements: &[
            "ALTER TABLE event ADD COLUMN utcOffsetMinutes INTEGER",
        ],
        has_kotlin_logic: false,
    },

    // 70 -> 71 (`MIGRATION_70_71_SQL`).
    MigrationStep {
        from_version: 70,
        to_version: 71,
        sql_statements: &[
            "ALTER TABLE playlist ADD COLUMN importSourceId TEXT",
            "CREATE UNIQUE INDEX index_playlist_importSourceId ON playlist(importSourceId)",
        ],
        has_kotlin_logic: false,
    },

    // 71 -> 72 (`MIGRATION_71_72_SQL`).
    MigrationStep {
        from_version: 71,
        to_version: 72,
        sql_statements: &[
            "ALTER TABLE event ADD COLUMN playlistId TEXT",
        ],
        has_kotlin_logic: false,
    },

    // 72 -> 73 (`MIGRATION_72_73_SQL`).
    MigrationStep {
        from_version: 72,
        to_version: 73,
        sql_statements: &[
            "CREATE TABLE IF NOT EXISTS `song_analysis` (`songId` TEXT NOT NULL, `bpm` REAL, `tempoConfidence` REAL NOT NULL, `keyName` TEXT, `keyConfidence` REAL NOT NULL, `beatsJson` TEXT NOT NULL, `downbeatsJson` TEXT NOT NULL, `detectorId` TEXT NOT NULL, `analyzedAt` INTEGER NOT NULL, `waveform` BLOB, PRIMARY KEY(`songId`))",
            "CREATE TABLE IF NOT EXISTS `mixing_transition` (`playlistId` TEXT NOT NULL, `fromSongId` TEXT NOT NULL, `toSongId` TEXT NOT NULL, `outgoingStartMs` INTEGER NOT NULL, `incomingStartMs` INTEGER NOT NULL, `bars` INTEGER NOT NULL, `presetId` TEXT NOT NULL, `updatedAt` INTEGER NOT NULL, `beatMatch` INTEGER NOT NULL DEFAULT 1, `volumeStyle` INTEGER, `eqStyle` INTEGER, `filterStyle` INTEGER, `fxStyle` INTEGER, `customCurves` TEXT, PRIMARY KEY(`playlistId`, `fromSongId`, `toSongId`))",
        ],
        has_kotlin_logic: false,
    },
];

/// Returns the step that migrates `from` to `to`, if the original registers
/// one.
pub fn migration(from: u32, to: u32) -> Option<&'static MigrationStep> {
    MIGRATIONS
        .iter()
        .find(|step| step.from_version == from && step.to_version == to)
}

/// Iterates all steps needed to bring a database at `from_version` up to
/// version 73, in ascending order.
pub fn migrations_from(from_version: u32) -> impl Iterator<Item = &'static MigrationStep> {
    MIGRATIONS
        .iter()
        .filter(move |step| step.from_version >= from_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_exactly_37_steps_without_gaps() {
        assert_eq!(MIGRATIONS.len(), 37);
        for (i, step) in MIGRATIONS.iter().enumerate() {
            assert_eq!(
                step.from_version,
                36 + i as u32,
                "from_version at index {i}"
            );
            assert_eq!(step.to_version, 37 + i as u32, "to_version at index {i}");
            if i > 0 {
                assert_eq!(
                    MIGRATIONS[i - 1].to_version,
                    step.from_version,
                    "gap before index {i}"
                );
            }
        }
        assert_eq!(MIGRATIONS[0].from_version, 36);
        assert_eq!(MIGRATIONS[MIGRATIONS.len() - 1].to_version, 73);
    }

    #[test]
    fn migration_lookup() {
        assert!(migration(36, 37).is_some());
        assert!(migration(1, 2).is_none());
        assert!(
            migration(37, 36).is_none(),
            "reverse direction must not match"
        );
        assert!(migration(72, 73).is_some());
        assert!(migration(73, 74).is_none());
    }

    #[test]
    fn migrations_from_70_yields_last_three_steps() {
        let steps: Vec<(u32, u32)> = migrations_from(70)
            .map(|s| (s.from_version, s.to_version))
            .collect();
        assert_eq!(steps, vec![(70, 71), (71, 72), (72, 73)]);
        assert_eq!(migrations_from(36).count(), 37);
        assert_eq!(migrations_from(73).count(), 0);
    }

    #[test]
    fn every_step_has_sql_or_kotlin_logic() {
        for step in MIGRATIONS {
            assert!(
                !step.sql_statements.is_empty() || step.has_kotlin_logic,
                "step {} -> {} has neither SQL statements nor kotlin logic",
                step.from_version,
                step.to_version
            );
        }
    }

    #[test]
    fn spot_check_original_sql_fragments() {
        // Quoted from MusicDatabase.kt, `MIGRATION_44_45_DATA_SQL`:
        // "UPDATE speed_dial SET type = 'PODCAST' WHERE type = 'PLAYLIST' AND id LIKE 'MPSP%'"
        let step = migration(44, 45).expect("step 44 -> 45 exists");
        let expected =
            "UPDATE speed_dial SET type = 'PODCAST' WHERE type = 'PLAYLIST' AND id LIKE 'MPSP%'";
        assert!(step.sql_statements.contains(&expected));

        // Fragment quoted from MusicDatabase.kt, `MIGRATION_45_46_SQL`:
        // "WHERE id GLOB 'LP????????'"
        let step = migration(45, 46).expect("step 45 -> 46 exists");
        assert!(
            step.sql_statements
                .iter()
                .any(|s| s.contains("WHERE id GLOB 'LP????????'")),
            "45 -> 46 must contain the GLOB fragment from the original"
        );

        // Fragment quoted from MusicDatabase.kt, `MIGRATION_72_73_SQL`:
        // "CREATE TABLE IF NOT EXISTS `song_analysis`"
        let step = migration(72, 73).expect("step 72 -> 73 exists");
        assert!(
            step.sql_statements
                .iter()
                .any(|s| s.contains("CREATE TABLE IF NOT EXISTS `song_analysis`")),
            "72 -> 73 must contain the song_analysis fragment from the original"
        );
    }

    #[test]
    fn kotlin_logic_steps_are_the_documented_ones() {
        // 36 -> 37 and 38 -> 39: normalizeLegacySpeedDial (+ column guard),
        // 37 -> 38: deliberate no-op, 46 -> 47: tableColumns guard.
        let flagged: Vec<(u32, u32)> = MIGRATIONS
            .iter()
            .filter(|s| s.has_kotlin_logic)
            .map(|s| (s.from_version, s.to_version))
            .collect();
        assert_eq!(flagged, vec![(36, 37), (37, 38), (38, 39), (46, 47)]);
    }
}
