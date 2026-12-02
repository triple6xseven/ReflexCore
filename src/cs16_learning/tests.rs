use super::*;

pub(super) fn episodes() -> Vec<Episode> {
    (0..TRAIN_EPISODES)
        .map(|i| {
            let first = Candidate {
                option: 1,
                features: [2000, 2000, 5000, 1000, 2500],
            };
            let second = Candidate {
                option: 2,
                features: [2800, 1600, 2400, 0, 2000],
            };
            Episode {
                id: Identity {
                    session: "0".repeat(32),
                    round: 1,
                    life: 1,
                    userid: 3,
                    sequence: i as u32 + 1,
                },
                map_sha: "a".repeat(64),
                team: 1,
                goal: 1,
                first,
                other: Some(second),
                selected: 1 + (i % 2) as u16,
                behavior: "1".repeat(64),
                effect: if i % 2 == 0 {
                    Effect {
                        elapsed_ms: 8000,
                        progress_bp: 3000,
                        stall_ms: 6000,
                        damage: 30,
                        reached: false,
                        engaged: true,
                    }
                } else {
                    Effect {
                        elapsed_ms: 6000,
                        progress_bp: 10000,
                        stall_ms: 600,
                        damage: 0,
                        reached: true,
                        engaged: true,
                    }
                },
            }
        })
        .collect()
}

#[test]
fn learns_real_weights_and_reloads_same_bounded_ranking() {
    let episodes = episodes();
    let artifact = fit_rows(&episodes, || false).unwrap();
    let hash_a = hash(&artifact).unwrap();
    assert!(artifact.valid());
    assert_ne!(
        hash(&artifact.scorer).unwrap(),
        artifact.initial_weights_sha
    );
    assert_eq!(artifact.experience.len(), 2);
    let restored: Artifact =
        serde_json::from_slice(&serde_json::to_vec(&artifact).unwrap()).unwrap();
    assert_eq!(hash(&restored).unwrap(), hash_a);
    let options = [episodes[0].first, episodes[0].other.unwrap()];
    let ranker = |a: &Artifact| {
        rank(&options, 1, 1, &a.experience, Some(&a.scorer))
            .map(|(choice, score)| (choice.option, score))
    };
    assert_eq!(ranker(&artifact), ranker(&restored));
    assert_eq!(ranker(&artifact).unwrap().0, 2);
}

#[test]
fn selected_experience_changes_a_cost_and_unselected_outcome_is_unknown() {
    let mut row = episodes()[0].clone();
    row.first.features = [1000, 0, 0, 0, 0];
    row.other.as_mut().unwrap().features = [1500, 0, 0, 0, 0];
    let options = [row.first, row.other.unwrap()];
    let baseline = rank(&options, 1, 1, &[], None).unwrap();
    assert_eq!(baseline.0.option, 1);
    let memory = learn_experience(&[row]);
    assert_eq!(memory.len(), 1);
    assert!(memory[0].penalty() > 0);
    assert_eq!(rank(&options, 1, 1, &memory, None).unwrap().0.option, 2);
    assert_eq!(rank(&options, 2, 1, &memory, None).unwrap().0.option, 1);
}

#[test]
fn invalid_receipts_and_expired_fits_do_not_create_candidates() {
    let mut rows = episodes();
    assert!(fit_rows(&rows, || true).is_err());
    rows[0].effect.stall_ms = 8001;
    assert!(fit_rows(&rows, || false).is_err());
    rows[0].effect.stall_ms = 1;
    rows[0].id = rows[1].id.clone();
    assert!(fit_rows(&rows, || false).is_err());
    rows[0].id.sequence = 25;
    rows[0].map_sha = "b".repeat(64);
    assert!(fit_rows(&rows, || false).is_err());
}
