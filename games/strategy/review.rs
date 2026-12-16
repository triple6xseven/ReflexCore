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
