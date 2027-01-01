use serde::Serialize;
pub(crate) mod admission;
pub(crate) mod composition;
pub(crate) mod discovery;
pub(crate) mod replay;
pub(crate) mod saved_text;
pub(crate) mod semantic;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Capability {
    ObserveMotion,
    ProbeMotion,
    ApplyBoundedPulse,
    OwnedGoldsrcPractice,
    OwnedArtifact,
    ReopenDisk,
    SelectedFilesystemScope,
    SelectedShelfImage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Operation {
    Probe,
    FixedPulse,
    CalibratedPulse,
    GoldsrcPulse,
    VerifySavedText,
    FindEmpty,
    FindDuplicateContent,
    FindLargest,
    PreviewShelfPng,
    SearchFilesystemSnapshot,
    InspectFilesystemEntry,
    SummarizeFilesystemStorage,
}

#[derive(Serialize)]
pub(crate) struct Skill {
    pub id: &'static str,
    pub version: u32,
    category: &'static str,
    from: &'static str,
    to: &'static str,
    requires: &'static [Capability],
    inputs: &'static [&'static str],
    pub(crate) effect: &'static str,
    pub(crate) verifier: &'static str,
    cost: u32,
    pub operation: Operation,
}

pub(crate) const GOLDSRC_PULSE_ID: &str = "cs16.advance";

impl Skill {
    pub(crate) fn catalog_entry(&self) -> serde_json::Value {
        let mut entry = serde_json::json!(self);
        if self.operation == Operation::VerifySavedText {
            entry["description"] = "Verify the exact text saved by the requested editor".into();
            entry["status"] = "executable".into();
            entry["domain"] = "artifact".into();
            entry["contract_version"] = 1.into();
            entry["bindings"] = serde_json::json!(saved_text::BINDINGS);
            entry["output"] = "reflexcore.skill.evidence.v1".into();
            entry["permission"] = "read_owned_output".into();
            entry["max_bytes"] = saved_text::LIMIT.into();
        } else if self.category == "filesystem" {
            entry["description"] = self.effect.into();
            entry["status"] = "experimental_read_only".into();
            entry["domain"] = "filesystem".into();
            entry["contract_version"] = self.version.into();
            entry["permission"] = "read_selected_index_scope".into();
            entry["output"] = "reflexcore.files.snapshot.v1".into();
        } else if self.operation == Operation::PreviewShelfPng {
            entry["description"] = self.effect.into();
            entry["status"] = "studio_preview_only".into();
            entry["domain"] = "shelf".into();
            entry["contract_version"] = self.version.into();
            entry["permission"] = "review_selected_shelf_image".into();
            entry["output"] = "reflexcore.selection.preview.v1".into();
            if let Some(contract) = semantic::describe(self) {
                entry["semantic"] = contract;
            }
        } else if folder_skill(self.operation).is_some() {
            entry["description"] = self.effect.into();
            entry["status"] = "experimental_read_only".into();
            entry["domain"] = "folder".into();
            entry["contract_version"] = self.version.into();
            entry["permission"] = "read_selected_folder".into();
            entry["output"] = "reflexcore.folder.inspection.v1".into();
            if let Some(contract) = semantic::describe(self) {
                entry["semantic"] = contract;
            }
        } else {
            entry["status"] = "experimental_lab".into();
            entry["domain"] = if self.operation == Operation::GoldsrcPulse {
                "goldsrc"
            } else {
                "motion"
            }
            .into();
        }
        entry
    }
}

const fn folder_inspection(
    id: &'static str,
    effect: &'static str,
    verifier: &'static str,
    operation: Operation,
) -> Skill {
    Skill {
        id,
        version: 1,
        category: "artifact",
        from: "user_selected_local_folder",
        to: "verified_folder_observation",
        requires: &[Capability::OwnedArtifact, Capability::ReopenDisk],
        inputs: &["pinned_direct_file_inventory"],
        effect,
        verifier,
        cost: 1,
        operation,
    }
}

pub(crate) fn folder_skill(operation: Operation) -> Option<&'static Skill> {
    SKILLS
        .iter()
        .find(|skill| skill.operation == operation && skill.category == "artifact")
}

const fn filesystem(
    id: &'static str,
    operation: Operation,
    inputs: &'static [&'static str],
    effect: &'static str,
    verifier: &'static str,
) -> Skill {
    Skill {
        id,
        version: 1,
        category: "filesystem",
        from: "user_selected_filesystem_snapshot",
        to: "bounded_filesystem_observation",
        requires: &[Capability::SelectedFilesystemScope],
        inputs,
        effect,
        verifier,
        cost: 1,
        operation,
    }
}

