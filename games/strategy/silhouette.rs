//! Anonymous, normalized BGRA input. No map identity or scene-specific colors.
//! The thin rim has two projected slopes. Vote along a line only where
//! both flanks support a local increase in red relative to green and blue.
//! Sampled approaches are for visualization, never evidence of legal input.
#[derive(Clone, Copy, Debug)]
struct Rim {
    x: usize,
    y: usize,
    dir: usize,
}
type Site = [u16; 6];
const DIM: usize = 960;
const END: usize = 444;
pub(super) const RADIUS: usize = 15;

fn project(x: usize, y: usize) -> [i32; 4] {
    let a = x as i32 * 3;
    let b = y as i32 * 4;
    [a + b, a - b, b - a, -a - b]
}

// A thin decoration can move an extreme out past a long visible side.
// With only one well-backed extreme, require a coherent segment on every
// quadrant at a similar scale. These traces can corroborate the field only.
// They never move a support line inward or authorize an additional side.
fn corroborated(
    columns: &[Option<(usize, usize)>; DIM],
    support: [i32; 4],
    votes: [usize; 4],
) -> bool {
    let Some(anchor) = votes.iter().position(|&n| n >= 48) else {
        return false;
    };
    let origin = project(DIM / 2, 237);
    let radius = support[anchor] - origin[anchor];
    if radius <= 0 {
        return false;
    }
    (0..4).all(|k| {
        let mut band = [0; DIM];
        for (x, &column) in columns.iter().enumerate() {
            let Some((hi, lo)) = column else { continue };
            let lower = k % 2 == 0;
            let y = if lower { lo } else { hi };
            if (x >= DIM / 2) != (k < 2) || (y >= 237) != lower {
                continue;
            }
            let v = project(x, y)[k];
            let d = v - origin[k];
            if (3 * radius..=5 * radius).contains(&(4 * d)) && (k != anchor || support[k] - v <= 30)
            {
                band[x] = d;
            }
        }
        // Three pixels of perpendicular spread, with at most four holes.
        band.windows(36).any(|window| {
            let mut min = i32::MAX;
            let mut max = 0;
            let mut count = 0;
            for &d in window {
                if d != 0 {
                    min = min.min(d);
                    max = max.max(d);
                    count += 1;
                }
            }
            count >= 32 && max - min <= 15
        })
    })
}

// Sample only the floor inside an already clear disk. Keep boundary pixels,
// clearance and line-of-sight at native resolution in both passes.
fn floor_score<const DIAGONALS: bool>(px: &[u8], u: usize, v: usize) -> (usize, bool) {
    let smooth = |x: usize, y: usize| {
        let p = (x + y * DIM) * 4;
        let row = DIM * 4;
        std::array::from_fn::<u8, 3, _>(|k| {
            let at = p + k;
            let cross = [at, at - 4, at + 4, at - row, at + row]
                .map(|i| u16::from(px[i]))
                .into_iter()
                .sum::<u16>();
            if DIAGONALS {
                let corners = [at - row - 4, at - row + 4, at + row - 4, at + row + 4]
                    .map(|i| u16::from(px[i]))
                    .into_iter()
                    .sum::<u16>();
                ((cross + corners + 4) / 9) as u8
            } else {
                ((cross + 2) / 5) as u8
            }
        })
    };
    let variation = |a: [u8; 3], b: [u8; 3]| {
        a.into_iter()
            .zip(b)
            .map(|(x, y)| u16::from(x.abs_diff(y)))
            .sum::<u16>()
    };
    // Adjacent samples share both slope endpoints. Smooth the patch once.
    let mut tile = [[[0u8; 3]; 26]; 26];
    for (dy, row) in tile.iter_mut().enumerate() {
        for (dx, value) in row.iter_mut().enumerate() {
            *value = smooth(u - 12 + dx, v - 12 + dy);
        }
    }
    let center = tile[12][12];
    let mut total = 0;
    let mut good = 0;
    let mut sharp = false;
    for j in 0usize..25 {
        for i in 0usize..25 {
            if i.abs_diff(12).pow(2) + j.abs_diff(12).pow(2) > 144 {
                continue;
            }
            let c = tile[j][i];
            let slope = variation(c, tile[j][i + 1]).max(variation(c, tile[j + 1][i]));
            let span = variation(c, center);
            good += usize::from(slope < 55 && span < 108);
            sharp |= slope >= 95 || span >= 140;
            total += 1;
        }
    }
    (good * 100 / total, sharp)
}

type Reading = (Vec<Site>, Vec<[u16; 3]>, usize, usize);

pub(super) fn entries(px: &[u8], map: &mut [u32; 16]) -> Reading {
    scan(px, map).0
}

