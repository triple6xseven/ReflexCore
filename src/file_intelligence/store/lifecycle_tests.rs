use super::*;
use std::sync::atomic::AtomicUsize;

fn simple() -> Result<Connection> {
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE t(x INTEGER UNIQUE);")?;
    Ok(db)
}

fn count(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT count(*) FROM t", [], |row| row.get(0))?)
}

fn timeout(db: &Connection) -> Result<i64> {
    Ok(db.pragma_query_value(None, "busy_timeout", |row| row.get(0))?)
}

#[test]
fn ambient_transaction_is_never_owned_or_rolled_back_by_wrapper() -> Result<()> {
    let mut db = simple()?;
    db.execute_batch("BEGIN IMMEDIATE; INSERT INTO t VALUES (1);")?;
    let mut entered = false;
    let result = interruptible(
        &mut db,
        || false,
        |_| {
            entered = true;
            Ok(())
        },
    );
    assert!(result.is_err());
    assert!(!entered);
    assert!(!db.is_autocommit());
    assert_eq!(count(&db)?, 1);
    db.execute_batch("ROLLBACK")?;
    assert_eq!(count(&db)?, 0);
    Ok(())
}

#[test]
fn leaked_transaction_never_reports_success_after_rollback() -> Result<()> {
    let mut db = simple()?;
    let outcome = interruptible(
        &mut db,
        || false,
        |db| {
            db.execute_batch("BEGIN IMMEDIATE; INSERT INTO t VALUES (1);")?;
            Ok(42)
        },
    );
    assert!(outcome.is_err());
    assert!(db.is_autocommit());
    assert_eq!(count(&db)?, 0);
    Ok(())
}

#[test]
fn unwind_disarms_hooks_and_releases_owned_transaction() -> Result<()> {
    let mut db = simple()?;
    db.busy_timeout(Duration::from_millis(173))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _: Result<()> = interruptible(
            &mut db,
            move || stopped.load(Ordering::Acquire),
            |db| {
                db.execute_batch("BEGIN IMMEDIATE; INSERT INTO t VALUES (1);")?;
                panic!("owned fixture");
            },
        );
    }));
    assert!(result.is_err());
    assert!(db.is_autocommit());
    assert_eq!(count(&db)?, 0);
    assert_eq!(timeout(&db)?, 173);
    stop.store(true, Ordering::Release);
    assert_eq!(db.query_row("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4096) SELECT count(*) FROM n", [], |r| r.get::<_, i64>(0))?, 4096);
    Ok(())
}

#[test]
fn genuine_sql_error_and_late_durable_commit_keep_their_meaning() -> Result<()> {
    let mut db = simple()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let error = interruptible(
        &mut db,
        move || stopped.load(Ordering::Acquire),
        |db| {
            let error = db.execute("INSERT INTO absent VALUES (1)", []).unwrap_err();
            stop.store(true, Ordering::Release);
            Err::<(), _>(error.into())
        },
    )
    .unwrap_err();
    assert!(error.is::<rusqlite::Error>());
    stop.store(false, Ordering::Release);
    let stopped = stop.clone();
    assert!(interruptible(
        &mut db,
        move || stopped.load(Ordering::Acquire),
        |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute("INSERT INTO t VALUES (2)", [])?;
            tx.commit()?;
            stop.store(true, Ordering::Release);
            Ok(true)
        }
    )?);
    assert_eq!(count(&db)?, 1);
    Ok(())
}

#[test]
fn cleanup_failure_keeps_original_error_as_source_and_refuses_reuse() -> Result<()> {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization, TransactionOperation};
    let mut db = simple()?;
    let outcome = interruptible(
        &mut db,
        || false,
        |db| {
            db.execute_batch("BEGIN IMMEDIATE; INSERT INTO t VALUES (1);")?;
            db.authorizer(Some(|ctx: AuthContext<'_>| {
                if matches!(
                    ctx.action,
                    AuthAction::Transaction {
                        operation: TransactionOperation::Rollback
                    }
                ) {
                    Authorization::Deny
                } else {
                    Authorization::Allow
                }
            }))?;
            db.execute("INSERT INTO t VALUES (1)", [])?;
            Ok(())
        },
    )
    .unwrap_err();
    assert!(outcome.to_string().contains("cleanup"));
    assert!(outcome
        .source()
        .is_some_and(|source| source.to_string().contains("UNIQUE")));
    assert!(!db.is_autocommit());
    let refused = interruptible(&mut db, || false, |_| Ok(()));
    assert!(refused.is_err());
    db.authorizer(None::<fn(AuthContext<'_>) -> Authorization>)?;
    db.execute_batch("ROLLBACK")?;
    assert_eq!(count(&db)?, 0);
    Ok(())
}

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn file_fixture() -> Result<(Fixture, PathBuf, Connection)> {
    let root = std::env::temp_dir().join(format!(
        "rc-store-guard-{}",
        crate::task_integrity::run_id()
    ));
    fs::create_dir(&root)?;
    let fixture = Fixture(root);
    let path = fixture.0.join("index.sqlite3");
    let db = Connection::open(&path)?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL; CREATE TABLE t(x INTEGER UNIQUE); INSERT INTO t VALUES (1);",
    )?;
    db.busy_timeout(Duration::from_millis(900))?;
    Ok((fixture, path, db))
}

