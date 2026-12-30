//! Legacy backup conversion for databases older than the current schema
//! (`DATABASE_VERSION = 73`).
//!
//! Port of the Kotlin original's legacy restore path:
//! * `LegacyBackupConversion.kt` — `copyLegacyBackupTables`, `copyLegacyTable`,
//!   `importVersionOne`, `LEGACY_BOOLEAN_COLUMNS`, `VERSION_ONE_EXPLICIT_TABLES`.
//! * `BackupFormat.kt` — `legacyBackupDataMigrations`, `ROOM_DATA_TABLES`,
//!   `TRANSIENT_TABLES`, `requireSupportedBackupDatabaseTables`,
//!   `legacySpeedDialIndexExpression`, `LEGACY_SPEED_DIAL_MAX_ROWS`.
//! * `MusicDatabase.kt` — `MIGRATION_44_45_DATA_SQL`, `MIGRATION_45_46_SQL`.
//!
//! Supported legacy versions (original `requireSupportedBackupDatabaseVersion`):
//! version **1** or **36..=73**; everything else is rejected.
//!
//! ## Deliberate differences to the original
//!
//! 1. **Two connections instead of `ATTACH`.** The original attaches the legacy
//!    file to the target connection (`ATTACH DATABASE ... AS legacy`) and runs
//!    cross-database `INSERT INTO main.t ... SELECT ... FROM legacy.t`. This port
//!    takes the legacy database as a separate [`Connection`] (`source`) and
//!    transfers rows with a `SELECT` on `source` plus parameterized `INSERT`s on
//!    `target`. All source-side expressions (boolean `CASE`, speed-dial index
//!    subquery, version-1 casts) are evaluated on `source`, so the SQL semantics
//!    are unchanged. Rows are transferred one by one (slower than the original's
//!    single `INSERT ... SELECT`, but identical in result).
//! 2. **No static `LEGACY_TABLE_COPIES` list.** The original has no static
//!    table/column list: `copyLegacyBackupTables` iterates the *target's* user
//!    tables and intersects their columns with the legacy table's columns at
//!    runtime. This port mirrors that dynamic behavior; [`LegacyTableCopy`] is
//!    used for [`LEGACY_BOOLEAN_COLUMNS`], the exact port of the Kotlin map of
//!    the same name.
//! 3. **`legacy_version` parameter.** The original `copyLegacyBackupTables(
//!    database, legacyPath, legacyVersion)` also takes the version explicitly; it
//!    drives the version-1 special case, the `< 59` boolean conversion and the
//!    data migrations. A version-less port could not reproduce those behaviors.
//! 4. **Errors instead of exceptions.** [`LegacyConvertError`] mirrors the
//!    original's `check`/`require` failures and `BackupValidationException`.
//! 5. **No transaction / pragma handling here.** The original wraps everything in
//!    `PRAGMA foreign_keys = OFF` + `BEGIN IMMEDIATE` ... `COMMIT` (rollback on
//!    error). The caller must reproduce that wrapper; see [`copy_legacy_tables`].
//!
//! ## Not ported here (remaining steps of `copyLegacyBackupTables`)
//!
//! After `legacyBackupDataMigrations` the original additionally runs, inside the
//! same transaction: `PROTECT_LEGACY_LYRICS_SQL` (when `version < 66`),
//! `recoverLegacyUserLyrics()`, `removeLegacyOrphans()`,
//! `invalidateSongPlayTimeRepair()` and `PRAGMA foreign_key_check`
//! (`LegacyUserLyricsRecovery.kt`, `SongPlayTimeRecovery.kt`,
//! `LegacyBackupConversion.kt`). These are out of scope for this file; the caller
//! must wire them between [`apply_legacy_data_migrations`] and the commit.
//!
//! ## Original copy semantics (faithfully mirrored)
//!
//! * Every target user table is `DELETE`d first — **even when the legacy source
//!   table is missing** (a no-op on the fresh staging database the original
//!   uses).
//! * A missing source table is otherwise skipped silently (`else -> return`).
//! * Version 1: `song`, `artist`, `playlist`, `song_artist_map`,
//!   `playlist_song_map` are not copied column-wise but filled by the explicit
//!   `importVersionOne` statements ([`VERSION_ONE_EXPLICIT_TABLES`]).
//! * Copied columns are the intersection of target and legacy columns (in target
//!   order); `speed_dial` may be sourced from `speed_dial_item` and then gets a
//!   computed `"index"` column; `cached_audio` gets `'CACHE'` as `kind` when the
//!   legacy table lacks it.
//! * Required target columns (`NOT NULL` without default) missing on the legacy
//!   side abort with [`LegacyConvertError::MissingRequiredColumns`].
//! * For versions `< 59`, the [`LEGACY_BOOLEAN_COLUMNS`] are converted with
//!   `CASE col WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE col END`.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;

use metrolist_db::{require_supported_backup_database_version, DatabaseVersionError};
use rusqlite::{Connection, OptionalExtension};

/// Maximum rows accepted in a legacy speed dial table before the computed
/// `"index"` column is generated (`LEGACY_SPEED_DIAL_MAX_ROWS` in `BackupFormat.kt`).
pub const LEGACY_SPEED_DIAL_MAX_ROWS: u64 = 1_000;

/// Tables that version-1 backups fill via the explicit `importVersionOne`
/// statements instead of the generic column copy (`VERSION_ONE_EXPLICIT_TABLES`
/// in `LegacyBackupConversion.kt`).
pub const VERSION_ONE_EXPLICIT_TABLES: &[&str] = &[
    "song",
    "artist",
    "playlist",
    "song_artist_map",
    "playlist_song_map",
];

/// One table entry with its column names; mirrors the entries of the Kotlin
/// `Map<String, Set<String>>` constants (e.g. `LEGACY_BOOLEAN_COLUMNS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyTableCopy {
    /// Table name.
    pub table: &'static str,
    /// Column names of the table.
    pub columns: &'static [&'static str],
}

/// Boolean columns stored as `'true'`/`'false'` text in legacy databases with
/// version < 59; exact port of `LEGACY_BOOLEAN_COLUMNS` in
/// `LegacyBackupConversion.kt`.
pub const LEGACY_BOOLEAN_COLUMNS: &[LegacyTableCopy] = &[
    LegacyTableCopy {
        table: "song",
        columns: &[
            "explicit",
            "isLocal",
            "romanizeLyrics",
            "isDownloaded",
            "isUploaded",
            "isVideo",
            "isEpisode",
            "isCached",
        ],
    },
    LegacyTableCopy {
        table: "artist",
        columns: &["isLocal", "isPodcastChannel"],
    },
    LegacyTableCopy {
        table: "album",
        columns: &["explicit", "isLocal", "isUploaded"],
    },
    LegacyTableCopy {
        table: "playlist",
        columns: &["isEditable", "isLocal", "isAutoSync"],
    },
    LegacyTableCopy {
        table: "lyrics",
        columns: &["translationNotNeeded", "isUserSelected"],
    },
    LegacyTableCopy {
        table: "event",
        columns: &["remoteSynced"],
    },
];

