//! Infer card pitch from repeated, tall vertical transitions, not from slot count.
//! This is an observation of the HUD, not the identity or capacity of an army.
#[derive(Clone, Debug, PartialEq)]
pub struct Ruler {
    pub step_tenths: u16,
    pub intervals: usize,
    pub matched: usize,
    pub height: u16,
    pub rails: Vec<u16>,
}
fn median(a: &mut [u16]) -> u16 {
    a.sort_unstable();
    (a[(a.len() - 1) / 2] + a[a.len() / 2]) / 2
}
impl Ruler {
    pub fn from_rails(rails: &[[u16; 3]]) -> Option<Self> {
        if !(4..=180).contains(&rails.len())
            || rails.windows(2).any(|p| p[0][1] >= p[1][0])
            || rails
                .iter()
                .any(|&[a, b, h]| a > b || b >= 960 || h == 0 || h > 96)
        {
            return None;
        }
        let mut tall = rails.iter().map(|r| r[2]).collect::<Vec<_>>();
        tall.sort_unstable_by(|a, b| b.cmp(a));
        let height = median(&mut tall[..4]);
        if height < 32 {
            return None;
        }
        let mut merged: Vec<[u16; 2]> = Vec::new();
        for &[a, b, h] in rails {
            if h * 10 < height * 8 || b - a > 16 {
                continue;
            }
            if let Some(last) = merged.last_mut() {
                if a - last[1] <= 12 && b - last[0] <= 16 {
                    last[1] = b;
                    continue;
                }
            }
            merged.push([a, b]);
        }
        let line: Vec<u16> = merged.iter().map(|r| (r[0] + r[1] + 1) / 2).collect();
        if line.len() < 4 {
            return None;
        }
        let gaps: Vec<u16> = line.windows(2).map(|p| p[1] - p[0]).collect();
        let mut fits = vec![];
        for pitch in 295..=870u16 {
            if !(height * 6..=height * 14).contains(&pitch) {
                continue;
            }
            let eps = (pitch / 10).clamp(35, 65);
            let mut weight = 0u32;
            let mut hits = 0;
            let mut run = 0;
            let mut best = 0;
            for &gap in &gaps {
                let err = (gap * 10).abs_diff(pitch);
                if err <= eps {
                    weight += u32::from(2 * eps - err) * 200 / u32::from(eps);
                    hits += 1;
                    run += 1;
                    best = best.max(run);
                } else {
                    run = 0;
                }
            }
            if hits >= 3 && best >= 2 && 5 * hits >= 3 * gaps.len() {
                fits.push((weight, hits, pitch));
            }
        }
        let (_, matched, step_tenths) = fits.into_iter().max()?;
        Some(Self {
            step_tenths,
            intervals: gaps.len(),
            matched,
            height,
            rails: line,
        })
    }
    pub fn compatible(&self, other: &Self) -> bool {
        self.step_tenths.abs_diff(other.step_tenths) <= 20
            && self.height.abs_diff(other.height) <= 5
            && self.rails.len() == other.rails.len()
            && self
                .rails
                .iter()
                .zip(&other.rails)
                .all(|(&x, &y)| x.abs_diff(y) <= 3)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rails(first: u16, pitch: u16, n: u16) -> Vec<[u16; 3]> {
        let mut result = vec![];
        for i in 0..n {
            let x = first + i * pitch;
            result.push([x, x + 2, pitch + 2]);
            result.push([x + 6, x + 6, pitch]);
            result.push([x + 17, x + 19, pitch / 2]);
        }
        result
    }
    #[test]
    fn pitch_is_not_an_inventory() {
        for n in [4, 7, 10] {
            let x = Ruler::from_rails(&rails(150, 60, n)).unwrap();
            let y = Ruler::from_rails(&rails(122, 43, n)).unwrap();
            assert_eq!(x.step_tenths, 600);
            assert_eq!(y.step_tenths, 430);
            assert!(!x.compatible(&y));
            assert_eq!(x.intervals, usize::from(n - 1));
        }
    }
    #[test]
    fn weak_irregular_or_displaced_is_not_a_stable_row() {
        let a = Ruler::from_rails(&rails(137, 54, 10)).unwrap();
        assert!(!a.compatible(&Ruler::from_rails(&rails(144, 54, 10)).unwrap()));
        assert!(
            Ruler::from_rails(&[[60, 62, 55], [101, 103, 54], [174, 177, 53], [228, 231, 55]])
                .is_none()
        );
        assert!(
            Ruler::from_rails(&[[60, 62, 29], [102, 103, 27], [144, 147, 29], [186, 191, 28]])
                .is_none()
        );
    }
}
