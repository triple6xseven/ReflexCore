#![allow(dead_code)]
// Audit-only wrapper. The enclosed P0 implementation files are exact Git objects.
extern crate self as reflexcore;
pub mod replanning;
mod neural_runtime {
    pub(crate) mod dense;
}
mod descriptor;
mod transfer_lab {
    mod contract;
    mod fixtures;
    mod evaluation;
    mod model;
    #[cfg(test)]
    mod qualification;
    mod audit;
    pub(crate) use audit::{report, verify_p0};
}
fn main() {
    let output= match std::env::args().nth(1).as_deref() {
        Some("--p0") => transfer_lab::verify_p0(),
        None => transfer_lab::report(),
        _ => panic!("Usage: reflex-transfer-portable [--p0]"),
    };
    println!("{}",serde_json::to_string_pretty(&output).unwrap());
}
