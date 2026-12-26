//! Only a selected scan may initialize an empty File Intelligence database.
use crate::Result;
use rusqlite::{Connection, TransactionBehavior};

const APPLICATION_ID: i64 = 0x52434649;
const SCHEMA_VERSION: i64 = 1;

fn header(db: &Connection) -> Result<(i64, i64)> {
    Ok(db.query_row(
        "SELECT application_id,user_version FROM pragma_application_id(),pragma_user_version()",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

pub(super) fn admit(db: &mut Connection, initialize: bool) -> Result<()> {
    match header(db)? {
        (APPLICATION_ID, SCHEMA_VERSION) => Ok(()),
        (0, 0) if initialize => initialize_empty(db),
        _ => Err("Unsupported file-index schema. Preserve it for recovery.".into()),
    }
}

fn initialize_empty(db: &mut Connection) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Another process may have initialized or claimed the file between our
    // optimistic read and this write lease. Recheck BOTH header fields.
    match header(&tx)? {
        (APPLICATION_ID, SCHEMA_VERSION) => (),
        (0, 0) => {
            let exists: bool =
                tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                    r.get(0)
                })?;
            if exists {
                return Err("Unrecognized database. Preserve it for recovery.".into());
            }
            tx.pragma_update(None, "auto_vacuum", 2)?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        _ => return Err("Unsupported file-index schema. Preserve it for recovery.".into()),
    }
    tx.commit()?;
    Ok(())
}

pub(super) const SCHEMA: &str = "
CREATE TABLE scope(
  id INTEGER PRIMARY KEY AUTOINCREMENT, root TEXT NOT NULL UNIQUE,
  root_volume TEXT, root_file TEXT, generation INTEGER NOT NULL,
  files INTEGER NOT NULL, dirs INTEGER NOT NULL, skipped INTEGER NOT NULL,
  coverage TEXT NOT NULL CHECK(coverage IN ('complete','partial')),
  scanned_ms INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL,
  logical INTEGER NOT NULL, previous_logical INTEGER
);
CREATE TABLE directory(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  relative TEXT NOT NULL, path_key TEXT NOT NULL,
  logical INTEGER NOT NULL DEFAULT 0, files INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX directory_scope ON directory(scope);
CREATE TABLE entry(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  parent INTEGER NOT NULL REFERENCES directory(id) ON DELETE CASCADE,
  name TEXT NOT NULL, name_key TEXT NOT NULL, extension TEXT NOT NULL,
  is_directory INTEGER NOT NULL, size INTEGER, created INTEGER, modified INTEGER,
  attributes INTEGER NOT NULL, file_id TEXT
);
CREATE INDEX entry_name ON entry(scope, name_key);
CREATE INDEX entry_size ON entry(scope, size DESC);
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechecks_identity_inside_writer_lease_even_if_foreign_database_is_empty() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        assert_eq!(header(&db)?, (0, 0)); // observed before a racing owner claims the header
        db.pragma_update(None, "application_id", 17)?;
        assert!(initialize_empty(&mut db).is_err());
        assert_eq!(header(&db)?, (17, 0));
        assert_eq!(
            db.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r
                .get::<_, i64>(0))?,
            0
        );
        assert!(db.is_autocommit());
        Ok(())
    }

    #[test]
    fn fresh_admission_is_idempotent_and_never_adopts_legacy_or_future_schemas() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        assert!(admit(&mut db, false).is_err());
        admit(&mut db, true)?;
        let schema_count = |db: &Connection| {
            db.query_row("SELECT count(*) FROM sqlite_schema", [], |r| {
                r.get::<_, i64>(0)
            })
        };
        let before = schema_count(&db)?;
        assert!(before > 0);
        initialize_empty(&mut db)?; // A competing legitimate initializer won.
        admit(&mut db, false)?;
        assert_eq!(schema_count(&db)?, before);
        db.pragma_update(None, "user_version", SCHEMA_VERSION + 1)?;
        assert!(initialize_empty(&mut db).is_err());
        assert_eq!(header(&db)?, (APPLICATION_ID, SCHEMA_VERSION + 1));
        assert_eq!(schema_count(&db)?, before);
        let mut foreign = Connection::open_in_memory()?;
        foreign.execute_batch("CREATE TABLE unrelated(n); INSERT INTO unrelated VALUES(42)")?;
        assert!(admit(&mut foreign, true).is_err());
        assert_eq!(header(&foreign)?, (0, 0));
        assert_eq!(
            foreign.query_row("SELECT n FROM unrelated", [], |r| r.get::<_, i64>(0))?,
            42
        );
        Ok(())
    }
}
