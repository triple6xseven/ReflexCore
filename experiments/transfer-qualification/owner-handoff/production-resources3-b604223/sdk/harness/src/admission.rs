use super::{discovery,saved_text,Skill};
use crate::Result;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest,Sha256};
use std::collections::BTreeMap;
#[cfg(feature="digest-count")] use std::cell::Cell;
#[cfg(feature="digest-count")] thread_local!{static COUNT:Cell<Option<usize>>=const{Cell::new(None)};}
pub(super) fn original_fingerprint(value: &impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(value)?)))
}


pub(super) fn fingerprint(value:&impl Serialize)->Result<String>{
    #[cfg(feature="digest-count")]
    COUNT.with(|c|if let Some(n)=c.get(){c.set(Some(n+1))});
    original_fingerprint(value)
}
pub(crate) fn normalize_lines(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .copied()
        .enumerate()
        .filter(|(index, byte)| *byte != b'\r' || bytes.get(index + 1) != Some(&b'\n'))
        .map(|(_, byte)| byte)
        .collect()
}

fn contract(skill: &Skill, binding: &saved_text::Binding) -> Value {
    let mut manifest = discovery::candidate(skill, binding, Value::Null);
    let fields = manifest.as_object_mut().expect("candidate object");
    for name in [
        "observation_metrics",
        "effect_verification",
        "status",
        "model_calls",
    ] {
        fields.remove(name);
    }
    manifest["verifier_version"] = saved_text::VERIFIER_VERSION.into();
    manifest["scope"] = "owned_fixture_only".into();
    manifest
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn current_binding() -> Result<(&'static Skill, &'static saved_text::Binding)> {
    let skill = super::SKILLS
        .iter()
        .find(|skill| skill.id == saved_text::ID)
        .ok_or("Missing admitted fixture operation")?;
    let binding = saved_text::bind(skill.id, skill.version, saved_text::Adapter::Winforms, true)?;
    Ok((skill, binding))
}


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
