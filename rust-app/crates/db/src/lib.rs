//! Database crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): local persistence for library,
//! history, playlists, queue state and statistics, including schema
//! migrations that import existing databases of the Kotlin original without
//! data loss (fixture-tested, see `FEATURE_PARITY.md`).
//!
//! Currently implemented and tested:
//! * [`version`]: the database version gate (`PRAGMA user_version`,
//!   downgrade protection, backup-restore version acceptance, Room identity
//!   hash reading) compatible with the original.
//! * [`validate`]: `PRAGMA integrity_check` and `PRAGMA foreign_key_check`
//!   validation for backup databases.
//! * [`triggers`]: the history-stat trigger whitelist and the backup
//!   validation rule that only whitelisted triggers with exact SQL may
//!   remain in a restored database.
//! * [`schema`]: parser for the original's Room schema JSON files
//!   (`shared/schemas/.../36.json`..`73.json`).
//! * [`migrations_data`]: all 37 migration steps 36→73 as pure data
//!   (SQL statements + Kotlin-logic flags), extracted from the original.
//! * [`migration_logic`]: the Kotlin-side logic of the 4 flagged steps
//!   (`normalizeLegacySpeedDial`, column guards, no-op).
//! * [`migrate`]: transactional migration runner over those steps, calling
//!   [`migration_logic`] for flagged steps instead of their SQL.

pub mod migrate;
pub mod migration_logic;
pub mod migrations_data;
pub mod schema;
pub mod triggers;
pub mod validate;
pub mod version;

pub use migrate::{apply_migrations, apply_migrations_with, MigrateError, MigrationOutcome};
pub use migration_logic::apply_kotlin_logic;
pub use migrations_data::{migration, migrations_from, MigrationStep, MIGRATIONS};
pub use schema::{
    available_versions, identity_hash_matches, load_schema, parse_schema, EntitySchema,
    FieldSchema, RoomSchema, SchemaError, ViewSchema,
};
pub use triggers::{
    check_trigger_whitelist, history_exclusion_triggers, TriggerViolation, TriggerViolationReason,
};
pub use validate::{
    validate_connection, validate_database_file, DatabaseValidation, ForeignKeyViolation,
};
pub use version::{
    check_database_version, read_database_info, require_supported_backup_database_version,
    DatabaseInfo, DatabaseVersionError, CURRENT_DATABASE_VERSION, LEGACY_BACKUP_DATABASE_VERSION,
    MIN_BACKUP_DATABASE_VERSION,
};
