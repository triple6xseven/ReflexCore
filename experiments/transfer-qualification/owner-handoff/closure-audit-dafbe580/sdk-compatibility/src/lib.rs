#![allow(dead_code)]
use serde::{Serialize,Deserialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
enum Capability { Read, Verify, Publish }
struct NativeSkill {
    id:&'static str,version:u32,verifier:&'static str,requires:Vec<Capability>
}
mod skill_registry {
    use super::{NativeSkill,Capability};
    pub(crate) static SKILLS: std::sync::LazyLock<Vec<NativeSkill>>=std::sync::LazyLock::new(||vec![NativeSkill{id:"artifact.verify_saved_text",version:1,verifier:"disk_readback",requires:vec![Capability::Read,Capability::Verify]}]);
}
mod audit {
    use super::{NativeSkill,Serialize};
    use serde_json::{Value,json};
    use sha2::{Digest,Sha256};
    pub(crate) type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
    pub(crate) mod saved_text {
        use serde::{Serialize,Deserialize};
        #[derive(Copy,Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum Adapter { Winforms, Notepad }
        #[derive(Serialize)]
        pub struct Binding {pub adapter:Adapter,pub adapter_version:u32,pub contract_version:u32,pub backend:&'static str}
        pub const LIMIT:usize=4096;
        pub const VERIFIER_VERSION:u32=1;
        pub struct Evidence<'a>{pub run:&'a str,pub matching:bool}
        impl<'a> Evidence<'a>{
            pub fn matches_qualification(&self,run:&str,matching:bool)->bool{self.run==run && self.matching==matching}
        }
    }
    mod task_integrity {
        #[derive(Debug)]
        pub enum Fault{EffectUnknown}
        impl std::fmt::Display for Fault{
            fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("effect_unknown")}
        }
        impl std::error::Error for Fault{}
        pub fn run_id()->String{"generated-trial-id".into()}
    }
    use saved_text::{Binding,Adapter};
    static BINDING:Binding=Binding{adapter:Adapter::Winforms,adapter_version:1,contract_version:1,backend:"uia"};
    fn current_binding()->Result<(&'static NativeSkill,&'static Binding)>{Ok((&crate::skill_registry::SKILLS[0],&BINDING))}
    fn contract(skill:&NativeSkill,binding:&Binding)->Value{
        json!({"operation":skill.id,"version":skill.version,"binding":binding})
    }
    fn hex(value:&str,len:usize)->bool{value.len()==len && value.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
    fn fingerprint(v:&impl Serialize)->Result<String>{Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(v)?)))}
    fn normalize_lines(bytes:&[u8])->Vec<u8>{bytes.iter().copied().enumerate().filter(|(i,b)| *b!=b'\r'||bytes.get(i+1)!=Some(&b'\n')).map(|(_,b)|b).collect()}
    fn compatible_runtime()->&'static str{"fixed-external-runtime-key"}
    #[derive(Copy,Clone,Debug,PartialEq,Eq)]
    enum State{Admitted,Revoked,Stale,Incompatible,Rejected}
    struct Proposal{contract_sha256:String}
    struct Entry{state:State,proposal:Proposal,compatible:bool}
    impl Entry{fn current(&self)->Result<bool>{Ok(self.compatible)}}
    #[path = "sdk.rs"] pub mod sdk;
}
mod flow {
    // All native calls are inert. The fixtures test only SDK validation/routing
    // and how the effect module handles a known negative witness.
    use crate::audit::saved_text::{Binding,Evidence};
    use crate::audit::Result;
    use std::cell::Cell;
    thread_local!{pub static CALLS:Cell<usize>=Cell::new(0);pub static BAD_NEGATIVE:Cell<bool>=Cell::new(false);}
    pub(crate) fn qualify_discovery_fixture<'a>(_:&Binding,run:&'a str,_:&str,_:&str)->Result<(Evidence<'a>,Evidence<'a>)>{
        CALLS.with(|c|c.set(c.get()+2));
        Ok((Evidence{run,matching:true},Evidence{run,matching:BAD_NEGATIVE.with(Cell::get)}))
    }
    pub(crate) fn verify_admitted_fixture<'a>(_:&Binding,run:&'a str)->Result<Evidence<'a>>{
        CALLS.with(|c|c.set(c.get()+1));
        Ok(Evidence{run,matching:true})
    }
}
