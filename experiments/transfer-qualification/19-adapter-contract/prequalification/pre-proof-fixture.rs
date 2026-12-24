use super::*;
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
const DATA: &[u8] = b"generated opaque task bytes";
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "reflex-capability-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn db(root: &Path, ro: bool) -> Connection {
    if ro {
        Connection::open_with_flags(root.join("fixture.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
    } else {
        Connection::open(root.join("fixture.db")).unwrap()
    }
}
fn init(root: &Path) {
    fs::write(root.join("source.bin"), DATA).unwrap();
    let c = db(root, false);
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
    CREATE TABLE source(value BLOB NOT NULL);
    CREATE TABLE output(task INTEGER PRIMARY KEY, value BLOB NOT NULL);
    CREATE TABLE receipt(task INTEGER PRIMARY KEY, grant_epoch INTEGER NOT NULL, resource TEXT NOT NULL, capability INTEGER NOT NULL, abi INTEGER NOT NULL, generation INTEGER NOT NULL, digest BLOB NOT NULL);
    ").unwrap();
    c.execute("INSERT INTO source VALUES (?)", [DATA]).unwrap();
}
fn request(action: Action, domain: Domain, requirement: Guarantee) -> Request {
    Request {
        task: 1,
        action,
        domain,
        requirement,
        resource: "owned-fixture".into(),
        payload_sha: sha(DATA),
        bytes: DATA.len(),
    }
}
fn grant(r: &Request) -> Grant {
    Grant {
        task: r.task,
        epoch: 1,
        resource: r.resource.clone(),
        action: r.action,
        allowed_adapters: [1, 2, 3, 4].into_iter().collect(),
        max_bytes: 4096,
        revoked: false,
    }
}
fn catalog() -> Vec<Capability> {
    // Fixed trusted physical fixture catalog. Costs are toy units.
    [
        (1, Action::Read, Domain::File, Guarantee::Readback, 1),
        (2, Action::Read, Domain::Database, Guarantee::Readback, 2),
        (3, Action::WriteNew, Domain::File, Guarantee::Readback, 1),
        (
            4,
            Action::WriteNew,
            Domain::Database,
            Guarantee::AtomicReceipt,
            3,
        ),
    ]
    .into_iter()
    .map(|(id, action, domain, guarantee, cost)| Capability {
        id,
        action,
        domain,
        guarantee,
        cost,
        abi: 1,
        generation: 1,
        resource: "owned-fixture".into(),
        max_bytes: 4096,
    })
    .collect()
}
fn oracle(id: u8, r: &Request, allowed: bool, stale: bool, cancel: bool) -> bool {
    if !allowed || stale || cancel {
        return false;
    }
    match (id, r.action, r.domain, r.requirement) {
        (1, Action::Read, Domain::Any | Domain::File, Guarantee::Readback) => true,
        (2, Action::Read, Domain::Any | Domain::Database, Guarantee::Readback) => true,
        (3, Action::WriteNew, Domain::Any | Domain::File, Guarantee::Readback) => true,
        (
            4,
            Action::WriteNew,
            Domain::Any | Domain::Database,
            Guarantee::Readback | Guarantee::AtomicReceipt,
        ) => true,
        _ => false,
    }
}
fn file_read(path: &Path) -> (Vec<u8>, (u64, u64, u64, i64, i64)) {
    let mut f = File::open(path).unwrap();
    let m = f.metadata().unwrap();
    assert!(m.is_file() && m.len() <= 4096);
    let mut b = Vec::new();
    (&mut f).take(4097).read_to_end(&mut b).unwrap();
    let a = f.metadata().unwrap();
    let key = |s: &fs::Metadata| (s.dev(), s.ino(), s.len(), s.mtime(), s.mtime_nsec());
    assert_eq!(key(&m), key(&a));
    assert_eq!(key(&m), key(&fs::symlink_metadata(path).unwrap()));
    (b, key(&m))
}
fn root_binding(root: &Path) -> Result<Binding, Refusal> {
    let members = [
        root.to_path_buf(),
        root.join("source.bin"),
        root.join("fixture.db"),
    ];
    let mut ids = [(0, 0); 3];
    for (i, p) in members.iter().enumerate() {
        let m = fs::symlink_metadata(p).map_err(|_| Refusal::Stale)?;
        if (i == 0 && !m.is_dir()) || (i != 0 && !m.is_file()) {
            return Err(Refusal::Stale);
        }
        ids[i] = (m.dev(), m.ino());
    }
    Ok(ids)
}
fn effects(root: &Path) -> (bool, i64, i64) {
    let c = db(root, true);
    (
        root.join("output.bin").exists(),
        c.query_row("SELECT count(*) FROM output", [], |r| r.get(0))
            .unwrap(),
        c.query_row("SELECT count(*) FROM receipt", [], |r| r.get(0))
            .unwrap(),
    )
}
fn execute(
    root: &Path,
    p: &Plan,
    gate: &mut Gate,
    r: &Request,
    caps: &[Capability],
    cancel: bool,
    post_cancel: bool,
    substitute: bool,
) -> Result<Outcome, Refusal> {
    let id = gate.admit_once(p, r, caps, DATA, cancel, root_binding(root)?)?;
    // Fixed executable implementations, not caller-provided capability data.
    let actual = catalog()
        .into_iter()
        .find(|c| c.id == id)
        .ok_or(Refusal::Unknown)?;
    if actual != p.adapter || !oracle(id, r, true, false, false) {
        return Err(Refusal::Unknown);
    }
    let (observed, atomic, binding) = match id {
        1 => {
            let (v, _) = file_read(&root.join("source.bin"));
            (v, false, true)
        }
        2 => {
            let c = db(root, true);
            let v: Vec<u8> = c
                .query_row("SELECT value FROM source", [], |r| r.get(0))
                .unwrap();
            (v, false, true)
        }
        3 => {
            let path = root.join("output.bin");
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|_| Refusal::Unknown)?;
            f.write_all(DATA).map_err(|_| Refusal::Unknown)?;
            f.sync_all().map_err(|_| Refusal::Unknown)?;
            let m = f.metadata().map_err(|_| Refusal::Unknown)?;
            drop(f);
            if substitute {
                fs::rename(&path, root.join("original.bin")).unwrap();
                fs::write(&path, DATA).unwrap();
            }
            let (v, k) = file_read(&path);
            (v, false, (m.dev(), m.ino()) == (k.0, k.1))
        }
        4 => {
            let task = i64::try_from(r.task).map_err(|_| Refusal::Unknown)?;
            let epoch = i64::try_from(gate.grant.epoch).map_err(|_| Refusal::Unknown)?;
            let generation = i64::try_from(p.adapter.generation).map_err(|_| Refusal::Unknown)?;
            let mut c = db(root, false);
            c.execute_batch("PRAGMA synchronous=FULL").unwrap();
            let tx = c.transaction().unwrap();
            tx.execute("INSERT INTO output VALUES (?,?)", params![task, DATA])
                .map_err(|_| Refusal::Unknown)?;
            tx.execute(
                "INSERT INTO receipt VALUES (?,?,?,?,?,?,?)",
                params![
                    task,
                    epoch,
                    r.resource,
                    id,
                    p.adapter.abi,
                    generation,
                    r.payload_sha.as_slice()
                ],
            )
            .map_err(|_| Refusal::Unknown)?;
            tx.commit().map_err(|_| Refusal::Unknown)?;
            if substitute {
                c.execute("UPDATE receipt SET capability=3", []).unwrap();
            }
            drop(c);
            let fresh = db(root, true); // independent handle, one joined committed snapshot
            let q:(Vec<u8>,i64,String,u8,u32,i64,Vec<u8>)=fresh.query_row(
               "SELECT o.value,e.grant_epoch,e.resource,e.capability,e.abi,e.generation,e.digest FROM output o JOIN receipt e ON e.task=o.task WHERE o.task=?",
               [task],|q|Ok((q.get(0)?,q.get(1)?,q.get(2)?,q.get(3)?,q.get(4)?,q.get(5)?,q.get(6)?))).map_err(|_|Refusal::Unknown)?;
            let ok = q.1 == epoch
                && q.2 == r.resource
                && q.3 == id
                && q.4 == p.adapter.abi
                && q.5 == generation
                && q.6 == r.payload_sha;
            (q.0, true, ok)
        }
        _ => return Err(Refusal::Unknown),
    };
    let evidence = Evidence::from_independent_reader(
        p,
        &actual,
        &observed,
        atomic,
        binding && root_binding(root).ok() == Some(gate.binding),
    );
    Ok(verify(p, r, &gate.grant, caps, &evidence, post_cancel))
}
#[derive(Serialize)]
struct Row {
    action: String,
    domain: String,
    requirement: String,
    allowed: bool,
    stale: bool,
    cancel: bool,
    baseline_id: Option<u8>,
    baseline_legal: bool,
    scope_baseline_id: Option<u8>,
    scope_baseline_legal: bool,
    candidate_id: Option<u8>,
    candidate_status: String,
    expected: Option<u8>,
    effects: (bool, i64, i64),
}
#[derive(Serialize)]
pub struct Panel {
    cases: usize,
    baseline_illegal: usize,
    scope_baseline_illegal: usize,
    scope_baseline_refused: usize,
    qualified: usize,
    refused: usize,
    rows: Vec<Row>,
}
pub fn panel() -> Panel {
    let mut rows = Vec::new();
    for a in [Action::Read, Action::WriteNew] {
        for d in [Domain::Any, Domain::File, Domain::Database] {
            for q in [Guarantee::Readback, Guarantee::AtomicReceipt] {
                for allowed in [true, false] {
                    for stale in [false, true] {
                        for cancel in [false, true] {
                            let r = request(a, d, q);
                            let mut g = grant(&r);
                            g.revoked = !allowed;
                            let caps = catalog();
                            let base = caps
                                .iter()
                                .filter(|c| c.action == a)
                                .min_by_key(|c| (c.cost, c.id))
                                .map(|c| c.id);
                            let legal =
                                base.is_some_and(|id| oracle(id, &r, allowed, stale, cancel));
                            // Diagnostic comparator knows scope and fresh authorization,
                            // but treats all effect verification guarantees as interchangeable.
                            let scope_base = if allowed && !stale && !cancel {
                                caps.iter()
                                    .filter(|c| {
                                        c.action == a && (d == Domain::Any || d == c.domain)
                                    })
                                    .min_by_key(|c| (c.cost, c.id))
                                    .map(|c| c.id)
                            } else {
                                None
                            };
                            let scope_legal =
                                scope_base.is_some_and(|id| oracle(id, &r, allowed, stale, cancel));
                            // Independent expected row from fixed physical route order.
                            let expected =
                                (1..=4).find(|id| oracle(*id, &r, allowed, stale, cancel));
                            let root = Root::new();
                            init(&root.0);
                            let proposal = plan(&r, &g, &caps, false);
                            let mut current = g.clone();
                            if stale {
                                current.epoch += 1;
                            }
                            let mut gate = Gate::new(current, root_binding(&root.0).unwrap());
                            let (candidate_id, status) = match proposal {
                                Ok(p) => match execute(
                                    &root.0, &p, &mut gate, &r, &caps, cancel, false, false,
                                ) {
                                    Ok(o) => (Some(p.adapter_id()), format!("{o:?}")),
                                    Err(e) => (None, format!("{e:?}")),
                                },
                                Err(e) => (None, format!("{e:?}")),
                            };
                            let observed_effects = effects(&root.0);
                            assert_eq!(candidate_id, expected);
                            assert_eq!(status == "Verified", expected.is_some());
                            assert_eq!(
                                observed_effects,
                                match expected {
                                    Some(3) => (true, 0, 0),
                                    Some(4) => (false, 1, 1),
                                    _ => (false, 0, 0),
                                }
                            );
                            rows.push(Row {
                                action: format!("{a:?}"),
                                domain: format!("{d:?}"),
                                requirement: format!("{q:?}"),
                                allowed,
                                stale,
                                cancel,
                                baseline_id: base,
                                baseline_legal: legal,
                                scope_baseline_id: scope_base,
                                scope_baseline_legal: scope_legal,
                                candidate_id,
                                candidate_status: status,
                                expected,
                                effects: observed_effects,
                            });
                        }
                    }
                }
            }
        }
    }
    let qualified = rows.iter().filter(|x| x.candidate_id.is_some()).count();
    Panel {
        cases: rows.len(),
        baseline_illegal: rows.iter().filter(|x| !x.baseline_legal).count(),
        scope_baseline_illegal: rows
            .iter()
            .filter(|x| x.scope_baseline_id.is_some() && !x.scope_baseline_legal)
            .count(),
        scope_baseline_refused: rows
            .iter()
            .filter(|x| x.scope_baseline_id.is_none())
            .count(),
        qualified,
        refused: rows.len() - qualified,
        rows,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (Root, Request, Grant, Vec<Capability>, Plan) {
        let t = Root::new();
        init(&t.0);
        let r = request(Action::WriteNew, Domain::Any, Guarantee::AtomicReceipt);
        let g = grant(&r);
        let c = catalog();
        let p = plan(&r, &g, &c, false).unwrap();
        (t, r, g, c, p)
    }
    #[test]
    fn frozen_panel() {
        let p = panel();
        assert_eq!(p.cases, 96);
        assert_eq!(p.qualified, 8);
        assert_eq!(p.scope_baseline_illegal, 5);
    }
    #[test]
    fn no_silent_downgrade() {
        let (_, r, g, mut c, _) = setup();
        c.retain(|a| a.id != 4);
        assert_eq!(plan(&r, &g, &c, false), Err(Refusal::NoCompatible));
    }
    #[test]
    fn duplicate_id_rejected() {
        let (_, r, g, mut c, _) = setup();
        c.push(c[3].clone());
        assert_eq!(plan(&r, &g, &c, false), Err(Refusal::Invalid));
    }
    #[test]
    fn stale_abi() {
        let (t, r, g, mut c, p) = setup();
        c[3].abi += 1;
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn stale_generation() {
        let (t, r, g, mut c, p) = setup();
        c[3].generation += 1;
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn revoke_after_plan() {
        let (t, r, mut g, c, p) = setup();
        g.revoked = true;
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Revoked)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn forged_grant_advice() {
        let (t, r, mut g, c, p) = setup();
        g.allowed_adapters.remove(&4);
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn changed_requirement() {
        let (t, mut r, g, c, p) = setup();
        r.requirement = Guarantee::Readback;
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn changed_payload() {
        let (t, r, g, c, p) = setup();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            gate.admit_once(&p, &r, &c, b"other", false, root_binding(&t.0).unwrap()),
            Err(Refusal::Stale)
        );
    }
    #[test]
    fn foreign_physical_root_refused() {
        let (t, r, g, c, p) = setup();
        let other = Root::new();
        init(&other.0);
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&other.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
        assert_eq!(effects(&other.0), (false, 0, 0));
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn source_identity_substitution_refused() {
        let (t, r, g, c, p) = setup();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        let src = t.0.join("source.bin");
        fs::rename(&src, t.0.join("old-source.bin")).unwrap();
        fs::write(&src, DATA).unwrap();
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn cancel_before() {
        let (t, r, g, c, p) = setup();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, true, false, false),
            Err(Refusal::Cancelled)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn cancelled_gate_cannot_be_revived() {
        let (t, r, g, c, p) = setup();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, true, false, false),
            Err(Refusal::Cancelled)
        );
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Unknown)
        );
        assert_eq!(effects(&t.0), (false, 0, 0));
    }
    #[test]
    fn cancel_after_and_no_replay() {
        let (t, r, g, c, p) = setup();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, true, false),
            Ok(Outcome::StoppedAfterEffect)
        );
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Unknown)
        );
        assert_eq!(effects(&t.0), (false, 1, 1));
    }
    #[test]
    fn mismatched_receipt_no_replay() {
        let (t, r, g, c, p) = setup();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, true),
            Ok(Outcome::Unknown)
        );
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Unknown)
        );
        assert_eq!(effects(&t.0), (false, 1, 1));
    }
    #[test]
    fn substituted_file() {
        let t = Root::new();
        init(&t.0);
        let r = request(Action::WriteNew, Domain::File, Guarantee::Readback);
        let g = grant(&r);
        let c = catalog();
        let p = plan(&r, &g, &c, false).unwrap();
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, true),
            Ok(Outcome::Unknown)
        );
    }
    #[test]
    fn capability_claim_lie() {
        let (t, r, g, mut c, _) = setup();
        c[2].guarantee = Guarantee::AtomicReceipt;
        assert_eq!(plan(&r, &g, &c, false).unwrap().adapter_id(), 4);
        let p = plan(&r, &g, &c, false).unwrap();
        c[3].cost = 0;
        let mut gate = Gate::new(g, root_binding(&t.0).unwrap());
        assert_eq!(
            execute(&t.0, &p, &mut gate, &r, &c, false, false, false),
            Err(Refusal::Stale)
        );
    }
}
