#![allow(dead_code)]
// Portable fixture trainer. Reads one explicit JSON file; prints decisions.
// No filesystem/game/SQLite execution, policy authority, model loading,
// external provider, persistence, or actual input dispatch.
pub mod replanning;
mod neural_runtime {
    pub(crate) mod dense;
}
mod trainer {
    mod contract;
    mod model;
    mod protocol;
    pub(crate) use protocol::run;
}
use std::{io::Read, path::Path};
const MAX_INPUT_BYTES:u64=8*1024*1024;
fn read(path:&Path)->Result<Vec<u8>,String>{
    let f=std::fs::File::open(path).map_err(|e|format!("Cannot open explicit study input: {e}"))?;
    let mut contents=vec![];
    f.take(MAX_INPUT_BYTES+1).read_to_end(&mut contents)
        .map_err(|e|format!("Unable to read study input: {e}"))?;
    if contents.len() as u64>MAX_INPUT_BYTES{return Err("Study input exceeds 8 MiB limit".into())}
    Ok(contents)
}
fn main(){
    let result=(||->Result<(),String>{
        let args:Vec<_>=std::env::args_os().skip(1).collect();
        if args.len()!=1{return Err("Usage: reflex-transfer-portable <one-storage-repair-v3-study.json>".into())}
        let input=read(Path::new(&args[0]))?;
        let report=trainer::run(&input)?;
        let bytes=serde_json::to_string_pretty(&report).map_err(|e|e.to_string())?;
        println!("{bytes}");Ok(())
    })();
    if let Err(e)=result{eprintln!("Study rejected: {e}");std::process::exit(2)}
}
