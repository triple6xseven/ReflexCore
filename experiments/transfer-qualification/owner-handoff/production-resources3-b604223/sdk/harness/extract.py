"""Portable exact-source SDK parse/resolve/contract validator.

Only data, hash functions and pure validation extracted. No review/approval,
live adapter, filesystem open, execution or game code is included.
"""
import argparse,hashlib,pathlib,re
P=pathlib.Path
def cut(s,a,b):
    if s.count(a)!=1:raise ValueError(f'nonunique start {a}')
    i=s.index(a);j=s.index(b,i)
    return s[i:j]
def digest(b):return hashlib.sha256(b).hexdigest()
WRAPPER='''
pub(super) fn parse_only(bytes:&[u8])->Result<usize>{
    let parsed=parse(bytes)?;
    std::hint::black_box(&parsed);
    Ok(parsed.len())
}
pub(super) fn report(bytes:&[u8])->Result<(Value,BTreeMap<String,String>)>{
    let parsed=parse(bytes)?;
    let mut digests=BTreeMap::new();
    for (id,contract) in &parsed {
        assert!(contract.check_record(&contract.key())?);
        assert!(Resolved::is_current(&serde_json::to_value(contract)?)?);
        digests.insert(id.clone(),contract.digest()?);
    }
    Ok((serde_json::to_value(parsed)?,digests))
}
'''
def sdk(s,profile):
    body=cut(s,'pub(super) const DDL:', 'fn read(path:')
    return '''use super::{contract,current_binding,fingerprint,hex,saved_text,Result};
use crate::skill_registry::Capability;
use serde::{Deserialize,Serialize};
use serde_json::Value;
use sha2::{Digest,Sha256};
use std::collections::{BTreeMap,BTreeSet};
mod effect {
use serde::{Deserialize,Serialize};
'''+profile+''' }
use effect::Profile;
'''+body+WRAPPER
if __name__=='__main__':
    p=argparse.ArgumentParser()
    for flag in ('base','candidate','root','out'):p.add_argument('--'+flag,type=P,required=True)
    a=p.parse_args()
    root=a.root/'src';out=a.out
    out.mkdir(parents=True,exist_ok=True);(out/'sdk').mkdir(exist_ok=True)
    files={}
    effects=root/'skill_registry/sdk/effect.rs'
    raw=effects.read_bytes();(out/'sdk/effect.rs').write_bytes(raw)
    profile=cut(raw.decode(),'#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]','pub(super) fn run')
    files['sdk/effect.rs']=digest(raw)
    for name,file in [('before',a.base),('after',a.candidate)]:
        src=sdk(file.read_text(),profile)
        target=out/f'{name}.rs';target.write_text(src)
        print(name,digest(file.read_bytes()),digest(target.read_bytes()))
    registry=(root/'skill_registry.rs').read_text()
    types=cut(registry,'#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]','impl Skill {')
    metadata=cut(registry,'const fn folder_inspection(', 'pub(crate) fn plan(')
    registry_src='''use serde::Serialize;
#[path="saved_text.rs"] pub(crate) mod saved_text;
#[path="discovery.rs"] mod discovery;
#[path="admission.rs"] pub(crate) mod admission;
'''+types+metadata
    (out/'skill_registry.rs').write_text(registry_src)
    saved=(root/'skill_registry/saved_text.rs').read_text()
    (out/'saved_text.rs').write_text('''use super::{Capability,Skill,SKILLS};
use crate::task_integrity::Fault;
use serde::Serialize;
'''+cut(saved,'pub(crate) const ID:', 'pub(crate) fn describe_binding('))
    discovery=(root/'skill_registry/discovery.rs').read_text()
    (out/'discovery.rs').write_text('''use super::{saved_text,Skill};
use serde::Serialize;
'''+cut(discovery,'pub(super) const FIXTURE:', '#[derive(Deserialize)]')+
        cut(discovery,'#[derive(Serialize)]\n#[serde(rename_all = "snake_case")]\nenum InputPort','fn validate(')+
        cut(discovery,'pub(super) fn candidate(', '#[derive(Serialize)]\npub(super) struct Qualification'))
    fault=(root/'task_integrity.rs').read_text()
    (out/'task_integrity.rs').write_text('use std::{fmt,error::Error};\n'+cut(fault,'#[derive(Debug, Clone, Copy)]\npub(crate) enum Fault','pub(crate) fn run_id('))
    admission=(root/'skill_registry/admission.rs').read_text()
    # The source body is exact; only name changed for a harness counter wrapper.
    fingerprint=cut(admission,'pub(super) fn fingerprint(', '// All inputs').replace('fn fingerprint(', 'fn original_fingerprint(',1)
    admission_src='''use super::{discovery,saved_text,Skill};
use crate::Result;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest,Sha256};
use std::collections::BTreeMap;
#[cfg(feature="digest-count")] use std::cell::Cell;
#[cfg(feature="digest-count")] thread_local!{static COUNT:Cell<Option<usize>>=const{Cell::new(None)};}
'''+fingerprint+'''
pub(super) fn fingerprint(value:&impl Serialize)->Result<String>{
    #[cfg(feature="digest-count")]
    COUNT.with(|c|if let Some(n)=c.get(){c.set(Some(n+1))});
    original_fingerprint(value)
}
'''+cut(admission,'pub(crate) fn normalize_lines(', 'pub(crate) fn trusted_fixture(')+cut(admission,'fn contract(', '#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]\n#[serde(rename_all = "snake_case")]\nenum State')+cut(admission,'fn hex(', 'impl Entry {')+'''
#[path="before.rs"] mod before;
#[path="after.rs"] mod after;
pub(crate) fn run(optimized:bool,bytes:&[u8])->Result<usize>{if optimized{after::parse_only(bytes)}else{before::parse_only(bytes)}}
pub(crate) fn report(optimized:bool,bytes:&[u8])->Result<(Value,BTreeMap<String,String>)>{if optimized{after::report(bytes)}else{before::report(bytes)}}
#[cfg(feature="digest-count")]
pub(crate) fn count(optimized:bool,bytes:&[u8])->Result<(usize,usize)>{
    COUNT.with(|c|c.set(Some(0)));
    let result=run(optimized,bytes);
    let n=COUNT.with(|c|c.replace(None).unwrap());
    result.map(|number|(number,n))
}
'''
    (out/'admission.rs').write_text(admission_src)
    for name in ['skill_registry.rs','saved_text.rs','discovery.rs','task_integrity.rs','admission.rs']:
        print(name,digest((out/name).read_bytes()))
    print('sdk/effect.rs',digest(raw))
