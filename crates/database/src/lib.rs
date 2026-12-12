//! # Database
//!
//! SQLite storage for what needs queries rather than a file: the OCR/nOCR
//! training database and the installed-model metadata index.
//!
//! The crate owns the schema and its migrations; callers never write SQL. The
//! engine is `rusqlite` against a bundled SQLite, so no system library has to be
//! present for the application to open a database.
//!
//! Subtitle documents themselves stay as files — this database only indexes
//! them, so the source of truth is always the file the user saved.

use core::{Paragraph, Subtitle};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

/// Schema version this build writes. Bumped when a migration changes a table.
pub const SCHEMA_VERSION: u32 = 1;

/// A database connection plus its schema.
pub struct Database {
    /// The SQLite connection this type wraps.
    connection: Connection,
}

impl Database {
    /// Open (creating when needed) the database at `path` and migrate it.
    pub fn open(path: &Path) -> Result<Self, database_error::Error> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                database_error::Error::Open(format!(
                    "cannot create database directory {}: {e}",
                    parent.display()
                ))
            })?;
        }

        let connection =
            Connection::open(path).map_err(|e| database_error::Error::Open(e.to_string()))?;
        let database = Self { connection };
        database.migrate()?;
        Ok(database)
    }

    /// Open an in-memory database, for tests and for read-only one-shot queries.
    pub fn open_in_memory() -> Result<Self, database_error::Error> {
        let connection =
            Connection::open_in_memory().map_err(|e| database_error::Error::Open(e.to_string()))?;
        let database = Self { connection };
        database.migrate()?;
        Ok(database)
    }

    /// Bring the schema up to `SCHEMA_VERSION`.
    ///
    /// Every statement is `IF NOT EXISTS`, so running the migration twice — or
    /// on a database another build already migrated — is harmless.
    pub fn migrate(&self) -> Result<(), database_error::Error> {
        self.connection
            .execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS paragraphs (
                    row_id     INTEGER PRIMARY KEY AUTOINCREMENT,
                    file_name  TEXT    NOT NULL,
                    number     INTEGER NOT NULL,
                    start_ms   REAL    NOT NULL,
                    end_ms     REAL    NOT NULL,
                    text       TEXT    NOT NULL
                );

                CREATE INDEX IF NOT EXISTS paragraphs_by_file
                    ON paragraphs (file_name);

                CREATE TABLE IF NOT EXISTS models (
                    id           TEXT    PRIMARY KEY,
                    version      TEXT    NOT NULL,
                    size_bytes   INTEGER NOT NULL,
                    sha256       TEXT    NOT NULL,
                    installed_at TEXT    NOT NULL
                );
                "#,
            )
            .map_err(|e| database_error::Error::Migration(e.to_string()))?;

        self.connection
            .pragma_update(None, "user_version", SCHEMA_VERSION)
            .map_err(|e| database_error::Error::Migration(e.to_string()))?;
        Ok(())
    }

    /// Index the paragraphs of a subtitle under `file_name`.
    ///
    /// Returns how many paragraphs were written. The subtitle itself is not
    /// stored here — only the index the queries need.
    pub fn record_paragraphs(
        &self,
        file_name: &str,
        paragraphs: &[Paragraph],
    ) -> Result<usize, database_error::Error> {
        for paragraph in paragraphs {
            self.connection
                .execute(
                    "INSERT INTO paragraphs (file_name, number, start_ms, end_ms, text)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        file_name,
                        paragraph.number,
                        paragraph.start_time.total_milliseconds,
                        paragraph.end_time.total_milliseconds,
                        paragraph.text
                    ],
                )
                .map_err(|e| database_error::Error::Write(e.to_string()))?;
        }
        Ok(paragraphs.len())
    }

    /// Index a whole subtitle under `file_name`.
    pub fn record_subtitle(
        &self,
        file_name: &str,
        subtitle: &Subtitle,
    ) -> Result<usize, database_error::Error> {
        self.record_paragraphs(file_name, &subtitle.paragraphs)
    }

    /// How many paragraphs the database indexes.
    pub fn paragraph_count(&self) -> Result<u64, database_error::Error> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM paragraphs", [], |row| row.get(0))
            .map_err(|e| database_error::Error::Read(e.to_string()))?;
        Ok(count.max(0) as u64)
    }

    /// The indexed file names, in the order they were recorded.
    pub fn indexed_files(&self) -> Result<Vec<String>, database_error::Error> {
        let mut statement = self
            .connection
            .prepare("SELECT DISTINCT file_name FROM paragraphs ORDER BY row_id")
            .map_err(|e| database_error::Error::Read(e.to_string()))?;

        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| database_error::Error::Read(e.to_string()))?;

        let mut files = Vec::new();
        for file in rows {
            files.push(file.map_err(|e| database_error::Error::Read(e.to_string()))?);
        }
        Ok(files)
    }

    /// Record an installed model's metadata.
    pub fn record_model(
        &self,
        id: &str,
        version: &str,
        size_bytes: u64,
        sha256: &str,
        installed_at: &str,
    ) -> Result<(), database_error::Error> {
        // SQLite stores integers as i64, so a size that does not fit is a write
        // error rather than a silent wrap-around.
        let size_bytes: i64 = size_bytes.try_into().map_err(|_| {
            database_error::Error::Write(format!(
                "model size {size_bytes} does not fit in a SQLite integer"
            ))
        })?;

        self.connection
            .execute(
                "INSERT OR REPLACE INTO models (id, version, size_bytes, sha256, installed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![id, version, size_bytes, sha256, installed_at],
            )
            .map_err(|e| database_error::Error::Write(e.to_string()))?;
        Ok(())
    }

    /// Look up a recorded model's size and hash, for install verification.
    pub fn model_digest(&self, id: &str) -> Result<Option<(u64, String)>, database_error::Error> {
        self.connection
            .query_row(
                "SELECT size_bytes, sha256 FROM models WHERE id = ?1",
                rusqlite::params![id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?.max(0) as u64,
                        row.get::<_, String>(1)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| database_error::Error::Read(e.to_string()))
    }
}