/// Room data tables of the current schema (`ROOM_DATA_TABLES` in `BackupFormat.kt`).
pub const ROOM_DATA_TABLES: &[&str] = &[
    "song",
    "artist",
    "album",
    "playlist",
    "song_artist_map",
    "song_album_map",
    "album_artist_map",
    "playlist_song_map",
    "search_history",
    "format",
    "lyrics",
    "event",
    "related_song_map",
    "set_video_id",
    "playCount",
    "recognition_history",
    "speed_dial",
    "podcast",
];

/// Tables that hold per-query scratch rows only; ignored by the table-set
/// validation (`TRANSIENT_TABLES` in `BackupFormat.kt`).
pub const TRANSIENT_TABLES: &[&str] = &[
    "history_stat_exclusion",
    "song_analysis",
    "mixing_transition",
];

/// First statement of `MIGRATION_44_45_DATA_SQL` (`MusicDatabase.kt`, after
/// Kotlin `trimIndent()`).
pub const LYRICS_OFFSET_MIGRATION_SQL: &str = r#"UPDATE lyrics
SET offsetMs = COALESCE(
    (SELECT lyricsOffset FROM song WHERE song.id = lyrics.id),
    0
)"#;

/// Second statement of `MIGRATION_44_45_DATA_SQL` (`MusicDatabase.kt`).
pub const SPEED_DIAL_PODCAST_MIGRATION_SQL: &str =
    "UPDATE speed_dial SET type = 'PODCAST' WHERE type = 'PLAYLIST' AND id LIKE 'MPSP%'";

/// `MIGRATION_44_45_DATA_SQL` (`MusicDatabase.kt`) — data-only statements of the
/// 44 -> 45 migration, without the `ALTER TABLE` that `MIGRATION_44_45_SQL` adds.
pub const MIGRATION_44_45_DATA_SQL: &[&str] = &[
    LYRICS_OFFSET_MIGRATION_SQL,
    SPEED_DIAL_PODCAST_MIGRATION_SQL,
];

/// `LEGACY_EDITED_ARTISTS_SQL` (`BackupFormat.kt`, after Kotlin `trimIndent()`):
/// keeps a v13 edit's artists as the custom artist of a YouTube song.
pub const LEGACY_EDITED_ARTISTS_SQL: &str = r#"UPDATE song SET customArtist = (
    SELECT group_concat(name, ', ') FROM (
        SELECT artist.name FROM song_artist_map JOIN artist ON artist.id = song_artist_map.artistId
        WHERE song_artist_map.songId = song.id ORDER BY song_artist_map.position
    )
)
WHERE customArtist IS NULL AND isLocal NOT IN (1, 'true')
    AND EXISTS (SELECT 1 FROM song_artist_map WHERE song_artist_map.songId = song.id)
    AND NOT EXISTS (
        SELECT 1 FROM song_artist_map JOIN artist ON artist.id = song_artist_map.artistId
        WHERE song_artist_map.songId = song.id AND NOT (artist.isLocal IN (1, 'true') AND artist.id LIKE 'LA%')
    )"#;

/// `MIGRATION_45_46_SQL` (`MusicDatabase.kt`, after Kotlin `trimIndent()`).
pub const DELETE_LEGACY_PLAYLISTS_SQL: &str = r#"DELETE FROM playlist
WHERE id GLOB 'LP????????'
  AND browseId IS NULL
  AND name = 'Playlist'
  AND isEditable = 0
  AND isLocal = 0
  AND remoteSongCount = 0
  AND thumbnailUrl IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM playlist_song_map WHERE playlistId = playlist.id
  )"#;

/// `MIGRATION_45_46_SQL` (`MusicDatabase.kt`).
pub const MIGRATION_45_46_SQL: &[&str] = &[DELETE_LEGACY_PLAYLISTS_SQL];

/// First `< 51` statement of `legacyBackupDataMigrations` (`BackupFormat.kt`).
pub const EVENT_PLAY_TIME_KNOWN_SQL: &str =
    "UPDATE event SET playTimeKnown = 0 WHERE source = 'YOUTUBE'";

/// Second `< 51` statement of `legacyBackupDataMigrations` (`BackupFormat.kt`).
pub const HISTORY_IMPORT_POLICY_SQL: &str =
    "INSERT INTO history_import_policy (id, enabled) VALUES (1, 0)";

/// Statements for versions < 45 (1 and 36..=44), in the original's `buildList`
/// order: `MIGRATION_44_45_DATA_SQL`, then `LEGACY_EDITED_ARTISTS_SQL`, then
/// `MIGRATION_45_46_SQL`, then the two `< 51` statements.
const LEGACY_DATA_MIGRATIONS_PRE_45: &[&str] = &[
    LYRICS_OFFSET_MIGRATION_SQL,
    SPEED_DIAL_PODCAST_MIGRATION_SQL,
    LEGACY_EDITED_ARTISTS_SQL,
    DELETE_LEGACY_PLAYLISTS_SQL,
    EVENT_PLAY_TIME_KNOWN_SQL,
    HISTORY_IMPORT_POLICY_SQL,
];

/// Statements for version 45: `MIGRATION_45_46_SQL` plus the two `< 51` statements.
const LEGACY_DATA_MIGRATIONS_45: &[&str] = &[
    DELETE_LEGACY_PLAYLISTS_SQL,
    EVENT_PLAY_TIME_KNOWN_SQL,
    HISTORY_IMPORT_POLICY_SQL,
];

/// Statements for versions 46..=50: only the two `< 51` statements.
const LEGACY_DATA_MIGRATIONS_46_TO_50: &[&str] =
    &[EVENT_PLAY_TIME_KNOWN_SQL, HISTORY_IMPORT_POLICY_SQL];

