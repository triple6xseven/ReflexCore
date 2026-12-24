use portable_model_abi::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    frozen: f64,
    adapt: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    case: u64,
    split: String,
    order: [u8; 3],
    values: [f64; 13],
    reference: Reference,
}
#[derive(Serialize)]
struct Summary {
    artifact_sha: String,
    rows: usize,
    case_count: usize,
    reference_score_max_error: f64,
    explicit_reorder_score_mismatches: usize,
    reference_choice_mismatches: usize,
    reordered_choice_mismatches: usize,
    naive_reversed_choice_differences: usize,
    source_naive_differences: usize,
    target_naive_differences: usize,
}
#[derive(Serialize)]
struct Report {
    base: &'static str,
    previous_qualification: &'static str,
    models: BTreeMap<&'static str, Summary>,
}
const ORDERS: [[u8; 3]; 6] = [
    [5, 6, 7],
    [5, 7, 6],
    [6, 5, 7],
    [6, 7, 5],
    [7, 5, 6],
    [7, 6, 5],
];
fn validate_panel(rows: &[Row]) -> Result<(), &'static str> {
    if rows.len() != 480 {
        return Err("unexpected row count");
    }
    let expected = (1000..1032)
        .map(|i| (i, "source_holdout"))
        .chain((3000..3048).map(|i| (i, "target_holdout")));
    for (group, (id, split)) in rows.chunks_exact(6).zip(expected) {
        for (r, order) in group.iter().zip(ORDERS) {
            if r.case != id
                || r.split != split
                || r.order != order
                || !r.reference.frozen.is_finite()
                || !r.reference.adapt.is_finite()
                || r.values
                    .iter()
                    .any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0)
            {
                return Err("unexpected frozen case or feature");
            }
        }
    }
    Ok(())
}
fn evaluate(m: &Loaded, rows: &[Row], adapt: bool) -> Summary {
    let normal = descriptors();
    let rev: Vec<_> = normal.iter().rev().cloned().collect();
    let mut groups: BTreeMap<u64, Vec<(&Row, [f64; 4])>> = BTreeMap::new();
    let (mut max_err, mut mismatches) = (0.0_f64, 0);
    for r in rows {
        let reference = if adapt {
            r.reference.adapt
        } else {
            r.reference.frozen
        };
        let native = m.predict(&normal, &r.values).unwrap();
        let reversed: Vec<_> = r.values.iter().rev().copied().collect();
        let mapped = m.predict(&rev, &reversed).unwrap();
        let naive = m.predict(&normal, &reversed).unwrap() // deliberately false descriptor claim, diagnostic only
        ;
        let err = (native - reference).abs();
        max_err = max_err.max(err);
        assert!(err < 1e-12);
        if native.to_bits() != mapped.to_bits() {
            mismatches += 1;
        }
        groups
            .entry(r.case)
            .or_default()
            .push((r, [reference, native, mapped, naive]));
    }
    assert_eq!(groups.len(), 80);
    let (
        mut reference_choice_mismatches,
        mut reordered_choice_mismatches,
        mut naive_count,
        mut src,
        mut dst,
    ) = (0, 0, 0, 0, 0);
    for vals in groups.values() {
        assert_eq!(vals.len(), 6);
        let mut orders = std::collections::BTreeSet::new();
        for (r, _) in vals {
            assert!(orders.insert(r.order));
        }
        let pick = |k: usize| {
            let mut best = 0;
            for i in 1..vals.len() {
                if vals[i].1[k] > vals[best].1[k] {
                    best = i;
                }
            }
            best
        };
        if pick(0) != pick(1) {
            reference_choice_mismatches += 1;
        }
        if pick(1) != pick(2) {
            reordered_choice_mismatches += 1;
        }
        if pick(1) != pick(3) {
            naive_count += 1;
            if vals[0].0.split == "source_holdout" {
                src += 1;
            } else {
                assert_eq!(vals[0].0.split, "target_holdout");
                dst += 1;
            }
        }
    }
    assert_eq!(
        (
            mismatches,
            reference_choice_mismatches,
            reordered_choice_mismatches
        ),
        (0, 0, 0)
    );
    Summary {
        artifact_sha: m.artifact_sha().into(),
        rows: rows.len(),
        case_count: groups.len(),
        reference_score_max_error: max_err,
        explicit_reorder_score_mismatches: mismatches,
        reference_choice_mismatches,
        reordered_choice_mismatches,
        naive_reversed_choice_differences: naive_count,
        source_naive_differences: src,
        target_naive_differences: dst,
    }
}
fn main() {
    let raw = std::env::args()
        .nth(1)
        .expect("generated directory required");
    let dir = Path::new(&raw);
    let source = read_bounded(&dir.join("holdout-inputs.json"), 512 * 1024).unwrap();
    assert_eq!(sha(&source), INPUTS_SHA);
    let rows: Vec<Row> = serde_json::from_slice(&source).unwrap();
    validate_panel(&rows).expect("frozen case identities and order");
    let mut models = BTreeMap::new();
    for (name, hash, adapt) in [("frozen", FROZEN_SHA, false), ("adapt", ADAPT_SHA, true)] {
        let model = Loaded::load_path(&dir.join(format!("{name}.json")), hash).unwrap();
        let prior = PriorReview::previous_frozen();
        let antecedent = "f512565126b1a42a58abc64be5ea09ab16695234f8b8843e62c8208375dfbcbc";
        assert_eq!(prior.allows_review_of(&model, antecedent).is_ok(), !adapt);
        models.insert(name, evaluate(&model, &rows, adapt));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&Report {
            base: "f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de",
            previous_qualification: "REVIEW_ONLY",
            models
        })
        .unwrap()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn generated_panel() -> Vec<Row> {
        let mut rows = Vec::new();
        for (id, split) in (1000..1032)
            .map(|i| (i, "source_holdout"))
            .chain((3000..3048).map(|i| (i, "target_holdout")))
        {
            for order in ORDERS {
                rows.push(Row {
                    case: id,
                    split: split.into(),
                    order,
                    values: [0.0; 13],
                    reference: Reference {
                        frozen: 0.0,
                        adapt: 0.0,
                    },
                });
            }
        }
        rows
    }
    #[test]
    fn exact_panel_shape() {
        let mut r = generated_panel();
        assert_eq!(validate_panel(&r), Ok(()));
        r[0].order = [5, 5, 5];
        assert!(validate_panel(&r).is_err());
    }
    #[test]
    fn mixed_split_refused() {
        let mut r = generated_panel();
        r[1].split = "target_holdout".into();
        assert!(validate_panel(&r).is_err());
    }
    #[test]
    fn order_and_case_swap_refused() {
        let mut r = generated_panel();
        r.swap(0, 1);
        assert!(validate_panel(&r).is_err());
        let mut r = generated_panel();
        r.swap(0, 6);
        assert!(validate_panel(&r).is_err());
    }
}
