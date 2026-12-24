//! Depth-first traversal over an owned provider handle. Siblings are discovered
//! only when needed: the stack retains at most one next sibling per ancestor.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    pub index: usize,
    pub parent: Option<usize>,
    pub depth: usize,
    pub ordinal: usize,
}

struct Work<T> {
    element: T,
    parent: Option<usize>,
    depth: usize,
    ordinal: usize,
}

pub(super) fn walk<T>(
    root: T,
    max_nodes: usize,
    max_depth: usize,
    mut expired: impl FnMut() -> bool,
    mut first: impl FnMut(&T) -> Option<T>,
    mut next: impl FnMut(&T) -> Option<T>,
    mut emit: impl FnMut(&T, Position),
) -> Option<&'static str> {
    let mut pending = vec![Work { element: root, parent: None, depth: 0, ordinal: 0 }];
    let mut count = 0;
    let mut depth_limited = false;
    while let Some(Work { element, parent, depth, ordinal }) = pending.pop() {
        if expired() {
            return Some("time_budget");
        }
        if max_nodes > 0 && count >= max_nodes {
            return Some("node_budget");
        }
        let index = count;
        emit(&element, Position { index, parent, depth, ordinal });
        count += 1;
        if expired() {
            return Some("time_budget");
        }
        if max_nodes > 0 && count == max_nodes && !pending.is_empty() {
            return Some("node_budget");
        }
        // Look ahead by one sibling before descending. Unlike storing the
        // current handle as a continuation, a single-child chain retains no
        // ancestor handles. Siblings remain behind descendants on the stack.
        if let Some(parent) = parent {
            let sibling = next(&element);
            if expired() {
                return Some("time_budget");
            }
            if let Some(element) = sibling {
                if max_nodes > 0 && count == max_nodes {
                    return Some("node_budget");
                }
                pending.push(Work { element, parent: Some(parent), depth, ordinal: ordinal.saturating_add(1) });
            }
        }
        if max_depth > 0 && depth >= max_depth {
            depth_limited = true;
        } else {
            let child = first(&element);
            if expired() {
                return Some("time_budget");
            }
            if let Some(element) = child {
                pending.push(Work { element, parent: Some(index), depth: depth.saturating_add(1), ordinal: 0 });
            }
        }
    }
    depth_limited.then_some("depth_budget")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    fn tree(limit: usize, depth: usize) -> (Vec<(usize, Position)>, Option<&'static str>) {
        // 0 -> [1, 2, 3]; 1 -> [4, 5]; 4 -> [6]; 3 -> [7].
        let mut out = Vec::new();
        let reason = walk(0, limit, depth, || false,
            |n| match n { 0 => Some(1), 1 => Some(4), 4 => Some(6), 3 => Some(7), _ => None },
            |n| match n { 1 => Some(2), 2 => Some(3), 4 => Some(5), _ => None },
            |n, pos| out.push((*n, pos)));
        (out, reason)
    }

    #[test]
    fn full_preorder_and_parent_ordinals() {
        let (nodes, reason) = tree(0, 0);
        assert_eq!(reason, None);
        let got: Vec<_> = nodes.into_iter().map(|(n,p)| (n,p.index,p.parent,p.depth,p.ordinal)).collect();
        assert_eq!(got, vec![(0,0,None,0,0),(1,1,Some(0),1,0),(4,2,Some(1),2,0),
            (6,3,Some(2),3,0),(5,4,Some(1),2,1),(2,5,Some(0),1,1),
            (3,6,Some(0),1,2),(7,7,Some(6),2,0)]);
    }

    #[test]
    fn node_cap_emits_exact_prefix_and_exact_fit_is_complete() {
        let (full, _) = tree(0, 0);
        for limit in 1..full.len() {
            let (nodes, reason) = tree(limit, 0);
            assert_eq!(nodes, full[..limit]);
            assert_eq!(reason, Some("node_budget"));
        }
        assert_eq!(tree(full.len(), 0), (full, None));
    }

    #[test]
    fn depth_cap_preserves_parent_indices_and_priority() {
        let (nodes, reason) = tree(0, 1);
        assert_eq!(nodes.iter().map(|(n,_)| *n).collect::<Vec<_>>(), vec![0,1,2,3]);
        assert_eq!(reason, Some("depth_budget"));
        assert_eq!(tree(3, 1).1, Some("node_budget"));
        assert_eq!(tree(4, 1).1, Some("depth_budget"));
    }

    #[test]
    fn deadline_is_checked_before_provider_calls() {
        let emitted = Cell::new(0);
        let reason = walk(0, 0, 0, || emitted.get() > 0,
            |_| -> Option<usize> { panic!("provider called after deadline") },
            |_| -> Option<usize> { panic!("provider called after deadline") },
            |_, _| emitted.set(emitted.get()+1));
        assert_eq!(emitted.get(), 1);
        assert_eq!(reason, Some("time_budget"));
        let reason = walk(0, 0, 0, || true, |_| None, |_| None, |_,_| panic!("expired emit"));
        assert_eq!(reason, Some("time_budget"));
    }

    // Non-cloneable representative handles expose live ownership and drop.
    struct Handle { n: usize, live: Rc<Cell<usize>>, peak: Rc<Cell<usize>> }
    impl Handle {
        fn new(n: usize, live: &Rc<Cell<usize>>, peak: &Rc<Cell<usize>>) -> Self {
            live.set(live.get()+1); peak.set(peak.get().max(live.get()));
            Self { n, live: live.clone(), peak: peak.clone() }
        }
        fn other(&self, n: usize) -> Self { Self::new(n, &self.live, &self.peak) }
    }
    impl Drop for Handle { fn drop(&mut self) { self.live.set(self.live.get()-1); } }

    #[test]
    fn wide_tree_has_constant_live_handle_count() {
        for (limit, expected, reason) in [(0, 10001, None), (10, 10, Some("node_budget"))] {
            let live = Rc::new(Cell::new(0)); let peak = Rc::new(Cell::new(0));
            let mut emitted = 0;
            let result = walk(Handle::new(0,&live,&peak), limit, 0, || false,
                |h| (h.n == 0).then(|| h.other(1)),
                |h| (h.n < 10000).then(|| h.other(h.n+1)),
                |h,p| { assert_eq!(h.n,p.index); emitted += 1; });
            assert_eq!((emitted,result), (expected,reason));
            assert_eq!(peak.get(),2);
            assert_eq!(live.get(),0);
        }
    }
    #[test]
    fn deep_single_child_chain_does_not_pin_ancestors() {
        let live = Rc::new(Cell::new(0)); let peak = Rc::new(Cell::new(0));
        let mut emitted = 0;
        let result = walk(Handle::new(0,&live,&peak), 0, 0, || false,
            |h| (h.n < 10000).then(|| h.other(h.n+1)), |_| None,
            |h,p| { assert_eq!(h.n,p.depth); emitted += 1; });
        assert_eq!((emitted,result), (10001,None));
        assert_eq!(peak.get(),2);
        assert_eq!(live.get(),0);
    }

    #[test]
    fn deadline_is_checked_after_last_provider_call() {
        for expire_in_next in [false, true] {
            let expired = Cell::new(false);
            let reason = walk(0, 0, 0, || expired.get(),
                |n| if expire_in_next && *n == 0 { Some(1) } else { expired.set(true); None },
                |_| { expired.set(true); None }, |_,_| {});
            assert_eq!(reason, Some("time_budget"));
        }
    }
}
