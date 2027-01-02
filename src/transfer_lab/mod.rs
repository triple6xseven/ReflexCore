//! Explicit, bounded synthetic transfer experiment. No live adapter, input
//! dispatch, existing experience-store mutation, or model admission.
mod contract;
#[cfg(any(test, feature = "owned-replay"))]
pub(crate) use contract::{Candidate, Episode, Observation, Outcome, Panel, Sample, Witness};
mod evaluation;
mod fixtures;
mod model;
mod progression;
mod progression_artifact;
mod progression_fixtures;
mod progression_gate;
mod progression_receipts;
mod selective;
mod selective_calibration;
mod selective_fixtures;
mod selective_policy;
mod risk_study;
mod risk_fixtures;
mod risk_model;
mod risk_evidence;
mod risk_calibration;
mod acquisition_fixtures;
mod acquisition_select;
mod acquisition_metrics;
mod acquisition_budget;
mod acquisition_study;
#[cfg(test)]
mod qualification;

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let report = evaluation::run()?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

pub(crate) fn run_replay() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(&evaluation::run_replay()?)?);
    Ok(())
}

pub(crate) fn run_progression() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(&progression::run()?)?);
    Ok(())
}

pub(crate) fn run_selective() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(&selective::run()?)?);
    Ok(())
}

pub(crate) fn run_risk() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(&risk_study::run()?)?);
    Ok(())
}

pub(crate) fn run_acquisition() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(&acquisition_study::run()?)?);
    Ok(())
}
