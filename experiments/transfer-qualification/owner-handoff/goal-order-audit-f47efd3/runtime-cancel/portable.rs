use std::{fmt,error::Error};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
mod task_integrity {
    use super::*;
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

pub(crate) fn fault_of<T>(result: &Result<T>) -> Option<Fault> {
    result.as_ref().err().map(|error| {
        error.downcast_ref::<Fault>().copied().unwrap_or(Fault::Infrastructure)
    })
}

}
use task_integrity::Fault;
fn verify_postcondition(observed: Result<bool>) -> Result<()> {
    match observed {
        Ok(true) => Ok(()),
        Ok(false) => Err(Fault::VerificationFailed.into()),
        Err(error)
            if matches!(
                error.downcast_ref::<Fault>(),
                Some(Fault::Cancelled | Fault::CancelledUnknown)
            ) =>
        {
            Err(Fault::CancelledUnknown.into())
        }
        Err(_) => Err(Fault::EffectUnknown.into()),
    }
}


#[cfg(test)] mod tests {
 use super::*;
    #[test]
    fn postcondition_worker_cancellation_keeps_cancelled_unknown_effect() {
        for cancelled in [Fault::Cancelled, Fault::CancelledUnknown] {
            let result = verify_postcondition(Err(cancelled.into()));
            let fault = task_integrity::fault_of(&result).unwrap();
            assert!(
                matches!(fault, Fault::CancelledUnknown),
                "postcondition fault = {fault:?}"
            );
            assert_eq!(fault.outcome(), "cancelled");
            assert_eq!(fault.code(), "cancelled_effect_unknown");
        }
        assert!(verify_postcondition(Ok(true)).is_ok());
        assert!(matches!(
            task_integrity::fault_of(&verify_postcondition(Ok(false))),
            Some(Fault::VerificationFailed)
        ));
        for unavailable in [
            Fault::FocusLost,
            Fault::Infrastructure,
            Fault::PreconditionFailed,
            Fault::EffectUnknown,
        ] {
            let result = verify_postcondition(Err(unavailable.into()));
            assert!(matches!(
                task_integrity::fault_of(&result),
                Some(Fault::EffectUnknown)
            ));
        }
    }


}
