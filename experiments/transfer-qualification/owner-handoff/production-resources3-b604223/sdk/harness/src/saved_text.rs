use super::{Capability,Skill,SKILLS};
use crate::task_integrity::Fault;
use serde::Serialize;
pub(crate) const ID: &str = "artifact.verify_saved_text";
pub(super) const LIMIT: usize = 4096;
const CONTRACT: u32 = 1;
pub(super) const VERIFIER_VERSION: u32 = CONTRACT;
const DISK: &[Capability] = &[Capability::OwnedArtifact, Capability::ReopenDisk];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Adapter {
    Winforms,
    Notepad,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum TextEncoding {
    Utf8,
    BomOrUtf8,
}

#[derive(Serialize)]
pub(crate) struct Binding {
    adapter: Adapter,
    adapter_version: u32,
    contract_version: u32,
    capabilities: &'static [Capability],
    encoding: TextEncoding,
    pub(crate) background: bool,
    pub(crate) backend: &'static str,
}

pub(crate) const BINDINGS: &[Binding] = &[
    Binding {
        adapter: Adapter::Winforms,
        encoding: TextEncoding::Utf8,
        adapter_version: 1,
        contract_version: CONTRACT,
        capabilities: DISK,
        background: true,
        backend: "owned_uia_fixture",
    },
    Binding {
        adapter: Adapter::Notepad,
        encoding: TextEncoding::BomOrUtf8,
        adapter_version: 1,
        contract_version: CONTRACT,
        capabilities: DISK,
        background: false,
        backend: "owned_foreground_editor",
    },
];

fn compatible(skill: &Skill, version: u32, background: bool, binding: &Binding) -> bool {
    version == skill.version
        && binding.contract_version == CONTRACT
        && (!background || binding.background)
        && skill
            .requires
            .iter()
            .all(|cap| binding.capabilities.contains(cap))
}

pub(crate) fn bind(
    id: &str,
    version: u32,
    adapter: Adapter,
    background: bool,
) -> Result<&'static Binding, Fault> {
    let skill = SKILLS
        .iter()
        .find(|s| s.id == id && s.operation == super::Operation::VerifySavedText)
        .ok_or(Fault::PreconditionFailed)?;
    BINDINGS
        .iter()
        .find(|b| b.adapter == adapter && compatible(skill, version, background, b))
        .ok_or(Fault::PreconditionFailed)
}

