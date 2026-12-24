use std::{fmt,error::Error};
#[derive(Debug, Clone, Copy)]
pub(crate) enum Fault {
    Cancelled,
    CancelledUnknown,
    VerificationFailed,
    PreconditionFailed,
    EffectUnknown,
    FocusLost,
    Infrastructure,
}
impl Fault {
    pub(crate) fn outcome(self) -> &'static str {
        match self {
            Self::Cancelled | Self::CancelledUnknown => "cancelled",
            Self::EffectUnknown => "unverified",
            _ => "failed",
        }
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Cancelled => "operator_cancelled",
            Self::CancelledUnknown => "cancelled_effect_unknown",
            Self::VerificationFailed => "verification_failed",
            Self::PreconditionFailed => "precondition_failed",
            Self::EffectUnknown => "effect_unknown",
            Self::FocusLost => "focus_lost",
            Self::Infrastructure => "infrastructure_error",
        }
    }
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl Error for Fault {}

