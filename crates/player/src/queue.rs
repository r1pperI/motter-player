//! What plays next: songs added by hand first, then the rest of the context.
//!
//! The context keeps its own order. `order` says in which order it is played, and `at` is a place
//! in `order`, so that turning shuffle off goes on from the current song in the real order.

use motter_core::catalog::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    Context,
    Track,
}

/// A song that is still to come.
#[derive(Clone, Debug, PartialEq)]
pub struct Upcoming {
    pub by_hand: bool,
    pub track: Track,
}

/// Small and good enough to mix songs. Not for secrets.
#[derive(Clone, Debug)]
struct Dice(u64);

impl Dice {
    fn new() -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Self(now | 1)
    }

    /// Below `n`.
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[derive(Clone, Debug)]
pub struct Queue {
    pub label: String,
    pub context: String,
    tracks: Vec<Track>,
    order: Vec<usize>,
    at: usize,
    by_hand: Vec<Track>,
    /// The current song came from `by_hand`, and `at` still points at the one before it.
    beside: Option<Track>,
    shuffle: bool,
    pub repeat: RepeatMode,
    /// `false` stops after the current song.
    pub auto_advance: bool,
    dice: Dice,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            label: String::new(),
            context: String::new(),
            tracks: Vec::new(),
            order: Vec::new(),
            at: 0,
            by_hand: Vec::new(),
            beside: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            auto_advance: true,
            dice: Dice::new(),
        }
    }
}

impl Queue {
    /// Starts something new. Songs added by hand stay.
    pub fn set_context(&mut self, label: String, context: String, tracks: Vec<Track>, index: usize) {
        self.label = label;
        self.context = context;
        self.order = (0..tracks.len()).collect();
        self.tracks = tracks;
        self.at = index.min(self.tracks.len().saturating_sub(1));
        self.beside = None;
        if self.shuffle {
            self.mix();
        }
    }