/// Error type for database operations.
pub mod database_error {
    /// The database could not be opened or created.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The database file could not be opened or created.
        #[error("database open error: {0}")]
        Open(String),
        /// The schema could not be migrated.
        #[error("database migration error: {0}")]
        Migration(String),
        /// A write failed.
        #[error("database write error: {0}")]
        Write(String),
        /// A read failed.
        #[error("database read error: {0}")]
        Read(String),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::{CoreError, Guid, Paragraph, Subtitle, TimeCode};

    fn paragraph(number: i32, text: &str) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(1000.0), TimeCode::new(2000.0))
    }

    fn database() -> Database {
        Database::open_in_memory().expect("an in-memory database opens")
    }

    #[test]
    fn a_fresh_database_indexes_nothing() {
        let database = database();
        assert_eq!(database.paragraph_count().expect("count"), 0);
        assert!(database.indexed_files().expect("files").is_empty());
    }

    #[test]
    fn recorded_paragraphs_are_counted_and_listed() {
        let database = database();
        let written = database
            .record_paragraphs("a.srt", &[paragraph(1, "one"), paragraph(2, "two")])
            .expect("write");

        assert_eq!(written, 2);
        assert_eq!(database.paragraph_count().expect("count"), 2);
        assert_eq!(
            database.indexed_files().expect("files"),
            vec!["a.srt".to_string()]
        );
    }

    #[test]
    fn a_whole_subtitle_can_be_indexed() {
        let database = database();
        let mut subtitle = Subtitle::empty();
        subtitle.add_paragraph(paragraph(1, "one"));

        database
            .record_subtitle("b.srt", &subtitle)
            .expect("write the subtitle");

        assert_eq!(database.paragraph_count().expect("count"), 1);
    }

    #[test]
    fn a_model_digest_survives_a_round_trip() {
        let database = database();
        database
            .record_model("whisper", "1.0", 1024, "abc123", "2026-12-11")
            .expect("record the model");

        let digest = database
            .model_digest("whisper")
            .expect("read the digest")
            .expect("the model is recorded");
        assert_eq!(digest, (1024, "abc123".to_string()));
        assert!(
            database
                .model_digest("missing")
                .expect("read the digest")
                .is_none()
        );
    }

    #[test]
    fn a_model_size_that_does_not_fit_an_integer_is_refused() {
        let database = database();
        let error = database
            .record_model("huge", "1.0", u64::MAX, "abc", "2026-12-11")
            .expect_err("the size cannot be stored");
        assert!(matches!(error, database_error::Error::Write(_)));
    }

    #[test]
    fn the_migration_is_idempotent() {
        let database = database();
        database.migrate().expect("the migration runs again");
        database.migrate().expect("the migration runs a third time");
        assert_eq!(database.paragraph_count().expect("count"), 0);
    }

    #[test]
    fn the_core_types_the_index_stores_are_plain_data() {
        // The index stores times and text, so the values have to reach the
        // database layer unchanged.
        let source = Paragraph {
            id: Guid::new(),
            ..paragraph(1, "one")
        };
        assert_eq!(source.start_time, TimeCode::new(1000.0));
        assert_eq!(source.text, "one");
        assert_ne!(
            CoreError::GuidGeneration.to_string(),
            CoreError::TimeCodeOutOfRange("x".to_string()).to_string()
        );
    }
}