/// Failures of the legacy conversion, mirroring the original's exceptions.
#[derive(Debug)]
pub enum LegacyConvertError {
    /// Underlying SQLite error.
    Sql(rusqlite::Error),
    /// The backup database version is not supported
    /// (`requireSupportedBackupDatabaseVersion` / `BackupValidationException`).
    UnsupportedVersion(DatabaseVersionError),
    /// The legacy table set does not match the declared version
    /// (`requireSupportedBackupDatabaseTables`: "Backup database schema does not
    /// match its declared version").
    TableSetMismatch {
        /// Declared legacy version.
        version: u32,
    },
    /// Required target columns are missing on the legacy side
    /// (`check(missingRequired.isEmpty())` in `copyLegacyTable`).
    MissingRequiredColumns {
        /// Target table being copied.
        table: String,
        /// Missing column names.
        columns: Vec<String>,
    },
    /// The legacy speed dial has more rows than [`LEGACY_SPEED_DIAL_MAX_ROWS`]
    /// (`check(count <= LEGACY_SPEED_DIAL_MAX_ROWS)` in `copyLegacyTable`).
    SpeedDialTooManyRows {
        /// Rows found in the legacy speed dial table.
        count: u64,
        /// Accepted maximum.
        max: u64,
    },
}

impl fmt::Display for LegacyConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sql(e) => write!(f, "database error during legacy conversion: {e}"),
            Self::UnsupportedVersion(e) => write!(f, "{e}"),
            Self::TableSetMismatch { version } => write!(
                f,
                "backup database schema does not match its declared version {version}"
            ),
            Self::MissingRequiredColumns { table, columns } => write!(
                f,
                "legacy {table} data is missing required columns: {}",
                columns.join(", ")
            ),
            Self::SpeedDialTooManyRows { count, max } => {
                write!(
                    f,
                    "legacy speed dial contains too many rows ({count} > {max})"
                )
            }
        }
    }
}

impl Error for LegacyConvertError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Sql(e) => Some(e),
            Self::UnsupportedVersion(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for LegacyConvertError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}

impl From<DatabaseVersionError> for LegacyConvertError {
    fn from(e: DatabaseVersionError) -> Self {
        Self::UnsupportedVersion(e)
    }
}

/// Returns the data-migration SQL statements for a legacy version, mirroring
/// `legacyBackupDataMigrations` (`BackupFormat.kt`).
///
/// Like the original, unsupported versions (anything except 1 and 36..=73) are an
/// error ([`LegacyConvertError::UnsupportedVersion`]); supported versions >= 51
/// yield an empty list.
pub fn legacy_data_migrations(version: u32) -> Result<&'static [&'static str], LegacyConvertError> {
    require_supported_backup_database_version(version)?;
    Ok(if version < 45 {
        LEGACY_DATA_MIGRATIONS_PRE_45
    } else if version < 46 {
        LEGACY_DATA_MIGRATIONS_45
    } else if version < 51 {
        LEGACY_DATA_MIGRATIONS_46_TO_50
    } else {
        &[]
    })
}

/// Executes [`legacy_data_migrations`] for `from_version` on `conn`, one
/// statement at a time like the original's `forEach(database::execSQL)`.
///
/// Returns the number of executed statements. Transaction handling is left to the
/// caller (the original runs these inside the `copyLegacyBackupTables`
/// transaction on the target database).
pub fn apply_legacy_data_migrations(
    conn: &Connection,
    from_version: u32,
) -> Result<usize, LegacyConvertError> {
    let statements = legacy_data_migrations(from_version)?;
    for sql in statements {
        conn.execute(sql, [])?;
    }
    Ok(statements.len())
}

/// Validates the legacy table set against the declared version, mirroring
/// `requireSupportedBackupDatabaseTables` (`BackupFormat.kt`).
///
/// `all_tables` are the user tables of the legacy database (transient tables are
/// ignored inside, like in the original). The version gate
/// (`requireSupportedBackupDatabaseVersion`) runs first, as in the original.
pub fn require_supported_backup_database_tables(
    version: u32,
    all_tables: &HashSet<String>,
) -> Result<(), LegacyConvertError> {
    require_supported_backup_database_version(version)?;
    let tables: HashSet<&str> = all_tables
        .iter()
        .map(String::as_str)
        .filter(|name| !TRANSIENT_TABLES.contains(name))
        .collect();

    let mut required: HashSet<&'static str> = if version == 1 {
        ["song", "artist", "playlist", "playlist_song"]
            .into_iter()
            .collect()
    } else if version < 40 {
        ROOM_DATA_TABLES
            .iter()
            .copied()
            .filter(|table| *table != "speed_dial")
            .collect()
    } else if version < 50 {
        ROOM_DATA_TABLES.iter().copied().collect()
    } else if version < 51 {
        ROOM_DATA_TABLES
            .iter()
            .copied()
            .chain(["import_track_match"])
            .collect()
    } else {
        ROOM_DATA_TABLES
            .iter()
            .copied()
            .chain([
                "import_track_match",
                "history_snapshot",
                "history_provenance",
                "history_import_policy",
            ])
            .collect()
    };
    if version >= 58 {
        required.insert("pending_scrobble");
    }

    let supported: HashSet<&'static str> = if version == 1 {
        ROOM_DATA_TABLES
            .iter()
            .copied()
            .chain([
                "cached_audio",
                "playlist_song",
                "speed_dial_item",
                "download",
            ])
            .collect()
    } else if version < 40 {
        ROOM_DATA_TABLES
            .iter()
            .copied()
            .chain(["speed_dial_item"])
            .collect()
    } else {
        let mut set: HashSet<&'static str> = ROOM_DATA_TABLES
            .iter()
            .copied()
            .chain(["cached_audio"])
            .collect();
        if version >= 50 {
            set.insert("import_track_match");
        }
        if version >= 51 {
            set.extend([
                "history_snapshot",
                "history_provenance",
                "history_import_policy",
            ]);
        }
        if version >= 58 {
            set.insert("pending_scrobble");
        }
        set
    };

    let speed_dial_tables = tables
        .iter()
        .filter(|table| **table == "speed_dial" || **table == "speed_dial_item")
        .count();
    let valid = required.iter().all(|table| tables.contains(*table))
        && tables.iter().all(|table| supported.contains(*table))
        && speed_dial_tables <= 1
        && !((36..=39).contains(&version) && speed_dial_tables == 0);
    if valid {
        Ok(())
    } else {
        Err(LegacyConvertError::TableSetMismatch { version })
    }
}

