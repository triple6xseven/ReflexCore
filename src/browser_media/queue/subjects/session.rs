//! Studio owns this short-lived worker through stdin. One serial request at
//! a time, no background matching. File authority never crosses requests.
use super::*;
use std::os::windows::io::AsHandle;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

const LIMIT: u8 = 16;
const IDLE: Duration = Duration::from_secs(20);
const LIFETIME: Duration = Duration::from_secs(120);
const TICK: Duration = Duration::from_secs(2);

fn room(available: usize, commit: usize, loaded: bool) -> bool {
    // Match the native cold admission floors. Once loaded, allow for the
    // resident graph while preserving the original 512 MiB UHD floor.
    // Available pages and commit headroom are distinct, neither is reserved.
    const MIB: usize = 1024 * 1024;
    let (physical, virtual_space) = if loaded { (512, 768) } else { (768, 1024) };
    available >= physical * MIB && commit >= virtual_space * MIB
}

fn capacity(loaded: bool) -> bool {
    crate::neural_runtime::local_resource_headroom()
        .is_ok_and(|r| room(r.available, r.commit, loaded))
}

pub(super) fn can_retain() -> bool {
    capacity(true)
}

enum Input {
    Reserve(u8),
    Rank(Search),
}

fn input_loop(
    mut pipe: impl BufRead,
    tx: mpsc::SyncSender<Input>,
    ready: &AtomicBool,
) -> Checked<()> {
    for expected in 1..=LIMIT + 1 {
        let mut id = [0];
        pipe.read_exact(&mut id).map_err(|_| CANCEL)?;
        if id[0] != expected || expected > LIMIT || !ready.swap(false, Ordering::AcqRel) {
            return Err(INVALID_SEARCH);
        }
        tx.try_send(Input::Reserve(expected)).map_err(|_| CANCEL)?;
        let request = read_input(&mut pipe, INVALID_SEARCH)?;
        tx.try_send(Input::Rank(request)).map_err(|_| CANCEL)?;
    }
    Err(CANCEL)
}

pub(in crate::browser_media::queue) fn run() -> crate::Result<()> {
    let mut output = File::from(io::stdout().as_handle().try_clone_to_owned()?);
    let input = File::from(io::stdin().as_handle().try_clone_to_owned()?);
    let admitting = Arc::new(AtomicBool::new(true));
    let ready = admitting.clone();
    let (tx, rx) = mpsc::sync_channel(2);
    let (signal, stop) = watch::channel(());
    let (_finished, done) = mpsc::channel();
    std::thread::Builder::new()
        .name("rank-owner".into())
        .spawn(move || {
            let _ = input_loop(BufReader::new(input), tx, &ready);
            owner_gone(signal, done);
        })?;
    // The Studio request deadline is 60 s. Even a blocked WinML call or
    // full output pipe with the owner still open cannot keep us forever.
    let (_alive, exit) = mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("rank-cap".into())
        .spawn(move || {
            if matches!(
                exit.recv_timeout(LIFETIME + Duration::from_secs(65)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                std::process::exit(124);
            }
        })?;
    let started = Instant::now();
    let mut idle = started;
    let mut ranker = Ranker {
        retain: true,
        ..Ranker::default()
    };
    loop {
        let remaining = IDLE
            .saturating_sub(idle.elapsed())
            .min(LIFETIME.saturating_sub(started.elapsed()));
        if remaining.is_zero() {
            break;
        }
        let id = match rx.recv_timeout(TICK.min(remaining)) {
            Ok(Input::Reserve(id)) => id,
            Err(mpsc::RecvTimeoutError::Timeout) if ranker.model.is_none() || can_retain() => {
                continue
            }
            _ => break,
        };
        active(&stop)?;
        if !capacity(ranker.model.is_some())
            || started.elapsed() >= LIFETIME
            || idle.elapsed() >= IDLE
        {
            // Decline before the caller sends any request. Only here is a
            // fresh one-shot invocation safe without a new user decision.
            output.write_all(&[0])?;
            break;
        }
        output.write_all(&[id])?;
        let Ok(Input::Rank(request)) = rx.recv_timeout(Duration::from_secs(5)) else {
            break;
        };
        request.validate()?;
        active(&stop)?;
        let result = Journal::open().and_then(|journal| ranker.rank(&journal, request, &stop));
        active(&stop)?;
        let keep = result.is_ok()
            && ranker.retain
            && id < LIMIT
            && started.elapsed() < LIFETIME
            && can_retain();
        let flags = u8::from(keep) | (u8::from(result.is_ok() && ranker.query_hit) << 1);
        let body = serde_json::to_vec(&result.unwrap_or_else(failed))?;
        let length = u16::try_from(body.len())?.to_le_bytes();
        active(&stop)?;
        output.write_all(&[id, flags, length[0], length[1]])?;
        // Release the slot before the last byte can be observed by Studio.
        admitting.store(keep, Ordering::Release);
        output.write_all(&body)?;
        if !keep {
            break;
        }
        idle = Instant::now();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_pressure_is_not_admission() {
        const M: usize = 1024 * 1024;
        assert!(room(768 * M, 1024 * M, false));
        assert!(!room(768 * M - 1, 1024 * M, false));
        assert!(!room(1024 * M, 1024 * M - 1, false));
        assert!(room(512 * M, 768 * M, true));
        assert!(!room(512 * M - 1, 1024 * M, true));
        assert!(!room(1024 * M, 768 * M - 1, true));
        assert!(!room(0, usize::MAX, true));
    }

    #[test]
    fn invalid_or_overlapping_reservations_cannot_submit_work() {
        for (frame, ready) in [(vec![2], true), (vec![0], true), (vec![1], false)] {
            let (send, recv) = mpsc::sync_channel(2);
            assert!(input_loop(frame.as_slice(), send, &AtomicBool::new(ready)).is_err());
            assert!(recv.try_recv().is_err());
        }
        let (send, recv) = mpsc::sync_channel(2);
        let body = [vec![1], vec![b' '; REQUEST_LIMIT + 1]].concat();
        assert!(input_loop(body.as_slice(), send, &AtomicBool::new(true)).is_err());
        assert!(matches!(recv.try_recv(), Ok(Input::Reserve(1))));
        assert!(recv.try_recv().is_err());
    }
}