    /// More songs of the same context, which came later.
    pub fn extend(&mut self, tracks: Vec<Track>) {
        let from = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.extend(from..self.tracks.len());
        if self.shuffle {
            // Only what is still to come is mixed again.
            self.mix_from(self.at + 1);
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.beside.as_ref().or_else(|| self.tracks.get(*self.order.get(self.at)?))
    }

    /// The place of the current song in the context as it is shown on its page.
    pub fn index(&self) -> usize {
        self.order.get(self.at).copied().unwrap_or(0)
    }

    pub fn context_tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn by_hand(&self) -> &[Track] {
        &self.by_hand
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if on {
            self.mix();
        } else {
            self.at = self.index();
            self.order = (0..self.tracks.len()).collect();
        }
    }

    /// Shows a different state of the switch without mixing: somebody else mixed already.
    pub fn note_shuffle(&mut self, on: bool) {
        self.shuffle = on;
    }

    /// Puts the current song first and mixes the others.
    fn mix(&mut self) {
        if let Some(current) = self.order.get(self.at).copied() {
            self.order = std::iter::once(current).chain((0..self.tracks.len()).filter(|i| *i != current)).collect();
            self.at = 0;
            self.mix_from(1);
        }
    }

    fn mix_from(&mut self, from: usize) {
        for i in (from + 1..self.order.len()).rev() {
            let j = from + self.dice.roll(i - from + 1);
            self.order.swap(i, j);
        }
    }

    pub fn play_next(&mut self, track: Track) {
        self.by_hand.insert(0, track);
    }

    pub fn add(&mut self, track: Track) {
        self.by_hand.push(track);
    }

    pub fn clear_by_hand(&mut self) {
        self.by_hand.clear();
    }

    /// `index` counts as in [`Self::upcoming`].
    pub fn remove_upcoming(&mut self, index: usize) {
        if index < self.by_hand.len() {
            self.by_hand.remove(index);
            return;
        }
        let place = self.at + 1 + index - self.by_hand.len();
        if place < self.order.len() {
            // It stays in the context, so that the numbers of the others don't change.
            self.order.remove(place);
        }
    }

    /// Moves a song to another place. What is dragged among the songs added by hand becomes one.
    pub fn move_upcoming(&mut self, from: usize, to: usize) {
        let hand = self.by_hand.len();
        let first = self.at + 1;
        if from < hand && to < hand {
            let track = self.by_hand.remove(from);
            self.by_hand.insert(to, track);
        } else if from >= hand && to >= hand {
            let (a, b) = (first + from - hand, first + to - hand);
            if a < self.order.len() && b < self.order.len() {
                let i = self.order.remove(a);
                self.order.insert(b, i);
            }
        } else if from >= hand && first + from - hand < self.order.len() {
            let i = self.order.remove(first + from - hand);
            self.by_hand.insert(to, self.tracks[i].clone());
        } else if from < hand {
            // Behind the others added by hand is as far as it goes: they play before the context.
            let track = self.by_hand.remove(from);
            self.by_hand.push(track);
        }
    }

    pub fn upcoming(&self, most: usize) -> Vec<Upcoming> {
        let hand = self.by_hand.iter().map(|t| Upcoming { by_hand: true, track: t.clone() });
        let rest = self.order.iter().skip(self.at + 1).map(|i| Upcoming { by_hand: false, track: self.tracks[*i].clone() });
        hand.chain(rest).take(most).collect()
    }

    /// How many songs of the context are left after the current one.
    pub fn left(&self) -> usize {
        self.order.len().saturating_sub(self.at + 1)
    }

    fn next_place(&self) -> Option<usize> {
        let playable = |place: &usize| self.tracks[self.order[*place]].playable;
        if let Some(next) = (self.at + 1..self.order.len()).find(playable) {
            return Some(next);
        }
        (self.repeat == RepeatMode::Context).then(|| (0..self.order.len()).find(playable)).flatten()
    }

    /// What plays after the current song has ended, apart from repeating it.
    pub fn peek_next(&self) -> Option<&Track> {
        self.by_hand.iter().find(|t| t.playable).or_else(|| self.next_place().map(|p| &self.tracks[self.order[p]]))
    }

    /// Goes to the next song. `ended` when the song came to its end by itself, which repeats it if
    /// that is asked for.
    pub fn next_track(&mut self, ended: bool) -> Option<Track> {
        if ended && self.repeat == RepeatMode::Track {
            return self.current().cloned();
        }
        while !self.by_hand.is_empty() {
            let track = self.by_hand.remove(0);
            if track.playable {
                self.beside = Some(track.clone());
                return Some(track);
            }
        }
        let place = self.next_place()?;
        self.beside = None;
        self.at = place;
        self.current().cloned()
    }

    pub fn previous_track(&mut self) -> Option<Track> {
        // Back from a song added by hand is the one that played before it.
        if self.beside.is_some() && !self.tracks.is_empty() {
            self.beside = None;
            return self.current().cloned();
        }
        let playable = |place: &usize| self.tracks[self.order[*place]].playable;
        let before = (0..self.at.min(self.order.len())).rev().find(playable);
        let place = before.or_else(|| (self.repeat == RepeatMode::Context).then(|| (0..self.order.len()).rev().find(playable)).flatten())?;
        self.at = place;
        self.current().cloned()
    }

    /// Takes note that the next song, `uri`, plays already.
    pub fn advance_to(&mut self, uri: &str) {
        if self.peek_next().is_some_and(|t| t.uri == uri) {
            self.next_track(false);
        }
    }

    /// Jumps to a song of [`Self::upcoming`]. Songs added by hand before it are dropped, as they
    /// were passed over.
    pub fn jump(&mut self, index: usize) -> Option<Track> {
        if index < self.by_hand.len() {
            let track = self.by_hand.drain(..=index).next_back()?;
            self.beside = Some(track.clone());
            return Some(track);
        }
        let place = self.at + 1 + index - self.by_hand.len();
        if place >= self.order.len() {
            return None;
        }
        self.beside = None;
        self.at = place;
        self.current().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(name: &str) -> Track {
        Track { uri: format!("spotify:track:{name}"), title: name.into(), playable: true, ..Default::default() }
    }
    fn queue(names: &str, index: usize) -> Queue {
        let mut q = Queue::default();
        q.set_context("Mix".into(), "x:mix".into(), names.chars().map(|c| song(&c.to_string())).collect(), index);
        q
    }
    fn name(track: Option<Track>) -> String {
        track.map(|t| t.title).unwrap_or_default()
    }
    fn names(q: &Queue) -> String {
        q.upcoming(100).into_iter().map(|u| u.track.title).collect()
    }

    #[test]
    fn songs_added_by_hand_come_first_and_the_context_goes_on_after_them() {
        let mut q = queue("abc", 0);
        q.add(song("x"));
        q.play_next(song("y"));
        assert_eq!(names(&q), "yxbc");
        assert_eq!([name(q.next_track(true)), name(q.next_track(true))], ["y", "x"]);
        assert_eq!((q.index(), names(&q).as_str()), (0, "bc"));
        assert_eq!(name(q.previous_track()), "a", "back to what was left for it");
        assert_eq!([name(q.next_track(true)), name(q.next_track(true)), name(q.next_track(true))], ["b", "c", ""]);
        assert_eq!(q.current().unwrap().title, "c");
    }

    #[test]
    fn repeating() {
        let mut q = queue("ab", 1);
        assert_eq!(q.peek_next(), None);
        q.repeat = RepeatMode::Context;
        assert_eq!(q.peek_next().unwrap().title, "a");
        assert_eq!(name(q.next_track(true)), "a");
        assert_eq!(name(q.previous_track()), "b");
        q.repeat = RepeatMode::Track;
        assert_eq!(name(q.next_track(true)), "b");
        assert_eq!(name(q.next_track(false)), "", "Next leaves the song all the same");
    }

    #[test]
    fn shuffle_plays_everything_once_and_finds_back() {
        let all = "abcdefghijklmnopqrst";
        let mut q = queue(all, 5);
        q.set_shuffle(true);
        assert_eq!((q.current().unwrap().title.as_str(), q.index()), ("f", 5));
        let mixed = names(&q);
        let mut sorted: Vec<char> = mixed.chars().chain(['f']).collect();
        sorted.sort();
        assert_eq!(sorted.into_iter().collect::<String>(), all);
        assert_ne!(mixed, "abcdeghijklmnopqrst", "one chance in 10^17");
        let now = name(q.next_track(true)).chars().next().unwrap();
        q.set_shuffle(false);
        assert_eq!(names(&q), all[all.find(now).unwrap() + 1..]);
    }

    #[test]
    fn songs_that_cannot_play_are_skipped() {
        let mut q = queue("abcd", 0);
        q.tracks[1].playable = false;
        q.tracks[3].playable = false;
        q.add(Track { playable: false, ..song("x") });
        assert_eq!(q.peek_next().unwrap().title, "c");
        assert_eq!(name(q.next_track(true)), "c");
        assert_eq!((q.peek_next().is_none(), name(q.previous_track()).as_str()), (true, "a"));
    }

    #[test]
    fn the_list_can_be_changed() {
        let mut q = queue("abcde", 0);
        q.add(song("x"));
        q.add(song("y"));
        q.remove_upcoming(3);
        assert_eq!(names(&q), "xybde");
        q.move_upcoming(4, 2);
        assert_eq!(names(&q), "xyebd");
        q.move_upcoming(2, 0);
        assert_eq!((names(&q).as_str(), q.by_hand().len()), ("exybd", 3));
        q.move_upcoming(0, 4);
        assert_eq!(names(&q), "xyebd");
        assert_eq!((name(q.jump(1)).as_str(), names(&q).as_str()), ("y", "ebd"));
        assert_eq!((name(q.jump(2)).as_str(), q.jump(5)), ("d", None));
        for i in 0..9 {
            q.remove_upcoming(i);
            q.move_upcoming(i, 8 - i);
        }
    }

    #[test]
    fn a_long_list_that_arrives_in_parts() {
        let mut q = queue("ab", 1);
        q.set_shuffle(true);
        q.extend(vec![song("c"), song("d")]);
        assert_eq!((q.current().unwrap().title.as_str(), q.left()), ("b", 3));
        q.advance_to("spotify:track:other");
        assert_eq!(q.current().unwrap().title, "b");
        let next = q.peek_next().unwrap().uri.clone();
        q.advance_to(&next);
        assert_eq!(q.current().unwrap().uri, next);
        assert_eq!(name(Queue::default().next_track(true)), "");
        assert_eq!(name(Queue::default().previous_track()), "");
    }
}
