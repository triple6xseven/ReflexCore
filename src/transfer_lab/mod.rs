//! Explicit, bounded synthetic transfer experiment. No live adapter, input
//! dispatch, existing experience-store mutation, or model admission.
mod contract;
mod evaluation;
mod fixtures;
mod model;
#[cfg(test)]
mod qualification;

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let report = evaluation::run()?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
