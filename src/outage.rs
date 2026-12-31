//! Tells a real outage from a Mac that sleeps and from a box that hesitates.

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    None,
    Down,
    Back { from: u64, to: u64 },
}

#[derive(Default)]
pub struct Watch {
    last: Option<(u64, u64)>,
    down_since: Option<u64>,
    back_at: Option<u64>,
}

impl Watch {
    pub fn stable(&self) -> bool {
        self.last.is_some() && self.down_since.is_none()
    }

    /// `clock`: the time of day, and the time spent awake, in seconds.
    pub fn note(&mut self, clock: (u64, u64), online: bool, shortest: u64) -> Change {
        let (now, awake) = clock;
        // A sleeping Mac has no network, and that is not an outage.
        if self.last.is_some_and(|(n, a)| now.saturating_sub(n) > awake.saturating_sub(a) + 30) {
            *self = Self::default();
        }
        self.last = Some(clock);
        if !online {
            self.back_at = None;
            if self.down_since.is_none() {
                self.down_since = Some(now);
                return Change::Down;
            }
            return Change::None;
        }
        let Some(from) = self.down_since else { return Change::None };
        // Twice in a row: a box that restarts often comes and goes.
        let Some(to) = self.back_at else {
            self.back_at = Some(now);
            return Change::None;
        };
        self.down_since = None;
        self.back_at = None;
        if to.saturating_sub(from) >= shortest { Change::Back { from, to } } else { Change::None }
    }
}
