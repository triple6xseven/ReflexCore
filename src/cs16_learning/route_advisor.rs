//! Read-only replay of decision-time route choices. The worker never receives
//! the recorded selection, terminal observation, evaluator scores or a motor.
use super::{
    empirical_costs, neural_costs, Attempt, CandidateV2, Decision, Options, Result, Row, Scorer,
    STARTS,
};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Context<'a> {
    session: &'a str,
    candidate: &'a str,
    attempt: Attempt,
    options: Options,
}

#[derive(Clone, Copy)]
struct Advice<'a> {
    context: Context<'a>,
    costs: [f32; 2],
    score_time: Duration,
}

fn winner(nodes: [u16; 2], costs: [f32; 2]) -> u16 {
    nodes[usize::from(costs[1] < costs[0])]
}

fn select(
    current: Context,
    baseline: u16,
    advice: Option<&Advice>,
    now: Instant,
    deadline: Instant,
) -> (u16, bool) {
    if let Some(advice) = advice {
        if now < deadline && advice.context == current && advice.costs.iter().all(|v| v.is_finite())
        {
            return (winner(current.options.nodes, advice.costs), true);
        }
    }
    (baseline, false)
}

type Job<'a> = (Context<'a>, [f32; 2], SyncSender<Advice<'a>>);

fn advise(jobs: Receiver<Job<'_>>, scorer: &Scorer) {
    for (context, empirical, return_to) in jobs {
        let begin = Instant::now();
        let costs = neural_costs(context.options, scorer, empirical);
        // A receiver may already have moved on when a job finishes.
        let _ = return_to.try_send(Advice {
            context,
            costs,
            score_time: begin.elapsed(),
        });
    }
}

