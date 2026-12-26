//! Historical geometry diagnostics for two engine-observed legal attachments.
use super::{store, Path, Result, Sample};
use serde::Serialize;
use sha2::{Digest, Sha256};

const MAX_NODES: usize = 256;
const TRAINING_STARTS: usize = 24;
type Point = [f64; 3];

struct Node {
    point: Point,
    seeded_corridors: u8,
}

#[derive(Default, Serialize)]
pub(super) struct Audit {
    graph_nodes: usize,
    observed_pairs: usize,
    equal_rounded_distance: usize,
    equal_model_distance: usize,
    shared_seeded_corridor: usize,
    elevation_delta_at_least_32_units: usize,
    first_heading_delta_at_least_30_degrees_from_provisioned_xy: usize,
    first_heading_unavailable: usize,
    first_leg_horizontal_delta_at_least_64_units_from_provisioned_xy: usize,
}

fn point<'a>(fields: impl Iterator<Item = &'a str>) -> Result<Point> {
    let values = fields
        .take(4)
        .map(str::parse)
        .collect::<std::result::Result<Vec<f32>, _>>()?;
    let [x, y, z] = values.as_slice() else {
        return Err("invalid static route coordinate count".into());
    };
    if values
        .iter()
        .any(|value| !value.is_finite() || value.abs() > 16_384.0)
    {
        return Err("invalid static route coordinate".into());
    }
    Ok([*x, *y, *z].map(f64::from))
}

fn nodes(routes: [&str; 4]) -> Result<Vec<Node>> {
    let mut result: Vec<Node> = Vec::new();
    for (corridor, route) in routes.into_iter().enumerate() {
        let mask = 1 << corridor;
        for line in route.lines().filter(|line| !line.trim().is_empty()) {
            let at = point(line.split_ascii_whitespace())?;
            if let Some(node) = result
                .iter_mut()
                .find(|node| (0..3).map(|i| (node.point[i] - at[i]).powi(2)).sum::<f64>() <= 144.0)
            {
                node.seeded_corridors |= mask;
            } else {
                if result.len() >= MAX_NODES {
                    return Err("static route data exceeds the graph bound".into());
                }
                result.push(Node {
                    point: at,
                    seeded_corridors: mask,
                });
            }
        }
    }
    Ok(result)
}

impl Audit {
    fn observe(&mut self, origin: Point, first: &Node, second: &Node, costs: [u32; 2]) {
        self.observed_pairs += 1;
        self.equal_rounded_distance += usize::from(costs[0] == costs[1]);
        self.equal_model_distance += usize::from(costs[0].min(4096) == costs[1].min(4096));
        self.shared_seeded_corridor +=
            usize::from(first.seeded_corridors & second.seeded_corridors != 0);
        self.elevation_delta_at_least_32_units +=
            usize::from((first.point[2] - second.point[2]).abs() >= 32.0);

        let legs =
            [first, second].map(|node| [node.point[0] - origin[0], node.point[1] - origin[1]]);
        let lengths = legs.map(|[x, y]| x.hypot(y));
        self.first_leg_horizontal_delta_at_least_64_units_from_provisioned_xy +=
            usize::from((lengths[0] - lengths[1]).abs() >= 64.0);
        if lengths.contains(&0.0) {
            self.first_heading_unavailable += 1;
        } else {
            let [a, b] = legs.map(|[x, y]| y.atan2(x));
            let angle = ((a - b).sin().atan2((a - b).cos())).abs();
            self.first_heading_delta_at_least_30_degrees_from_provisioned_xy +=
                usize::from(angle >= 30.0_f64.to_radians());
        }
    }
}

