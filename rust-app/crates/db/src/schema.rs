//! Parser for the Room schema JSON exports of the Kotlin original.
//!
//! The original exports its Room schemas as `<version>.json` files under
//! `shared/schemas/com.metrolist.shared.db.MusicDatabase/` (versions
//! 36..=73). Each file has the shape:
//!
//! ```text
//! { "formatVersion": 1,
//!   "database": { "version": 73, "identityHash": "...",
//!                 "entities": [ { "tableName": ..., "fields": [...],
//!                                 "primaryKey": { "columnNames": [...] }, ... } ],
//!                 "views": [ { "viewName": ..., ... } ], ... } }
//! ```
//!
//! This module parses them into [`RoomSchema`] so that migrations and
//! schema comparisons can be driven by the original's exports instead of
//! hand-maintained copies (e.g. cross-checked against the identity hash
//! read in [`crate::version`]). Unknown fields (`createSql`, `indices`,
//! `notNull`, `defaultValue`, `columnName`, `setupQueries`, ...) are
//! ignored.
//!
//! Note: in all current exports `fieldPath` and `columnName` of a field
//! are identical; [`FieldSchema::field_name`] carries the `fieldPath`
//! value.

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// A parsed Room schema export (`<version>.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSchema {
    /// Room database version (`database.version`).
    pub version: u32,
    /// Room identity hash (`database.identityHash`); compared against
    /// `room_master_table.identity_hash` when validating databases.
    pub identity_hash: String,
    /// Entity (table) schemas (`database.entities`).
    pub entities: Vec<EntitySchema>,
    /// View schemas (`database.views`).
    pub views: Vec<ViewSchema>,
}

/// Schema of one Room entity (table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntitySchema {
    /// Table name (`tableName`).
    pub table_name: String,
    /// Columns of the table (`fields`).
    pub fields: Vec<FieldSchema>,
    /// Primary key column names (`primaryKey.columnNames`).
    pub primary_key: Vec<String>,
    /// Room's `CREATE TABLE` statement for the entity (`createSql`).
    pub create_sql: String,
}

/// Schema of one column (a `fields[]` entry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSchema {
    /// Kotlin field path (`fieldPath`); identical to `columnName` in all
    /// current exports.
    pub field_name: String,
    /// SQLite type affinity (`affinity`), e.g. `TEXT` or `INTEGER`.
    pub affinity: String,
}

/// Schema of one Room view (a `views[]` entry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSchema {
    /// View name (`viewName`).
    pub view_name: String,
}

/// Errors when listing, loading or parsing Room schema exports.
#[derive(Debug)]
pub enum SchemaError {
    /// Reading the schema file failed.
    Read {
        /// Path of the file that could not be read.
        path: PathBuf,
        /// The underlying I/O error.
        source: io::Error,
    },
    /// Listing the schema directory failed.
    ReadDir {
        /// Path of the directory that could not be listed.
        path: PathBuf,
        /// The underlying I/O error.
        source: io::Error,
    },
    /// The content is not valid JSON or not a Room schema export.
    Parse(serde_json::Error),
    /// The version in the file name differs from `database.version`
    /// inside the file.
    VersionMismatch {
        /// Version requested via the file name.
        expected: u32,
        /// Version found inside the file.
        found: u32,
    },
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(f, "failed to read schema file {}: {source}", path.display())
            }
            Self::ReadDir { path, source } => write!(
                f,
                "failed to list schema directory {}: {source}",
                path.display()
            ),
            Self::Parse(source) => write!(f, "failed to parse schema JSON: {source}"),
            Self::VersionMismatch { expected, found } => write!(
                f,
                "schema file version {expected} does not match database.version {found}"
            ),
        }
    }
}

impl Error for SchemaError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } | Self::ReadDir { source, .. } => Some(source),
            Self::Parse(source) => Some(source),
            Self::VersionMismatch { .. } => None,
        }
    }
}

/// Raw JSON shape of a schema export; unknown fields are ignored.
#[derive(Debug, Deserialize)]
struct SchemaFile {
    database: DatabaseDto,
}

