//! Export coarse evidence for replay in Studio. An excerpt contains no raw
//! frames, absolute coordinates, session credentials, action or score fields.
use super::{Evidence, Phase};
use std::fmt::Write;

impl Evidence {
    /// An excerpt starts at elapsed_ms = 0. Observer time excludes acquisition
    /// and the original image extractor. A missing edge remains a hole.
    pub fn review_row(&self, elapsed_ms: u32, observer_us: u32) -> Option<String> {
        if !matches!(
            self.phase,
            Phase::Changed | Phase::Observing | Phase::Partial | Phase::Estimates
        ) || elapsed_ms > 220_000
            || self.sample_rows < 27
            || observer_us > 500_000
        {
            return None;
        }
        let [a, b, c, r] = self.shares();
        let [greedy, low, chosen] = self.costs().map(|x| x.unwrap_or(0));
        let flag = self.routes.reason as u32;
        let mut line=format!("{elapsed_ms} {} {} {} {} {} {a} {b} {c} {r} {observer_us} {} {} {greedy} {low} {chosen} {} {flag}",
             self.pitch_tenths,self.sample_rows,self.estimates(),self.candidates(),self.compared(),
             self.tracked,u8::from(self.capped()),self.sectors());
        for (edge, [peaks, sites, proposed]) in self.rim.into_iter().zip(self.overlay()) {
            write!(line, " {edge} {peaks} {sites} {proposed}").ok()?;
        }
        Some(line)
    }
}

/// Offline only. A reduced diagram cannot stand in for a live Frame. Use
/// one common texture-unknown penalty, one cell per feature and the least
/// favorable patch/clearance accepted by the original observer. No gesture
/// or camera coordinate is recoverable from the output.
#[derive(Default)]
pub struct Replan {
    history: super::outlook::History,
    comparison: Option<super::outlook::Timing>,
}

impl Replan {
    pub fn with_confirmation() -> Self {
        Self {
            comparison: Some(super::outlook::Timing::ReplayWithConfirmation),
            ..Self::default()
        }
    }

    /// One review owns one continuous quantity scenario. An interrupted or
    /// incomplete frame drops both the proposal and its controls.
    pub fn with_adjustment() -> Self {
        Self {
            comparison: Some(super::outlook::Timing::ReplayWithGroups),
            ..Self::default()
        }
    }

    pub fn forecast(
        &mut self,
        ordinal: u64,
        mask: &[[u32; 3]; 16],
    ) -> Option<(Evidence, super::outlook::Outlook)> {
        self.forecast_stack(ordinal, mask, None)
    }

    /// Re-evaluate one repeated counter on the reduced map. The percentage
    /// history is unchanged. No count is shared with another stack.
    pub fn forecast_stack(
        &mut self,
        ordinal: u64,
        mask: &[[u32; 3]; 16],
        count: Option<u16>,
    ) -> Option<(Evidence, super::outlook::Outlook)> {
        let old = std::mem::take(&mut self.history);
        if ordinal == 0 || !old.precedes(ordinal) {
            return None;
        }
        let mut state = Evidence::new(Phase::Partial, 0);
        for (row, &[edge, patches, options]) in mask.iter().enumerate() {
            if (edge | patches | options) >> 30 != 0 {
                return None;
            }
            state.rim[row] = edge;
            for x in 0..30u16 {
                let (u, v) = (112 + 25 * x, 52 + 25 * row as u16);
                if patches & (1 << x) != 0 {
                    state.points.push(super::Blob {
                        at: [u, v],
                        width: 25,
                        strength: 96,
                    });
                }
                if options & (1 << x) != 0 {
                    state.sites.push([u, v, u, v, 95, 15]);
                }
            }
        }
        if !(4..=80).contains(&state.points.len())
            || !(1..=64).contains(&state.sites.len())
            || state.rim.iter().all(|n| *n == 0)
        {
            return None;
        }
        let started = std::time::Instant::now();
        let budget = std::time::Duration::from_millis(12);
        let unknown = [0; super::GRID];
        state.routes = super::rank(&state.points, &state.sites, &unknown, started, budget, None);
        let timing = self.comparison.unwrap_or(super::outlook::Timing::Replay);
        let (estimate, plan) = state.project(&unknown, started, budget, &old, count, timing)?;
        if timing == super::outlook::Timing::ReplayWithGroups
            && estimate.recheck.is_some()
            && estimate.frozen.is_none()
        {
            return None;
        }
        if !estimate.capped {
            self.history = old;
            self.history.record(ordinal, &plan, &state.sites, &estimate);
        }
        Some((state, estimate))
    }
}