pub(super) fn replay(
    identity: &str,
    session: &str,
    candidate: &CandidateV2,
    rows: &[(Row, Decision)],
) -> Result<()> {
    if !(1..=STARTS).contains(&rows.len()) {
        return Err("expected one bounded set of independently paired arm C decisions".into());
    }
    // This is a replay-time allowance, not a reconstruction of game tick timing.
    let allowance = Duration::from_millis(100);
    let mut samples = Vec::new();
    std::thread::scope(|scope| -> Result<()> {
        let (submit, jobs) = sync_channel(1);
        let scorer = &candidate.scorer;
        scope.spawn(move || advise(jobs, scorer));
        for &(row, decision) in rows {
            let options = decision.inputs(row);
            let current = Context {
                session,
                candidate: identity,
                attempt: row.attempt,
                options,
            };
            let empirical = empirical_costs(options, candidate);
            let baseline = winner(options.nodes, empirical);
            let begin = Instant::now();
            let deadline = begin + allowance;
            let (return_to, results) = sync_channel(1);
            let dispatch = match submit.try_send((current, empirical, return_to)) {
                Ok(()) => "submitted",
                Err(TrySendError::Full(_)) => "busy",
                Err(TrySendError::Disconnected(_)) => "unavailable",
            };
            // First poll is the native decision path; only the offline verifier
            // waits for a delayed reply, with the original deadline.
            let first = results.try_recv().ok();
            let first_choice = select(current, baseline, first.as_ref(), Instant::now(), deadline);
            let first_poll = begin.elapsed();
            let reply = match first {
                Some(reply) => Some(reply),
                None => results
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .ok(),
            };
            let applied_at = Instant::now();
            let (selected, accepted) =
                select(current, baseline, reply.as_ref(), applied_at, deadline);
            samples.push(serde_json::json!({
                "round":row.attempt.round,"life":row.attempt.life,"userid":row.attempt.userid,"sequence":row.attempt.sequence,
                "legal":options.nodes,"travel":options.travel,"baseline":baseline,"empirical_costs":empirical,
                "dispatch":dispatch,"first_poll_selected":first_choice.0,"first_poll_accepted":first_choice.1,
                "learned_costs":reply.as_ref().map(|r| r.costs),"selected":selected,"accepted":accepted,
                "recorded_engine_choice":decision.actual,
                "first_poll_ns":first_poll.as_nanos() as u64,
                "worker_compute_ns":reply.as_ref().map(|r| r.score_time.as_nanos() as u64),
                "replay_elapsed_ns":applied_at.duration_since(begin).as_nanos() as u64
            }));
        }
        drop(submit);
        Ok(())
    })?;
    println!(
        "{}",
        serde_json::json!({
            "schema":"reflexcore.cs16.route-advisor-replay.v1","candidate":identity,"session":session,
            "map":candidate.map,"routes":candidate.routes,"historical_controller":candidate.controller,
            "deadline_ms":allowance.as_millis() as u64,"paired_decisions":samples.len(),
            "training_updates":0,"game_actions_dispatched":0,"activated":false,
            "decisions":samples
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Context<'static> {
        let options = Options {
            nodes: [4, 8],
            travel: [120, 130],
            team: 1,
            goal: 2,
        };
        Context {
            candidate: "weights",
            session: "session",
            attempt: Attempt {
                round: 2,
                life: 8,
                userid: 1,
                sequence: 42,
            },
            options,
        }
    }

    #[test]
    fn discarded_reply_cannot_block_or_relabel_the_next_decision() {
        let old = sample();
        let active = Context {
            session: "next",
            ..old
        };
        let scorer = Scorer::seeded();
        let (submit, jobs) = sync_channel(1);
        let (dead, gone) = sync_channel(1);
        let (reply, results) = sync_channel(1);
        drop(gone);
        let empirical = [120.0, 130.0];
        let worker = std::thread::spawn(move || advise(jobs, &scorer));
        submit.send((old, [500.0, 600.0], dead)).unwrap();
        submit.send((active, empirical, reply)).unwrap();
        drop(submit);
        let advice = results.recv().unwrap();
        worker.join().unwrap();
        assert!(advice.context == active);
        assert_eq!(
            advice.costs,
            neural_costs(active.options, &Scorer::seeded(), empirical)
        );
        assert!(results.try_recv().is_err());
    }

    #[test]
    fn late_or_substituted_advice_preserves_the_current_baseline() {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(1);
        let original = sample();
        let options = original.options;
        let advice = Advice {
            context: original,
            costs: [120.0, 110.0],
            score_time: Duration::ZERO,
        };
        assert_eq!(select(original, 4, Some(&advice), now, deadline), (8, true));
        assert_eq!(select(original, 4, None, now, deadline), (4, false));
        assert_eq!(
            select(original, 4, Some(&advice), deadline, deadline),
            (4, false)
        );
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let invalid = Advice {
                costs: [120.0, value],
                ..advice
            };
            assert_eq!(
                select(original, 4, Some(&invalid), now, deadline),
                (4, false)
            );
        }
        let attempt = original.attempt;
        let with_attempt = |attempt| Context {
            attempt,
            ..original
        };
        let with_options = |options| Context {
            options,
            ..original
        };
        for current in [
            Context {
                candidate: "other weights",
                ..original
            },
            Context {
                session: "new session",
                ..original
            },
            with_attempt(Attempt {
                round: 3,
                ..attempt
            }),
            with_attempt(Attempt { life: 9, ..attempt }),
            with_attempt(Attempt {
                userid: 2,
                ..attempt
            }),
            with_attempt(Attempt {
                sequence: 43,
                ..attempt
            }),
            with_options(Options {
                nodes: [2, 8],
                ..options
            }),
            with_options(Options {
                travel: [120, 150],
                ..options
            }),
            with_options(Options { goal: 1, ..options }),
            with_options(Options { team: 2, ..options }),
        ] {
            let baseline = current.options.nodes[0];
            assert_eq!(
                select(current, baseline, Some(&advice), now, deadline),
                (baseline, false)
            );
        }
    }
}
