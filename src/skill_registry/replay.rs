//! Owned Replay search exercises. No registry entry here can dispatch UI input.
use serde_json::{json, Value};

#[cfg(any(test, feature = "owned-replay"))]
mod decision;
#[cfg(any(test, feature = "owned-replay"))]
mod experience;
#[cfg(any(test, feature = "owned-replay"))]
mod history;
#[cfg(any(test, feature = "owned-replay"))]
mod ledger;
#[cfg(any(test, feature = "owned-replay"))]
mod owner;
#[cfg(any(test, feature = "owned-replay"))]
mod registry;
#[cfg(test)]
mod tests;

pub(crate) fn catalog() -> Value {
    json!({
        "schema":"reflexcore.registry.replay.v1",
        "scope":"owned_search_options",
        "available":cfg!(feature="owned-replay") && option_env!("REFLEX_REPLAY_KIT_SHA256").is_some(),
        "operations":["match_case_on","whole_word_on"],
        "default_training":false,
        "admission":"preview_only_after_target_and_source_retention",
        "retained_lessons":"learning registry replay <library>",
        "execution_authority":false
    })
}

pub(crate) fn run(args: &[&str]) -> crate::Result<()> {
    if args.is_empty() {
        println!("{}", catalog());
        return Ok(());
    }
    #[cfg(any(test, feature = "owned-replay"))]
    if cfg!(feature = "owned-replay") {
        return owner::run(args);
    }
    Err("Replay qualification requires a separately built owned Windows exercise".into())
}