// The projected approach needs the original thin strokes, including short
// fragments that did not have enough votes to become part of the silhouette.
pub(super) struct Ground<'a> {
    pub(super) pixels: &'a [u8],
    pub(super) red: Vec<u8>,
}

#[inline(always)]
pub(super) fn stroke(img: &[u8], x: usize, y: usize) -> bool {
    let delta = |x: usize, y: usize| {
        let p = 4 * (y * 960 + x);
        let [b, g, r] = [img[p], img[p + 1], img[p + 2]].map(i32::from);
        (2 * r - b - g, r, g, b)
    };
    let (s, r, g, b) = delta(x, y);
    if r < 60 {
        return false;
    }
    let (up, ru, gu, bu) = delta(x, y - 4);
    let (lo, rl, gl, bl) = delta(x, y + 4);
    // Compare both channels with the two flanks on tinted terrain.
    let visible = r >= g + 19 && r >= b + 17 && s >= 68;
    let mixed = r - g > (ru - gu).max(rl - gl) + 26
        && r - b > (ru - bu).max(rl - bl) + 26
        && r >= (ru + rl) / 2 - 12;
    s > up.max(lo) + 34 && (visible || mixed)
}

pub(super) fn scan<'a>(px: &'a [u8], map: &mut [u32; 16]) -> (Reading, Ground<'a>) {
    map.fill(0);
    if px.len() != 4 * 960 * 540 {
        return (
            Reading::default(),
            Ground {
                pixels: px,
                red: Vec::new(),
            },
        );
    }
    let mut red = vec![0u8; DIM * END];
    for y in 23..435 {
        for x in 121..839 {
            if stroke(px, x, y) {
                red[y * DIM + x] = 1;
            }
        }
    }
    let ground = Ground { pixels: px, red };
    (trace(&ground, map), ground)
}