/// Copies the legacy tables of `source` into the current-schema `target`,
/// mirroring `copyLegacyBackupTables` (without its transaction/`ATTACH` wrapper
/// and without the post-migration repair steps listed in the module docs).
///
/// `legacy_version` is the declared version of the legacy database (original
/// parameter `legacyVersion`; supported: 1 or 36..=73). The source table set is
/// validated first ([`require_supported_backup_database_tables`]), then every
/// user table of `target` is cleared and refilled from `source` where a matching
/// legacy table exists; missing source tables are skipped without error. For
/// version 1 the explicit `importVersionOne` statements run afterwards.
///
/// Returns the number of inserted rows.
///
/// Intended wiring (original order, inside one transaction with
/// `PRAGMA foreign_keys = OFF`): [`copy_legacy_tables`], then
/// [`apply_legacy_data_migrations`], then the repair steps listed in the module
/// docs, then `PRAGMA foreign_key_check` before `COMMIT`.
pub fn copy_legacy_tables(
    source: &Connection,
    target: &Connection,
    legacy_version: u32,
) -> Result<usize, LegacyConvertError> {
    // Original: requireSupportedBackupDatabaseTables(legacyVersion,
    // database.userTables("legacy").toSet()) — before any copying.
    let source_tables: HashSet<String> = user_tables(source)?.into_iter().collect();
    require_supported_backup_database_tables(legacy_version, &source_tables)?;

    let mut copied = 0usize;
    // Original: database.userTables("main").forEach { copyLegacyTable(it, legacyVersion) }
    for table in user_tables(target)? {
        copied += copy_legacy_table(source, target, &table, legacy_version)?;
    }
    // Original: if (legacyVersion == 1) database.importVersionOne()
    if legacy_version == 1 {
        copied += import_version_one(source, target)?;
    }
    Ok(copied)
}

/// Port of `copyLegacyTable` (`LegacyBackupConversion.kt`) for one target table.
fn copy_legacy_table(
    source: &Connection,
    target: &Connection,
    table: &str,
    legacy_version: u32,
) -> Result<usize, LegacyConvertError> {
    // Original: execSQL("DELETE FROM main.${table.sqlIdentifier()}") — runs
    // unconditionally, even when the legacy table is missing (no-op on a fresh
    // staging database).
    target.execute(&format!("DELETE FROM {}", sql_identifier(table)), [])?;

    if legacy_version == 1 && VERSION_ONE_EXPLICIT_TABLES.contains(&table) {
        // Filled by import_version_one, like the original.
        return Ok(0);
    }

    let source_table = if table_exists(source, table)? {
        table.to_string()
    } else if table == "speed_dial" && table_exists(source, "speed_dial_item")? {
        "speed_dial_item".to_string()
    } else {
        // Missing source table: skipped silently (`else -> return`).
        return Ok(0);
    };

    let legacy_columns = table_columns(source, &source_table)?;
    let target_columns = table_columns(target, table)?;
    // Original: tableColumns("main", table).intersect(legacyColumns) — target order.
    let mut shared: Vec<String> = target_columns
        .iter()
        .filter(|column| legacy_columns.contains(*column))
        .cloned()
        .collect();

    let needs_speed_dial_index =
        table == "speed_dial" && !legacy_columns.iter().any(|column| column == "index");
    if needs_speed_dial_index {
        // COUNT(*) is never negative; rusqlite reads SQLite integers as i64.
        let count: i64 = source.query_row(
            &format!("SELECT COUNT(*) FROM {}", sql_identifier(&source_table)),
            [],
            |row| row.get(0),
        )?;
        if count > LEGACY_SPEED_DIAL_MAX_ROWS as i64 {
            return Err(LegacyConvertError::SpeedDialTooManyRows {
                count: count as u64,
                max: LEGACY_SPEED_DIAL_MAX_ROWS,
            });
        }
        shared.retain(|column| column != "index");
    }
    let needs_cached_audio_kind =
        table == "cached_audio" && !legacy_columns.iter().any(|column| column == "kind");

    // Original: requiredColumns(table) - legacyColumns - suppliedColumns, where
    // required = NOT NULL columns without default of the *target* table and
    // supplied = { "index" if needsSpeedDialIndex, "kind" if needsCachedAudioKind }.
    let missing: Vec<String> = required_columns(target, table)?
        .into_iter()
        .filter(|column| {
            !legacy_columns.contains(column)
                && !(needs_speed_dial_index && column == "index")
                && !(needs_cached_audio_kind && column == "kind")
        })
        .collect();
    if !missing.is_empty() {
        return Err(LegacyConvertError::MissingRequiredColumns {
            table: table.to_string(),
            columns: missing,
        });
    }
    if shared.is_empty() && !needs_speed_dial_index && !needs_cached_audio_kind {
        return Ok(0);
    }

    let boolean_columns: &[&str] = LEGACY_BOOLEAN_COLUMNS
        .iter()
        .find(|entry| entry.table == table)
        .map(|entry| entry.columns)
        .unwrap_or(&[]);

    let mut select_exprs: Vec<String> = Vec::new();
    let mut target_cols: Vec<String> = Vec::new();
    for column in &shared {
        let identifier = sql_identifier(column);
        target_cols.push(identifier.clone());
        if legacy_version < 59 && boolean_columns.contains(&column.as_str()) {
            select_exprs.push(format!(
                "CASE {identifier} WHEN 'true' THEN 1 WHEN 'false' THEN 0 ELSE {identifier} END"
            ));
        } else {
            select_exprs.push(identifier);
        }
    }
    if needs_speed_dial_index {
        target_cols.push(sql_identifier("index"));
        select_exprs.push(speed_dial_index_expression(&source_table));
    }
    if needs_cached_audio_kind {
        target_cols.push(sql_identifier("kind"));
        select_exprs.push("'CACHE'".to_string());
    }

    // Original: FROM legacy.<sourceTable> [AS legacy_speed_dial]; the `legacy.`
    // schema prefix is dropped because `source` is its own connection.
    let from = if needs_speed_dial_index {
        format!("{} AS legacy_speed_dial", sql_identifier(&source_table))
    } else {
        sql_identifier(&source_table)
    };
    let select_sql = format!("SELECT {} FROM {}", select_exprs.join(","), from);
    let placeholders = vec!["?"; target_cols.len()].join(",");
    let insert_sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        sql_identifier(table),
        target_cols.join(","),
        placeholders
    );
    copy_rows(source, target, &select_sql, &insert_sql, target_cols.len())
}

/// One explicit `importVersionOne` statement pair (`LegacyBackupConversion.kt`).
///
/// The original runs cross-database `INSERT INTO main.t ... SELECT ... FROM
/// legacy.s`; with two connections the `INSERT` runs on `target` and the `SELECT`
/// on `source` (schema prefixes dropped, identifiers quoted).
struct VersionOneImport {
    insert_sql: &'static str,
    select_sql: &'static str,
    column_count: usize,
}

