use super::*;
const BUDGET: Duration = Duration::from_secs(2);
fn field(seq: u64) -> Frame {
    let mut cells = vec![0; GRID];
    for x in [29, 40, 52, 63] {
        for y in [12, 26] {
            for dy in 0..3 {
                for dx in 0..3 {
                    cells[W * (y + dy) + x + dx] = u32::from_le_bytes([5, 63, 0, 55]);
                }
            }
        }
    }
    Frame {
        w: 960,
        h: 540,
        seq,
        epoch: 1,
        stamp: seq * 2_500_000,
        age: 30_000,
        cost: 8_000,
        rows: 340,
        cols: 350,
        cells,
        sites: vec![[199, 200, 235, 200, 97, 19], [761, 200, 725, 200, 98, 19]],
        edge: (60..400).step_by(4).map(|y| [y, 235, 725]).collect(),
        rails: (0..7).map(|x| [100 + 60 * x, 101 + 60 * x, 60]).collect(),
    }
}
#[test]
fn single_stack_requires_three_consistent_pairs_and_never_populates_a_ruler() {
    let run = |slots: [Option<[u16; 2]>; 3]| {
        let mut observer = Observer::default();
        let mut last = None;
        for (i, slot) in slots.into_iter().enumerate() {
            let mut f = field(1 + i as u64);
            f.rails.clear();
            let (e, view) = observer.assess_inventory(&f, BUDGET, slot, |_| Some(20));
            assert!(e.bar.is_none());
            last = view.and_then(|v| v.capacity.map(|c| c.count));
            if i < 2 {
                assert!(last.is_none());
            }
        }
        last
    };
    let slot = Some([149, 203]);
    assert_eq!(run([slot, Some([151, 204]), slot]), Some(20));
    assert_eq!(run([slot, None, slot]), None);
    assert_eq!(run([slot, Some([152, 203]), slot]), None);
    assert_eq!(run([Some([203, 149]); 3]), None);
}
fn tracked() -> (Observer, Evidence) {
    let mut o = Observer::default();
    for s in 1..3 {
        let r = o.update(&field(s), BUDGET);
        assert_eq!(r.phase, Phase::Observing);
        assert!(r
            .outline()
            .is_some_and(|edge| edge[1] == (1 << 5 | 1 << 25)));
        assert_eq!(r.compared(), 0);
    }
    let r = o.update(&field(3), BUDGET);
    assert_eq!(r.phase, Phase::Estimates);
    (o, r)
}

#[test]
fn one_observed_stack_changes_the_feasible_routes_and_never_escapes_its_frame() {
    fn solve(n: Option<u16>) -> outlook::Outlook {
        let (mut controller, _) = tracked();
        let (_, view) = controller.assess_with(&field(4), BUDGET, |_| n);
        view.unwrap()
    }
    let frozen = solve(None);
    assert!(frozen.capacity.is_none() && solve(Some(1)).capacity.is_none());
    let small = solve(Some(2));
    assert_eq!(frozen.selected, small.selected);
    let a = small.capacity.unwrap();
    // One affordable group can still choose between two approaches.
    assert_eq!((a.held, a.groups, a.compared), (1, [1, 0, 0], 2));
    assert_eq!(a.sites.iter().map(|m| m.count_ones()).sum::<u32>(), 1);
    assert!(a.selected[1] <= a.single[1]);
    assert!(a.original.is_none());
    let large = solve(Some(27));
    assert_eq!(frozen.selected, large.selected);
    let b = large.capacity.unwrap();
    assert_eq!(b.groups.iter().sum::<u16>() + b.held, 27);
    assert!(b.compared > 1 && b.compared <= 12);
    assert!(b.groups[1] > 0 && b.selected[1] < b.single[1]);
    assert!(b.selected[1] <= b.original.unwrap()[1]);
    let (mut controller, _) = tracked();
    let (_, study) = controller.assess_with(&field(4), BUDGET, |_| Some(999));
    assert_eq!(study.unwrap().capacity.unwrap().count, 999);
    let (_, empty) = controller.assess(&field(5), BUDGET);
    assert!(empty.unwrap().capacity.is_none());
    let (_, late) = controller.assess_with(&field(6), Duration::ZERO, |_| Some(27));
    assert!(late.is_none());
}

