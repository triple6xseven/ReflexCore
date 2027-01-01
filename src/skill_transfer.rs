//! Additive, fixture-scoped skill transfer interface. No queue admission,
//! live execution authority, provider calls, or legacy store migrations.
mod capsule;
mod contract;
#[cfg(all(windows, any(test, feature = "owned-replay")))]
pub(crate) use contract::{canonical_digest, sha256};
#[cfg(all(windows, any(test, feature = "owned-replay")))]
pub(crate) fn matches_record(domain: &str, body: &str, expected: &str) -> bool {
    contract::canonical_digest_bytes(domain, body.as_bytes()).is_ok_and(|hash| hash == expected)
}
mod corpus;
mod desktop;
mod evaluation;
mod fixtures;
mod gamex;
mod policy;
mod wire;

use self::{
    capsule::CapsuleV1,
    contract::{Contract, Outcome, TransferResult},
    corpus::CorpusV1,
    fixtures::{Domain, Split, TeacherPolicy},
    policy::Policy,
};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

// Corpus limit + encoded capsule + envelope. All inner limits are checked again.
const FIT_BYTES: usize = 9 * 1024 * 1024;
const MAX_GENERATED_EPISODES: u16 = 64;
const MAX_FIXTURE_CASE: u16 = 4095;
const USAGE: &str = "learning transfer contract | benchmark | fixture-corpus <source|target> <count> | validate-corpus (JSON stdin) | fit (JSON stdin) | inspect-capsule (JSON stdin) | run-fixture <source|target> <train|holdout> <case> (capsule JSON stdin) | inspect-gamex (JSON stdin) | inspect-desktop (JSON stdin)";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FitRequest {
    schema: String,
    parent: Option<CapsuleV1>,
    corpus: CorpusV1,
}

fn fit_json(input: impl Read) -> TransferResult<CapsuleV1> {
    let mut bytes = Vec::new();
    input
        .take(FIT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > FIT_BYTES {
        return Err("oversized transfer fit request".into());
    }
    let request: FitRequest = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    drop(bytes); // Release wire storage before canonical encoding.
    if request.schema != "reflexcore.transfer.fit.v1" {
        return Err("unsupported fit request schema".into());
    }
    // FitInput binds validation to the immutable corpus digest; the parent
    // is independently loaded and validated by fit_checked. Do not validate
    // either envelope twice or expose the unvalidated decoded request.
    policy::fit(request.parent.as_ref(), &request.corpus)
}

fn domain(value: &str) -> TransferResult<Domain> {
    match value {
        "source" => Ok(Domain::Source),
        "target" => Ok(Domain::Target),
        _ => Err("unsupported fixture domain".into()),
    }
}
fn split(value: &str) -> TransferResult<Split> {
    match value {
        "train" => Ok(Split::Train),
        "holdout" => Ok(Split::Holdout),
        _ => Err("unsupported fixture split".into()),
    }
}
fn number(value: &str, max: u16) -> TransferResult<u16> {
    let n: u16 = value
        .parse()
        .map_err(|_| "invalid fixture number".to_owned())?;
    if n > max {
        return Err("fixture number exceeds limit".into());
    }
    Ok(n)
}

fn print<T: Serialize>(value: &T) -> crate::Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

pub(crate) fn run(args: &[String]) -> crate::Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["contract"] => {
            let contract = Contract::pending();
            print(
                &serde_json::json!({"schema":"reflexcore.transfer.contract-report.v1","contract":contract,"contract_sha256":contract.digest()?,"active_in_core":false}),
            )
        }
        ["benchmark"] => print(&evaluation::benchmark()?),
        ["fixture-corpus", env, count] => {
            let count = number(count, MAX_GENERATED_EPISODES)?;
            if count == 0 {
                return Err("fixture count must be positive".into());
            }
            let env = domain(env)?;
            let mut episodes = Vec::with_capacity(count as usize);
            let teacher = TeacherPolicy;
            for i in 0..count {
                episodes.push(fixtures::run_episode(env, Split::Train, i, &teacher)?);
            }
            print(&CorpusV1::new(episodes)?)
        }
        ["validate-corpus"] => {
            let (corpus, digest) = CorpusV1::read_json_and_digest(io::stdin().lock())?;
            let confirmed = corpus
                .episodes
                .iter()
                .filter(|e| e.terminal == Outcome::Confirmed)
                .count();
            let mismatch = corpus
                .episodes
                .iter()
                .filter(|e| e.terminal == Outcome::Mismatch)
                .count();
            let interrupted = corpus
                .episodes
                .iter()
                .filter(|e| e.interventions > 0)
                .count();
            print(
                &serde_json::json!({"schema":"reflexcore.transfer.corpus-report.v1","state":"validated_structure","corpus_sha256":digest,"episodes":corpus.episodes.len(),"confirmed":confirmed,"mismatch":mismatch,"other":corpus.episodes.len()-confirmed-mismatch,"with_interventions":interrupted,"live_evidence":false}),
            )
        }
        ["fit"] => print(&fit_json(io::stdin().lock())?),
        ["inspect-capsule"] => {
            let capsule = CapsuleV1::read_json(io::stdin().lock())?;
            let validated_backend = policy::load(&capsule)?;
            // Every backend binds its revision to the validated input envelope.
            // Use that exact digest rather than encoding and hashing it again.
            let revision = validated_backend.revision();
            print(
                &serde_json::json!({"schema":"reflexcore.transfer.capsule-report.v1","state":"candidate","capsule_sha256":revision,"contract":capsule.contract,"backend":capsule.backend,"backend_version":capsule.backend_version,"parent_sha256":capsule.parent_sha256,"corpus_sha256":capsule.corpus_sha256,"artifact_sha256":capsule.artifact_sha256,"artifact_bytes":capsule.artifact.len(),"active_in_core":false}),
            )
        }
        ["run-fixture", env, mode, case] => {
            let capsule = CapsuleV1::read_json(io::stdin().lock())?;
            let policy = policy::load(&capsule)?;
            print(&fixtures::run_episode(
                domain(env)?,
                split(mode)?,
                number(case, MAX_FIXTURE_CASE)?,
                &policy,
            )?)
        }
        ["inspect-gamex"] => print(&gamex::inspect(io::stdin().lock())?),
        ["inspect-desktop"] => print(&desktop::inspect(io::stdin().lock())?),
        _ => Err(USAGE.into()),
    }
}
