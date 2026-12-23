//! Recovery of one witnessed console exchange. The console keeps admission
//! through residency and lease publication, even after inference has ended.
use super::{Ledger, Result, SharedRequest};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::io::{Read, Write};

const MAX_COMPLETION: usize = 32 * 1024;

pub(super) fn first_byte(input: &mut impl Read) -> std::io::Result<u8> {
    let mut tag = [0];
    input.read_exact(&mut tag)?;
    if tag[0] == 0xef {
        let mut tail = [0; 3];
        input.read_exact(&mut tail)?;
        if tail[..2] != [0xbb, 0xbf] {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        return Ok(tail[2]);
    }
    Ok(tag[0])
}

fn completion(input: &mut impl Read, model: &str) -> Result<()> {
    let mut encoded = [0; 4];
    input.read_exact(&mut encoded)?;
    let size = u32::from_le_bytes(encoded) as usize;
    if !(1..=MAX_COMPLETION).contains(&size) {
        return Err("invalid console completion length".into());
    }
    let mut body = vec![0; size];
    input.read_exact(&mut body)?;
    if !super::super::ollama::terminal_reply(std::str::from_utf8(&body)?, model) {
        return Err("console completion does not match admission".into());
    }
    Ok(())
}

pub(crate) fn console_pipe(model: &str) -> Result<()> {
    let request = SharedRequest::begin("console", model)?;
    let mut output = std::io::stdout().lock();
    writeln!(output, "reserved")?;
    output.flush()?;
    serve(request, model, std::io::stdin().lock(), &mut output)
}

fn serve(
    mut request: SharedRequest,
    model: &str,
    mut input: impl Read,
    mut output: impl Write,
) -> Result<()> {
    // A pre-submit refusal can release its own slot. A missing or malformed
    // response cannot be rescued by an affirmative final byte.
    match first_byte(&mut input) {
        Ok(b'1') => return request.close(true),
        Ok(b'T') => (),
        _ => return request.close(false),
    }
    if let Err(failure) = completion(&mut input, model) {
        request.close(false)?;
        return Err(failure);
    }
    // A missing reply pipe also implies the caller cannot confirm readback.
    let readback = output.write_all(b"observed\n").and_then(|_| output.flush());
    if readback.is_ok() {
        let mut final_byte = [0];
        match input.read(&mut final_byte) {
            Ok(0) => (), // Script exited after a witnessed POST.
            Ok(1) if final_byte[0] == b'1' => return request.close(true),
            _ => return request.close(false),
        }
    }

    // Only the child holding this exact admission may issue the witness.
    // Atomicity means another process sees either reserved, or an unknown
    // attempt with a matching receipt. No model payload is stored.
    let tx = request
        .ledger
        .0
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.execute(
        "UPDATE attempt SET status='unknown' WHERE id=?1 AND status='reserved'
         AND campaign='local-provider' AND recipe='console' AND profile=?2",
        params![request.id, model],
    )? != 1
    {
        return Err("console reservation changed".into());
    }
    tx.execute(
        "INSERT INTO console_completion(attempt,model,ticket) VALUES(?1,?2,lower(hex(randomblob(16))))",
        params![request.id, model],
    )?;
    tx.commit()?;
    Ok(())
}

fn eligible(db: &Connection) -> Result<Option<(i64, String)>> {
    Ok(db.query_row(
        "SELECT a.id,c.ticket FROM attempt a JOIN console_completion c ON c.attempt=a.id AND c.model=a.profile
         WHERE a.campaign='local-provider' AND a.recipe='console' AND a.status='unknown'
         AND a.seconds=0 AND a.generations=0 AND a.updates=0 AND a.microbatches=0",
        [], |r| Ok((r.get(0)?, r.get(1)?)),
    ).optional()?)
}

pub(super) fn status(db: &Connection) -> Result<Option<serde_json::Value>> {
    // A ledger from before console completion witnesses can still hold an
    // active reservation. Report that row, but never invent a recovery ticket.
    let receipt = if super::has_table(db, "console_completion")? {
        eligible(db)?
    } else {
        None
    };
    Ok(db.query_row(
        "SELECT id,recipe,profile,status FROM attempt WHERE campaign='local-provider' AND status!='ended'",
        [],
        |row| {
            let id = row.get::<_, i64>(0)?;
            Ok(serde_json::json!({
                "attempt": id,
                "client": row.get::<_, String>(1)?,
                "model": row.get::<_, String>(2)?,
                "state": row.get::<_, String>(3)?,
                "recovery_ticket": receipt.filter(|(rid,_)| *rid == id).map(|(_,ticket)| ticket),
            }))
        },
    ).optional()?)
}

pub(super) fn reconcile(db: &rusqlite::Transaction<'_>, expected: Option<&str>) -> Result<bool> {
    let Some((id, ticket)) = eligible(db)? else {
        return Ok(false);
    };
    if expected.is_some_and(|value| value != ticket.as_str()) {
        return Ok(false);
    }
    if db.execute(
        "UPDATE attempt SET status='ended' WHERE id=?1 AND status='unknown' AND campaign='local-provider'",
        [id],
    )? != 1
        || db.execute(
            "DELETE FROM console_completion WHERE attempt=?1 AND ticket=?2",
            params![id,ticket],
        )? != 1
    {
        return Err("console recovery changed".into());
    }
    Ok(true)
}

pub(crate) fn recover(ticket: &str) -> Result<()> {
    if ticket.len() != 32 || !ticket.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("expected an exact console recovery ticket".into());
    }
    let mut ledger = Ledger::host()?;
    let tx = ledger
        .0
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let recovered = reconcile(&tx, Some(ticket))?;
    tx.commit()?;
    println!("{}", serde_json::json!({"recovered":recovered}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, path::Path};

    const GOOD: &[u8] = br#"{"done":true,"model":"fixture:local"}"#;

    fn start(root: &Path) -> SharedRequest {
        SharedRequest::begin_in(Ledger::open(root).unwrap(), "console", "fixture:local").unwrap()
    }

    fn observe(mut bytes: Vec<u8>, body: &[u8]) -> Vec<u8> {
        bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn completion_does_not_authorize_early_release_or_another_attempt() {
        let root = std::env::temp_dir().join(crate::task_integrity::run_id());
        let request = start(&root);
        let mut out = Vec::new();
        serve(
            request,
            "fixture:local",
            Cursor::new(observe(b"\xef\xbb\xbfT".to_vec(), GOOD)),
            &mut out,
        )
        .unwrap();
        assert_eq!(out, b"observed\n");
        let stale_ticket = {
            let mut reopened = Ledger::open(&root).unwrap();
            let id = reopened.active().unwrap().unwrap();
            assert_eq!(id.1, "unknown");
            let (attempt, ticket) = eligible(&reopened.0).unwrap().unwrap();
            assert_eq!(id.0, attempt);
            let tx = reopened.0.transaction().unwrap();
            assert!(!reconcile(&tx, Some("bad-ticket")).unwrap());
            assert!(reconcile(&tx, Some(&ticket)).unwrap());
            assert!(!reconcile(&tx, Some(&ticket)).unwrap());
            tx.commit().unwrap();
            assert!(reopened.active().unwrap().is_none());
            ticket
        };
        let request = start(&root);
        serve(
            request,
            "fixture:local",
            Cursor::new(observe(vec![b'T'], GOOD)),
            Vec::new(),
        )
        .unwrap();
        {
            let mut reopened = Ledger::open(&root).unwrap();
            let tx = reopened.0.transaction().unwrap();
            assert!(!reconcile(&tx, Some(&stale_ticket)).unwrap());
            assert!(eligible(&tx).unwrap().is_some());
        }
        let next = start(&root);
        assert!(eligible(&next.ledger.0).unwrap().is_none());
        next.close(true).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn missing_malformed_or_wrong_completion_stays_blocked() {
        let mut malformed_ack = observe(vec![b'T'], GOOD);
        malformed_ack.push(b'0');
        for input in [
            vec![],
            vec![0xef],
            vec![b'T', 1],
            vec![b'T', 0xff, 0xff, 0xff, 0xff],
            observe(vec![b'T'], br#"{"model":"other","done":true}"#),
            observe(vec![b'T'], br#"{"model":"fixture:local","done":"true"}"#),
            observe(
                vec![b'T'],
                br#"{"model":"fixture:local","done":false,"done":true}"#,
            ),
            malformed_ack,
        ] {
            let root = std::env::temp_dir().join(crate::task_integrity::run_id());
            let _ = serve(
                start(&root),
                "fixture:local",
                Cursor::new(input),
                Vec::new(),
            );
            let ledger = Ledger::open(&root).unwrap();
            assert_eq!(ledger.active().unwrap().unwrap().1, "unknown");
            assert!(eligible(&ledger.0).unwrap().is_none());
            assert!(SharedRequest::begin_in(ledger, "vision", "fixture:local").is_err());
            std::fs::remove_dir_all(&root).unwrap();
        }
    }
}