#[test]
fn separate_features_and_recheck_the_current_sites() {
    let (mut o, r) = tracked();
    assert_eq!(r.estimates(), 8);
    assert_eq!(r.pitch_tenths, 600);
    assert_eq!((r.candidates(), r.sectors()), (2, 2));
    assert_eq!(r.shares().iter().sum::<u8>(), 100);
    assert!(r.shares()[3] >= 10);
    assert!(r.compared() <= 2048 && r.compared() > 0);
    assert!(r.alternatives() <= 5);
    assert!(r.costs()[1] <= r.costs()[0]);
    let old = r.overlay();
    let excerpt = r.review_row(201, 1400).unwrap();
    let parts: Vec<_> = excerpt
        .split_whitespace()
        .map(|x| x.parse::<u32>().unwrap())
        .collect();
    assert_eq!(parts.len(), 18 + 4 * 16);
    assert_eq!(&parts[..5], &[201, 600, 85, 8, 2]);
    assert_eq!(parts[10], 1400);
    assert!(r.review_row(220001, 10).is_none());
    for (row, expected) in parts[18..].chunks_exact(4).zip(old) {
        assert_eq!(&row[1..], &expected);
    }
    assert_eq!(old.iter().map(|m| m[1].count_ones()).sum::<u32>(), 2);
    assert_eq!(old.iter().map(|m| m[2].count_ones()).sum::<u32>(), 2);
    let mut f = field(4);
    f.sites.remove(0);
    let next = o.update(&f, BUDGET);
    assert_eq!(next.candidates(), 1);
    assert_eq!(next.shares()[1], 0);
    assert_ne!(old, next.overlay());
    assert!(next.overlay().iter().all(|m| m[1] == m[2]));
    f = field(5);
    f.sites.clear();
    let no = o.update(&f, BUDGET);
    assert_eq!(
        (no.phase, no.candidates(), no.compared()),
        (Phase::Partial, 0, 0)
    );
    assert_eq!(no.shares(), [0; 4]);
    for s in 6..9 {
        assert_eq!(
            o.update(&field(s), BUDGET).phase == Phase::Estimates,
            s == 8
        );
    }
}
#[test]
fn duplicate_age_gap_and_new_geometry_invalidate_estimates() {
    let (mut o, r) = tracked();
    assert_eq!(o.update(&field(3), BUDGET).phase, Phase::Late);
    assert!(o.update(&field(4), BUDGET).epoch > r.epoch);
    let mut f = field(5);
    f.age = 499_999;
    assert_eq!(o.update(&f, BUDGET).phase, Phase::Late);
    let (mut o, _) = tracked();
    let mut f = field(4);
    f.epoch = 2;
    assert_eq!(o.update(&f, BUDGET).phase, Phase::Changed);
    assert_eq!(o.update(&field(5), BUDGET).phase, Phase::Late);
    for mode in 0..4 {
        let (mut o, _) = tracked();
        let mut f = field(4);
        match mode {
            0 => f.cells.fill(0),
            1 => {
                for row in &mut f.edge {
                    row[1] += 20;
                }
            }
            2 => {
                f.w = 882;
                f.h = 496;
            }
            _ => f.stamp += 19_000_000,
        }
        let r = o.update(&f, BUDGET);
        assert_eq!((r.phase, r.compared(), r.tracked), (Phase::Changed, 0, 1));
    }
}
#[test]
fn no_negative_space_as_boundary_and_no_inferred_roster() {
    let (mut o, _) = tracked();
    let mut f = field(4);
    f.edge.clear();
    assert_eq!(o.update(&f, BUDGET).phase, Phase::NoBoundary);
    for s in 5..=7 {
        let mut f = field(s);
        f.rails.truncate(3);
        let r = o.update(&f, BUDGET);
        assert_eq!((r.compared(), r.pitch_tenths), (0, 0));
        if s == 7 {
            assert_eq!((r.phase, r.estimates()), (Phase::Partial, 8));
        }
    }
    let (mut o, _) = tracked();
    let mut f = field(4);
    for rail in &mut f.rails {
        rail[0] += 9;
        rail[1] += 9;
    }
    let r = o.update(&f, BUDGET);
    assert_eq!((r.phase, r.compared()), (Phase::Partial, 0));
}
#[test]
fn reject_invalid_dimensions_and_data_without_retaining_a_plan() {
    for mode in 0..10 {
        let (mut o, _) = tracked();
        let mut f = field(4);
        match mode {
            0 => f.w = u64::MAX,
            1 => f.sites[0][0] = u16::MAX,
            2 => f.cells.clear(),
            3 => f.cells[0] = 101,
            4 => f.edge[0][1] = u16::MAX,
            5 => f.edge.reverse(),
            6 => f.rails.reverse(),
            7 => f.sites[0][2] += 1,
            8 => f.sites.push(f.sites[0]),
            _ => f.rails[0][1] = u16::MAX,
        }
        let r = o.update(&f, BUDGET);
        assert_eq!(
            (r.phase, r.overlay(), r.shares()),
            (Phase::Invalid, [[0; 3]; 16], [0; 4])
        );
    }
}
#[test]
fn tiny_budget_or_repeated_timestamp_cannot_produce_a_new_plan() {
    let (mut o, _) = tracked();
    let r = o.update(&field(4), Duration::ZERO);
    assert!(r.capped());
    assert_eq!(r.compared(), 0);
    assert_eq!(r.shares(), [0; 4]);
    let mut f = field(5);
    f.stamp = field(4).stamp;
    assert_eq!(o.update(&f, BUDGET).phase, Phase::Late);
}

