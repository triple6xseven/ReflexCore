//! A small page near the end of a known candidate range need not buffer every
//! matching ordinal. The range is an upper bound; filters can still reject rows.
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(crate) struct TailWindow<T: Ord> {
    heap: BinaryHeap<Reverse<T>>,
    capacity: usize,
    count: usize,
}

impl<T: Ord> TailWindow<T> {
    pub(crate) fn for_page(upper: usize, offset: usize) -> Option<Self> {
        let capacity = upper.saturating_sub(offset);
        // Keep only small suffixes; middle pages keep the linear selection plan.
        if capacity > 256 || capacity * std::mem::size_of::<T>() > upper * 4 {
            return None;
        }
        Some(Self {
            heap: BinaryHeap::with_capacity(capacity),
            capacity,
            count: 0,
        })
    }

    pub(crate) fn push(&mut self, rank: impl FnOnce() -> T) {
        self.count += 1;
        if self.capacity == 0 {
            return;
        }
        let rank = rank();
        if self.heap.len() < self.capacity {
            self.heap.push(Reverse(rank));
        } else if let Some(mut least) = self.heap.peek_mut() {
            if rank > least.0 {
                *least = Reverse(rank);
            }
        }
    }

    pub(crate) fn page(self, offset: usize, limit: usize) -> (Vec<T>, usize) {
        let start = self.count - self.heap.len();
        let rows = self
            .heap
            .into_sorted_vec()
            .into_iter()
            .rev()
            .skip(offset.saturating_sub(start))
            .take(limit)
            .map(|r| r.0)
            .collect();
        (rows, self.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suffix_page_matches_full_order_for_filtered_candidates_and_ties() {
        let upper = 10_000;
        for offset in [upper - 256, upper - 77, upper - 1, upper, upper + 1] {
            for reject_every in [None, Some(99), Some(3), Some(1)] {
                let mut reference = Vec::new();
                let mut window = TailWindow::for_page(upper, offset).unwrap();
                for i in 0..upper {
                    if reject_every.is_some_and(|n| i % n == 0) {
                        continue;
                    }
                    let row = ((53 * i + 41) % 97, i);
                    reference.push(row);
                    window.push(|| {
                        assert!(offset < upper);
                        row
                    });
                }
                reference.sort_unstable();
                let (page, count) = window.page(offset, 50);
                assert_eq!(count, reference.len());
                assert_eq!(
                    page,
                    reference
                        .into_iter()
                        .skip(offset)
                        .take(50)
                        .collect::<Vec<_>>()
                );
            }
        }
        assert!(TailWindow::<(usize, usize)>::for_page(upper, 42).is_none());
    }
}
