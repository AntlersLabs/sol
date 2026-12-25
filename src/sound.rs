//! Alarm sounds: pure PCM synthesis (one distinct phrase per priority) and a small playback
//! engine over Rune's cross-platform `AudioOutput`.

use std::time::Instant;

use rune::{AudioOutput, AudioOutputSpec, SampleFormat};

use crate::model::Priority;

pub const SAMPLE_RATE: u32 = 48_000;

// Harmonic recipes: (frequency multiple, relative amplitude).
const BELL: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.22), (3.0, 0.06)];
const WARM: &[(f32, f32)] = &[(1.0, 1.0), (3.0, 0.20), (5.0, 0.07)];
const BRIGHT: &[(f32, f32)] = &[(1.0, 1.0), (3.0, 0.28), (5.0, 0.12)];
const SIREN: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.30), (3.0, 0.16)];

const PEAK: f32 = 0.92;
const MASTER: f32 = 0.9;

/// One enveloped oscillator voice inside a phrase.
struct Voice {
    start: f32,
    end: f32,
    f0: f32,
    /// End frequency for sweeps; equal to `f0` for a steady tone.
    f1: f32,
    amp: f32,
    attack: f32,
    release: f32,
    /// Exponential decay time constant in seconds; `0.0` keeps a flat sustain.
    decay: f32,
    partials: &'static [(f32, f32)],
}

fn voice(
    start: f32,
    dur: f32,
    f0: f32,
    amp: f32,
    decay: f32,
    partials: &'static [(f32, f32)],
) -> Voice {
    Voice {
        start,
        end: start + dur,
        f0,
        f1: f0,
        amp,
        attack: 0.008,
        release: 0.12,
        decay,
        partials,
    }
}

fn beep(start: f32, amp: f32) -> Voice {
    Voice {
        start,
        end: start + 0.09,
        f0: 880.0,
        f1: 880.0,
        amp,
        attack: 0.004,
        release: 0.014,
        decay: 0.0,
        partials: BRIGHT,
    }
}

fn sweep(start: f32, dur: f32, f0: f32, f1: f32, amp: f32) -> Voice {
    Voice {
        start,
        end: start + dur,
        f0,
        f1,
        amp,
        attack: 0.012,
        release: 0.035,
        decay: 0.0,
        partials: SIREN,
    }
}

