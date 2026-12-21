//! Single-use timeline for a timed field in the private lab. No control surface.
//! Timestamps use monotonic milliseconds from the capture, never wall time.
pub const SCOUT: u64 = 30_000;
pub const ACTION: u64 = 180_000;
const COMMIT_MARGIN: u64 = 1_500;
const SPAN: u64 = 600;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Transit,
    Preview,
    Deployment,
    Running,
    Replay,
    Final,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Waiting,
    Scouting,
    Battle,
    ObservedLate,
    Playback,
    Expired,
    Ended,
    Invalid,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    state: Phase,
    last: Option<u64>,
    opened: Option<u64>,
    end: Option<u64>,
}
impl Clock {
    pub fn state(&self) -> Phase {
        self.state
    }
    pub fn remaining(&self, now: u64) -> Option<u64> {
        if self.last.is_none_or(|t| now < t) {
            return None;
        }
        match self.state {
            Phase::Scouting => self
                .opened
                .map(|s| s.saturating_add(SCOUT).saturating_sub(now)),
            Phase::Battle => self.end.map(|d| d.saturating_sub(now)),
            _ => None,
        }
    }
    // A planning cutoff, never a deployment permit. A paused or expired capture
    // cannot extend the window. A late observation does not get a fresh timer.
    pub fn planning_ms(&self, now: u64) -> u64 {
        if self.state != Phase::Scouting || self.last.is_none_or(|s| now < s || now - s > SPAN) {
            return 0;
        }
        self.remaining(now)
            .unwrap_or(0)
            .saturating_sub(COMMIT_MARGIN)
    }
    /// A cue can close the opening without providing any evidence of a result.
    pub fn interrupt(&mut self) {
        if !matches!(self.state, Phase::Playback | Phase::Ended | Phase::Expired) {
            self.state = Phase::Invalid;
        }
    }

    /// Discard links between frames after a gap. A known deadline never moves
    /// forward and an already retired opening never becomes available again.
    pub fn lose_continuity(&mut self) {
        if self.state == Phase::Waiting {
            self.last = None;
        }
    }

    pub fn opening_closed(&self, now: u64) -> bool {
        match self.state {
            Phase::Waiting | Phase::ObservedLate => false,
            Phase::Scouting => self.remaining(now).is_none_or(|t| t <= COMMIT_MARGIN),
            _ => true,
        }
    }

    pub fn update(&mut self, at: u64, event: Event) -> Phase {
        use Phase::*;
        if matches!(self.state, Ended | Invalid | Playback) {
            return self.state;
        }
        let prev = self.last;
        if prev.is_some_and(|p| at <= p) {
            self.state = Invalid;
            return Invalid;
        }
        self.last = Some(at);
        if event == Event::Replay {
            self.state = Playback;
            return self.state;
        }
        if event == Event::Final {
            self.state = Ended;
            return self.state;
        }
        if matches!(self.state, Expired | ObservedLate) {
            return self.state;
        }
        if event == Event::Transit {
            if self.state != Waiting {
                self.state = Invalid;
            }
            return self.state;
        }
        if self.state == Waiting {
            if event != Event::Preview || prev.is_none_or(|s| at - s > 1_800) {
                self.state = ObservedLate;
                return self.state;
            }
            // The true appearance is in [last transition frame, first field].
            // Use the earlier bound, with no reset on camera or geometry changes.
            self.opened = prev;
            self.state = Scouting;
        }
        let cutoff = self.opened.unwrap().saturating_add(SCOUT);
        if self.state == Scouting
            && (at >= cutoff || matches!(event, Event::Deployment | Event::Running))
        {
            // No deployment may reset an elapsed scouting window. When a running
            // field is first seen after a gap, retain the earliest possible start.
            let began = match event {
                Event::Preview => cutoff,
                _ => prev.unwrap_or(at).min(cutoff),
            };
            self.end = Some(began.saturating_add(ACTION));
            self.state = Battle;
        }
        if self.end.is_some_and(|d| at >= d) {
            self.state = Expired;
        }
        self.state
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_from_appearance() {
        let mut c = Clock::default();
        for t in [10, 100, 7500, 9100] {
            assert_eq!(c.update(t, Event::Transit), Phase::Waiting);
        }
        assert_eq!(c.update(9300, Event::Preview), Phase::Scouting);
        assert_eq!(c.planning_ms(9400), 28_200);
        assert_eq!(c.planning_ms(10_000), 0);
        assert_eq!(c.update(37_850, Event::Preview), Phase::Scouting);
        assert_eq!(c.planning_ms(37_851), 0);
        assert_eq!(c.update(39_100, Event::Preview), Phase::Battle);
        assert_eq!(c.remaining(39_100), Some(180_000));
        assert_eq!(c.update(219_100, Event::Preview), Phase::Expired);
        assert_eq!(c.update(220_000, Event::Running), Phase::Expired);
        assert_eq!(c.update(220_200, Event::Final), Phase::Ended);
    }
    #[test]
    fn first_effect_consumes_the_preparation() {
        let mut c = Clock::default();
        c.update(900, Event::Transit);
        c.update(1100, Event::Preview);
        c.update(3800, Event::Preview);
        assert_eq!(c.update(3900, Event::Deployment), Phase::Battle);
        assert_eq!(c.remaining(3900), Some(179900));
        assert_eq!(c.update(4500, Event::Deployment), Phase::Battle);
        assert_eq!(c.remaining(4500), Some(179300));
        assert_eq!(c.planning_ms(4500), 0);
    }
    #[test]
    fn no_new_live_time_after_a_replay_or_a_late_attach() {
        let mut c = Clock::default();
        assert_eq!(c.update(27, Event::Preview), Phase::ObservedLate);
        assert_eq!(c.planning_ms(28), 0);
        assert_eq!(c.update(300, Event::Replay), Phase::Playback);
        assert_eq!(c.update(500, Event::Final), Phase::Playback);
        assert_eq!(c.update(520, Event::Running), Phase::Playback);
        assert_eq!(c.remaining(520), None);
    }
    #[test]
    fn observing_battle_late_cannot_extend_it() {
        let mut c = Clock::default();
        c.update(1, Event::Transit);
        c.update(20, Event::Preview);
        c.update(29_995, Event::Preview);
        assert_eq!(c.update(45_000, Event::Running), Phase::Battle);
        assert_eq!(c.remaining(45_000), Some(164_995));
        assert_eq!(c.update(209_995, Event::Deployment), Phase::Expired);
        assert_eq!(c.remaining(210_000), None);
    }
    #[test]
    fn never_renew_on_gap_restart_or_interruption() {
        let mut c = Clock::default();
        c.update(300, Event::Transit);
        c.update(2300, Event::Preview);
        assert_eq!(c.state(), Phase::ObservedLate);
        let mut c = Clock::default();
        c.update(300, Event::Transit);
        c.update(400, Event::Preview);
        assert_eq!(c.update(401, Event::Transit), Phase::Invalid);
        assert_eq!(c.update(407, Event::Preview), Phase::Invalid);
        let mut c = Clock::default();
        c.update(500, Event::Transit);
        c.update(500, Event::Preview);
        assert_eq!(c.state(), Phase::Invalid);
    }
}