#[inline(always)]
fn trace(ground: &Ground<'_>, map: &mut [u32; 16]) -> Reading {
    let px = ground.pixels;
    let red = &ground.red;
    let mut outline = vec![false; DIM * END];
    let mut perimeter = Vec::new();
    for y in 40usize..434 {
        for x in 133usize..827 {
            if red[x + 960 * y] == 0 {
                continue;
            }
            let support = |sign: i32| -> usize {
                (-14i32..=14)
                    .filter(|k| {
                        let j = (y as i32 + sign * k * 3 / 4) as usize;
                        j < 439
                            && (-1i32..=1).any(|d| {
                                red[(j as i32 + d) as usize * 960 + (x as i32 + k) as usize] == 1
                            })
                    })
                    .count()
            };
            let v = support(1).max(support(-1));
            if v >= 21 {
                outline[y * DIM + x] = true;
                map[(y - 40) / 25] |= 1 << ((x - 100) / 25);
            }
        }
    }
    let mut outer = Vec::new();
    let mut edges = 0;
    for y in 27..END - 7 {
        let left = (133..828).find(|x| outline[y * DIM + x]);
        let right = (133..828).rev().find(|x| outline[y * DIM + x]);
        if let (Some(a), Some(b)) = (left, right) {
            if b - a > 80 {
                edges += 1;
                if y % 4 == 0 {
                    perimeter.push([y as u16, a as u16, b as u16]);
                }
                outer.push(Rim { x: a, y, dir: 0 });
                outer.push(Rim { x: b, y, dir: 1 });
            }
        }
    }
    // Retain the outermost observation per column. For a fixed x every
    // projection is monotone in y, so these two values also give the exact
    // four maxima and the same distinct-column votes as the full mask.
    let mut vertical = 0;
    let mut columns = [None; DIM];
    for x in 132..828 {
        let a = (40..434).find(|y| outline[y * DIM + x]);
        let b = (40..434).rev().find(|y| outline[y * DIM + x]);
        if let (Some(hi), Some(lo)) = (a, b) {
            columns[x] = Some((hi, lo));
            if (145..815).contains(&x) && lo - hi > 74 {
                vertical += 1;
                outer.push(Rim { x, y: hi, dir: 2 });
                outer.push(Rim { x, y: lo, dir: 3 });
            }
        }
    }
    if edges < 116 || vertical < 137 {
        return (Vec::new(), perimeter, edges, vertical);
    }
    // A clipped edge or a gap in a red line must never expose an inner court.
    // In this projection the four outward edge normals are (+/-3,+/-4).
    // Only propose an approach beyond a support line of the complete silhouette.
    let peaks = || {
        columns.iter().enumerate().filter_map(|(x, col)| {
            let (hi, lo) = (*col)?;
            let top = project(x, hi);
            let bottom = project(x, lo);
            Some([bottom[0], top[1], bottom[2], top[3]])
        })
    };
    let mut support = [i32::MIN; 4];
    for peak in peaks() {
        for i in 0..4 {
            support[i] = support[i].max(peak[i]);
        }
    }
    let mut votes = [0usize; 4];
    for peak in peaks() {
        for i in 0..4 {
            votes[i] += usize::from(support[i] - peak[i] <= 30);
        }
    }
    if votes.iter().filter(|n| **n >= 24).count() < 2 && !corroborated(&columns, support, votes) {
        return (vec![], perimeter, edges, vertical);
    }
    let mut ranked = Vec::new();
    let mut tiled = Vec::new();
    let strong_sides = votes.iter().filter(|n| **n >= 48).count() >= 2;
    for Rim { x, y, dir } in outer {
        let (dx, dy) = [(-1_i32, 0), (1, 0), (0, -1), (0, 1)][dir];
        // Red should be a narrow line. A broad band is scenery or an object.
        if y < 9 || y + 8 >= END {
            continue;
        }
        let broad = (-8_i32..=8)
            .filter(|k| red[(y as i32 + dy * k) as usize * DIM + (x as i32 + dx * k) as usize] != 0)
            .count();
        if broad > 8 {
            continue;
        }
        for advance in [36, 42, 49] {
            let u = x as i32 + dx * advance;
            let v = y as i32 + dy * advance;
            if !(195..=765).contains(&u) || !(58..=422).contains(&v) {
                continue;
            }
            let (u, v) = (u as usize, v as usize);
            let edge_pad = project(u, v)
                .into_iter()
                .enumerate()
                .filter(|(i, _)| votes[*i] >= 24)
                .map(|(i, v)| (v - support[i]) / 5)
                .max()
                .unwrap_or(-1);
            if edge_pad < 20 {
                continue;
            }
            let mut margin = usize::MAX;
            let mut safe = true;
            'pad: for j in v - 19..=v + 19 {
                if !red[j * DIM + u - 19..=j * DIM + u + 19].contains(&1) {
                    continue;
                }
                for i in u - 19..=u + 19 {
                    let d2 = i.abs_diff(u).pow(2) + j.abs_diff(v).pow(2);
                    if red[j * DIM + i] != 0 {
                        margin = margin.min(d2);
                        if d2 <= RADIUS * RADIUS {
                            safe = false;
                            break 'pad;
                        }
                    }
                }
            }
            if !safe {
                continue;
            }
            let (score, sharp) = floor_score::<false>(px, u, v);
            let seam = score < 95;
            // A thin tile seam can produce moderate gradients under a cross
            // kernel. Recheck only near misses with two well-supported sides.
            // Never smooth over a strong edge or displace a primary approach.
            if seam && (!ranked.is_empty() || !strong_sides || sharp || score < 90) {
                continue;
            }
            // Line-of-sight to the *outer* frame on a 9px ray bundle. Reject
            // narrow holes, disconnected forbidden islands, and ambiguous sides.
            if (-4_i32..=4).any(|d| {
                let mut a = u as i32 + d * dy;
                let mut b = v as i32 + d * dx;
                while (132..828).contains(&a) && (19..END as i32 - 2).contains(&b) {
                    if outline[b as usize * DIM + a as usize] {
                        return true;
                    }
                    a += dx;
                    b += dy;
                }
                false
            }) {
                continue;
            }
            let score = if seam {
                let (filtered, _) = floor_score::<true>(px, u, v);
                if filtered < 95 {
                    continue;
                }
                filtered
            } else {
                score
            };
            let clearance = if margin == usize::MAX {
                20
            } else {
                (margin as f64).sqrt() as usize
            }
            .min(20);
            let candidates = if seam { &mut tiled } else { &mut ranked };
            candidates.push((
                score + clearance - (advance as usize - 36) / 4,
                [u, v, x, y, score, clearance.min(edge_pad as usize)],
            ));
            if !seam {
                break;
            }
        }
    }
    if ranked.is_empty() {
        ranked = tiled;
    }
    ranked.sort_unstable_by(|a, b| b.cmp(a));
    let mut accepted: Vec<Site> = Vec::new();
    for (_, p) in ranked {
        if accepted.iter().any(|q| {
            let x = p[0].abs_diff(usize::from(q[0]));
            let y = p[1].abs_diff(usize::from(q[1]));
            x * x + y * y * 16 / 9 < 28 * 28
        }) {
            continue;
        }
        accepted.push(p.map(|i| i as u16));
        if accepted.len() == 64 {
            break;
        }
    }
    (accepted, perimeter, edges, vertical)
}
