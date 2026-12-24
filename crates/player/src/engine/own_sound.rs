//! Plays what the program decodes itself: files of the listener and the lines of the DJ.

use super::*;
use crate::local::{self, Decoder};
use crate::speaker::Speaker;

/// So much is decoded ahead.
const AHEAD_MS: u64 = 600;

struct Sound {
    decoder: Decoder,
    speaker: Speaker,
    /// Where in the song the speaker began.
    base_ms: u64,
    piece: Vec<f32>,
    at_end: bool,
}

impl Sound {
    fn position(&self) -> u64 {
        self.base_ms + self.speaker.played_ms()
    }

    fn seek(&mut self, ms: u64) {
        self.at_end = !self.decoder.seek(ms) && ms > 0;
        self.speaker.clear();
        self.base_ms = ms;
    }

    /// `false` when everything was heard.
    fn feed(&mut self) -> bool {
        while !self.at_end && self.speaker.waiting_ms() < AHEAD_MS {
            match self.decoder.next(&mut self.piece) {
                Some((rate, _)) => self.speaker.push(rate, &self.piece),
                None => self.at_end = true,
            }
        }
        !self.at_end || self.speaker.waiting_ms() > 0
    }
}

impl Engine {
    fn open_sound(&mut self, track: &Track) -> Result<Sound, String> {
        let decoder = match &track.narration {
            Some(line) => Decoder::mp3((self.helpers.voice)(line).ok_or("no voice")?),
            None => match local::path_of(&track.uri) {
                Some(path) if path.is_file() => Decoder::file(&path),
                Some(_) => Err("the file is gone".into()),
                None => Err("nothing plays this".into()),
            },
        }?;
        let speaker = Speaker::open(self.output.as_deref(), cast::gain(self.state.volume))?;
        Ok(Sound { decoder, speaker, base_ms: 0, piece: Vec::new(), at_end: false })
    }

    pub(super) fn play_own(&mut self, track: Track) {
        self.pending_auto = false;
        self.link.hush();
        let mut sound = match self.open_sound(&track) {
            Ok(sound) => sound,
            Err(trouble) => return self.fail_song(trouble),
        };
        if let Some(ms) = self.start_position(track.duration_ms) {
            sound.seek(ms);
        }
        self.failures = 0;
        self.state.audio_loading = false;
        self.state.audio_backend = "";
        self.state.ab_repeat_available = self.state.duration_ms > 0 && track.narration.is_none();
        self.state.position_ms = sound.position();
        self.publish();
        loop {
            loop {
                match self.rx.try_recv() {
                    Ok(command) => {
                        if self.own_command(&mut sound, command) {
                            return;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if self.pending.is_some() || self.stop_requested || self.overhear() {
                return;
            }
            if self.sleep_due() {
                self.pause_own(&sound, true);
            }
            self.absorb_autoplay();
            self.maybe_prefetch_autoplay();
            if sound.speaker.is_broken() {
                // The headphones were pulled out: silence, not the loudspeakers.
                self.state.position_ms = sound.position();
                self.state.playing = false;
                self.state.paused = true;
                return self.publish();
            }
            if self.state.is_playing() {
                if !sound.feed() {
                    let end = self.state.duration_ms.max(sound.position());
                    return self.after_end(end);
                }
                let position = sound.position();
                if let Some(back) = self.state.ab_repeat.loop_target(position, true) {
                    sound.seek(back);
                    self.state.position_ms = back;
                    self.publish();
                } else if position.abs_diff(self.state.position_ms) >= 250 {
                    self.state.position_ms = position;
                    self.publish();
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    fn pause_own(&mut self, sound: &Sound, paused: bool) {
        sound.speaker.pause(paused);
        self.state.position_ms = sound.position();
        self.state.playing = !paused;
        self.state.paused = paused;
        self.publish();
    }

    fn seek_own(&mut self, sound: &mut Sound, ms: u64) {
        sound.seek(ms);
        self.state.position_ms = ms;
        self.publish();
    }

    /// `true` when the song has to end.
    fn own_command(&mut self, sound: &mut Sound, command: PlayerCommand) -> bool {
        match command {
            PlayerCommand::TogglePause => self.pause_own(sound, self.state.is_playing()),
            PlayerCommand::SetPaused(paused) => self.pause_own(sound, paused),
            PlayerCommand::SeekMs(ms) => {
                let target = self.state.ab_repeat.seek_target(ms.min(self.state.duration_ms));
                self.seek_own(sound, target);
            }
            PlayerCommand::SetAbRepeat { generation, action } => {
                if generation == self.state.playback_generation && self.state.ab_repeat.apply(action, sound.position(), self.state.duration_ms) {
                    match self.state.ab_repeat.bounds() {
                        Some((start, _)) => self.seek_own(sound, start),
                        None => self.publish(),
                    }
                }
            }
            PlayerCommand::Next => {
                let track = self.queue.next_track(false);
                if self.start(track) {
                    return true;
                }
                self.next_from_autoplay();
            }
            PlayerCommand::Previous => {
                let before = if sound.position() <= 3000 { self.queue.previous_track() } else { None };
                if self.start(before) {
                    return true;
                }
                self.seek_own(sound, 0);
            }
            PlayerCommand::SetOutput(id) => {
                let changed = self.output != id;
                self.apply_meta_command(PlayerCommand::SetOutput(id));
                if changed {
                    self.state.position_ms = sound.position();
                    if self.state.is_playing() {
                        self.resume();
                    }
                    return true;
                }
            }
            command => {
                let leave = self.apply_meta_command(command);
                sound.speaker.set_gain(cast::gain(self.state.volume));
                return leave || self.stop_requested;
            }
        }
        false
    }
}
