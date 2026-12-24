use serde::{Deserialize,Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ValuePredicate {
    pub(crate) automation_id: String,
    pub(crate) equals: String,
}


// Test double only at the native pinned-input result boundary. The original
// Memory::apply and SQLite read/write SQL execute unchanged.
#[derive(Clone)]
pub(crate) enum KnownPin { Verified([u8;32]), Unverified, Error }
pub(crate) struct Prepared(Option<[u8;32]>);
impl Prepared{pub(crate) fn fingerprint(&self)->Option<&[u8]>{self.0.as_ref().map(|v|v.as_slice())}}
#[derive(Default)]
pub(crate) struct Inputs{pub(crate) entries:std::collections::BTreeMap<String,KnownPin>,pub(crate) calls:Vec<String>}
impl Inputs {pub(crate) fn pin(&mut self,path:&str)->crate::Result<Prepared>{
    self.calls.push(path.to_owned());
    match self.entries.get(path){
        Some(KnownPin::Verified(v))=>Ok(Prepared(Some(*v))),
        Some(KnownPin::Unverified)=>Ok(Prepared(None)),
        _=>Err("owned fixture pin failed".into()),
    }
}}