#[test]
fn forecast_rechecks_each_approach_and_does_not_spend_the_reserve() {
    let (mut o, _) = tracked();
    let (base, outcome) = o.assess(&field(4), BUDGET);
    let p = outcome.unwrap();
    assert!(p.reviewed >= 3);
    assert!(p.robust.slow <= p.beam.slow.min(p.greedy.slow));
    assert!(p.robust.nominal <= p.robust.slow);
    assert_eq!(p.selected.shares.iter().sum::<u8>(), 100);
    let support = p.support.unwrap();
    assert!(support.protected >= support.held.max(support.initial));
    assert!(support.protected <= support.features);
    assert!(support.compared > 0 && support.compared <= 6);
    assert_eq!(support.ordinary, [p.robust.nominal, p.robust.slow]);
    assert!(p.selected.shares[3] >= 10);
    assert_eq!(p.beam.shares, base.shares());
    let diagram = base.diagram(&p.selected.sites);
    let at = p.progress.unwrap();
    assert_eq!(usize::from(at.features), base.estimates());
    assert!(at.floor <= at.ordinary && at.ordinary <= at.features);
    assert!(at.single <= at.features);
    for (i, row) in diagram.iter().enumerate() {
        assert_eq!(row[0], i as u32);
        assert_eq!(row[4], p.selected.sites[i]);
        assert_eq!(row[4] & !row[3], 0);
    }
    for (i, &sector) in p.bearings.iter().enumerate() {
        assert_eq!(sector != 0, p.selected.shares[i] > 0);
        assert!(sector <= 8);
    }
    assert_eq!(p.selected, p.robust);
    let (_, next) = o.assess(&field(5), BUDGET);
    let next = next.unwrap();
    assert!(next.retained);
    assert_eq!(p.frozen, None);
    assert_eq!(next.frozen, Some((4, 4, next.recheck.unwrap())));

    let mut withdrawn = field(6);
    withdrawn.sites.retain(|s| s[0] == 761);
    let (_, reduced) = o.assess(&withdrawn, BUDGET);
    let reduced = reduced.unwrap();
    assert_eq!(reduced.selected.shares[1], 0);
    assert!(!reduced.retained);
    assert_eq!(reduced.frozen, Some((4, 5, [0, 0])));
    assert!(o.assess(&field(7), Duration::ZERO).1.is_none());
}

#[test]
fn slight_camera_changes_eventually_invalidate_the_original_position() {
    let (mut o, _) = tracked();
    for seq in 4..=6 {
        let mut f = field(seq);
        for row in &mut f.edge {
            row[1] += 3 * (seq - 3) as u16;
            row[2] += 3 * (seq - 3) as u16;
        }
        let (e, p) = o.assess(&f, BUDGET);
        if seq == 6 {
            assert_eq!(e.phase, Phase::Changed);
            assert!(p.is_none());
        } else {
            assert!(p.is_some());
        }
    }
}

#[test]
fn a_second_approach_in_the_same_sector_gets_a_forward_comparison() {
    let mut o = Observer::default();
    for seq in 1..=3 {
        let mut f = field(seq);
        f.sites[1] = [199, 245, 235, 245, 97, 19];
        let (e, p) = o.assess(&f, BUDGET);
        if seq == 3 {
            assert_eq!(e.sectors(), 1);
            let p = p.unwrap();
            // Two distinct entries and the other reserve size at the winner.
            assert_eq!(p.reviewed, 3);
            assert_eq!(p.support.unwrap().original[1], 0);
            assert_eq!(p.selected.shares[1], 0);
        }
    }
}

#[test]
fn the_counted_split_matches_the_measured_site_not_a_nearby_patch() {
    let (mut observer, _) = tracked();
    let (e, view) = observer.assess_with(&field(4), BUDGET, |_| Some(27));
    let split = view.unwrap().capacity.unwrap();
    let at = &e.sites;
    assert_eq!(at.len(), 2);
    for group in 0..2 {
        let side = match split.bearings[group] {
            1 => 1,
            5 => 0,
            _ => panic!("expected east and west"),
        };
        let mut neighbor = at[side];
        neighbor[0] += 1;
        neighbor[2] += 1;
        assert!(split.matches_site(&e, group, &at[side]));
        assert!(!split.matches_site(&e, group, &neighbor));
        assert!(!split.matches_site(&e, group, &at[1 - side]));
        let mut changed = at[side];
        changed[4] -= 1;
        assert!(!split.matches_site(&e, group, &changed));
    }
    assert!(!split.matches_site(&e, 2, &at[0]));
    assert!(!split.matches_site(&e, 3, &at[0]));
}