pub(super) fn audit(learning: &Path, route_identity: &str, samples: &[Sample]) -> Result<Audit> {
    let lobby = learning.parent().ok_or("missing navigation directory")?;
    let routes: Vec<String> = (0..4)
        .map(|index| {
            store::read_text(&lobby.join(format!("route{index}.txt")), 64 << 10)?
                .ok_or_else(|| "missing static route geometry".into())
        })
        .collect::<Result<_>>()?;
    let hashes: Vec<_> = routes
        .iter()
        .map(|s| format!("{:x}", Sha256::digest(s.as_bytes())))
        .collect();
    if format!("{:x}", Sha256::digest(hashes.join(":"))) != route_identity {
        return Err("static route geometry differs from the witnessed route identity".into());
    }
    let [a, b, c, d] = routes.as_slice() else {
        return Err("invalid static route file count".into());
    };
    let graph = nodes([a, b, c, d])?;
    let schedule = store::read_text(&lobby.join("practice-starts.txt"), 8192)?
        .ok_or("missing static practice starts")?;
    let starts = schedule
        .lines()
        .take(TRAINING_STARTS + 1)
        .map(|line| {
            let mut fields = line.split_ascii_whitespace();
            let site = match fields.next() {
                Some("0") => 1,
                Some("1") => 2,
                _ => return Err("invalid static practice goal".into()),
            };
            Ok((site, point(fields)?))
        })
        .collect::<Result<Vec<_>>>()?;
    if starts.len() != TRAINING_STARTS {
        return Err("invalid static practice start count".into());
    }
    let mut audit = Audit {
        graph_nodes: graph.len(),
        ..Audit::default()
    };
    for sample in samples.iter().filter(|s| s.row.alternative > 0) {
        let &(site, start) = starts
            .get(sample.start.checked_sub(1).ok_or("missing start")? as usize)
            .ok_or("historical sample has no provisioned start")?;
        if site != sample.row.goal {
            return Err("historical sample and provisioned goal differ".into());
        }
        let first = graph
            .get(usize::from(
                sample
                    .row
                    .selected
                    .checked_sub(1)
                    .ok_or("missing selected option")?,
            ))
            .ok_or("unknown recorded option")?;
        let second = graph
            .get((sample.row.alternative - 1) as usize)
            .ok_or("unknown recorded alternative")?;
        audit.observe(
            start,
            first,
            second,
            [
                sample.row.travel,
                sample
                    .row
                    .alternate_travel
                    .ok_or("missing alternative distance")?,
            ],
        );
    }
    Ok(audit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_model_distance_can_hide_different_attachment_geometry() {
        let graph = nodes(["0 120 48\n120 0 0", "121 0 0", "", ""]).unwrap();
        assert_eq!(graph.len(), 2);
        let mut audit = Audit::default();
        audit.observe([0.0; 3], &graph[0], &graph[1], [2500, 2500]);
        assert_eq!(audit.equal_rounded_distance, 1);
        assert_eq!(audit.equal_model_distance, 1);
        assert_eq!(audit.shared_seeded_corridor, 1);
        assert_eq!(
            audit.first_heading_delta_at_least_30_degrees_from_provisioned_xy,
            1
        );
        assert_eq!(audit.elevation_delta_at_least_32_units, 1);
        assert_eq!(
            audit.first_leg_horizontal_delta_at_least_64_units_from_provisioned_xy,
            0
        );
        audit.observe([120.0, 0.0, 0.0], &graph[0], &graph[1], [4096, 4550]);
        assert_eq!(audit.equal_rounded_distance, 1);
        assert_eq!(audit.equal_model_distance, 2);
        assert_eq!(audit.first_heading_unavailable, 1);
    }

    #[test]
    fn independent_seed_corridors_remain_distinguishable() {
        let graph = nodes(["0 150 0", "230 0 0", "", ""]).unwrap();
        let mut audit = Audit::default();
        audit.observe([0.0; 3], &graph[0], &graph[1], [1900, 2000]);
        assert_eq!(audit.observed_pairs, 1);
        assert_eq!(audit.shared_seeded_corridor, 0);
        assert_eq!(audit.equal_model_distance, 0);
        assert_eq!(
            audit.first_heading_delta_at_least_30_degrees_from_provisioned_xy,
            1
        );
        assert_eq!(
            audit.first_leg_horizontal_delta_at_least_64_units_from_provisioned_xy,
            1
        );
    }

    #[test]
    fn malformed_static_geometry_is_refused() {
        for line in ["0 1 2 3", "0 bad 1 2", "0 NaN 2", "16385 0 0"] {
            assert!(nodes([line, "", "", ""]).is_err());
        }
    }
}
