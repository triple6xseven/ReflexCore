//! Independent, procedural color and geometry controls. There are no game frames here.
use super::{sensor::Source, silhouette::entries, Observer};
const W: usize = 960;
const H: usize = 540;

fn diamond(floor: [u8; 3], gap: bool) -> Vec<u8> {
    let mut image = vec![0; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let d = 3 * x.abs_diff(480) + 4 * y.abs_diff(235);
            let mut color = floor;
            if d.abs_diff(670) < 5 && !(gap && (200..270).contains(&y)) {
                for i in 0..3 {
                    color[i] = ((u16::from(floor[i]) * 6 + [25, 30, 233][i] * 4) / 10) as u8;
                }
            }
            let offset = 4 * (y * W + x);
            image[offset..offset + 3].copy_from_slice(&color);
        }
    }
    image
}
#[test]
fn one_outline_across_background_colors() {
    let mut previous = None;
    for floor in [
        [60, 139, 112],
        [22, 22, 25],
        [219, 173, 105],
        [208, 225, 230],
        [20, 103, 179],
        [96, 50, 128],
    ] {
        let image = diamond(floor, false);
        let mut mask = [0; 16];
        let (sites, slices, rows, cols) = entries(&image, &mut mask);
        assert!(
            rows >= 250 && cols >= 300 && slices.len() >= 60,
            "missing contour {floor:?}"
        );
        assert!(sites.len() >= 4, "no approaches {floor:?}");
        if let Some(expected) = previous {
            assert_eq!(mask, expected);
        }
        previous = Some(mask);
        for [x, y, ..] in sites {
            // Independent analytic exterior test in image coordinates,
            // with a clearance of at least 18 px (normal has length 5).
            assert!(3 * x.abs_diff(480) + 4 * y.abs_diff(235) >= 670 + 5 * 18);
        }
    }
}

#[test]
fn thin_floor_seams_are_a_last_resort_and_never_erase_a_strong_edge() {
    let floor = [180; 3];
    let scan = |contrast: u8, right_only: bool| {
        let mut image = diamond(floor, false);
        for y in 0..H {
            for x in 0..W {
                if (right_only && x < 480) || (x + y) % 25 != 0 {
                    continue;
                }
                // Outside the contour only. Keep the red strokes unchanged.
                if 3 * x.abs_diff(480) + 4 * y.abs_diff(235) > 680 {
                    let p = 4 * (y * W + x);
                    image[p..p + 3].fill(180 - contrast);
                }
            }
        }
        let mut mask = [0; 16];
        let (sites, slices, rows, columns) = entries(&image, &mut mask);
        (sites, (mask, slices, rows, columns))
    };
    let (baseline, rim) = scan(0, false);
    assert!(!baseline.is_empty());
    let (seams, outline) = scan(60, false);
    assert_eq!(outline, rim);
    assert!(!seams.is_empty());
    for [x, y, _, _, score, ..] in seams {
        assert!(score >= 95);
        assert!(3 * x.abs_diff(480) + 4 * y.abs_diff(235) >= 670 + 5 * 20);
    }
    let (mixed, _) = scan(60, true);
    assert!(!mixed.is_empty());
    assert!(mixed.iter().all(|p| p[0] < 480));
    let (blocked, outline) = scan(86, false);
    assert_eq!(outline, rim);
    assert!(blocked.is_empty());
}

#[test]
fn dense_rim_finishes_all_group_counts_before_the_split_limit() {
    let image = diamond([60, 139, 112], false);
    let (sites, ..) = entries(&image, &mut [0; 16]);
    let points: Vec<_> = [375, 445, 525, 595]
        .into_iter()
        .flat_map(|x| {
            [195, 275].map(|y| super::Blob {
                at: [x, y],
                width: 30,
                strength: 150,
            })
        })
        .collect();
    let routes = super::rank(
        &points,
        &sites,
        &[0; super::GRID],
        std::time::Instant::now(),
        std::time::Duration::from_secs(2),
        None,
    );
    assert!(sites.len() >= 32);
    assert!(
        !routes.limited && routes.nodes <= 2048,
        "{} entries exhausted the budget at {} splits",
        sites.len(),
        routes.nodes
    );
    for groups in 1..=3 {
        assert!(routes.shortlist.iter().any(|plan| plan.count == groups));
    }
}

