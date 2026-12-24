use std::{env,fs,path::PathBuf};
fn main() {
    let dir=PathBuf::from(env::var_os("QUAL_SOURCES").expect("Use qualify.sh"));
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for name in ["before.rs","after.rs","privacy_in.rs"] {
        let path=dir.join(name);println!("cargo:rerun-if-changed={}",path.display());
        let src=fs::read_to_string(path).unwrap();
        // Make inner documentation comments legal inside include!, not a code edit.
        fs::write(out.join(name),if name=="privacy_in.rs"{src.replace("//!","//")}else{src}).unwrap();
    }
    println!("cargo:rerun-if-env-changed=QUAL_SOURCES");
}
