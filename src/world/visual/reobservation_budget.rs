//! Candidate readback scheduler for independently registered, owned fields.
//! Compiled in the qualification study only until the reader owner wires a
//! trusted source binding and independent receipt. No I/O or action authority.
//! Time and cost units are supplied by the adapter, never inferred from OCR.

const MAX_FIELDS: usize = 6;
const ALL: u8 = (1 << MAX_FIELDS) - 1;

/// A unique, non-reused adapter/session/registration generation identity.
/// The owner must make this identity different on every rebind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Binding(pub(super) [u8; 32]);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Mode {
    Addressed,
    Batch,
}

#[derive(Clone, Copy)]
pub(super) struct Budget {
    pub(super) fields: u8,
    pub(super) cost: u64,
    pub(super) addressed_cost: u64,
    /// Full registered snapshot only; None means no qualified batch capability.
    pub(super) full_batch_cost: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Plan {
    binding: Binding,
    sequence: u64,
    issued: u64,
    deadline: u64, // exclusive, in the same monotonic clock
    selected: u8,
    mode: Mode,
}
impl Plan {
    pub(super) fn selected(self) -> u8 {
        self.selected
    }
    pub(super) fn mode(self) -> Mode {
        self.mode
    }
}

/// Receipt must originate from the independent adapter, not the OCR selector.
/// No value or verified effect is fabricated by the scheduler.
#[derive(Clone, Copy)]
pub(super) struct Receipt {
    pub(super) plan: Plan,
    pub(super) observed_at: u64,
    pub(super) verified: u8,
    pub(super) unavailable: u8,
}

pub(super) struct Scheduler {
    binding: Binding,
    registered: u8,
    attempted: [u64; MAX_FIELDS],
    verified_at: [Option<u64>; MAX_FIELDS],
    unavailable: u8,
    watermark: u64,
    last_sequence: u64,
    pending: Option<Plan>,
}

impl Scheduler {
    pub(super) fn new(binding: Binding, registered: u8) -> Option<Self> {
        if registered == 0 || registered & !ALL != 0 {
            return None;
        }
        Some(Self {
            binding,
            registered,
            attempted: [0; MAX_FIELDS],
            verified_at: [None; MAX_FIELDS],
            unavailable: registered,
            watermark: 0,
            last_sequence: 0,
            pending: None,
        })
    }

    fn expire(&mut self, now: u64) {
        if self.pending.is_some_and(|p| now >= p.deadline) {
            let plan = self.pending.take().unwrap();
            self.unavailable |= plan.selected;
        }
    }

    pub(super) fn begin(
        &mut self,
        now: u64,
        sequence: u64,
        lifetime: u64,
        hints: u8,
        budget: Budget,
    ) -> Option<Plan> {
        if now < self.watermark {
            return None;
        }
        // Trusted clock progression is separate from request acceptance.
        // An invalid proposal cannot undo elapsed time or preserve a lease.
        self.watermark = now;
        self.expire(now);
        if sequence <= self.last_sequence
            || hints & !self.registered != 0
            || lifetime == 0
            || budget.fields == 0
            || budget.fields as usize > MAX_FIELDS
            || budget.addressed_cost == 0
            || budget.full_batch_cost == Some(0)
        {
            return None;
        }
        let deadline = now.checked_add(lifetime)?;
        if self.pending.is_some() {
            return None;
        }

        let affordable =
            (budget.cost / budget.addressed_cost).min(u64::from(budget.fields)) as usize;
        let mut selected = 0u8;
        // Reserve the oldest registered attempt regardless of visible hints.
        // Subsequent slots prioritize oldest pending hints. No hidden oracle.
        for slot in 0..affordable {
            let eligible = if slot == 0 { self.registered } else { hints };
            let Some(i) = (0..MAX_FIELDS)
                .filter(|i| eligible & !selected & (1 << i) != 0)
                .min_by_key(|i| (self.attempted[*i], *i))
            else {
                break;
            };
            selected |= 1 << i;
        }
        let addressed_cost = u64::from(selected.count_ones()) * budget.addressed_cost;
        let full_fits = self.registered.count_ones() <= u32::from(budget.fields);
        let batch = full_fits
            && budget
                .full_batch_cost
                .is_some_and(|c| c <= budget.cost && (selected == 0 || c <= addressed_cost));
        let mode = if batch {
            selected = self.registered;
            Mode::Batch
        } else {
            Mode::Addressed
        };
        if selected == 0 {
            return None;
        }
        let plan = Plan {
            binding: self.binding,
            sequence,
            issued: now,
            deadline,
            selected,
            mode,
        };
        self.last_sequence = sequence;
        self.pending = Some(plan);
        // Dispatch consumes fairness even if the source cannot answer.
        for i in 0..MAX_FIELDS {
            if selected & (1 << i) != 0 {
                self.attempted[i] = sequence;
            }
        }
        Some(plan)
    }

    pub(super) fn settle(&mut self, now: u64, receipt: Receipt) -> bool {
        if now < self.watermark {
            return false;
        }
        self.watermark = now;
        self.expire(now);
        let Some(plan) = self.pending else {
            return false;
        };
        if receipt.plan != plan
            || receipt.observed_at < plan.issued
            || receipt.observed_at > now
            || receipt.verified & receipt.unavailable != 0
            || receipt.verified | receipt.unavailable != plan.selected
        {
            return false;
        }
        self.pending = None;
        self.unavailable = (self.unavailable & !receipt.verified) | receipt.unavailable;
        for i in 0..MAX_FIELDS {
            if receipt.verified & (1 << i) != 0 {
                self.verified_at[i] = Some(receipt.observed_at);
            }
        }
        true
    }