#[test]
fn distant_marks_cannot_lend_their_side_to_a_landing() {
    let floor = [60, 139, 112];
    let mut image = diamond(floor, false);
    let mark = |image: &mut [u8], sx: i32, sy: i32| {
        // A short stroke across each normal moves the outer support line
        // without providing a long edge parallel to the field.
        for t in -20..=20 {
            let x = (480 + sx * (198 + t)) as usize;
            let y = (235 + sy * (128 + 3 * t / 4)) as usize;
            let p = 4 * (y * W + x);
            image[p..p + 3].copy_from_slice(&[30, 40, 211]);
        }
    };
    for (sx, sy) in [(1, 1), (1, -1), (-1, -1)] {
        mark(&mut image, sx, sy);
    }
    let scan = |image: &[u8]| entries(image, &mut [0; 16]);
    let (sites, ..) = scan(&image);
    assert!(!sites.is_empty());
    for [x, y, ..] in sites {
        // Only the unspoiled lower left may supply a point. Preserve all
        // twenty pixels of clearance from the independent ideal outline.
        assert!(4 * (i32::from(y) - 235) - 3 * (i32::from(x) - 480) >= 670 + 5 * 20);
    }

    let mut lost = image.clone();
    for y in 0..235 {
        for x in 481..W {
            let p = 4 * (y * W + x);
            lost[p..p + 3].copy_from_slice(&floor);
        }
    }
    mark(&mut lost, 1, -1);
    let (sites, _, rows, cols) = scan(&lost);
    assert!(rows >= 116 && cols >= 137);
    assert!(
        sites.is_empty(),
        "a missing quadrant must not count as a side"
    );

    mark(&mut image, -1, 1);
    assert!(scan(&image).0.is_empty(), "no measured extreme left");
}

#[test]
fn preserve_gaps_and_abstain_on_scenery_without_a_rim() {
    let mut mask = [0; 16];
    let image = diamond([202, 167, 96], true);
    let (_, slices, _, _) = entries(&image, &mut mask);
    assert!(!slices.is_empty());
    assert!(slices.iter().all(|p| !(200..270).contains(&p[0])));
    assert_eq!(mask[7], 0);
    assert_eq!(mask[8], 0);
    let mut stripes = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            if (x + y) % 90 < 35 || x % 113 < 2 || y % 37 == 0 {
                stripes[4 * (y * W + x) + 2] = 231;
            }
        }
    }
    for image in [
        vec![0u8; W * H * 4],
        stripes,
        vec![255u8; W * H * 4],
        vec![0u8; 1],
    ] {
        let (sites, _, rows, cols) = entries(&image, &mut mask);
        assert!(sites.is_empty() && (rows < 116 || cols < 137));
    }
}
#[test]
fn camera_change_revokes_observation_and_malformed_input_clears_evidence() {
    let mut o = Observer::default();
    let mut source = Source {
        w: W,
        h: H,
        age: 1,
        stamp: 1,
        seq: 1,
        epoch: 1,
    };
    let frame = diamond([30, 141, 104], false);
    // Control the extraction clock separately from an unoptimized CI run.
    assert_eq!(
        o.sample_timed(source, &frame, || 500_000).unwrap().status,
        1
    );
    source.seq += 1;
    source.stamp += 2_500_000;
    assert_eq!(o.sample_timed(source, &frame, || 1000).unwrap().status, 4);
    source.seq += 1;
    source.stamp += 2_500_000;
    source.epoch += 1;
    let r = o.sample_timed(source, &frame, || 1000).unwrap();
    assert_eq!(r.status, 3);
    assert!(r.rows.iter().all(|x| x[3] == 0));
    assert!(o.sample(source, &frame[..100]).is_none());
    source.seq += 1;
    source.stamp += 2_500_000;
    assert_eq!(
        o.sample_timed(source, &frame, || 1000).unwrap().stats[10],
        1
    );
}
