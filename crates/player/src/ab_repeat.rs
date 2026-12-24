//! Repeats a part of a song, from A to B.

/// Shorter parts would only stutter.
const SHORTEST_MS: u64 = 1_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AbRepeat {
    #[default]
    Off,
    /// The start is chosen, the end not yet.
    From(u64),
    Between(u64, u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbAction {
    /// Off, then the start, then the end, then off again: one button for everything.
    Step,
    Set(u64, u64),
    Clear,
}

impl AbRepeat {
    /// `false` when nothing changed.
    pub fn apply(&mut self, action: AbAction, position: u64, duration: u64) -> bool {
        let new = match (action, *self) {
            (AbAction::Clear, _) => Self::Off,
            (AbAction::Set(a, b), _) if b.min(duration) >= a + SHORTEST_MS => Self::Between(a, b.min(duration)),
            (AbAction::Set(..), old) => old,
            (AbAction::Step, Self::Off) => Self::From(position),
            (AbAction::Step, Self::From(a)) if position >= a + SHORTEST_MS => Self::Between(a, position.min(duration)),
            // Too close, or before the start: that is the new start.
            (AbAction::Step, Self::From(_)) => Self::From(position),
            (AbAction::Step, Self::Between(..)) => Self::Off,
        };
        std::mem::replace(self, new) != new
    }

    pub fn clear(&mut self) {
        *self = Self::Off;
    }

    pub fn bounds(self) -> Option<(u64, u64)> {
        if let Self::Between(a, b) = self { Some((a, b)) } else { None }
    }

    /// Where to go back to, once the end of the part is reached.
    pub fn loop_target(self, position: u64, playing: bool) -> Option<u64> {
        self.bounds().filter(|(_, b)| playing && position >= *b).map(|(a, _)| a)
    }

    /// A jump stays inside the part.
    pub fn seek_target(self, ms: u64) -> u64 {
        self.bounds().map_or(ms, |(a, b)| ms.clamp(a, b.saturating_sub(100).max(a)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_button_goes_through_all_states() {
        let mut ab = AbRepeat::Off;
        assert!(ab.apply(AbAction::Step, 5_000, 60_000));
        assert!(ab.apply(AbAction::Step, 5_500, 60_000));
        assert_eq!(ab, AbRepeat::From(5_500), "too short for a part");
        assert!(ab.apply(AbAction::Step, 9_000, 60_000));
        assert_eq!(ab.bounds(), Some((5_500, 9_000)));
        assert_eq!((ab.loop_target(8_999, true), ab.loop_target(9_000, true), ab.loop_target(9_000, false)), (None, Some(5_500), None));
        assert_eq!((ab.seek_target(1), ab.seek_target(6_000), ab.seek_target(50_000)), (5_500, 6_000, 8_900));
        assert!(ab.apply(AbAction::Step, 6_000, 60_000));
        assert_eq!((ab, ab.seek_target(1)), (AbRepeat::Off, 1));
        assert!(!ab.apply(AbAction::Clear, 0, 0) && !ab.apply(AbAction::Set(10, 20), 0, 60_000));
        assert!(ab.apply(AbAction::Set(10, 99_000), 0, 60_000));
        assert_eq!(ab.bounds(), Some((10, 60_000)));
    }
}
