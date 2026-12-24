//! Plays samples on an output of the computer, for what the program decodes itself.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: String,
    pub name: String,
}

/// Every output there is right now.
pub fn outputs() -> Vec<Output> {
    let devices = cpal::default_host().output_devices().into_iter().flatten();
    devices.filter_map(|d| Some(Output { id: d.id().ok()?.to_string(), name: d.description().ok()?.name().to_owned() })).collect()
}

#[derive(Default)]
struct Shared {
    /// Left and right in turn.
    samples: Mutex<VecDeque<f32>>,
    played: AtomicU64,
    paused: AtomicBool,
    broken: AtomicBool,
    gain: AtomicU32,
}

pub struct Speaker {
    shared: Arc<Shared>,
    rate: u32,
    resampler: Option<Resampler>,
    _stream: cpal::Stream,
}

impl Speaker {
    /// `id` comes from [`outputs`]. `None`, or one that is gone, is the default output.
    pub fn open(id: Option<&str>, gain: f32) -> Result<Self, String> {
        let host = cpal::default_host();
        let chosen = id.and_then(|id| host.device_by_id(&id.parse().ok()?));
        let device = chosen.or_else(|| host.default_output_device()).ok_or("no sound output")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared { gain: AtomicU32::new(gain.to_bits()), ..Default::default() });
        let format = config.sample_format();
        let config: cpal::StreamConfig = config.into();
        let stream = match format {
            SampleFormat::F32 => stream::<f32>(&device, config, &shared),
            SampleFormat::I16 => stream::<i16>(&device, config, &shared),
            SampleFormat::I32 => stream::<i32>(&device, config, &shared),
            SampleFormat::U8 => stream::<u8>(&device, config, &shared),
            SampleFormat::I24 => stream::<cpal::I24>(&device, config, &shared),
            other => return Err(format!("the output wants {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { shared, rate: config.sample_rate, resampler: None, _stream: stream })
    }

    /// Adds samples of this rate behind the others.
    pub fn push(&mut self, rate: u32, samples: &[f32]) {
        let queue = |samples: &[f32]| self.shared.samples.lock().unwrap_or_else(|e| e.into_inner()).extend(samples);
        if rate == self.rate {
            return queue(samples);
        }
        if self.resampler.as_ref().is_none_or(|r| r.from != rate) {
            self.resampler = Some(Resampler::new(rate, self.rate));
        }
        let mut out = Vec::new();
        if let Some(resampler) = &mut self.resampler {
            resampler.run(samples, &mut out);
        }
        queue(&out);
    }

    /// How much is waiting to be heard.
    pub fn waiting_ms(&self) -> u64 {
        let samples = self.shared.samples.lock().unwrap_or_else(|e| e.into_inner()).len() as u64;
        samples / 2 * 1000 / u64::from(self.rate)
    }

    /// How much was heard since the last [`Self::clear`].
    pub fn played_ms(&self) -> u64 {
        self.shared.played.load(Ordering::Relaxed) * 1000 / u64::from(self.rate)
    }

    pub fn clear(&mut self) {
        self.shared.samples.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.shared.played.store(0, Ordering::Relaxed);
        self.resampler = None;
    }

    pub fn pause(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    pub fn set_gain(&self, gain: f32) {
        self.shared.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// The output was unplugged.
    pub fn is_broken(&self) -> bool {
        self.shared.broken.load(Ordering::Relaxed)
    }
}

fn stream<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: cpal::StreamConfig, shared: &Arc<Shared>) -> Result<cpal::Stream, String> {
    let channels = usize::from(config.channels).max(1);
    // Changes of the volume, and pauses, take this many frames, so that they don't click.
    let step = 1. / (config.sample_rate as f32 * 0.02);
    let (source, trouble) = (shared.clone(), shared.clone());
    let mut gain = 0f32;
    let write = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let paused = source.paused.load(Ordering::Relaxed);
        let wanted = if paused { 0. } else { f32::from_bits(source.gain.load(Ordering::Relaxed)) };
        let mut samples = source.samples.lock().unwrap_or_else(|e| e.into_inner());
        let mut played = 0;
        for frame in data.chunks_mut(channels) {
            gain += (wanted - gain).clamp(-step, step);
            let silent = paused && gain <= 0.;
            let (left, right) = match (silent, samples.len() >= 2) {
                (false, true) => {
                    played += 1;
                    (samples.pop_front().unwrap_or(0.), samples.pop_front().unwrap_or(0.))
                }
                _ => (0., 0.),
            };
            for (i, out) in frame.iter_mut().enumerate() {
                let sample = match (channels, i) {
                    (1, _) => (left + right) * 0.5,
                    (_, 0) => left,
                    (_, 1) => right,
                    _ => 0.,
                };
                *out = T::from_sample((sample * gain).clamp(-1., 1.));
            }
        }
        source.played.fetch_add(played, Ordering::Relaxed);
    };
    let failed = move |e: cpal::Error| {
        if !matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied) {
            trouble.broken.store(true, Ordering::Relaxed);
        }
    };
    device.build_output_stream(config, write, failed, None).map_err(|e| e.to_string())
}

/// Changes the rate of stereo sound with a windowed sinc filter.
struct Resampler {
    from: u32,
    step: f64,
    /// Where the next sample is taken, counted from the start of `past`.
    at: f64,
    /// Samples that are still needed, left and right in turn.
    past: Vec<f32>,
    /// `PHASES + 1` filters of `TAPS` values.
    filters: Vec<f32>,
}

const TAPS: usize = 32;
const PHASES: usize = 256;

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        // What the new rate can't hold must go, or it comes back as noise.
        let cutoff = (f64::from(to) / f64::from(from)).min(1.) * 0.95;
        let mut filters = Vec::with_capacity((PHASES + 1) * TAPS);
        for phase in 0..=PHASES {
            let shift = phase as f64 / PHASES as f64;
            let one: Vec<f64> = (0..TAPS)
                .map(|i| {
                    let x = i as f64 - (TAPS / 2 - 1) as f64 - shift;
                    let sinc = if x == 0. { 1. } else { (std::f64::consts::PI * x * cutoff).sin() / (std::f64::consts::PI * x * cutoff) };
                    let w = (x / (TAPS / 2) as f64).clamp(-1., 1.);
                    sinc * (0.42 + 0.5 * (std::f64::consts::PI * w).cos() + 0.08 * (2. * std::f64::consts::PI * w).cos())
                })
                .collect();
            let sum: f64 = one.iter().sum();
            filters.extend(one.iter().map(|v| (v / sum) as f32));
        }
        // Silence before the first sample.
        Self { from, step: f64::from(from) / f64::from(to), at: 0., past: vec![0.; (TAPS / 2 - 1) * 2], filters }
    }

    fn run(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        self.past.extend_from_slice(samples);
        let frames = self.past.len() / 2;
        while self.at as usize + TAPS <= frames {
            let start = self.at as usize;
            let place = self.at.fract() * PHASES as f64;
            let (phase, part) = (place as usize, place.fract() as f32);
            let (a, b) = (&self.filters[phase * TAPS..][..TAPS], &self.filters[(phase + 1) * TAPS..][..TAPS]);
            let (mut left, mut right) = (0., 0.);
            for (i, frame) in self.past[start * 2..][..TAPS * 2].chunks_exact(2).enumerate() {
                let f = a[i] + (b[i] - a[i]) * part;
                left += frame[0] * f;
                right += frame[1] * f;
            }
            out.extend([left, right]);
            self.at += self.step;
        }
        let done = (self.at as usize).min(frames);
        self.past.drain(..done * 2);
        self.at -= done as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_stays_the_same_tone_at_another_rate() {
        for (from, to) in [(44_100u32, 48_000u32), (96_000, 48_000), (8_000, 48_000)] {
            let tone = |rate: u32, i: usize| (i as f32 * 440. * std::f32::consts::TAU / rate as f32).sin() * 0.5;
            let input: Vec<f32> = (0..from as usize / 2).flat_map(|i| [tone(from, i), -tone(from, i)]).collect();
            let mut r = Resampler::new(from, to);
            let mut out = Vec::new();
            // In uneven pieces, as decoders give them.
            for piece in input.chunks(1154) {
                r.run(piece, &mut out);
            }
            let frames = out.len() / 2;
            assert!(frames.abs_diff(to as usize / 2) < 200, "{from} to {to}: {frames}");
            for i in 400..frames - 400 {
                assert!((out[i * 2] - tone(to, i)).abs() < 0.01, "{from} to {to} at {i}: {} {}", out[i * 2], tone(to, i));
                assert_eq!(out[i * 2], -out[i * 2 + 1]);
            }
        }
    }
}
