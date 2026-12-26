//! Bounded scheduling for independent owned research resets/metadata only.
//! No result cache, policy mutation, runtime authority, or reordered corpus.
use super::TransferResult;
use std::{cell::Cell, thread};
const MAX_WORKERS: usize = 4;
const WAVE_PER_WORKER: usize = 8;
thread_local! { static IN_WORKER:Cell<bool>=const{Cell::new(false)}; }
fn workers() -> usize {
    let available = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS);
    // Research/CI diagnostic: exact same starts with one worker for comparison.
    // Quota-limited runners can expose many logical CPUs while scheduling
    // only one. Measured on this cloud serial was faster; opt in on a real
    // multi-core host, never infer throughput merely from CPU affinity.
    std::env::var("REFLEXCORE_TRANSFER_WORKERS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map_or(1, |n| n.clamp(1, available))
}
pub(in crate::skill_transfer) fn ordered_map<
    T: Sync,
    U: Send,
    F: Fn(&T) -> TransferResult<U> + Sync,
>(
    items: &[T],
    f: F,
) -> TransferResult<Vec<U>> {
    ordered_map_with(items, workers(), f)
}
fn ordered_map_with<T: Sync, U: Send, F: Fn(&T) -> TransferResult<U> + Sync>(
    items: &[T],
    workers: usize,
    f: F,
) -> TransferResult<Vec<U>> {
    let workers = workers.clamp(1, MAX_WORKERS).min(items.len().max(1));
    if workers == 1 || IN_WORKER.with(Cell::get) {
        return items.iter().map(f).collect();
    }
    let mut result = Vec::with_capacity(items.len());
    for wave in items.chunks(workers * WAVE_PER_WORKER) {
        let chunk_size = wave.len().div_ceil(workers);
        let chunks = thread::scope(|scope| {
            let f = &f;
            let mut handles = vec![];
            for chunk in wave.chunks(chunk_size) {
                // A failed worker/spawn aborts the wave; join prior workers.
                match thread::Builder::new().spawn_scoped(scope, move || {
                    IN_WORKER.with(|c| c.set(true));
                    let r = chunk.iter().map(f).collect::<TransferResult<Vec<U>>>();
                    IN_WORKER.with(|c| c.set(false));
                    r
                }) {
                    Ok(h) => handles.push(h),
                    Err(_) => {
                        for h in handles {
                            let _ = h.join();
                        }
                        return Err("unable to start owned fixture worker".into());
                    }
                }
            }
            // Collect every joined result in input order before propagating
            // the earliest failed chunk. Never return a partial denominator.
            let joined = handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("owned fixture worker panicked".into()))
                })
                .collect::<Vec<_>>();
            joined.into_iter().collect::<TransferResult<Vec<Vec<U>>>>()
        })?;
        result.extend(chunks.into_iter().flatten());
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::fixtures::{run_episode, Domain, Split, TeacherPolicy};
    #[test]
    fn parallel_actual_reset_receipts_equal_serial_in_order() {
        let tasks = [Domain::Source, Domain::Target, Domain::Journal]
            .into_iter()
            .flat_map(|d| {
                [Split::Train, Split::ChallengeTrain, Split::ChallengeHoldout]
                    .into_iter()
                    .flat_map(move |s| [0, 2, 4, 7].into_iter().map(move |i| (d, s, i)))
            })
            .collect::<Vec<_>>();
        let run = |(d, s, i): &(Domain, Split, u16)| run_episode(*d, *s, *i, &TeacherPolicy);
        let a = ordered_map_with(&tasks, 1, run).unwrap();
        let b = ordered_map_with(&tasks, 4, run).unwrap();
        assert_eq!(a, b);
        assert_eq!(
            crate::skill_transfer::contract::canonical_digest("fixture.parallel-test.v1", &a)
                .unwrap(),
            crate::skill_transfer::contract::canonical_digest("fixture.parallel-test.v1", &b)
                .unwrap()
        );
    }
    #[test]
    fn ordered_failure_never_launches_next_wave() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let count = AtomicUsize::new(0);
        let tasks = (0..100).collect::<Vec<_>>();
        let error = ordered_map_with(&tasks, 2, |&i| {
            count.fetch_add(1, Ordering::Relaxed);
            if i == 2 || i == 9 {
                Err(format!("failure {i}"))
            } else {
                Ok(i)
            }
        })
        .unwrap_err();
        assert_eq!(error, "failure 2");
        assert!(count.load(Ordering::Relaxed) <= 2 * WAVE_PER_WORKER);
    }
}