#[derive(Debug, Deserialize)]
struct DatabaseDto {
    version: u32,
    #[serde(rename = "identityHash")]
    identity_hash: String,
    #[serde(default)]
    entities: Vec<EntityDto>,
    #[serde(default)]
    views: Vec<ViewDto>,
}

#[derive(Debug, Deserialize)]
struct EntityDto {
    #[serde(rename = "tableName")]
    table_name: String,
    #[serde(default)]
    fields: Vec<FieldDto>,
    #[serde(rename = "primaryKey", default)]
    primary_key: PrimaryKeyDto,
    #[serde(rename = "createSql", default)]
    create_sql: String,
}

#[derive(Debug, Deserialize)]
struct FieldDto {
    #[serde(rename = "fieldPath")]
    field_path: String,
    affinity: String,
}

#[derive(Debug, Default, Deserialize)]
struct PrimaryKeyDto {
    #[serde(rename = "columnNames", default)]
    column_names: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ViewDto {
    #[serde(rename = "viewName")]
    view_name: String,
}

impl From<SchemaFile> for RoomSchema {
    fn from(file: SchemaFile) -> Self {
        let database = file.database;
        Self {
            version: database.version,
            identity_hash: database.identity_hash,
            entities: database
                .entities
                .into_iter()
                .map(|entity| EntitySchema {
                    table_name: entity.table_name,
                    fields: entity
                        .fields
                        .into_iter()
                        .map(|field| FieldSchema {
                            field_name: field.field_path,
                            affinity: field.affinity,
                        })
                        .collect(),
                    primary_key: entity.primary_key.column_names,
                    create_sql: entity.create_sql,
                })
                .collect(),
            views: database
                .views
                .into_iter()
                .map(|view| ViewSchema {
                    view_name: view.view_name,
                })
                .collect(),
        }
    }
}

/// Parses the content of a Room schema export (`<version>.json`).
pub fn parse_schema(json: &str) -> Result<RoomSchema, SchemaError> {
    let file: SchemaFile = serde_json::from_str(json).map_err(SchemaError::Parse)?;
    Ok(RoomSchema::from(file))
}

/// Loads and parses `<dir>/<version>.json`.
///
/// Fails with [`SchemaError::VersionMismatch`] when the version inside the
/// file differs from the requested `version`.
pub fn load_schema(dir: &Path, version: u32) -> Result<RoomSchema, SchemaError> {
    let path = dir.join(format!("{version}.json"));
    let json = fs::read_to_string(&path).map_err(|source| SchemaError::Read {
        path: path.clone(),
        source,
    })?;
    let schema = parse_schema(&json)?;
    if schema.version != version {
        return Err(SchemaError::VersionMismatch {
            expected: version,
            found: schema.version,
        });
    }
    Ok(schema)
}

/// Lists the schema versions available in `dir` (the `*.json` file names),
/// sorted ascending.
///
/// Files whose name without extension is not an unsigned integer are
/// skipped.
pub fn available_versions(dir: &Path) -> Result<Vec<u32>, SchemaError> {
    let entries = fs::read_dir(dir).map_err(|source| SchemaError::ReadDir {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut versions = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| SchemaError::ReadDir {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if let Ok(version) = stem.parse::<u32>() {
            versions.push(version);
        }
    }
    versions.sort_unstable();
    Ok(versions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Directory of the original's Room schema exports.
    fn schemas_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../shared/schemas/com.metrolist.shared.db.MusicDatabase")
    }

    #[test]
    fn loads_latest_schema_version_73() {
        let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
        assert_eq!(schema.version, 73);
        assert!(!schema.identity_hash.is_empty());
        assert_eq!(schema.identity_hash, "f4a24221d57c12a2ce6ece1504aee365");
        assert_eq!(schema.entities.len(), 27);
        assert_eq!(schema.views.len(), 3);
    }

    #[test]
    fn loads_all_available_versions_36_to_73() {
        let dir = schemas_dir();
        let versions = available_versions(&dir).expect("list schema versions");
        let expected: Vec<u32> = (36..=73).collect();
        assert_eq!(versions, expected);
        for version in versions {
            let schema = load_schema(&dir, version).expect("load schema");
            assert_eq!(schema.version, version);
            assert!(!schema.identity_hash.is_empty());
            assert!(!schema.entities.is_empty());
        }
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(parse_schema("not json at all").is_err());
        assert!(parse_schema("{}").is_err());
        assert!(parse_schema("{\"database\": 42}").is_err());
    }

    #[test]
    fn song_entity_of_version_73_has_fields_and_primary_key() {
        let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
        let song = schema
            .entities
            .iter()
            .find(|entity| entity.table_name == "song")
            .expect("song entity");
        assert!(!song.fields.is_empty());
        assert!(song
            .fields
            .iter()
            .any(|field| field.field_name == "id" && field.affinity == "TEXT"));
        assert_eq!(song.primary_key, vec!["id".to_string()]);
        let view_names: Vec<&str> = schema
            .views
            .iter()
            .map(|view| view.view_name.as_str())
            .collect();
        assert!(view_names.contains(&"sorted_song_artist_map"));
    }

    #[test]
    fn load_schema_rejects_version_mismatch_and_missing_files() {
        let dir =
            std::env::temp_dir().join(format!("metrolist-schema-test-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(
            dir.join("36.json"),
            "{\"database\":{\"version\":37,\"identityHash\":\"x\"}}",
        )
        .expect("write schema file");
        fs::write(dir.join("notes.txt"), "ignored").expect("write non-json file");

        assert_eq!(available_versions(&dir).expect("list versions"), vec![36]);
        assert!(matches!(
            load_schema(&dir, 36),
            Err(SchemaError::VersionMismatch {
                expected: 36,
                found: 37
            })
        ));
        assert!(matches!(
            load_schema(&dir, 99),
            Err(SchemaError::Read { .. })
        ));

        fs::remove_dir_all(&dir).expect("remove temp dir");
    }
}

/// Compares the Room identity hash stored in a database
/// (`room_master_table.identity_hash`) with the expected hash of a schema
/// export. This is the check the original performs when validating backup
/// databases (`readBackupDatabaseInfo` + comparison against the known
/// hash for the database's version).
///
/// Returns `Ok(None)` when the database has no `room_master_table` (the
/// hash cannot be verified), `Ok(Some(true/false))` otherwise.
pub fn identity_hash_matches(
    conn: &rusqlite::Connection,
    schema: &RoomSchema,
) -> rusqlite::Result<Option<bool>> {
    let table_exists: bool = conn.query_row(
        "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'room_master_table'",
        [],
        |row| row.get(0),
    )?;
    if !table_exists {
        return Ok(None);
    }
    let actual: Option<String> = conn.query_row(
        "SELECT identity_hash FROM room_master_table LIMIT 1",
        [],
        |row| row.get(0),
    )?;
    Ok(Some(
        actual.as_deref() == Some(schema.identity_hash.as_str()),
    ))
}

#[cfg(test)]
mod identity_hash_tests {
    use super::*;
    use std::path::Path;

    fn schemas_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../shared/schemas/com.metrolist.shared.db.MusicDatabase")
    }

    fn db_with_hash(hash: &str) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        conn.execute_batch(&format!(
            "CREATE TABLE room_master_table (identity_hash TEXT NOT NULL);
             INSERT INTO room_master_table (identity_hash) VALUES ('{hash}');"
        ))
        .expect("schema");
        conn
    }

    #[test]
    fn matching_hash_verifies() {
        let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
        let conn = db_with_hash(&schema.identity_hash);
        assert_eq!(
            identity_hash_matches(&conn, &schema).expect("check"),
            Some(true)
        );
    }

    #[test]
    fn wrong_hash_is_detected() {
        let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
        let conn = db_with_hash("definitely-not-the-right-hash");
        assert_eq!(
            identity_hash_matches(&conn, &schema).expect("check"),
            Some(false)
        );
    }

    #[test]
    fn missing_room_master_table_is_unverifiable() {
        let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        assert_eq!(identity_hash_matches(&conn, &schema).expect("check"), None);
    }

    #[test]
    fn every_schema_version_has_a_nonempty_identity_hash() {
        for version in available_versions(&schemas_dir()).expect("versions") {
            let schema = load_schema(&schemas_dir(), version).expect("load");
            assert!(
                !schema.identity_hash.is_empty(),
                "version {version} has empty identity hash"
            );
        }
    }
}
