//! Test support: the music lab's demo song (docs/music-lab/core.js `songFrame`, `makeAnalyzer`):
//! an arrangement with known sections, analysed the way analyze.rs does it (peak automatic gain,
//! 0.1 dB/frame decay, −50 dB floor, fall 1/15 per frame), straight from per-band levels.
use super::analyze::{Analysis, BANDS, FALL};
use super::director::Section::{self, *};

const BEAT: f32 = 60.0 / 124.0;
const BAR: f32 = BEAT * 4.0;
pub const ARR: [(&str, Section, u32); 9] = [
    ("Intro", Calm, 8), ("Verse", Groove, 16), ("Chorus", Lift, 8), ("Build", Build, 8), ("Drop", Drop, 16),
    ("Breakdown", Breakdown, 8), ("Build", Build, 8), ("Drop", Drop, 16), ("Outro", Calm, 8),
];
pub const SONG_BARS: u32 = 96;
pub fn bar_time(bar: f32) -> f32 { bar * BAR }

pub struct Part { pub name: &'static str, pub section: Section, pub frac: f32 }

pub fn part_at(t: f32) -> Part {
    let bar = (t % bar_time(SONG_BARS as f32)) / BAR;
    let mut start = 0.0;
    for (name, section, len) in ARR {
        if bar < start + len as f32 { return Part { name, section, frac: (bar - start) / len as f32 }; }
        start += len as f32;
    }
    let (name, section, _) = ARR[8];
    Part { name, section, frac: 1.0 }
}

struct Mix { kick: f32, bass: f32, snare: f32, hat: f32, pad: f32, lead: f32, gain: f32 }

fn mix(s: Section) -> Mix {
    match s {
        Calm => Mix { kick: 0.0, bass: 0.0, snare: 0.0, hat: 0.12, pad: 0.55, lead: 0.15, gain: 0.5 },
        Groove => Mix { kick: 0.85, bass: 0.55, snare: 0.6, hat: 0.55, pad: 0.4, lead: 0.3, gain: 0.75 },
        Lift => Mix { kick: 0.9, bass: 0.6, snare: 0.75, hat: 0.8, pad: 0.7, lead: 0.8, gain: 1.0 },
        Drop => Mix { kick: 1.1, bass: 1.1, snare: 0.85, hat: 0.8, pad: 0.5, lead: 0.7, gain: 1.1 },
        Breakdown => Mix { kick: 0.0, bass: 0.0, snare: 0.0, hat: 0.15, pad: 1.0, lead: 0.5, gain: 0.55 },
        Build => unreachable!(),
    }
}

fn g(b: f32, c: f32, w: f32) -> f32 { (-((b - c).powi(2)) / (2.0 * w * w)).exp() }

pub struct Song { seed: u64, agc: f32, lagc: f32, levels: [f32; BANDS], loud: f32 }

impl Song {
    pub fn new() -> Self { Self { seed: 7, agc: -50.0, lagc: -50.0, levels: [0.0; BANDS], loud: 0.0 } }

    fn rnd(&mut self) -> f32 { self.seed = self.seed * 16807 % 2147483647; self.seed as f32 / 2147483647.0 }

    /// The per-band dB and RMS dB of the song at `t` (before automatic gain).
    pub fn raw(&mut self, t: f32) -> ([f32; BANDS], f32) {
        let p = part_at(t);
        let tt = t % bar_time(SONG_BARS as f32);
        let (bi, ph) = ((tt / BEAT) as u32, tt % BEAT);
        let (mut riser, mut roll) = (0.0, 0.0);
        let m = if p.section == Build {
            let f = p.frac;
            let mut m = Mix { kick: if f < 0.75 { 0.7 } else { 0.0 }, bass: 0.25 * (1.0 - f), snare: 0.0, hat: 0.4, pad: 0.4, lead: 0.2, gain: 0.6 + 0.35 * f };
            riser = f.powf(1.5);
            let div = if f < 0.25 { 1.0 } else if f < 0.5 { 2.0 } else if f < 0.75 { 4.0 } else { 8.0 };
            let sp = BEAT / div;
            roll = (0.4 + 0.5 * f) * (-(tt % sp) / (0.1f32).min(sp * 0.6)).exp();
            if f > 15.0 / 16.0 { m.gain *= 0.35; roll = 0.0; } // the gap before the drop
            m
        } else {
            let mut m = mix(p.section);
            if p.name == "Outro" { m.gain *= 1.0 - p.frac * 0.8; }
            m
        };
        let kick = m.kick * (-ph / 0.09).exp();
        let snare = m.snare * if bi % 2 == 1 { (-ph / 0.11).exp() } else { 0.0 } + roll;
        let hat = m.hat * (-(tt % (BEAT / 2.0)) / 0.035).exp();
        let bass = m.bass * (0.8 + 0.2 * (tt * 1.7).sin());
        let mut raw = [0.0; BANDS];
        let mut power = 0.0;
        for (b, r) in raw.iter_mut().enumerate() {
            let bf = b as f32;
            let pad = m.pad * (0.6 + 0.3 * (tt * 0.45 + bf * 0.55).sin()) * g(bf, 7.5, 3.0);
            let lead = m.lead * (0.5 + 0.5 * (tt * 3.1).sin()) * g(bf, 10.0 + 2.0 * (tt * 0.8).sin(), 1.4);
            let ris = riser * g(bf, 11.0 + 5.0 * riser, 2.5) * (0.8 + 0.2 * self.rnd());
            let v = kick * g(bf, 1.0, 1.5) + bass * g(bf, 2.5, 1.3) + snare * (g(bf, 8.0, 3.0) * 0.75 + 0.25 * bf / BANDS as f32)
                + hat * g(bf, 15.5, 1.8) + pad + lead + ris;
            let amp = m.gain * v * 0.3 + 0.001 * (1.0 + self.rnd());
            power += amp * amp;
            *r = 20.0 * amp.log10();
        }
        (raw, 10.0 * (power / BANDS as f32 + 1e-12).log10() + 3.0)
    }

    /// The analysis of the song at `t`, as analyze.rs would give it at `sensitivity`.
    pub fn frame(&mut self, t: f32, sensitivity: u8) -> Analysis {
        let (band_db, rms_db) = self.raw(t);
        self.analyse(band_db, rms_db, sensitivity)
    }

    /// Analysis of given raw levels (for hand-made test signals).
    pub fn analyse(&mut self, band_db: [f32; BANDS], rms_db: f32, sensitivity: u8) -> Analysis {
        let range = 12.0 + 4.0 * sensitivity as f32;
        if rms_db < -70.0 {
            self.levels = [0.0; BANDS]; self.loud = 0.0;
            return Analysis { bands: self.levels, loudness: 0.0, silent: true, band_db: [rms_db; BANDS], rms_db };
        }
        let peak = band_db.iter().copied().fold(f32::MIN, f32::max);
        self.agc = peak.max(self.agc - 0.1).max(-50.0);
        for (l, v) in self.levels.iter_mut().zip(&band_db) { *l = ((v - (self.agc - range)) / range).clamp(0.0, 1.0).max(*l - FALL); }
        self.lagc = rms_db.max(self.lagc - 0.1).max(-50.0);
        self.loud = ((rms_db - (self.lagc - range)) / range).clamp(0.0, 1.0).max(self.loud - FALL);
        Analysis { bands: self.levels, loudness: self.loud, silent: false, band_db, rms_db }
    }
}