/// The five `importVersionOne` statements, in the original's order.
const VERSION_ONE_IMPORTS: &[VersionOneImport] = &[
    VersionOneImport {
        insert_sql: "INSERT INTO \"song\" (id,title,duration,liked,totalPlayTime,inLibrary,isDownloaded) VALUES (?,?,?,?,?,?,?)",
        select_sql: "SELECT id,title,duration,liked,0,create_date,CASE WHEN download_state != 0 THEN 1 ELSE 0 END FROM \"song\"",
        column_count: 7,
    },
    VersionOneImport {
        insert_sql: "INSERT INTO \"artist\" (id,name,lastUpdateTime) VALUES (?,?,?)",
        select_sql: "SELECT CAST(id AS TEXT),name,0 FROM \"artist\"",
        column_count: 3,
    },
    VersionOneImport {
        insert_sql: "INSERT INTO \"playlist\" (id,name) VALUES (?,?)",
        select_sql: "SELECT CAST(playlistId AS TEXT),name FROM \"playlist\"",
        column_count: 2,
    },
    VersionOneImport {
        insert_sql: "INSERT INTO \"song_artist_map\" (songId,artistId,position) VALUES (?,?,?)",
        select_sql: "SELECT id,CAST(artistId AS TEXT),0 FROM \"song\" WHERE artistId IS NOT NULL",
        column_count: 3,
    },
    VersionOneImport {
        insert_sql: "INSERT INTO \"playlist_song_map\" (id,playlistId,songId,position) VALUES (?,?,?,?)",
        select_sql: "SELECT id,CAST(playlistId AS TEXT),songId,idInPlaylist FROM \"playlist_song\"",
        column_count: 4,
    },
];

/// Port of `importVersionOne` (`LegacyBackupConversion.kt`).
fn import_version_one(
    source: &Connection,
    target: &Connection,
) -> Result<usize, LegacyConvertError> {
    let mut copied = 0usize;
    for import in VERSION_ONE_IMPORTS {
        copied += copy_rows(
            source,
            target,
            import.select_sql,
            import.insert_sql,
            import.column_count,
        )?;
    }
    Ok(copied)
}

/// Runs `select_sql` on `source` and inserts every result row into `target`
/// with `insert_sql` (replacing the original's cross-database
/// `INSERT ... SELECT`). Returns the number of inserted rows.
fn copy_rows(
    source: &Connection,
    target: &Connection,
    select_sql: &str,
    insert_sql: &str,
    column_count: usize,
) -> Result<usize, LegacyConvertError> {
    let mut select = source.prepare(select_sql)?;
    let mut insert = target.prepare(insert_sql)?;
    let mut rows = select.query([])?;
    let mut copied = 0usize;
    while let Some(row) = rows.next()? {
        let mut values: Vec<rusqlite::types::Value> = Vec::with_capacity(column_count);
        for index in 0..column_count {
            values.push(row.get(index)?);
        }
        insert.execute(rusqlite::params_from_iter(values))?;
        copied += 1;
    }
    Ok(copied)
}

/// Port of `legacySpeedDialIndexExpression` (`BackupFormat.kt`, after Kotlin
/// `trimIndent()`); the `legacy.` schema prefix is dropped because the expression
/// is evaluated on the source connection. Requires the outer query to alias the
/// source table as `legacy_speed_dial`.
fn speed_dial_index_expression(source_table: &str) -> String {
    format!(
        "(SELECT COUNT(*) - 1\nFROM {} AS earlier_speed_dial\nWHERE earlier_speed_dial.createDate < legacy_speed_dial.createDate\n    OR (earlier_speed_dial.createDate = legacy_speed_dial.createDate\n        AND earlier_speed_dial.id <= legacy_speed_dial.id))",
        sql_identifier(source_table)
    )
}

/// Port of `userTables` (`LegacyBackupConversion.kt`) for one connection.
fn user_tables(conn: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' \
         AND name NOT IN ('room_master_table','android_metadata','metrolist_data_repairs')",
    )?;
    let tables = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(tables)
}

/// Port of `legacyTableExists` (`LegacyBackupConversion.kt`).
fn table_exists(conn: &Connection, table: &str) -> Result<bool, rusqlite::Error> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
            [table],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Port of `tableColumns` (`LegacyBackupConversion.kt`): column names of `table`
/// in `PRAGMA table_info` order.
fn table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", sql_identifier(table)))?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(columns)
}

/// Port of `requiredColumns` (`LegacyBackupConversion.kt`): `NOT NULL` columns
/// without a default value of the given table.
fn required_columns(conn: &Connection, table: &str) -> Result<Vec<String>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", sql_identifier(table)))?;
    let columns = stmt
        .query_map([], |row| {
            let not_null: i64 = row.get(3)?;
            let default: Option<String> = row.get(4)?;
            Ok((row.get::<_, String>(1)?, not_null != 0 && default.is_none()))
        })?
        .collect::<Result<Vec<(String, bool)>, _>>()?;
    Ok(columns
        .into_iter()
        .filter(|(_, required)| *required)
        .map(|(name, _)| name)
        .collect())
}