#[test]
fn lock_wait_observes_stop_without_relabelling_busy_or_replaying_work() -> Result<()> {
    let (_fixture, path, mut db) = file_fixture()?;
    let mut holder = Connection::open(&path)?;
    let lock = holder.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let reader = Connection::open(&path)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let entered = Arc::new(AtomicUsize::new(0));
    let observed_stop = Arc::new(AtomicBool::new(false));
    let calls = entered.clone();
    let observed = observed_stop.clone();
    let trigger = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        stop.store(true, Ordering::Release);
    });
    let stopped = cancel.clone();
    let mut operations = 0;
    let start = Instant::now();
    let result = interruptible(
        &mut db,
        move || {
            calls.fetch_add(1, Ordering::Relaxed);
            let cancelled = stopped.load(Ordering::Acquire);
            if cancelled {
                observed.store(true, Ordering::Release);
            }
            cancelled
        },
        |db| {
            operations += 1;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute("INSERT INTO t VALUES (2)", [])?;
            tx.commit()?;
            Ok(())
        },
    );
    let elapsed = start.elapsed();
    trigger.join().unwrap();
    let error = result.unwrap_err();
    assert!(
        matches!(error.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(code,_)) if code.code == rusqlite::ErrorCode::DatabaseBusy)
    );
    assert!(cancel.load(Ordering::Acquire));
    eprintln!(
        "contended Stop elapsed={elapsed:?}, stop calls={}",
        entered.load(Ordering::Relaxed)
    );
    assert!(entered.load(Ordering::Relaxed) > 0);
    assert!(observed_stop.load(Ordering::Acquire));
    // The test proves the cooperative check ran, not a Windows scheduling SLA.
    // The measured before/after wall time is recorded separately.
    assert_eq!(operations, 1);
    assert_eq!(count(&reader)?, 1);
    assert_eq!(timeout(&db)?, 900);
    assert!(db.is_autocommit());
    lock.rollback()?;
    // A prior true flag must not be used by a new operation.
    interruptible(
        &mut db,
        || false,
        |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute("INSERT INTO t VALUES (2)", [])?;
            tx.commit()?;
            Ok(())
        },
    )?;
    assert_eq!(count(&reader)?, 2);
    Ok(())
}

#[test]
fn unmarked_busy_keeps_timeout_and_stale_wal_upgrade_keeps_extended_code() -> Result<()> {
    let (_fixture, path, mut db) = file_fixture()?;
    db.busy_timeout(Duration::from_millis(140))?;
    let mut other = Connection::open(&path)?;
    let lock = other.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let started = Instant::now();
    let error = interruptible(
        &mut db,
        || false,
        |db| {
            db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            Ok(())
        },
    )
    .unwrap_err();
    assert!(
        matches!(error.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(code,_)) if code.code == rusqlite::ErrorCode::DatabaseBusy)
    );
    assert!(started.elapsed() >= Duration::from_millis(125));
    assert_eq!(timeout(&db)?, 140);
    lock.rollback()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let stopped = cancel.clone();
    let error = interruptible(
        &mut db,
        move || stopped.load(Ordering::Acquire),
        |db| {
            let tx = db.transaction()?;
            assert_eq!(count(&tx)?, 1);
            other.execute("INSERT INTO t VALUES (2)", [])?;
            cancel.store(true, Ordering::Release);
            tx.execute("INSERT INTO t VALUES (3)", [])?;
            tx.commit()?;
            Ok(())
        },
    )
    .unwrap_err();
    assert!(
        matches!(error.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(code,_)) if code.extended_code == 517)
    );
    assert_eq!(count(&db)?, 2);
    assert!(db.is_autocommit());
    Ok(())
}

#[test]
fn zero_timeout_or_external_busy_policy_is_not_overwritten() -> Result<()> {
    let mut db = simple()?;
    db.busy_handler(Some(|_| false))?;
    let mut entered = false;
    let outcome = interruptible(
        &mut db,
        || false,
        |_| {
            entered = true;
            Ok(())
        },
    );
    assert!(outcome.is_err());
    assert!(!entered);
    assert_eq!(timeout(&db)?, 0);
    Ok(())
}

#[test]
fn predicate_panic_fails_closed_and_next_operation_is_clean() -> Result<()> {
    let mut db = simple()?;
    let result = interruptible(
        &mut db,
        || panic!("test predicate panic"),
        |db| {
            Ok(db.query_row(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4096) SELECT count(*) FROM n",
            [],
            |r| r.get::<_, i64>(0),
        )?)
        },
    );
    let error = result.unwrap_err();
    assert!(matches!(
        error.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::SqliteFailure(code, _))
            if code.code == rusqlite::ErrorCode::OperationInterrupted
    ));
    assert!(db.is_autocommit());
    assert_eq!(
        db.query_row(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4096) SELECT count(*) FROM n",
            [],
            |r| r.get::<_, i64>(0),
        )?,
        4096
    );
    Ok(())
}

#[test]
fn elapsed_work_does_not_consume_next_lock_budget_and_release_commits_once() -> Result<()> {
    let (_fixture, path, mut db) = file_fixture()?;
    db.busy_timeout(Duration::from_millis(300))?;
    let (release, held) = std::sync::mpsc::channel();
    let (ready, acquired) = std::sync::mpsc::channel();
    let task = std::thread::spawn(move || {
        let mut writer = Connection::open(path).unwrap();
        let tx = writer
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        ready.send(()).unwrap();
        held.recv().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        tx.rollback().unwrap();
    });
    acquired.recv_timeout(Duration::from_secs(3))?;
    let mut operations = 0;
    interruptible(
        &mut db,
        || false,
        |db| {
            operations += 1;
            // Already longer than the busy timeout BEFORE the lock encounter.
            std::thread::sleep(Duration::from_millis(310));
            release.send(())?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute("INSERT INTO t VALUES (2)", [])?;
            tx.commit()?;
            Ok(())
        },
    )?;
    task.join().unwrap();
    assert_eq!(operations, 1);
    assert_eq!(count(&db)?, 2);
    assert_eq!(timeout(&db)?, 300);
    assert!(db.is_autocommit());
    Ok(())
}
