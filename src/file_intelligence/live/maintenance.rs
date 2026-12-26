//! Preparatory DDL is part of the monitor start transaction, not three
//! independent writes that can outlive a failed or revoked start.
use super::*;

pub(super) fn prepare(db: &mut Connection, expected: &Scope, cancel: &AtomicBool) -> Result<bool> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = load_scope(&tx, expected.id)?;
    if cancel.load(Ordering::Acquire) || preference(&tx, current.id)? != Preference::Enabled {
        return Ok(false);
    }
    if current.root_volume != expected.root_volume || current.root_file != expected.root_file {
        return Err("The selected monitoring root changed before setup".into());
    }
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS file_monitor_parent ON entry(scope,parent,name);
         CREATE INDEX IF NOT EXISTS file_monitor_identity ON entry(scope,file_id) WHERE file_id IS NOT NULL;
         CREATE INDEX IF NOT EXISTS file_monitor_directory ON directory(scope,relative)",
    )?;
    if cancel.load(Ordering::Acquire) {
        return Ok(false);
    }
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
pub(super) fn seed_scope(db: &Connection) -> Result<Scope> {
    db.execute_batch(crate::file_intelligence::schema::SCHEMA)?;
    db.execute_batch("INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical)
        VALUES(1,'fixture','volume','identity',1,0,0,0,'complete',1,1,0);
        CREATE TABLE monitor_preference(scope INTEGER, mode TEXT);
        INSERT INTO monitor_preference VALUES(1,'enabled')")?;
    load_scope(db, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start_fixture() -> Result<(Connection, Scope)> {
        let db = Connection::open_in_memory()?;
        let scope = seed_scope(&db)?;
        Ok((db, scope))
    }

    fn indexes(db: &Connection) -> Result<i64> {
        Ok(db.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type='index' AND name GLOB 'file_monitor_*'",
            [],
            |r| r.get(0),
        )?)
    }

    #[test]
    fn catalog_has_exact_order_defaults_and_bounded_admission_without_writes() -> Result<()> {
        let (db, _) = start_fixture()?;
        db.execute_batch("DROP TABLE monitor_preference;
            WITH RECURSIVE n(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM n WHERE i<24)
            INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical)
            SELECT i,printf('fixture%d',i),1,0,0,0,'complete',1,1,0 FROM n;")?;
        assert!(catalog(&db)?
            .iter()
            .all(|s| s.monitoring == Preference::Disabled));
        assert!(!has_preferences(&db)?);
        db.execute_batch(
            "CREATE TABLE monitor_preference(scope INTEGER PRIMARY KEY, mode TEXT NOT NULL);
            INSERT INTO monitor_preference VALUES(24,'enabled'),(3,'paused')",
        )?;
        let listed = catalog(&db)?;
        assert_eq!(listed.len(), MAX_SCOPES as usize);
        for (i, s) in listed.iter().enumerate() {
            assert_eq!(s.id, (i + 1) as i64);
            assert!(s.monitoring == preference(&db, s.id)?);
        }
        db.execute(
            "UPDATE monitor_preference SET mode='invalid' WHERE scope=24",
            [],
        )?;
        assert!(catalog(&db).is_err());
        db.execute_batch("DELETE FROM monitor_preference;
            INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical)
            VALUES(25,'too many',1,0,0,0,'complete',1,1,0)")?;
        assert!(catalog(&db).is_err());
        assert_eq!(
            db.query_row("SELECT count(*) FROM scope", [], |r| r.get::<_, i64>(0))?,
            25
        );
        Ok(())
    }

    #[test]
    fn failed_preparation_is_atomic_then_valid_retry_installs_all_three() -> Result<()> {
        let (mut db, scope) = start_fixture()?;
        let stop = AtomicBool::new(false);
        db.execute_batch("CREATE TABLE file_monitor_identity(n INTEGER)")?;
        assert!(prepare(&mut db, &scope, &stop).is_err());
        assert_eq!(indexes(&db)?, 0); // First index rolled back.
        assert!(db.is_autocommit());
        db.execute_batch("DROP TABLE file_monitor_identity")?;
        assert!(prepare(&mut db, &scope, &stop)?);
        assert!(prepare(&mut db, &scope, &stop)?);
        assert_eq!(indexes(&db)?, 3);
        Ok(())
    }

    #[test]
    fn stop_pause_and_changed_root_never_qualify_monitor_indexes() -> Result<()> {
        let (mut db, scope) = start_fixture()?;
        let stop = AtomicBool::new(true);
        assert!(!prepare(&mut db, &scope, &stop)?);
        stop.store(false, Ordering::Release);
        db.execute("UPDATE monitor_preference SET mode='paused'", [])?;
        assert!(!prepare(&mut db, &scope, &stop)?);
        db.execute("UPDATE monitor_preference SET mode='enabled'", [])?;
        db.execute("UPDATE scope SET root_file='different'", [])?;
        assert!(prepare(&mut db, &scope, &stop).is_err());
        assert_eq!(indexes(&db)?, 0);
        Ok(())
    }

    #[test]
    fn interruption_during_real_ddl_preserves_metadata_and_releases_writer() -> Result<()> {
        let (mut db, scope) = start_fixture()?;
        db.execute_batch(
            "INSERT INTO directory(id,scope,relative,path_key) VALUES(1,1,'','fixture');
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<8192)
            INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes)
            SELECT 1,1,printf('file%d',i),printf('FILE%d',i),'',0,0 FROM n;",
        )?;
        let mut ticks = 0;
        let result = store::interruptible(
            &mut db,
            move || {
                ticks += 1;
                ticks >= 3
            },
            |db| prepare(db, &scope, &AtomicBool::new(false)),
        );
        assert!(
            matches!(result.err().and_then(|e| e.downcast::<rusqlite::Error>().ok()).as_deref(),
            Some(rusqlite::Error::SqliteFailure(code,_)) if code.code==rusqlite::ErrorCode::OperationInterrupted)
        );
        assert!(db.is_autocommit());
        assert_eq!(indexes(&db)?, 0);
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM entry", [], |r| r.get::<_, i64>(0))?,
            8192
        );
        assert!(prepare(&mut db, &scope, &AtomicBool::new(false))?);
        Ok(())
    }
}
