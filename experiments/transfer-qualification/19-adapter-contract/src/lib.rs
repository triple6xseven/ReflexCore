use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Read,
    WriteNew,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Domain {
    Any,
    File,
    Database,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Guarantee {
    Readback,
    AtomicReceipt,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub task: u64,
    pub action: Action,
    pub domain: Domain,
    pub requirement: Guarantee,
    pub resource: String,
    pub payload_sha: [u8; 32],
    pub bytes: usize,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grant {
    pub task: u64,
    pub epoch: u64,
    pub resource: String,
    pub action: Action,
    pub allowed_adapters: BTreeSet<u8>,
    pub max_bytes: usize,
    pub revoked: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Capability {
    pub id: u8,
    pub abi: u32,
    pub generation: u64,
    pub action: Action,
    pub domain: Domain,
    pub guarantee: Guarantee,
    pub resource: String,
    pub max_bytes: usize,
    pub cost: u32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    request: Request,
    grant: Grant,
    adapter: Capability,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refusal {
    Cancelled,
    Revoked,
    Invalid,
    NoCompatible,
    Stale,
    Unknown,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    Verified,
    StoppedAfterEffect,
    Unknown,
}
pub fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

impl Plan {
    pub fn adapter_id(&self) -> u8 {
        self.adapter.id
    }
    pub fn request(&self) -> &Request {
        &self.request
    }
}
fn valid_request(r: &Request) -> bool {
    r.task != 0
        && !r.resource.is_empty()
        && r.resource.len() <= 96
        && r.bytes <= 4096
        && !(r.action == Action::Read && r.requirement == Guarantee::AtomicReceipt)
}
fn grant_valid(r: &Request, g: &Grant) -> bool {
    !g.revoked
        && g.task == r.task
        && g.action == r.action
        && g.resource == r.resource
        && g.epoch != 0
        && r.bytes <= g.max_bytes
}
fn matches(r: &Request, g: &Grant, c: &Capability) -> bool {
    g.allowed_adapters.contains(&c.id)
        && c.abi != 0
        && c.generation != 0
        && c.resource == r.resource
        && c.action == r.action
        && c.domain != Domain::Any
        && (r.domain == Domain::Any || r.domain == c.domain)
        && (r.requirement == Guarantee::Readback || c.guarantee == Guarantee::AtomicReceipt)
        && !(c.guarantee == Guarantee::AtomicReceipt
            && (c.domain != Domain::Database || c.action != Action::WriteNew))
        && r.bytes <= c.max_bytes
}
fn catalog_valid(c: &[Capability]) -> bool {
    let ids: BTreeSet<_> = c.iter().map(|x| x.id).collect();
    ids.len() == c.len() && c.len() <= 32 && !ids.contains(&0)
}
pub fn plan(
    r: &Request,
    g: &Grant,
    catalog: &[Capability],
    cancelled: bool,
) -> Result<Plan, Refusal> {
    if cancelled {
        return Err(Refusal::Cancelled);
    }
    if !valid_request(r) || !catalog_valid(catalog) {
        return Err(Refusal::Invalid);
    }
    if !grant_valid(r, g) {
        return Err(Refusal::Revoked);
    }
    let adapter = catalog
        .iter()
        .filter(|x| matches(r, g, x))
        .min_by_key(|x| (x.cost, x.id))
        .ok_or(Refusal::NoCompatible)?;
    Ok(Plan {
        request: r.clone(),
        grant: g.clone(),
        adapter: adapter.clone(),
    })
}
// Fresh operator grant, current request, and current capability snapshot are
// supplied by the trusted fixture coordinator, not deserialized from a plan.
fn admit(
    p: &Plan,
    r: &Request,
    g: &Grant,
    catalog: &[Capability],
    bytes: &[u8],
    cancelled: bool,
) -> Result<u8, Refusal> {
    if cancelled {
        return Err(Refusal::Cancelled);
    }
    if !valid_request(r) || !catalog_valid(catalog) {
        return Err(Refusal::Invalid);
    }
    if !grant_valid(r, g) {
        return Err(Refusal::Revoked);
    }
    if &p.request != r || &p.grant != g || bytes.len() != r.bytes || sha(bytes) != r.payload_sha {
        return Err(Refusal::Stale);
    }
    let c = catalog
        .iter()
        .find(|c| c.id == p.adapter.id)
        .ok_or(Refusal::Stale)?;
    if c != &p.adapter || !matches(r, g, c) {
        return Err(Refusal::Stale);
    }
    Ok(c.id)
}
// Result evidence can only be created by an independent trusted reader in
// this fixture. It carries the *actual* storage boundary, not a rank or
// adapter's claimed success. A stale grant/capability or readback mismatch
// can never result in Verified.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Evidence {
    task: u64,
    resource: String,
    adapter: Capability,
    action: Action,
    digest: [u8; 32],
    bytes: usize,
    grant_epoch: u64,
    atomic: bool,
    physical_binding_ok: bool,
}
impl Evidence {
    fn from_independent_reader(
        p: &Plan,
        actual_adapter: &Capability,
        bytes: &[u8],
        atomic: bool,
        physical_binding_ok: bool,
    ) -> Self {
        Self {
            task: p.request.task,
            resource: p.request.resource.clone(),
            adapter: actual_adapter.clone(),
            action: p.request.action,
            digest: sha(bytes),
            bytes: bytes.len(),
            grant_epoch: p.grant.epoch,
            atomic,
            physical_binding_ok,
        }
    }
}
fn verify(
    p: &Plan,
    r: &Request,
    g: &Grant,
    catalog: &[Capability],
    e: &Evidence,
    cancelled: bool,
) -> Outcome {
    if !grant_valid(r, g)
        || &p.request != r
        || &p.grant != g
        || !catalog_valid(catalog)
        || !catalog.iter().any(|x| x == &p.adapter && matches(r, g, x))
        || e.task != r.task
        || e.resource != r.resource
        || e.adapter != p.adapter
        || e.action != r.action
        || e.digest != r.payload_sha
        || e.bytes != r.bytes
        || e.grant_epoch != g.epoch
        || !e.physical_binding_ok
        || (r.requirement == Guarantee::AtomicReceipt && !e.atomic)
        || (p.adapter.guarantee == Guarantee::AtomicReceipt && !e.atomic)
    {
        return Outcome::Unknown;
    }
    if cancelled {
        Outcome::StoppedAfterEffect
    } else {
        Outcome::Verified
    }
}

// The owner state is distinct from the caller's advisory plan. This
// cooperative fixture does not export a constructor for grants/tickets.
type Binding = [(u64, u64); 3];
struct Gate {
    grant: Grant,
    binding: Binding,
    consumed: bool,
}
impl Gate {
    fn new(grant: Grant, binding: Binding) -> Self {
        Self {
            grant,
            binding,
            consumed: false,
        }
    }
    fn admit_once(
        &mut self,
        p: &Plan,
        r: &Request,
        catalog: &[Capability],
        bytes: &[u8],
        cancelled: bool,
        binding: Binding,
    ) -> Result<u8, Refusal> {
        if cancelled {
            self.consumed = true;
            return Err(Refusal::Cancelled);
        }
        if binding != self.binding {
            return Err(Refusal::Stale);
        }
        if self.consumed {
            return Err(Refusal::Unknown);
        }
        let id = admit(p, r, &self.grant, catalog, bytes, cancelled)?;
        self.consumed = true; // consume before I/O, including ambiguous errors
        Ok(id)
    }
}
mod fixture;

pub use fixture::panel;
