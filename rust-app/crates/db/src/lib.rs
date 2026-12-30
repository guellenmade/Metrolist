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

pub mod version;

pub use version::{
    check_database_version, read_database_info, require_supported_backup_database_version,
    DatabaseInfo, DatabaseVersionError, CURRENT_DATABASE_VERSION, LEGACY_BACKUP_DATABASE_VERSION,
    MIN_BACKUP_DATABASE_VERSION,
};
