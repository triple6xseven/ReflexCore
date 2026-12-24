//! Direction is a property of observed text rows. It cannot confirm wheel
//! delivery, identify a menu item or authorize a click.
use super::{clean, number_like, Label};
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub(super) struct RowMotion {
    pub(super) dy: i32,
    pub(super) upper: u8,
    pub(super) lower: u8,
}

// Label count is capped by the OCR reader (48). Avoid a text index and any
// persisted strings. Require two independently named rows that moved together.
// A fixed header, changing count or repeated button cannot establish motion.
pub(super) fn estimate(old: &[Label], now: &[Label], height: u32) -> Option<RowMotion> {
    let mut support: Option<RowMotion> = None;
    let mut lo = i32::MAX;
    let mut hi = i32::MIN;
    for (i, label) in now.iter().enumerate() {
        let name = clean(&label.text);
        if name.chars().filter(|c| c.is_alphabetic()).take(3).count() < 3
            || number_like(name)
            || now
                .iter()
                .filter(|other| clean(&other.text).eq_ignore_ascii_case(name))
                .count()
                != 1
        {
            continue;
        }
        let mut matches = old
            .iter()
            .filter(|other| clean(&other.text).eq_ignore_ascii_case(name));
        let Some(before) = matches.next() else {
            continue;
        };
        if matches.next().is_some() || clean(&before.text) != name {
            continue;
        }
        let dy = label.top as i32 - before.top as i32;
        let h = label.bottom - label.top;
        let tolerance = 2.max(h / 5);
        if dy.unsigned_abs() < (h / 2).max(5)
            || dy.unsigned_abs() > height / 2
            || label.left.abs_diff(before.left) > tolerance
            || label.right.abs_diff(before.right) > tolerance
            || (before.bottom - before.top).abs_diff(h) > tolerance
        {
            continue;
        }
        lo = lo.min(dy);
        hi = hi.max(dy);
        if hi.abs_diff(lo) > 3 {
            return None;
        }
        let entry = (i + 1) as u8;
        let witness = support.get_or_insert(RowMotion {
            dy,
            upper: entry,
            lower: entry,
        });
        if label.top < now[witness.upper as usize - 1].top {
            witness.upper = entry;
        }
        if label.top > now[witness.lower as usize - 1].top {
            witness.lower = entry;
        }
    }
    let mut witness = support?;
    let top = &now[witness.upper as usize - 1];
    let bottom = &now[witness.lower as usize - 1];
    if top.bottom.saturating_add(4) > bottom.top {
        return None;
    }
    witness.dy = (hi + lo) / 2;
    Some(witness)
}
