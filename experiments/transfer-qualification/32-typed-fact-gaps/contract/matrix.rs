//! Independent finite matrix. Uses only public types/select; no private proves().
use facts::*;
fn main() {
    let d = Decision {
        scope: Scope {
            run: "fixture",
            session: "fixture",
            generation: 1,
            goal: "fixture",
            clock: "logical",
        },
        ordinal: 1,
        cutoff: 100,
    };
    let gate = Gate {
        decision: d,
        status: OwnerStatus::Active,
        budget: Budget {
            accounting: "units",
            remaining_reads: 1,
            remaining_units: 4,
            remaining_ticks: 20,
        },
    };
    let predicates = [
        Predicate::Presence,
        Predicate::Equals { expected: "x" },
        Predicate::Count { unit: "slots" },
        Predicate::Coherence {
            contract: "capture-v1",
            peer: "other",
        },
    ];
    let values = [
        Answer::Present,
        Answer::Absent,
        Answer::Matches,
        Answer::Differs,
        Answer::Count(0),
        Answer::Count(3),
    ];
    let witnesses = [
        Witness::DirectExact,
        Witness::CompleteExact,
        Witness::ReconciledExact,
        Witness::Partial,
        Witness::Unreviewed,
    ];
    // Independent explicit truth table. Each (predicate index, answer index) has
    // a bitmask of the independently allowed witness cases; e.g., zero count
    // requires complete scope exactly as nonzero count does.
    let allowed: [[u8; 6]; 4] = [
        [0b00011, 0b00010, 0, 0, 0, 0],
        [0, 0, 0b00011, 0b00011, 0, 0],
        [0, 0, 0, 0, 0b00010, 0b00010],
        [0, 0, 0b00100, 0b00100, 0, 0],
    ];
    let mut checked = 0;
    let mut admitted = 0;
    for (i, p) in predicates.into_iter().enumerate() {
        let key = Key {
            object: "object",
            read_scope: "one-scope",
            predicate: p,
        };
        let r = Requirement {
            key,
            need: Need::Mandatory(Condition::AnyAnswer),
            rank: 0,
            max_age: 10,
        };
        let o = Offer {
            decision: d,
            key,
            capability: "scope-reader",
            source: "owner",
            accounting: "units",
            permitted: true,
            read_only: true,
            kind: ReadKind::IndependentReconciliation,
            max_units: Some(1),
            max_ticks: Some(10),
        };
        for (j, a) in values.iter().copied().enumerate() {
            for (k, w) in witnesses.iter().copied().enumerate() {
                for captured in [89, 90, 91, 100] {
                    let f = Fact {
                        decision: d,
                        key,
                        captured,
                        available: 100,
                        state: FactState::Known { value: a, proof: w },
                    };
                    let expected = (allowed[i][j] & (1 << k)) != 0 && captured >= 90;
                    let result = select(gate, &[r], &[f], &[o], &[]);
                    assert_eq!(
                        matches!(result, Advice::NoRelevantGap),
                        expected,
                        "{i} {j} {k} {captured}"
                    );
                    if !expected {
                        assert!(matches!(result, Advice::Ask { .. }), "{result:?}");
                    }
                    checked += 1;
                    admitted += u32::from(expected);
                }
            }
        }
    }
    // Independent permutation panel across rank and partial-budget costs. With
    // no facts, expected winner order is rank, full declared cost, stable key.
    let keys = ["z", "a", "m"].map(|object| Key {
        object,
        read_scope: "scope",
        predicate: Predicate::Presence,
    });
    let permutations = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut ranked = 0;
    for ra in [0, 1] {
        for rb in [0, 1] {
            for rc in [0, 1] {
                for ca in [1, 2, 5] {
                    for cb in [1, 2, 5] {
                        for cc in [1, 2, 5] {
                            let ranks = [ra, rb, rc];
                            let costs = [ca, cb, cc];
                            let requirements = core::array::from_fn::<_, 3, _>(|i| Requirement {
                                key: keys[i],
                                need: Need::Optional,
                                rank: ranks[i],
                                max_age: 10,
                            });
                            let offers = core::array::from_fn::<_, 3, _>(|i| Offer {
                                decision: d,
                                key: keys[i],
                                capability: "scope-reader",
                                source: "owner",
                                accounting: "units",
                                permitted: true,
                                read_only: true,
                                kind: ReadKind::ExactObservation,
                                max_units: Some(costs[i]),
                                max_ticks: Some(10),
                            });
                            let winner = (0..3)
                                .filter(|i| costs[*i] <= 4)
                                .min_by_key(|i| (ranks[*i], costs[*i], keys[*i].object));
                            for a in permutations {
                                for b in permutations {
                                    let req = a.map(|i| requirements[i]);
                                    let off = b.map(|i| offers[i]);
                                    let actual = select(gate, &req, &[], &off, &[]);
                                    match winner {
                                        Some(i) => assert!(
                                            matches!(actual,Advice::Ask{offer,..} if offer==offers[i])
                                        ),
                                        None => assert_eq!(actual, Advice::NoEligibleOptional),
                                    }
                                    ranked += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!(
        "proof/freshness cases={checked}, accepted={admitted}; rank/budget/order cases={ranked}"
    );
}
