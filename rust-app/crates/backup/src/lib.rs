//! Backup/restore/import crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): reading and writing the backup
//! format of the Kotlin original (fixture-tested against
//! `desktopApp/src/jvmTest/resources/backup`), plus playlist imports
//! (Spotify, Deezer, Tidal, Amazon Music, CSV). Migrations must be lossless.