    /// The latest attempted failure, an in-flight reread, or an expired
    /// historical value is not current evidence. A skipped field is not
    /// refreshed. This mask conveys only freshness, not a value or effect.
    pub(super) fn stale(&mut self, now: u64, max_age: u64) -> u8 {
        if now < self.watermark {
            return self.registered;
        }
        self.watermark = now;
        self.expire(now);
        let mut stale = self.unavailable | self.pending.map_or(0, |p| p.selected);
        for i in 0..MAX_FIELDS {
            if self.registered & (1 << i) != 0
                && self.verified_at[i].is_none_or(|t| now - t >= max_age)
            {
                stale |= 1 << i;
            }
        }
        stale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn budget(fields: u8, cost: u64, batch: Option<u64>) -> Budget {
        Budget {
            fields,
            cost,
            addressed_cost: 3,
            full_batch_cost: batch,
        }
    }
    fn receipt(plan: Plan, when: u64, verified: u8, unavailable: u8) -> Receipt {
        Receipt {
            plan,
            observed_at: when,
            verified,
            unavailable,
        }
    }

    #[test]
    fn exact_binding_partition_and_deadline() {
        let mut s = Scheduler::new(Binding([1; 32]), ALL).unwrap();
        let mut foreign = Scheduler::new(Binding([2; 32]), ALL).unwrap();
        let p = s.begin(10, 1, 5, 0b100010, budget(2, 6, None)).unwrap();
        let other = foreign
            .begin(10, 1, 5, 0b100010, budget(2, 6, None))
            .unwrap();
        assert_eq!(p.selected(), 0b11);
        assert!(s.begin(11, 2, 5, ALL, budget(2, 6, None)).is_none());
        for r in [
            receipt(other, 11, 3, 0),
            receipt(p, 9, 3, 0),
            receipt(p, 13, 3, 0),
            receipt(p, 11, 1, 1),
            receipt(p, 11, 1, 0),
            receipt(p, 11, 7, 0),
        ] {
            assert!(!s.settle(12, r));
            assert_eq!(s.verified_at, [None; MAX_FIELDS]);
        }
        assert!(s.settle(12, receipt(p, 11, 3, 0)));
        assert!(!s.settle(13, receipt(p, 13, 3, 0)));
        assert_eq!(s.stale(13, 5), ALL & !3);
        assert_eq!(s.stale(12, 5), ALL); // backwards query fails closed
        assert_eq!(s.stale(16, 5), ALL); // age starts at observation
        let p2 = s.begin(16, 2, 2, 0, budget(2, 6, None)).unwrap();
        assert!(!s.settle(18, receipt(p2, 17, p2.selected(), 0)));
        let p3 = s.begin(18, 3, 2, 0, budget(2, 6, None)).unwrap();
        assert!(!s.settle(18, receipt(p2, 18, p2.selected(), 0)));
        assert!(s.settle(19, receipt(p3, 18, p3.selected(), 0)));
        assert!(s.begin(19, 3, 2, 0, budget(2, 6, None)).is_none());
    }

    #[test]
    fn failed_latest_not_fresh_and_batch_never_bypasses_field_budget() {
        let mut s = Scheduler::new(Binding([3; 32]), ALL).unwrap();
        let p = s.begin(1, 1, 2, ALL, budget(6, 6, Some(1))).unwrap();
        assert_eq!(p.mode(), Mode::Batch);
        assert_eq!(p.selected(), ALL);
        assert!(s.settle(1, receipt(p, 1, ALL, 0)));
        assert_eq!(s.stale(1, 100), 0);
        let p = s.begin(2, 2, 2, ALL, budget(2, 6, Some(1))).unwrap();
        assert_eq!(p.mode(), Mode::Addressed);
        assert_eq!(p.selected(), 3);
        assert_eq!(s.stale(2, 100), 3); // in flight is conservative
        assert!(s.settle(2, receipt(p, 2, 2, 1)));
        assert_eq!(s.stale(2, 100), 1);
        assert_eq!(s.verified_at[0], Some(1));
        assert!(s.begin(3, 3, 3, ALL, budget(2, 2, Some(1))).is_none());
        assert!(s.begin(3, 3, 3, 0x80, budget(6, 6, Some(1))).is_none());
        assert!(
            s.begin(u64::MAX, 3, 1, ALL, budget(6, 6, Some(1)))
                .is_none()
        );
    }
    #[test]
    fn rejected_begin_still_advances_trusted_clock_and_expires() {
        let mut s = Scheduler::new(Binding([4; 32]), ALL).unwrap();
        let p = s.begin(10, 1, 5, ALL, budget(6, 6, Some(1))).unwrap();
        assert!(s.settle(10, receipt(p, 10, ALL, 0)));
        assert!(s.begin(100, 1, 5, ALL, budget(0, 0, None)).is_none());
        assert_eq!(s.stale(11, 20), ALL);
        let p = s.begin(101, 2, 2, 0, budget(2, 6, None)).unwrap();
        assert!(s.begin(103, 2, 0, ALL, budget(0, 0, None)).is_none());
        assert!(s.pending.is_none());
        assert!(!s.settle(103, receipt(p, 102, p.selected(), 0)));
    }
}