/// Port of `sqlIdentifier` (`BackupFormat.kt`): double-quoted identifier with
/// escaped double quotes.
fn sql_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The original's legacy Android v1 fixture
    /// (`desktopApp/src/jvmTest/resources/backup/android-v1.sql`).
    fn android_v1_sql() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../desktopApp/src/jvmTest/resources/backup/android-v1.sql");
        std::fs::read_to_string(&path).expect("read android-v1.sql fixture")
    }

    /// In-memory legacy database loaded from the android-v1.sql dump.
    fn source_v1() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory source");
        conn.execute_batch(&android_v1_sql()).expect("load fixture");
        conn
    }

    /// Minimal current-schema target with the tables the version-1 import fills,
    /// plus `album` (absent on the legacy side) to exercise the skip path.
    fn target_v1() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory target");
        conn.execute_batch(
            r#"
            CREATE TABLE song (
                id TEXT NOT NULL PRIMARY KEY,
                title TEXT NOT NULL,
                duration INTEGER NOT NULL,
                liked INTEGER NOT NULL DEFAULT 0,
                totalPlayTime INTEGER NOT NULL DEFAULT 0,
                inLibrary INTEGER,
                isDownloaded INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE artist (
                id TEXT NOT NULL PRIMARY KEY,
                name TEXT NOT NULL,
                lastUpdateTime INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE playlist (
                id TEXT NOT NULL PRIMARY KEY,
                name TEXT NOT NULL
            );
            CREATE TABLE song_artist_map (
                songId TEXT NOT NULL,
                artistId TEXT NOT NULL,
                position INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (songId, artistId)
            );
            CREATE TABLE playlist_song_map (
                id INTEGER NOT NULL PRIMARY KEY,
                playlistId TEXT NOT NULL,
                songId TEXT NOT NULL,
                position INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE album (id TEXT NOT NULL PRIMARY KEY, name TEXT);
            "#,
        )
        .expect("target schema");
        conn
    }

    fn set(tables: &[&str]) -> HashSet<String> {
        tables.iter().map(|table| table.to_string()).collect()
    }

    // (a) android-v1.sql fixture as source, current-schema target.
    #[test]
    fn copies_android_v1_fixture_into_current_schema() {
        let source = source_v1();
        let target = target_v1();
        let copied = copy_legacy_tables(&source, &target, 1).expect("copy legacy tables");
        // 1 song + 1 artist + 1 playlist + 1 song_artist_map + 1 playlist_song_map.
        assert_eq!(copied, 5);

        let song: (String, String, i64, i64, i64, i64, i64) = target
            .query_row(
                "SELECT id,title,duration,liked,totalPlayTime,inLibrary,isDownloaded FROM song",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                },
            )
            .expect("song row");
        assert_eq!(
            song,
            (
                "fixture-song".to_string(),
                "Fixture song".to_string(),
                123,
                1,
                0,
                1700000000000,
                0
            )
        );

        let artist: (String, String, i64) = target
            .query_row("SELECT id,name,lastUpdateTime FROM artist", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .expect("artist row");
        // CAST(id AS TEXT) in importVersionOne.
        assert_eq!(artist, ("7".to_string(), "Fixture artist".to_string(), 0));

        let playlist: (String, String) = target
            .query_row("SELECT id,name FROM playlist", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .expect("playlist row");
        assert_eq!(playlist, ("9".to_string(), "Fixture playlist".to_string()));

        let map: (String, String, i64) = target
            .query_row(
                "SELECT songId,artistId,position FROM song_artist_map",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("song_artist_map row");
        assert_eq!(map, ("fixture-song".to_string(), "7".to_string(), 0));

        let playlist_song: (i64, String, String, i64) = target
            .query_row(
                "SELECT id,playlistId,songId,position FROM playlist_song_map",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("playlist_song_map row");
        assert_eq!(
            playlist_song,
            (11, "9".to_string(), "fixture-song".to_string(), 0)
        );

        // `album` has no legacy source table: skipped, stays empty.
        let album_count: i64 = target
            .query_row("SELECT COUNT(*) FROM album", [], |row| row.get(0))
            .expect("album count");
        assert_eq!(album_count, 0);
    }

    // (b) Missing source table is skipped without error (original: `else -> return`).
    #[test]
    fn missing_source_table_is_skipped_without_error() {
        let source = source_v1();
        let target = target_v1();
        // `album` exists only on the target side.
        let copied = copy_legacy_tables(&source, &target, 1).expect("no error expected");
        assert_eq!(copied, 5);
    }

    #[test]
    fn target_table_is_cleared_even_when_source_table_is_missing() {
        // Pins the original's order: copyLegacyTable runs DELETE FROM main.<table>
        // BEFORE checking whether the legacy table exists.
        let source = source_v1();
        let target = target_v1();
        target
            .execute("INSERT INTO album (id, name) VALUES ('stale', 'x')", [])
            .expect("insert stale row");
        copy_legacy_tables(&source, &target, 1).expect("copy");
        let count: i64 = target
            .query_row("SELECT COUNT(*) FROM album", [], |row| row.get(0))
            .expect("album count");
        assert_eq!(count, 0);
    }

    #[test]
    fn source_missing_required_table_is_rejected() {
        // Original: requireSupportedBackupDatabaseTables throws when a required
        // table of the declared version is missing (here: v1 without `playlist`).
        let source = Connection::open_in_memory().expect("in-memory source");
        source
            .execute_batch(
                "PRAGMA user_version = 1;
                 CREATE TABLE song (id TEXT);
                 CREATE TABLE artist (id INTEGER);
                 CREATE TABLE playlist_song (id INTEGER);",
            )
            .expect("source schema");
        let target = target_v1();
        let err = copy_legacy_tables(&source, &target, 1).expect_err("must reject");
        assert!(matches!(
            err,
            LegacyConvertError::TableSetMismatch { version: 1 }
        ));
    }

    #[test]
    fn copy_rejects_unsupported_versions() {
        let source = source_v1();
        let target = target_v1();
        for version in [0u32, 2, 35, 999] {
            assert!(
                matches!(
                    copy_legacy_tables(&source, &target, version),
                    Err(LegacyConvertError::UnsupportedVersion(_))
                ),
                "version {version}"
            );
        }
    }

    // (c) legacy_data_migrations: non-empty for v1, error for unknown versions.
    #[test]
    fn legacy_data_migrations_lists_match_original() {
        let v1 = legacy_data_migrations(1).expect("v1 is supported");
        assert_eq!(v1.len(), 6);
        assert!(v1[0].contains("UPDATE lyrics"));
        assert!(v1[1].contains("UPDATE speed_dial"));
        assert!(v1[2].contains("customArtist")); // LEGACY_EDITED_ARTISTS_SQL
        assert!(v1[3].contains("DELETE FROM playlist")); // MIGRATION_45_46_SQL
        assert_eq!(v1[4], EVENT_PLAY_TIME_KNOWN_SQL);
        assert_eq!(v1[5], HISTORY_IMPORT_POLICY_SQL);

        assert_eq!(legacy_data_migrations(36).expect("v36").len(), 6);
        assert_eq!(legacy_data_migrations(44).expect("v44").len(), 6);
        assert_eq!(legacy_data_migrations(45).expect("v45").len(), 3);
        assert_eq!(legacy_data_migrations(46).expect("v46").len(), 2);
        assert_eq!(legacy_data_migrations(50).expect("v50").len(), 2);
        assert_eq!(legacy_data_migrations(51).expect("v51").len(), 0);
        assert_eq!(legacy_data_migrations(73).expect("v73").len(), 0);

        // Unknown versions throw in the original (BackupValidationException).
        for version in [0u32, 2, 35, 74, 999] {
            assert!(
                matches!(
                    legacy_data_migrations(version),
                    Err(LegacyConvertError::UnsupportedVersion(_))
                ),
                "version {version}"
            );
        }
    }

    /// Target database with the tables/columns the six v1 data-migration
    /// statements reference.
    fn migrations_target_db() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(
            r#"
            CREATE TABLE song (id TEXT PRIMARY KEY, lyricsOffset INTEGER, customArtist TEXT, isLocal INTEGER);
            CREATE TABLE lyrics (id TEXT PRIMARY KEY, offsetMs INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE speed_dial (id TEXT PRIMARY KEY, type TEXT);
            CREATE TABLE artist (id TEXT PRIMARY KEY, name TEXT, isLocal INTEGER);
            CREATE TABLE song_artist_map (songId TEXT, artistId TEXT, position INTEGER);
            CREATE TABLE playlist (id TEXT PRIMARY KEY, browseId TEXT, name TEXT, isEditable INTEGER, isLocal INTEGER, remoteSongCount INTEGER, thumbnailUrl TEXT);
            CREATE TABLE playlist_song_map (playlistId TEXT, songId TEXT);
            CREATE TABLE event (id INTEGER PRIMARY KEY, source TEXT, playTimeKnown INTEGER NOT NULL DEFAULT 1);
            CREATE TABLE history_import_policy (id INTEGER NOT NULL PRIMARY KEY, enabled INTEGER NOT NULL);
            INSERT INTO song (id, lyricsOffset, isLocal) VALUES ('s1', 42, 0);
            INSERT INTO lyrics (id) VALUES ('s1');
            INSERT INTO speed_dial (id, type) VALUES ('MPSP1', 'PLAYLIST');
            INSERT INTO event (id, source) VALUES (1, 'YOUTUBE');
            "#,
        )
        .expect("schema");
        conn
    }

    // (d) apply_legacy_data_migrations executes the SQL on a matching database.
    #[test]
    fn apply_legacy_data_migrations_executes_statements() {
        let conn = migrations_target_db();
        let applied = apply_legacy_data_migrations(&conn, 1).expect("apply migrations");
        assert_eq!(applied, 6);

        let offset: i64 = conn
            .query_row("SELECT offsetMs FROM lyrics WHERE id = 's1'", [], |row| {
                row.get(0)
            })
            .expect("offsetMs");
        assert_eq!(offset, 42);

        let dial_type: String = conn
            .query_row(
                "SELECT type FROM speed_dial WHERE id = 'MPSP1'",
                [],
                |row| row.get(0),
            )
            .expect("speed_dial type");
        assert_eq!(dial_type, "PODCAST");

        let known: i64 = conn
            .query_row("SELECT playTimeKnown FROM event WHERE id = 1", [], |row| {
                row.get(0)
            })
            .expect("playTimeKnown");
        assert_eq!(known, 0);

        let enabled: i64 = conn
            .query_row(
                "SELECT enabled FROM history_import_policy WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .expect("history_import_policy");
        assert_eq!(enabled, 0);

        // Unknown version behaves like the original: error, nothing executed.
        assert!(apply_legacy_data_migrations(&conn, 999).is_err());
    }

    #[test]
    fn apply_legacy_data_migrations_is_noop_for_recent_versions() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        assert_eq!(apply_legacy_data_migrations(&conn, 51).expect("v51"), 0);
        assert_eq!(apply_legacy_data_migrations(&conn, 73).expect("v73"), 0);
    }

    // (e) Spot-checks of the static ports against the Kotlin source.
    #[test]
    fn static_tables_match_kotlin_source() {
        // LEGACY_BOOLEAN_COLUMNS (LegacyBackupConversion.kt).
        assert_eq!(LEGACY_BOOLEAN_COLUMNS.len(), 6);
        let song = LEGACY_BOOLEAN_COLUMNS
            .iter()
            .find(|entry| entry.table == "song")
            .expect("song entry");
        assert!(song.columns.contains(&"explicit"));
        assert!(song.columns.contains(&"romanizeLyrics"));
        assert!(song.columns.contains(&"isCached"));
        let event = LEGACY_BOOLEAN_COLUMNS
            .iter()
            .find(|entry| entry.table == "event")
            .expect("event entry");
        assert_eq!(event.columns, &["remoteSynced"]);

        // VERSION_ONE_EXPLICIT_TABLES (LegacyBackupConversion.kt).
        assert_eq!(
            VERSION_ONE_EXPLICIT_TABLES,
            &[
                "song",
                "artist",
                "playlist",
                "song_artist_map",
                "playlist_song_map"
            ]
        );

        // ROOM_DATA_TABLES (BackupFormat.kt), incl. the oddly-cased "playCount".
        assert_eq!(ROOM_DATA_TABLES.len(), 18);
        assert!(ROOM_DATA_TABLES.contains(&"playCount"));
        assert!(ROOM_DATA_TABLES.contains(&"song_album_map"));
        assert!(ROOM_DATA_TABLES.contains(&"speed_dial"));

        assert_eq!(LEGACY_SPEED_DIAL_MAX_ROWS, 1_000);
        assert_eq!(TRANSIENT_TABLES.len(), 3);
    }

    #[test]
    fn table_set_validation_matches_original() {
        // v1 fixture tables pass.
        assert!(require_supported_backup_database_tables(
            1,
            &set(&["song", "artist", "playlist", "playlist_song", "download"])
        )
        .is_ok());
        // v1 without required `playlist` fails.
        assert!(matches!(
            require_supported_backup_database_tables(1, &set(&["song", "artist", "playlist_song"])),
            Err(LegacyConvertError::TableSetMismatch { version: 1 })
        ));
        // Unknown tables fail.
        assert!(require_supported_backup_database_tables(
            1,
            &set(&[
                "song",
                "artist",
                "playlist",
                "playlist_song",
                "unknown_table"
            ])
        )
        .is_err());
        // Transient tables are ignored.
        assert!(require_supported_backup_database_tables(
            1,
            &set(&[
                "song",
                "artist",
                "playlist",
                "playlist_song",
                "history_stat_exclusion",
                "song_analysis",
                "mixing_transition"
            ])
        )
        .is_ok());
        // Unsupported version gate runs first.
        assert!(matches!(
            require_supported_backup_database_tables(2, &set(&[])),
            Err(LegacyConvertError::UnsupportedVersion(_))
        ));

        // v36..39 require a speed dial table; both speed_dial and speed_dial_item
        // together are rejected.
        let mut v36: Vec<&str> = ROOM_DATA_TABLES
            .iter()
            .copied()
            .filter(|table| *table != "speed_dial")
            .collect();
        assert!(require_supported_backup_database_tables(36, &set(&v36)).is_err());
        v36.push("speed_dial_item");
        assert!(require_supported_backup_database_tables(36, &set(&v36)).is_ok());
        let mut both = v36.clone();
        both.push("speed_dial");
        assert!(require_supported_backup_database_tables(36, &set(&both)).is_err());

        // v58+ requires pending_scrobble.
        let mut v58: Vec<&str> = ROOM_DATA_TABLES.to_vec();
        v58.extend([
            "cached_audio",
            "import_track_match",
            "history_snapshot",
            "history_provenance",
            "history_import_policy",
        ]);
        assert!(require_supported_backup_database_tables(58, &set(&v58)).is_err());
        v58.push("pending_scrobble");
        assert!(require_supported_backup_database_tables(58, &set(&v58)).is_ok());
    }

    #[test]
    fn copies_shared_columns_with_legacy_boolean_conversion() {
        // General copyLegacyTable path (version < 59): column intersection plus
        // CASE WHEN 'true'/'false' conversion for LEGACY_BOOLEAN_COLUMNS.
        let source = Connection::open_in_memory().expect("in-memory source");
        source
            .execute_batch(
                r#"
                CREATE TABLE song (id TEXT, title TEXT, explicit TEXT, isLocal TEXT, legacyOnly TEXT);
                INSERT INTO song VALUES ('s1', 'Song', 'true', 'false', 'x');
                INSERT INTO song VALUES ('s2', 'Song2', 'false', 'true', 'y');
                "#,
            )
            .expect("source schema");
        let target = Connection::open_in_memory().expect("in-memory target");
        target
            .execute_batch(
                "CREATE TABLE song (id TEXT NOT NULL PRIMARY KEY, title TEXT, explicit INTEGER, isLocal INTEGER, targetOnly TEXT);",
            )
            .expect("target schema");

        let copied = copy_legacy_table(&source, &target, "song", 36).expect("copy table");
        assert_eq!(copied, 2);
        let s1: (i64, i64) = target
            .query_row(
                "SELECT explicit, isLocal FROM song WHERE id = 's1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("s1");
        assert_eq!(s1, (1, 0));
        let s2: (i64, i64) = target
            .query_row(
                "SELECT explicit, isLocal FROM song WHERE id = 's2'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("s2");
        assert_eq!(s2, (0, 1));
        // Non-shared columns are not copied.
        let target_only: Option<String> = target
            .query_row("SELECT targetOnly FROM song WHERE id = 's1'", [], |row| {
                row.get(0)
            })
            .expect("targetOnly");
        assert_eq!(target_only, None);
    }

    #[test]
    fn speed_dial_item_gets_computed_index() {
        // speed_dial is sourced from speed_dial_item and gets the computed
        // "index" column (legacySpeedDialIndexExpression).
        let source = Connection::open_in_memory().expect("in-memory source");
        source
            .execute_batch(
                r#"
                CREATE TABLE speed_dial_item (id TEXT, createDate INTEGER, type TEXT);
                INSERT INTO speed_dial_item VALUES ('a', 100, 'SONG');
                INSERT INTO speed_dial_item VALUES ('b', 200, 'SONG');
                INSERT INTO speed_dial_item VALUES ('c', 200, 'SONG');
                "#,
            )
            .expect("source schema");
        let target = Connection::open_in_memory().expect("in-memory target");
        target
            .execute_batch(
                "CREATE TABLE speed_dial (id TEXT NOT NULL PRIMARY KEY, createDate INTEGER, type TEXT, \"index\" INTEGER NOT NULL DEFAULT 0);",
            )
            .expect("target schema");

        let copied = copy_legacy_table(&source, &target, "speed_dial", 40).expect("copy");
        assert_eq!(copied, 3);
        for (id, expected) in [("a", 0i64), ("b", 1), ("c", 2)] {
            let index: i64 = target
                .query_row(
                    &format!("SELECT \"index\" FROM speed_dial WHERE id = '{id}'"),
                    [],
                    |row| row.get(0),
                )
                .expect("index");
            assert_eq!(index, expected, "id {id}");
        }
    }

    #[test]
    fn speed_dial_with_too_many_rows_is_rejected() {
        let source = Connection::open_in_memory().expect("in-memory source");
        source
            .execute_batch("CREATE TABLE speed_dial_item (id TEXT, createDate INTEGER);")
            .expect("source schema");
        for index in 0..(LEGACY_SPEED_DIAL_MAX_ROWS as i64 + 1) {
            source
                .execute(
                    "INSERT INTO speed_dial_item VALUES (?1, ?2)",
                    rusqlite::params![format!("id{index}"), index],
                )
                .expect("insert");
        }
        let target = Connection::open_in_memory().expect("in-memory target");
        target
            .execute_batch(
                "CREATE TABLE speed_dial (id TEXT NOT NULL PRIMARY KEY, createDate INTEGER, \"index\" INTEGER NOT NULL DEFAULT 0);",
            )
            .expect("target schema");
        let err = copy_legacy_table(&source, &target, "speed_dial", 40).expect_err("must reject");
        assert!(matches!(
            err,
            LegacyConvertError::SpeedDialTooManyRows {
                count: 1001,
                max: 1000
            }
        ));
    }

    #[test]
    fn cached_audio_gets_default_kind() {
        // cached_audio without a legacy "kind" column gets 'CACHE' supplied.
        let source = Connection::open_in_memory().expect("in-memory source");
        source
            .execute_batch(
                "CREATE TABLE cached_audio (songId TEXT, title TEXT);\
                 INSERT INTO cached_audio VALUES ('s1', 'Song');",
            )
            .expect("source schema");
        let target = Connection::open_in_memory().expect("in-memory target");
        target
            .execute_batch(
                "CREATE TABLE cached_audio (songId TEXT NOT NULL PRIMARY KEY, title TEXT, kind TEXT NOT NULL DEFAULT 'CACHE');",
            )
            .expect("target schema");

        let copied = copy_legacy_table(&source, &target, "cached_audio", 40).expect("copy");
        assert_eq!(copied, 1);
        let kind: String = target
            .query_row(
                "SELECT kind FROM cached_audio WHERE songId = 's1'",
                [],
                |row| row.get(0),
            )
            .expect("kind");
        assert_eq!(kind, "CACHE");
    }

    #[test]
    fn missing_required_columns_are_an_error() {
        // Original: check(missingRequired.isEmpty()) { "Legacy $table data is
        // missing required columns: ..." }.
        let source = Connection::open_in_memory().expect("in-memory source");
        source
            .execute_batch("CREATE TABLE song (id TEXT); INSERT INTO song VALUES ('s1');")
            .expect("source schema");
        let target = Connection::open_in_memory().expect("in-memory target");
        target
            .execute_batch("CREATE TABLE song (id TEXT NOT NULL PRIMARY KEY, title TEXT NOT NULL);")
            .expect("target schema");

        let err = copy_legacy_table(&source, &target, "song", 40).expect_err("must reject");
        match err {
            LegacyConvertError::MissingRequiredColumns { table, columns } => {
                assert_eq!(table, "song");
                assert_eq!(columns, vec!["title".to_string()]);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
