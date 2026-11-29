use super::{saved_text, task_integrity, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Profile {
    VerifiedMatch,
    VerifiedMatchWithNegativeControl,
}

impl Profile {
    pub(super) fn trials(self) -> u8 {
        match self {
            Self::VerifiedMatch => 1,
            Self::VerifiedMatchWithNegativeControl => 2,
        }
    }

    pub(super) fn outputs(self) -> &'static [&'static str] {
        match self {
            Self::VerifiedMatch => &["match:reflexcore.skill.evidence.v1"],
            Self::VerifiedMatchWithNegativeControl => &[
                "match:reflexcore.skill.evidence.v1",
                "negative_control:reflexcore.skill.evidence.v1",
            ],
        }
    }
}

pub(super) fn run<'a>(
    profile: Profile,
    binding: &saved_text::Binding,
    run: &'a str,
    negative_control: &mut Option<saved_text::Evidence<'a>>,
) -> Result<saved_text::Evidence<'a>> {
    if profile == Profile::VerifiedMatchWithNegativeControl {
        let matching_id = task_integrity::run_id();
        let mismatching_id = task_integrity::run_id();
        let (matching, mismatching) =
            crate::flow::qualify_discovery_fixture(binding, run, &matching_id, &mismatching_id)?;
        if !mismatching.matches_qualification(run, false) {
            return Err(task_integrity::Fault::EffectUnknown.into());
        }
        *negative_control = Some(mismatching);
        return Ok(matching);
    }
    crate::flow::verify_admitted_fixture(binding, run)
}
