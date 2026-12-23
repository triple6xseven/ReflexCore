//! Keep a guarded value tied to the selected foreground window across the read.
//! A negative comparison is evidence too: do not train on a lost witness.
use super::Result;
use crate::task_integrity::Fault;

pub(super) fn witnessed_read<T>(
    mut witness: impl FnMut() -> Result<()>,
    read: impl FnOnce() -> Result<T>,
) -> Result<T> {
    witness()?;
    let value = read().map_err(|error| {
        // The disposable UIA supervisor cannot in general know if its child
        // mutated anything before Stop. This particular child only reads.
        if matches!(error.downcast_ref::<Fault>(), Some(Fault::CancelledUnknown)) {
            Box::<dyn std::error::Error>::from(Fault::Cancelled)
        } else {
            error
        }
    })?;
    witness()?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::super::fixture_value_matches as value_matches;
    use super::*;
    use std::cell::Cell;

    #[test]
    fn only_a_confirmed_negative_comparison_can_be_recorded_as_a_miss() {
        let reply = |s, v| serde_json::json!({"status": s, "verification": v});
        assert!(!value_matches(reply("assertion_failed", "failed")).unwrap());
        assert!(value_matches(reply("assertion_passed", "verified")).unwrap());
        for malformed in [
            reply("assertion_failed", "unknown"),
            reply("assertion_failed", "verified"),
            serde_json::json!({"status":"assertion_failed"}),
            reply("assertion_passed", "failed"),
        ] {
            let err = value_matches(malformed).unwrap_err();
            assert_eq!(
                err.downcast_ref::<Fault>().unwrap().code(),
                Fault::EffectUnknown.code()
            );
        }
    }

    #[test]
    fn stopped_read_only_worker_did_not_issue_an_unknown_action() {
        let err =
            witnessed_read::<bool>(|| Ok(()), || Err(Fault::CancelledUnknown.into())).unwrap_err();
        assert_eq!(
            err.downcast_ref::<Fault>().unwrap().code(),
            Fault::Cancelled.code()
        );
    }

    #[test]
    fn rejects_lost_witness_for_both_results_without_replaying() {
        for value in [true, false] {
            for terminal in [Fault::FocusLost, Fault::Cancelled] {
                let reads = Cell::new(0);
                let mut checks = 0;
                let err = witnessed_read(
                    || {
                        checks += 1;
                        if checks == 2 {
                            Err(terminal.into())
                        } else {
                            Ok(())
                        }
                    },
                    || {
                        reads.set(reads.get() + 1);
                        Ok(value)
                    },
                )
                .unwrap_err();
                assert_eq!(err.downcast_ref::<Fault>().unwrap().code(), terminal.code());
                assert_eq!((checks, reads.get()), (2, 1));
            }
        }
    }

    #[test]
    fn requires_a_valid_start_and_keeps_real_provider_failures() {
        let err = witnessed_read::<bool>(
            || Err(Fault::PreconditionFailed.into()),
            || panic!("read after a refused witness"),
        )
        .unwrap_err();
        assert_eq!(
            err.downcast_ref::<Fault>().unwrap().code(),
            Fault::PreconditionFailed.code()
        );
        let mut checks = 0;
        let err = witnessed_read::<bool>(
            || {
                checks += 1;
                Ok(())
            },
            || Err(Fault::EffectUnknown.into()),
        )
        .unwrap_err();
        assert_eq!(
            err.downcast_ref::<Fault>().unwrap().code(),
            Fault::EffectUnknown.code()
        );
        assert_eq!(checks, 1);
        for expected in [false, true] {
            let mut checks = 0;
            assert_eq!(
                witnessed_read(
                    || {
                        checks += 1;
                        Ok(())
                    },
                    || Ok(expected)
                )
                .unwrap(),
                expected
            );
            assert_eq!(checks, 2);
        }
    }
}
