#![allow(dead_code)]
extern crate self as reflexcore;
pub mod replanning;
mod neural_runtime {
    pub(crate) mod dense;
}
mod transfer_lab {
    mod contract;
    mod model;
    mod fixtures;
    mod evaluation;
    #[cfg(test)]
    mod qualification;
    mod versioned;
    mod study_fixture;
    mod study;
    mod retention_fixture;
    mod retention;
    mod control_fixture;
    mod compute_control;
    pub(crate) use compute_control::run;
    pub(crate) use evaluation::run as p0;
}
fn main(){
    let result=match std::env::args().nth(1).as_deref(){
        None=>transfer_lab::run(),
        Some("--p0")=>transfer_lab::p0(),
        _=>Err("Usage: reflex-transfer-portable [--p0]".into())
    }.expect("study result");
    println!("{}",serde_json::to_string_pretty(&result).unwrap())
}
