//! Observations only. The private owner decides whether to act on this frame.
use super::{
    distance, field_portrait, health_strip, hero_face, locate, palette, pixel, selection, Advance,
    Card, Deck, Slot, Thumb, STRIP,
};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stance {
    Unclear,
    Ready,
    Selected,
    Health,
    DimWithHealth,
}

// The red and white portrait has a red patch in its upper right. Use the
// spatial pattern as well as the palette. The card number is not an identity.
fn crest(face: &Thumb) -> bool {
    let contrast = |start: usize| {
        (0..4)
            .flat_map(|y| &face[8 * y + start..8 * y + start + 4])
            .map(|&[b, g, r]| i32::from(r) - i32::from(g.max(b)))
            .sum::<i32>()
    };
    let red = contrast(4);
    red >= 640 && red >= contrast(0) + 360
}

fn dimmed(old: &Thumb, now: &Thumb) -> bool {
    // Require preserved portrait relief and a local loss of color. A dim
    // ability is unavailable. Its cause and its effect are still unknown.
    let gray = |&[b, g, r]: &[u8; 3]| (u32::from(b) + 2 * u32::from(g) + u32::from(r)) / 4;
    let mut muted = 0;
    let mut error = 0;
    let mut low = 255;
    let mut high = 0;
    for (a, b) in old.iter().zip(now) {
        let span = |c: &[u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
        muted += u32::from(span(a) > 48 && span(b) < 22);
        low = low.min(gray(b));
        high = high.max(gray(b));
        error += gray(a).abs_diff(gray(b));
    }
    muted >= 16 && high - low > 85 && error < 64 * 40
}

fn read(px: &[u8], group: &[Slot; 4]) -> Option<(Stance, Card)> {
    let mut found = None;
    for (index, slot) in group.iter().enumerate() {
        let c = slot.origin;
        let face = field_portrait(px, c);
        let colors = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
        if !crest(&slot.face) {
            // The neighboring portraits must still occupy the same rails.
            // Ignore depleted troops and spells outside this group.
            if !hero_face(index, colors) || distance(&slot.face, &face) >= 85 || crest(&face) {
                return None;
            }
            continue;
        }
        if found.is_some() {
            return None;
        }
        let health = health_strip(px, c);
        if health && dimmed(&slot.face, &face) {
            found = Some((Stance::DimWithHealth, c));
            continue;
        }
        if !hero_face(1, colors) || !crest(&face) {
            return None;
        }
        let live = locate(px, &slot.face, c.width, Some(c));
        if !live.valid() || live.x.abs_diff(c.x) > 5 || live.error >= 95 {
            return None;
        }
        let stroke = selection(px, c).max(selection(px, live));
        let state = if health {
            Stance::Health
        } else if partial_strip(px, c) {
            Stance::Unclear
        } else if stroke < 65 {
            Stance::Ready
        } else if stroke >= 74 {
            Stance::Selected
        } else {
            Stance::Unclear
        };
        found = Some((state, live));
    }
    found
}

// Short or low-health bars must veto selection even when the longer green
// strip needed for positive confirmation is missing.
fn partial_strip(px: &[u8], c: Card) -> bool {
    let top = c.bottom - c.width * 5 / 4;
    (top.saturating_sub(9)..=top + 2).any(|y| {
        let mut run = 0;
        (c.x - c.width * 3 / 8..=c.x + c.width * 3 / 8).any(|x| {
            let [b, g, r] = pixel(px, x, y);
            let vivid = g.max(r) > 130 && g.max(r).saturating_sub(b) > 64;
            run = if vivid && r.abs_diff(g) > 45 {
                run + 1
            } else {
                0
            };
            run >= 5
        })
    })
}

#[repr(u16)]
#[derive(Debug, PartialEq, Eq)]
enum Advice {
    NoFront,
    Exposed,
    Weak,
    TooFar,
    Follow,
}

// Compare measured activity ahead with activity at the boundary. The latter
// is an exposure proxy, not a count of defenders or their attack radius.
// Unknown equipment adds a margin. Unknown scale increases it further.
fn compare(depth: u16, motion: u16, edge: u16, scale: bool) -> Advice {
    if edge >= 12 {
        Advice::Exposed
    } else if depth == 0 || motion < 12 {
        Advice::NoFront
    } else if depth > 56 {
        Advice::TooFar
    } else if motion < edge + if scale { 16 } else { 24 } {
        Advice::Weak
    } else {
        Advice::Follow
    }
}

impl Advance {
    // Same frame as the card. Only the current winner on each sealed lane
    // contributes. Even a single fresh edge flash can veto a dispatch.
    fn corridors(&self) -> Vec<[u16; 3]> {
        self.bands
            .iter()
            .enumerate()
            .map(|(i, bands)| {
                let (depth, level, side) = self.active[i]
                    .and_then(|f| {
                        let k = bands.iter().position(|b| b.center == f.center)?;
                        let (t, side) = STRIP[k];
                        Some((t, f.level, side))
                    })
                    .unwrap_or_default();
                let edge = bands[4].signal[3];
                // Do not mistake a new group across the lane for advance
                // of the observed group. Preserve the lateral band as well.
                [
                    compare(depth, level, edge, self.radius != 0) as u16,
                    depth,
                    (side + 1) as u16,
                ]
            })
            .collect()
    }
}

impl Deck {
    pub(in super::super) fn vanguard(&self, seq: u64, px: &[u8], advance: &Advance) -> String {
        let (state, c) = self
            .heroes
            .as_ref()
            .and_then(|g| read(px, g))
            .unwrap_or((Stance::Unclear, Card::default()));
        format!(
            r#"{{"seq":{seq},"stance":{},"x":{},"y":{},"corridors":{:?}}}"#,
            state as u8,
            c.x,
            c.bottom.saturating_sub(c.width / 2),
            advance.corridors()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Entry, W};
    use super::*;

    #[test]
    fn weak_evidence_or_an_unknown_scale_can_change_the_choice() {
        assert_eq!(compare(34, 20, 2, true), Advice::Follow);
        assert_eq!(compare(34, 20, 2, false), Advice::Weak);
        assert_eq!(compare(34, 32, 2, false), Advice::Follow);
        assert_eq!(compare(34, 90, 12, true), Advice::Exposed);
        assert_eq!(compare(74, 90, 0, true), Advice::TooFar);
        assert_eq!(compare(0, 90, 0, true), Advice::NoFront);
    }

    #[test]
    fn a_flash_can_veto_but_cannot_authorize_a_release() {
        let mut px = vec![0; super::super::super::BYTES];
        let mut a = Advance::new(
            &px,
            &[Entry {
                point: [210, 252, 250, 252, 99, 18],
                units: 10,
            }],
            0,
        );
        let paint = |frame: &mut [u8], [x, y]: [u16; 2], value: u8| {
            for y in usize::from(y) - 12..=usize::from(y) + 12 {
                for x in usize::from(x) - 14..=usize::from(x) + 14 {
                    let i = (y * W + x) * 4;
                    frame[i..i + 3].fill(value);
                }
            }
        };
        let inside = a.bands[0][1].center;
        let edge = a.bands[0][4].center;
        for (i, value) in [240, 65, 220, 80, 212].into_iter().enumerate() {
            paint(&mut px, inside, value);
            if i == 4 {
                paint(&mut px, edge, 205);
            }
            a.observe(&px, (i as u64 + 1) * 950_000);
            if i == 0 {
                assert_eq!(a.corridors(), [[0, 0, 1]]);
            }
            if i == 3 {
                assert_eq!(a.corridors(), [[4, 34, 1]]);
            }
        }
        assert_eq!(a.corridors(), [[1, 34, 1]]);
        a.observe(&px, 10_000_000);
        assert_eq!(a.corridors(), [[0, 0, 1]]);
    }

    #[test]
    fn portrait_shape_and_a_short_bar_have_independent_vetoes() {
        let mut face = [[30, 30, 30]; 64];
        for i in 0..32 {
            if i % 8 >= 4 {
                face[i] = [60, 90, 240];
            }
        }
        assert!(crest(&face));
        let mut swapped = face;
        for row in swapped.chunks_exact_mut(8) {
            row.reverse();
        }
        assert!(!crest(&swapped));
        assert!(!dimmed(&face, &[[42; 3]; 64]));
        assert!(dimmed(
            &face,
            &face.map(|p| if p[2] == 240 { [120; 3] } else { p })
        ));
        let mut px = vec![0; super::super::super::BYTES];
        let c = super::super::cell(407, 44);
        for x in 394..400 {
            let i = (482 * W + x) * 4;
            px[i..i + 3].copy_from_slice(&[50, 56, 214]);
        }
        assert!(!health_strip(&px, c));
        assert!(partial_strip(&px, c));
    }
}
