//! Deliberately separate from the shipping CLI. No implicit search for local
//! test data. Open only explicit, digest-pinned files, then consume the run
//! before fitting. A failed or negative comparison cannot be retried in place.
use super::{admit_owned, bytes, fit, sha256, OwnedPins};
use serde::Deserialize;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pins {
    manifest_sha256: String,
    acquisition_sha256: String,
    collector_sha256: String,
    studio_sha256: String,
    forms_sha256: String,
    wpf_sha256: String,
}

fn path(name: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(format!("REFLEX_DESKTOP_STUDY_{name}")).expect(name));
    assert!(path.is_absolute(), "use absolute paths for study inputs");
    path
}

#[test]
#[ignore = "one explicit frozen local Windows panel, all 160 attempts required"]
fn pinned_owned_desktop_panel() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = path("MANIFEST");
    let base = manifest.parent().unwrap();
    let report = path("REPORT");
    let pins: Pins = serde_json::from_slice(&bytes(File::open(path("PINS"))?, 4096)?)?;
    let freeze = bytes(File::open(base.join("freeze.json"))?, 32768)?;
    let frozen = sha256(&freeze);
    assert_eq!(frozen, std::env::var("REFLEX_DESKTOP_STUDY_FREEZE_SHA256")?);
    let freeze: serde_json::Value = serde_json::from_slice(&freeze)?;
    assert_eq!(freeze["schema"], "reflexcore.desktop-export.freeze.v1");
    assert_eq!(
        freeze["protocol"],
        "reflexcore.desktop.admitted-table.cadence.v2"
    );
    assert_eq!(freeze["manifest_sha256"], pins.manifest_sha256);
    // Compare the sources compiled into this exact test against the plan
    // retained BEFORE learning. Never open a path taken from the plan.
    let sources = freeze["research_sources"]
        .as_object()
        .ok_or("missing sources")?;
    macro_rules! pinned {
        ($($p:literal),+ $(,)?) => {{
            assert_eq!(sources.len(), [$($p),+].len());
            $(assert_eq!(sources[$p], sha256(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $p))), "study source changed: {}", $p);)+
        }};
    }
    pinned!(
        "tests/replay_export/New-Panel.ps1",
        "src/skill_transfer/desktop.rs",
        "src/skill_transfer/desktop/admission.rs",
        "src/skill_transfer/desktop/fit.rs",
        "src/skill_transfer/desktop/fit/cadence.rs",
        "ui/ReplayPublication.cs",
        "ui/ReplayEvidence.cs",
        "ui/ReplayCheckpoint.cs",
        "ui/ReplayExport.cs",
        "tests/replay_export/fixtures/FixtureSession.cs",
        "tests/replay_export/Measure-Panel.ps1",
        "tasks/Test-InteractiveReplayExport.ps1",
        "src/skill_transfer/desktop/study_test.rs",
        "src/skill_transfer/contract.rs",
        "src/skill_transfer/policy.rs",
        "src/skill_transfer/corpus.rs",
        "src/skill_transfer/capsule.rs",
        "src/skill_transfer/wire.rs",
        "tests/replay_export/ReplayStudy.cs",
        "tests/replay_export/ReplayAssessment.cs",
    );
    let panel = admit_owned(
        File::open(&manifest)?,
        File::open(path("ACQUISITION"))?,
        &OwnedPins {
            manifest_sha256: &pins.manifest_sha256,
            acquisition_sha256: &pins.acquisition_sha256,
            collector_sha256: &pins.collector_sha256,
            studio_sha256: &pins.studio_sha256,
            forms_sha256: &pins.forms_sha256,
            wpf_sha256: &pins.wpf_sha256,
        },
    )?;
    let marker = base.join("desktop-study.started.json");
    assert!(!marker.exists() && !report.exists());
    let mut output = File::create_new(report)?;
    let mut started = File::create_new(marker)?;
    serde_json::to_writer(
        &mut started,
        &serde_json::json!({
            "freeze_sha256": frozen,
            "acquisition_sha256": pins.acquisition_sha256
        }),
    )?;
    started.sync_all()?;
    let study = serde_json::to_vec(&fit::study(&panel)?)?;
    output.write_all(&study)?;
    output.sync_all()?;
    println!("Desktop study SHA256 {}", sha256(&study));
    Ok(())
}