/// (total phrase seconds, voices) for a priority.
fn score(priority: Priority) -> (f32, Vec<Voice>) {
    match priority {
        // Low — soft two-note bell (E5 → A5), slow decay.
        Priority::Low => (
            1.6,
            vec![
                voice(0.0, 1.4, 659.25, 0.55, 0.38, BELL),
                voice(0.36, 1.24, 880.0, 0.50, 0.42, BELL),
            ],
        ),
        // Medium — warm rising arpeggio (C5 → E5 → G5).
        Priority::Medium => (
            1.3,
            vec![
                voice(0.0, 0.78, 523.25, 0.50, 0.24, WARM),
                voice(0.17, 0.78, 659.25, 0.50, 0.24, WARM),
                voice(0.34, 0.78, 783.99, 0.52, 0.27, WARM),
            ],
        ),
        // High — urgent triple beeps, twice.
        Priority::High => (
            0.9,
            vec![
                beep(0.0, 0.58),
                beep(0.15, 0.58),
                beep(0.30, 0.58),
                beep(0.50, 0.58),
                beep(0.65, 0.58),
                beep(0.80, 0.58),
            ],
        ),
        // Critical — alternating rising/falling siren.
        Priority::Critical => (
            1.8,
            vec![
                sweep(0.0, 0.42, 620.0, 1160.0, 0.55),
                sweep(0.44, 0.42, 1160.0, 620.0, 0.55),
                sweep(0.90, 0.42, 620.0, 1160.0, 0.55),
                sweep(1.34, 0.42, 1160.0, 620.0, 0.55),
            ],
        ),
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Extra per-priority output gain so more urgent alarms are also objectively louder.
pub fn priority_gain(priority: Priority) -> f32 {
    match priority {
        Priority::Low => 0.55,
        Priority::Medium => 0.68,
        Priority::High => 0.82,
        Priority::Critical => 0.95,
    }
}

/// The synthesized mono F32 phrase for a priority at 48 kHz, peak-normalized to 0.92.
pub fn synth(priority: Priority) -> Vec<f32> {
    let (total, voices) = score(priority);
    let len = (total * SAMPLE_RATE as f32).round() as usize;
    let mut out = vec![0.0f32; len];
    let sr = SAMPLE_RATE as f32;

    for v in &voices {
        let start_i = (v.start * sr).round() as usize;
        let end_i = ((v.end * sr).round() as usize).min(len);
        let dur = (v.end - v.start).max(1e-4);
        for (i, sample) in out.iter_mut().enumerate().take(end_i).skip(start_i) {
            let t = i as f32 / sr;
            let tau = (t - v.start).max(0.0);
            let phase =
                std::f32::consts::TAU * (v.f0 * tau + 0.5 * (v.f1 - v.f0) * tau * tau / dur);
            let mut wave = 0.0;
            for &(ratio, amp) in v.partials {
                wave += amp * (phase * ratio).sin();
            }
            let attack = smooth(tau / v.attack.max(1e-4));
            let release = smooth((v.end - t) / v.release.max(1e-4));
            let decay = if v.decay > 0.0 {
                (-tau / v.decay).exp()
            } else {
                1.0
            };
            *sample += v.amp * wave * attack * release * decay;
        }
    }

    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        let scale = PEAK / peak;
        for s in &mut out {
            *s = (*s * scale).clamp(-1.0, 1.0);
        }
    }
    out
}

/// Output scale for a phrase: user volume (0–100), priority gain and a conservative master.
fn effective_volume(priority: Priority, volume: u8, muted: bool) -> f32 {
    if muted {
        return 0.0;
    }
    (volume.min(100) as f32 / 100.0) * priority_gain(priority) * MASTER
}

/// Looping playback for a ringing alarm. Audio failures are recorded, never fatal.
pub struct SoundEngine {
    output: Option<AudioOutput>,
    error: Option<String>,
    current: Option<Priority>,
    last_push: Option<Instant>,
    volume: u8,
    muted: bool,
    silent: bool,
}

impl Default for SoundEngine {
    fn default() -> Self {
        SoundEngine {
            output: None,
            error: None,
            current: None,
            last_push: None,
            volume: 70,
            muted: false,
            silent: false,
        }
    }
}

impl SoundEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// The priority currently looping, if an alarm is ringing through the engine.
    pub fn ringing(&self) -> Option<Priority> {
        self.current
    }

    /// Last audio error (opening the device or pushing samples), shown softly in the overlay.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn ensure_output(&mut self) -> bool {
        if self.silent {
            return false;
        }
        if self.output.is_some() {
            return true;
        }
        if self.error.is_some() {
            return false;
        }
        let spec = AudioOutputSpec::new(SampleFormat::F32, SAMPLE_RATE, 1)
            .app_name("Sol")
            .stream_name("Alarm");
        match AudioOutput::open(spec) {
            Ok(out) => {
                self.output = Some(out);
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                false
            }
        }
    }

    fn push_now(&mut self, priority: Priority) -> bool {
        let volume = effective_volume(priority, self.volume, self.muted);
        let Some(out) = self.output.as_ref() else {
            return false;
        };
        out.set_volume(volume);
        if volume <= 0.0 {
            return true;
        }
        let samples = synth(priority);
        match out.push_f32(&samples) {
            Ok(0) => false,
            Ok(_) => {
                out.play();
                self.last_push = Some(Instant::now());
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                false
            }
        }
    }

    /// Starts looping the priority's phrase. `silent` keeps every test/headless run off the audio
    /// hardware entirely.
    pub fn start_ring(&mut self, priority: Priority, volume: u8, muted: bool, silent: bool) {
        self.volume = volume;
        self.muted = muted;
        self.silent = silent;
        self.current = Some(priority);
        self.last_push = None;
        self.error = None;
        if !self.ensure_output() {
            return;
        }
        if let Some(out) = self.output.as_ref() {
            out.flush();
        }
        self.push_now(priority);
    }

    /// Plays a priority's phrase once (the editor's "Test sound" button).
    pub fn preview(&mut self, priority: Priority, volume: u8, muted: bool, silent: bool) {
        self.volume = volume;
        self.muted = muted;
        self.silent = silent;
        self.error = None;
        if !self.ensure_output() {
            return;
        }
        if let Some(out) = self.output.as_ref() {
            out.flush();
        }
        self.push_now(priority);
    }

    /// Refills the loop while an alarm is ringing. Call from `poll` while `ringing().is_some()`.
    pub fn pump(&mut self, volume: u8, muted: bool) {
        self.volume = volume;
        self.muted = muted;
        let Some(priority) = self.current else {
            return;
        };
        if !self.ensure_output() {
            return;
        }
        let cadence = std::time::Duration::from_millis(priority.cadence_ms());
        let due = self.last_push.is_none_or(|at| at.elapsed() >= cadence);
        if due {
            self.push_now(priority);
        } else if let Some(out) = self.output.as_ref() {
            out.set_volume(effective_volume(priority, self.volume, self.muted));
        }
    }

    /// Stops any looping alarm sound and discards queued audio.
    pub fn stop(&mut self) {
        self.current = None;
        self.last_push = None;
        if let Some(out) = self.output.as_ref() {
            out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count()
    }

    #[test]
    fn every_priority_has_a_finite_normalized_phrase() {
        for p in Priority::ALL {
            let s = synth(p);
            assert!(s.len() > SAMPLE_RATE as usize / 2, "{p:?} phrase too short");
            assert!(s.iter().all(|x| x.is_finite()), "{p:?} must be finite");
            let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.8 && peak <= 1.0, "{p:?} peak {peak}");
            assert!(
                s[0].abs() < 0.02 && *s.last().unwrap() < 0.02,
                "{p:?} should start/end silently"
            );
        }
    }

    #[test]
    fn phrases_are_mutually_distinct() {
        let signatures: Vec<(usize, usize, f32)> = Priority::ALL
            .iter()
            .map(|&p| {
                let s = synth(p);
                let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
                (s.len(), zero_crossings(&s), rms)
            })
            .collect();
        for i in 0..signatures.len() {
            for j in i + 1..signatures.len() {
                assert_ne!(
                    signatures[i], signatures[j],
                    "priorities {i} and {j} share a signature"
                );
            }
        }
    }

    #[test]
    fn priority_controls_cadence_gain_and_length_character() {
        let low = synth(Priority::Low);
        let medium = synth(Priority::Medium);
        let high = synth(Priority::High);
        let critical = synth(Priority::Critical);
        // Durations follow the score: critical 1.8s > low 1.6s > medium 1.3s > high 0.9s.
        assert!(
            critical.len() > low.len() && low.len() > medium.len() && medium.len() > high.len()
        );
        assert_eq!(low.len(), (1.6 * SAMPLE_RATE as f32) as usize);
        assert_eq!(high.len(), (0.9 * SAMPLE_RATE as f32) as usize);
        // More urgent alarms repeat faster and play louder.
        let cadences: Vec<u64> = Priority::ALL.iter().map(|p| p.cadence_ms()).collect();
        assert!(
            cadences.windows(2).all(|w| w[0] > w[1]),
            "cadence must shorten with urgency: {cadences:?}"
        );
        let gains: Vec<f32> = Priority::ALL.iter().map(|&p| priority_gain(p)).collect();
        assert!(
            gains.windows(2).all(|w| w[0] < w[1]),
            "gain must grow with urgency: {gains:?}"
        );
        // The critical siren sweeps through many more zero crossings than the soft bell.
        assert!(zero_crossings(&critical) > zero_crossings(&low));
        // The high beep phrase has silence between beeps; the low bell rings continuously.
        let quiet_high = high
            .chunks(480)
            .filter(|c| c.iter().all(|x| x.abs() < 1e-3))
            .count();
        let quiet_low = low
            .chunks(480)
            .filter(|c| c.iter().all(|x| x.abs() < 1e-3))
            .count();
        assert!(
            quiet_high > quiet_low,
            "beeps should have gaps ({quiet_high} vs {quiet_low})"
        );
    }

    #[test]
    fn volume_mapping_respects_mute_and_priority() {
        assert_eq!(effective_volume(Priority::Critical, 70, true), 0.0);
        assert_eq!(effective_volume(Priority::Critical, 0, false), 0.0);
        let low = effective_volume(Priority::Low, 70, false);
        let critical = effective_volume(Priority::Critical, 70, false);
        assert!(critical > low && critical <= 1.0 && low > 0.0);
        assert!(effective_volume(Priority::Critical, 200, false) <= 1.0);
    }

    #[test]
    fn silent_engine_never_opens_hardware_and_keeps_state() {
        let mut engine = SoundEngine::new();
        assert!(engine.ringing().is_none());
        engine.start_ring(Priority::High, 80, false, true);
        assert_eq!(engine.ringing(), Some(Priority::High));
        assert!(engine.error().is_none());
        engine.pump(80, false);
        engine.stop();
        assert!(engine.ringing().is_none());
    }
}
