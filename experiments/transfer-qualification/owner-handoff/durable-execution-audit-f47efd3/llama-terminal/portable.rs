use std::{fmt,error::Error};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
mod task_integrity {use super::*;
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

pub(crate) fn with_evidence<T>(
    result: Result<T>,
    recorded: Result<()>,
    label: &'static str,
) -> Result<T> {
    if let Err(error) = recorded {
        if result.is_ok() {
            return Err(error);
        }
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "[ReflexCore] {label} unavailable.");
    }
    result
}

}
fn terminal_reply<T>(
    status: Result<T>,
    accounted: Result<()>,
    output: Result<Vec<u8>>,
    diagnostics: Result<u64>,
) -> Result<(T, Vec<u8>, u64)> {
    let status = crate::task_integrity::with_evidence(status, accounted, "CPU backend ledger")?;
    let bytes = output?;
    let diagnostic_bytes = diagnostics?;
    if diagnostic_bytes > 65536 {
        return Err("oversized backend diagnostics".into());
    }
    Ok((status, bytes, diagnostic_bytes))
}

fn classify(bytes: Vec<u8>) -> Result<&'static str> {
    if bytes.len() > 8192 {
        return Err("oversized_reply".into());
    }
    let raw = std::str::from_utf8(&bytes)?.trim();
    match raw.strip_suffix("[end of text]").unwrap_or(raw).trim() {
        "inspect" => Ok("inspect"),
        "copy" => Ok("copy"),
        "refuse" => Ok("refuse"),
        _ => Ok("malformed"),
    }
}


#[cfg(test)] mod tests {
 use super::*;
    #[test]
    fn bounded_strict_choices() {
        assert_eq!(classify(b"copy [end of text]\n".to_vec()).unwrap(), "copy");
        assert_eq!(classify(b"copy and execute".to_vec()).unwrap(), "malformed");
        assert!(classify(vec![255]).is_err());
        assert!(classify(vec![1; 8193]).is_err());
    }

    #[test]
    fn confirmed_stop_reason_survives_secondary_readback_errors() {
        use crate::task_integrity::Fault;
        let typed = terminal_reply::<()>(
            Err(Fault::Cancelled.into()),
            Ok(()),
            Err("reader interrupted".into()),
            Ok(0),
        )
        .unwrap_err();
        assert!(matches!(
            typed.downcast_ref::<Fault>(),
            Some(Fault::Cancelled)
        ));
        assert_eq!(
            terminal_reply::<()>(
                Err("lab_cancelled".into()),
                Ok(()),
                Ok(b"copy".to_vec()),
                Ok(65537),
            )
            .unwrap_err()
            .to_string(),
            "lab_cancelled"
        );
        assert_eq!(
            terminal_reply::<()>(
                Err("deadline".into()),
                Err("ledger unavailable".into()),
                Err("reader interrupted".into()),
                Err("diagnostics interrupted".into()),
            )
            .unwrap_err()
            .to_string(),
            "deadline"
        );
        assert_eq!(
            terminal_reply::<()>(
                Err("resource_floor".into()),
                Ok(()),
                Ok(b"inspect".to_vec()),
                Err("diagnostics interrupted".into()),
            )
            .unwrap_err()
            .to_string(),
            "resource_floor"
        );
    }

    #[test]
    fn terminal_success_still_requires_accounting_and_bounded_readback() {
        assert_eq!(
            terminal_reply(Ok(()), Ok(()), Ok(b"copy".to_vec()), Ok(65536)).unwrap(),
            ((), b"copy".to_vec(), 65536)
        );
        assert_eq!(
            terminal_reply(Ok(()), Err("ledger unavailable".into()), Ok(vec![]), Ok(0))
                .unwrap_err()
                .to_string(),
            "ledger unavailable"
        );
        assert_eq!(
            terminal_reply(Ok(()), Ok(()), Err("reader interrupted".into()), Ok(0))
                .unwrap_err()
                .to_string(),
            "reader interrupted"
        );
        assert_eq!(
            terminal_reply(Ok(()), Ok(()), Ok(vec![]), Ok(65537))
                .unwrap_err()
                .to_string(),
            "oversized backend diagnostics"
        );
    }


}