pub(crate) const SKILLS: &[Skill] = &[
    filesystem(
        "filesystem.search",
        Operation::SearchFilesystemSnapshot,
        &["scope", "generation", "filters", "page"],
        "Search a bounded page in one stored snapshot",
        "sqlite_read_transaction_generation_v1",
    ),
    filesystem(
        "filesystem.inspect_metadata",
        Operation::InspectFilesystemEntry,
        &["scope", "generation", "id"],
        "Read current attributes for an exact indexed file",
        "pinned_entry_identity_and_metadata_v1",
    ),
    filesystem(
        "filesystem.summarize_storage",
        Operation::SummarizeFilesystemStorage,
        &["scope"],
        "Summarize indexed logical sizes and independently query volume capacity",
        "sqlite_read_transaction_and_volume_readback_v1",
    ),
    folder_inspection(
        "folder.find_empty",
        "List files with zero bytes",
        "pinned_file_length_v1",
        Operation::FindEmpty,
    ),
    folder_inspection(
        "folder.find_duplicate_content",
        "Group byte-identical nonempty files",
        "bounded_pinned_byte_equality_v1",
        Operation::FindDuplicateContent,
    ),
    folder_inspection(
        "folder.find_largest",
        "List every file tied for largest",
        "pinned_file_size_maximum_v1",
        Operation::FindLargest,
    ),
    Skill {
        id: "shelf.preview_webp_png",
        version: 1,
        category: "shelf",
        from: "selected_webp_and_output_folder",
        to: "reviewable_png_destination",
        requires: &[Capability::SelectedShelfImage, Capability::ReopenDisk],
        inputs: &["shelf_collection_item_revision", "selected_output_folder"],
        effect: "Preview the PNG destination for one Shelf WebP in Reflex Batch",
        verifier: "shelf_webp_png_destination_v1",
        cost: 1,
        operation: Operation::PreviewShelfPng,
    },
    Skill {
        id: saved_text::ID,
        version: 1,
        category: "universal",
        from: "save_issued",
        to: "saved_text_confirmed",
        requires: &[Capability::OwnedArtifact, Capability::ReopenDisk],
        inputs: &["owned_saved_file", "expected_text"],
        effect: "saved_text_equals_expected",
        verifier: "bounded_ordinal_disk_readback_v1",
        cost: 1,
        operation: Operation::VerifySavedText,
    },
    Skill {
        id: "motion.probe",
        version: 1,
        category: "universal",
        from: "start",
        to: "calibrated",
        requires: &[Capability::ObserveMotion, Capability::ProbeMotion],
        inputs: &["bounded_probe"],
        effect: "measured_progress",
        verifier: "finite_positive_probe_readback",
        cost: 1,
        operation: Operation::Probe,
    },
    Skill {
        id: "motion.fixed",
        version: 1,
        category: "universal",
        from: "start",
        to: "arrived",
        requires: &[Capability::ObserveMotion, Capability::ApplyBoundedPulse],
        inputs: &["remaining_distance"],
        effect: "target_reached",
        verifier: "settled_position_in_tolerance",
        cost: 50,
        operation: Operation::FixedPulse,
    },
    Skill {
        id: "motion.calibrated",
        version: 1,
        category: "universal",
        from: "calibrated",
        to: "arrived",
        requires: &[Capability::ObserveMotion, Capability::ApplyBoundedPulse],
        inputs: &[
            "remaining_distance",
            "measured_progress",
            "observation_delay",
        ],
        effect: "target_reached",
        verifier: "settled_position_in_tolerance",
        cost: 10,
        operation: Operation::CalibratedPulse,
    },
    Skill {
        id: GOLDSRC_PULSE_ID,
        version: 1,
        category: "environment",
        from: "goldsrc_ready",
        to: "goldsrc_motion_observed",
        requires: &[
            Capability::OwnedGoldsrcPractice,
            Capability::ApplyBoundedPulse,
        ],
        inputs: &["forward_pulse_ms"],
        effect: "horizontal_displacement",
        verifier: "fresh_owned_actor_readback",
        cost: 10,
        operation: Operation::GoldsrcPulse,
    },
];

pub(crate) fn plan(
    capabilities: &[Capability],
    allow_calibration: bool,
) -> Result<Vec<&'static Skill>, Box<dyn std::error::Error>> {
    let eligible: Vec<_> = SKILLS
        .iter()
        .filter(|skill| {
            (allow_calibration || skill.operation == Operation::FixedPulse)
                && skill
                    .requires
                    .iter()
                    .all(|required| capabilities.contains(required))
        })
        .collect();
    let edges: Vec<_> = eligible
        .iter()
        .map(|s| (s.id, s.from, s.to, s.cost))
        .collect();
    let path = crate::agent::plan_edges("start", "arrived", &edges)?;
    Ok(path.into_iter().map(|i| eligible[i]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_capable_skills_and_refuses_missing_actuator() {
        let limited = [Capability::ObserveMotion, Capability::ApplyBoundedPulse];
        assert_eq!(
            plan(&limited, true).unwrap()[0].operation,
            Operation::FixedPulse
        );
        let full = [limited[0], limited[1], Capability::ProbeMotion];
        let choices: Vec<_> = plan(&full, true)
            .unwrap()
            .iter()
            .map(|s| s.operation)
            .collect();
        assert_eq!(choices, [Operation::Probe, Operation::CalibratedPulse]);
        assert!(plan(&[Capability::ObserveMotion], true).is_err());
    }
}
