//! Windows resource measurement and supervised terminal evidence for lab workers.
use crate::{task_integrity, uia_actions::session};
use serde::Serialize;
use std::{
    os::windows::io::OwnedHandle,
    path::Path,
    process::{Child, ExitStatus},
    time::{Duration, Instant},
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MIB: usize = 1024 * 1024;
#[derive(Clone, Copy, Serialize)]
pub(super) struct Headroom {
    pub(super) available: usize,
    pub(super) commit: usize,
}

pub(super) fn headroom() -> Result<Headroom> {
    let mut p = PERFORMANCE_INFORMATION::default();
    let size = std::mem::size_of_val(&p) as u32;
    unsafe { GetPerformanceInfo(&mut p, size)? };
    Ok(Headroom {
        available: p.PhysicalAvailable.saturating_mul(p.PageSize),
        commit: p
            .CommitLimit
            .saturating_sub(p.CommitTotal)
            .saturating_mul(p.PageSize),
    })
}

pub(super) fn check(deadline: Instant, stop: &Path) -> Result<()> {
    task_integrity::check_cancel()?;
    if stop.try_exists()? {
        return Err("lab_cancelled".into());
    }
    if Instant::now() >= deadline {
        return Err("deadline".into());
    }
    Ok(())
}

pub(super) fn wait(
    child: &mut Child,
    job: &OwnedHandle,
    deadline: Instant,
    stop: &Path,
    initial: Headroom,
    mut sample: impl FnMut() -> Result<Headroom>,
) -> Result<(Result<ExitStatus>, Headroom, serde_json::Value)> {
    let mut minimum = initial;
    let status: Result<_> = (|| loop {
        check(deadline, stop)?;
        let now = sample()?;
        minimum.available = minimum.available.min(now.available);
        minimum.commit = minimum.commit.min(now.commit);
        if now.available < 768 * MIB || now.commit < 1024 * MIB {
            return Err(format!(
                "resource_floor available={} commit_headroom={}",
                now.available, now.commit
            )
            .into());
        }
        if let Some(exit) = child.try_wait()? {
            break Ok(exit);
        }
        std::thread::sleep(Duration::from_millis(15));
    })();
    let job_accounting = session::finish_model_job(job, status.is_err())?;
    child.wait()?;
    Ok((status, minimum, job_accounting))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process::{Command, Stdio},
        time::Duration,
    };

    #[test]
    #[ignore = "spawned only inside a monitored Windows job"]
    fn sleeping_fixture() {
        std::thread::sleep(Duration::from_secs(30));
    }

    #[test]
    fn simulated_pressure_and_cancellation_stop_owned_job() {
        let path = std::env::temp_dir().join(task_integrity::run_id());
        let initial = Headroom {
            available: 2048 * MIB,
            commit: 4096 * MIB,
        };
        for cancellation in [false, true] {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "neural_runtime::owned::tests::sleeping_fixture",
                ])
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let job = session::contain(&child).unwrap();
            if cancellation {
                std::fs::write(&path, []).unwrap();
            }
            let (exit, _, evidence) = wait(
                &mut child,
                &job,
                Instant::now() + Duration::from_secs(3),
                &path,
                initial,
                || {
                    Ok(Headroom {
                        available: 512 * MIB,
                        ..initial
                    })
                },
            )
            .unwrap();
            assert!(exit.is_err());
            assert_eq!(evidence["active_processes"], 0);
            assert!(child.try_wait().unwrap().is_some());
        }
        std::fs::remove_file(path).unwrap();
    }
}
