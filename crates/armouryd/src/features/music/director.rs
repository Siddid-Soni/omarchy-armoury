//! Scar Show's section detector: which part of the song is playing (calm, groove, lift, build,
//! drop, breakdown), from the levels before automatic gain, 30 times a second. A port of the
//! music lab's `makeDirector` (docs/music-lab/core.js), tuned on a G533ZW over real music.
//! Pure: analysis in, section state out.
use super::analyze::{Analysis, BANDS};
use std::collections::VecDeque;

/// Seconds per analysis frame.
pub const TICK: f32 = 1.0 / 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section { Calm, Groove, Lift, Build, Drop, Breakdown }
pub const SECTIONS: [Section; 6] = [Section::Calm, Section::Groove, Section::Lift, Section::Build, Section::Drop, Section::Breakdown];

/// The four detection settings (config.toml [music]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tune { pub drop_jump_db: f32, pub breakdown_dip_db: f32, pub build_rise_db: f32, pub hold_s: f32 }

impl Default for Tune {
    fn default() -> Self { Self { drop_jump_db: 9.0, breakdown_dip_db: 8.0, build_rise_db: 1.2, hold_s: 1.0 } }
}

impl From<&crate::config::MusicConfig> for Tune {
    fn from(c: &crate::config::MusicConfig) -> Self {
        Self { drop_jump_db: c.drop_jump_db, breakdown_dip_db: c.breakdown_dip_db, build_rise_db: c.build_rise_db, hold_s: c.section_hold_s }
    }
}

/// What the director says after a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub section: Section,
    /// Seconds in this section.
    pub secs: f32,
    /// The section began this frame.
    pub entered: bool,
    /// 0..1: how far a build has got.
    pub tension: f32,
    /// 0..1: the level against the song's peak so far.
    pub intensity: f32,
    /// dB: the bass against the song's usual bass.
    pub bass_presence: f32,
    /// dB per 2 s: how steadily the level is climbing.
    pub rise: f32,
    /// A kick: the bass bands jumped.
    pub beat: bool,
    /// A snare-like hit: the mid bands jumped.
    pub hit: bool,
}

pub struct Director {
    tune: Tune,
    init: bool,
    warm: f32,
    e_s: f32, b_s: f32, b3: f32, t_s: f32,
    e20: Option<f32>, e20_secs: f32,
    peak: f32,
    rel_usual: f32,
    since_bass: f32,
    /// (level, treble) for the last 8 s, oldest first.
    hist: VecDeque<(f32, f32)>,
    section: Section, secs: f32, prev: Option<Section>, prev_secs: f32,
    tension: f32,
    votes: [f32; 6],
    prev_bass: f32, prev_mid: [f32; 6], since_beat: u32,
    /// Band levels with a fixed 32 dB range (the lab's, sensitivity 5), for kicks and snares:
    /// the user's sensitivity changes how much the bars show, not what counts as a kick.
    beat_agc: f32, beat_levels: [f32; BANDS],
}

/// Mean power of bands i..=j, in dB.
fn pw(db: &[f32; BANDS], i: usize, j: usize) -> f32 {
    10.0 * (db[i..=j].iter().map(|d| 10f32.powf(d / 10.0)).sum::<f32>() / (j - i + 1) as f32 + 1e-12).log10()
}
fn mean(v: &[f32; BANDS], i: usize, j: usize) -> f32 { v[i..=j].iter().sum::<f32>() / (j - i + 1) as f32 }
fn al(tau: f32) -> f32 { 1.0 - (-TICK / tau).exp() }
fn slot(s: Section) -> usize { SECTIONS.iter().position(|x| *x == s).unwrap() }

impl Director {
    pub fn new(tune: Tune) -> Self {
        Self {
            tune, init: false, warm: 0.0, e_s: 0.0, b_s: 0.0, b3: 0.0, t_s: 0.0, e20: None, e20_secs: 0.0,
            peak: -14.0, rel_usual: 2.0, since_bass: 99.0, hist: VecDeque::with_capacity(242),
            section: Section::Calm, secs: 0.0, prev: None, prev_secs: 0.0, tension: 0.0, votes: [0.0; 6],
            prev_bass: 0.0, prev_mid: [0.0; 6], since_beat: 99,
            beat_agc: -50.0, beat_levels: [0.0; BANDS],
        }
    }

    /// How steadily the level climbs, per 2 s: over the last 4 s when both 2 s halves rise (a
    /// step up rises in one half only), or over the last 8 s when every third rises and the total
    /// is at least 4 dB (a pad swelling for 7 s is not one).
    fn rise(&self) -> f32 {
        let n = self.hist.len();
        let now = (self.e_s, self.t_s);
        let n4 = n.min(121);
        let (h0, h2) = (self.hist[n - n4], self.hist[n - 1 - n4 / 2]);
        let climb = |now: f32, mid: f32, old: f32| { let (a, b) = (now - mid, mid - old); if a.min(b) > 0.4 { (a + b) / 2.0 } else { a.min(b) } };
        let mut r = climb(now.0, h2.0, h0.0).max(climb(now.1, h2.1, h0.1));
        if n > 240 {
            let slow = |p: [f32; 4]| if p[1] > p[0] + 0.3 && p[2] > p[1] + 0.3 && p[3] > p[2] + 0.3 && p[3] - p[0] >= 4.0 { (p[3] - p[0]) / 4.0 } else { -9.0 };
            let q = |k: usize| self.hist[k * 80];
            r = r.max(slow([q(0).0, q(1).0, q(2).0, now.0])).max(slow([q(0).1, q(1).1, q(2).1, now.1]));
        }
        r
    }

    fn go(&mut self, s: Section) {
        self.prev = Some(self.section); self.prev_secs = self.secs;
        self.section = s; self.secs = 0.0; self.votes = [0.0; 6];
    }

    pub fn step(&mut self, a: &Analysis) -> State {
        // kick and snare from levels after a gain of our own (as analyze.rs's, at a fixed 32 dB
        // range), so they don't depend on the sensitivity setting
        if a.silent { self.beat_levels = [0.0; BANDS]; } else {
            let peak = a.band_db.iter().copied().fold(f32::MIN, f32::max);
            self.beat_agc = peak.max(self.beat_agc - 0.1).max(-50.0);
            for (l, v) in self.beat_levels.iter_mut().zip(&a.band_db) {
                *l = ((v - (self.beat_agc - 32.0)) / 32.0).clamp(0.0, 1.0).max(*l - super::analyze::FALL);
            }
        }
        let lv = self.beat_levels;
        let bass = mean(&lv, 0, 2);
        self.since_beat = self.since_beat.saturating_add(1);
        let beat = bass - self.prev_bass > 0.14 && bass > 0.45 && self.since_beat > 7;
        if beat { self.since_beat = 0; }
        self.prev_bass = bass;
        let mut flux = 0.0;
        for k in 0..6 { flux += (lv[6 + k] - self.prev_mid[k]).max(0.0); self.prev_mid[k] = lv[6 + k]; }
        let hit = flux > 0.9;

        let (e, bd, td) = (a.rms_db, pw(&a.band_db, 0, 2), pw(&a.band_db, 12, 17));
        if !self.init { self.e_s = e; self.b_s = bd; self.b3 = bd; self.t_s = td; self.init = true; }
        self.e_s += (e - self.e_s) * al(0.3);
        self.b_s += (bd - self.b_s) * al(0.15);
        self.b3 += (bd - self.b3) * al(3.0);
        self.t_s += (td - self.t_s) * al(0.3);
        self.peak = self.e_s.max(self.peak - 0.1 * TICK).max(-40.0);
        let intensity = ((self.e_s - (self.peak - 18.0)) / 18.0).clamp(0.0, 1.0);
        let rel = self.b_s - self.e_s;
        let bass_presence = rel - self.rel_usual;
        // the song's usual bass: learnt quickly over the first 8 s, then slowly (a breakdown is absorbed only after ~40 s)
        self.warm += TICK;
        if self.e_s > -60.0 {
            let tau = if self.warm < 8.0 { 1.5 } else if bass_presence > -5.0 { 12.0 } else { 40.0 };
            self.rel_usual += (rel - self.rel_usual) * al(tau);
        }
        // only learnt from sound: in silence bands and level sit at the floor, so the bass looks
        // "present" and the usual level would sink, making the music look louder when it returns
        let sound = self.e_s > -60.0;
        self.since_bass = if sound && bass_presence > -4.0 { 0.0 } else { self.since_bass + TICK };
        // the song's usual level with the bass in
        if sound && bass_presence > -5.0 {
            self.e20_secs += TICK;
            let tau = (1.0 + self.e20_secs).min(20.0);
            self.e20 = Some(self.e20.map_or(self.e_s, |v| v + (self.e_s - v) * al(tau)));
        }
        self.hist.push_back((self.e_s, self.t_s));
        if self.hist.len() > 241 { self.hist.pop_front(); }
        let rise = self.rise();
        let jump = self.b_s - self.b3;
        self.secs += TICK;

        use Section::*;
        let t = self.tune;
        let want = if e < -65.0 { Calm }
            // a drop lasts 4–30 s: then the music is just loud, and Lift or Groove takes over
            else if self.section == Drop && (self.secs < 4.0 || (self.secs < 30.0 && bass_presence > -5.0 && intensity > 0.7)) { Drop }
            else if (rise > t.build_rise_db && jump < 3.0) || (self.section == Build && rise > t.build_rise_db * 0.3 && self.secs < 30.0) { Build }
            else if bass_presence < -t.breakdown_dip_db { if self.since_bass < 45.0 && intensity >= 0.3 { Breakdown } else { Calm } }
            else if intensity < 0.38 { Calm }
            else if intensity > 0.8 && bass_presence > -5.0 && self.e20.is_some_and(|u| self.e_s - u > if self.section == Lift { 0.5 } else { 2.5 }) { Lift }
            else { Groove };
        // a drop needs a real build or breakdown (4 s or more) just before it: a second without bass is not one
        let primed = (matches!(self.section, Build | Breakdown) && self.secs >= 4.0)
            || (matches!(self.prev, Some(Build) | Some(Breakdown)) && self.prev_secs >= 4.0 && self.secs < 2.0);
        let mut entered = false;
        if self.section != Drop && primed && beat && intensity > 0.7 && bass_presence > -3.0 && jump > t.drop_jump_db {
            self.go(Drop); entered = true;
        } else {
            // leaky vote: each frame votes for a section; votes drain with a 2 s time constant
            let keep = (-TICK / 2.0).exp();
            for v in self.votes.iter_mut() { *v *= keep; }
            self.votes[slot(want)] += TICK;
            let best = SECTIONS.into_iter().fold(Calm, |x, y| if self.votes[slot(y)] > self.votes[slot(x)] { y } else { x });
            // Lift and Groove are neighbours: once in one, stay 8 s before going to the other
            let neighbours = matches!((best, self.section), (Lift, Groove) | (Groove, Lift));
            let need = t.hold_s * match best { Calm => 1.6, Build => 1.4, _ => 1.0 };
            if best != self.section && (!neighbours || self.secs >= 8.0) && self.votes[slot(best)] >= need
                && self.votes[slot(best)] > self.votes[slot(self.section)] + 0.3 {
                self.go(best); entered = true;
            }
        }
        self.tension = if self.section == Build {
            (self.tension * 0.995).max((self.secs / 8.0).clamp(0.0, 1.0) * 0.5 + (rise / 3.0).clamp(0.0, 1.0) * 0.5)
        } else { self.tension * 0.94 };
        State { section: self.section, secs: self.secs, entered, tension: self.tension, intensity, bass_presence, rise, beat, hit }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::demo::{Song, bar_time, part_at, SONG_BARS};

    /// Plays the demo song once; returns (time, section entered).
    fn play(sensitivity: u8, tune: Tune) -> Vec<(f32, Section)> {
        let (mut song, mut d, mut t, mut out) = (Song::new(), Director::new(tune), 0.0, vec![]);
        while t < bar_time(SONG_BARS as f32) {
            let s = d.step(&song.frame(t, sensitivity));
            if s.entered { out.push((t, s.section)); }
            t += TICK;
        }
        out
    }

    #[test]
    fn drops_land_on_the_drops() {
        for sens in [5, 10] {
            let drops: Vec<f32> = play(sens, Tune::default()).iter().filter(|e| e.1 == Section::Drop).map(|e| e.0).collect();
            assert_eq!(drops.len(), 2, "sensitivity {sens}: {drops:?}");
            for (got, bar) in drops.iter().zip([40.0, 72.0]) {
                let late = got - bar_time(bar);
                assert!((0.0..1.0).contains(&late), "drop at bar {bar}: {late:.2} s late (sensitivity {sens})");
            }
        }
    }

    #[test]
    fn sensitivity_does_not_change_detection() {
        // sensitivity sets how much the bars show; the sections must come out the same
        let secs = |s| play(s, Tune::default()).iter().map(|e| ((e.0 * 10.0).round() as i32, e.1)).collect::<Vec<_>>();
        assert_eq!(secs(5), secs(10));
        assert_eq!(secs(1), secs(10));
    }

    #[test]
    fn a_step_up_is_not_a_build_or_a_drop() {
        // the verse arrives at bar 8: louder, with bass, at once
        let ev = play(5, Tune::default());
        assert!(ev.iter().all(|(t, s)| !(*s == Section::Build && (bar_time(8.0)..bar_time(10.0)).contains(t))), "{ev:?}");
        assert!(ev.iter().all(|(t, s)| !(*s == Section::Drop && *t < bar_time(40.0))), "{ev:?}");
    }

    #[test]
    fn the_breakdown_is_found() {
        let ev = play(5, Tune::default());
        let at = |t: f32| ev.iter().rev().find(|e| e.0 <= t).map(|e| e.1);
        assert_eq!(at(bar_time(62.0)), Some(Section::Breakdown), "{ev:?}");
        assert_eq!(at(bar_time(70.0)), Some(Section::Build), "{ev:?}");
    }

    #[test]
    fn lift_and_groove_hold_for_8_s() {
        let ev = play(5, Tune::default());
        for w in ev.windows(2) {
            let swap = matches!((w[0].1, w[1].1), (Section::Lift, Section::Groove) | (Section::Groove, Section::Lift));
            assert!(!swap || w[1].0 - w[0].0 >= 8.0 - 1e-3, "{w:?}");
        }
    }

    /// Steady bassy music (`bass_db` in bands 0–2, the rest −20 dB) with a kick every 0.5 s.
    fn steady(song: &mut Song, t: f32, bass_db: f32) -> Analysis {
        let mut raw = [-20.0; BANDS];
        let kick = (-(t % 0.5) / 0.09).exp() * 12.0;
        for b in raw.iter_mut().take(3) { *b = bass_db + kick; }
        let rms = 10.0 * (raw.iter().map(|d| 10f32.powf(d / 10.0)).sum::<f32>() / BANDS as f32).log10() + 3.0;
        song.analyse(raw, rms, 5)
    }

    #[test]
    fn a_one_second_bass_gap_is_not_a_drop() {
        let (mut song, mut d, mut t) = (Song::new(), Director::new(Tune::default()), 0.0);
        let mut seen = vec![];
        while t < 60.0 {
            let gap = (30.0..31.0).contains(&t);
            let s = d.step(&steady(&mut song, t, if gap { -60.0 } else { -8.0 }));
            if s.entered { seen.push((t, s.section)); }
            t += TICK;
        }
        assert!(seen.iter().all(|e| e.1 != Section::Drop), "{seen:?}");
    }

    #[test]
    fn drops_end_by_about_30_s() {
        // the demo's first drop, looped for 90 s: loud, bassy, never-ending
        let (mut song, mut d, mut t) = (Song::new(), Director::new(Tune::default()), 0.0);
        let (drop0, drop_len) = (bar_time(40.0), bar_time(16.0));
        let mut entered_drop = None;
        let mut longest: f32 = 0.0;
        while t < bar_time(40.0) + 90.0 {
            let src = if t < drop0 { t } else { drop0 + (t - drop0) % drop_len };
            let s = d.step(&song.frame(src, 5));
            if s.entered && s.section == Section::Drop { entered_drop = Some(t); }
            if s.section == Section::Drop { longest = longest.max(s.secs); }
            t += TICK;
        }
        assert!(entered_drop.is_some());
        assert!(longest <= 33.0, "drop held {longest:.1} s"); // 30 s, then the vote to move on
    }

    #[test]
    fn a_pad_swelling_and_fading_never_primes_a_drop() {
        // ±3.5 dB over a 14 s cycle, no bass change: rises for 7 s at a time. While it rises it
        // can't be told from a short build (that needs the future), but it must never last the
        // 4 s that would let a drop follow, and never be a drop.
        let (mut song, mut d, mut t) = (Song::new(), Director::new(Tune::default()), 0.0);
        while t < 90.0 {
            let swell = 3.5 * (2.0 * std::f32::consts::PI * t / 14.0).sin();
            let mut raw = [-24.0 + swell; BANDS];
            for b in raw.iter_mut().take(3) { *b = -14.0; }
            let rms = 10.0 * (raw.iter().map(|d| 10f32.powf(d / 10.0)).sum::<f32>() / BANDS as f32).log10() + 3.0;
            let s = d.step(&song.analyse(raw, rms, 5));
            assert_ne!(s.section, Section::Drop, "at {t:.1} s");
            assert!(s.section != Section::Build || s.secs < 4.0, "build held {:.1} s at {t:.1} s", s.secs);
            t += TICK;
        }
    }

    #[test]
    fn silence_then_music_recovers() {
        let (mut song, mut d, mut t) = (Song::new(), Director::new(Tune::default()), 0.0);
        let mut last = None;
        while t < 120.0 {
            let a = if (40.0..60.0).contains(&t) { song.analyse([-120.0; BANDS], -120.0, 5) } else { steady(&mut song, t, -8.0) };
            let s = d.step(&a);
            assert!(s.intensity.is_finite() && s.rise.is_finite() && s.bass_presence.is_finite(), "at {t:.1}");
            if (55.0..60.0).contains(&t) { assert_eq!(s.section, Section::Calm, "silence is calm"); }
            last = Some(s.section);
            t += TICK;
        }
        assert_eq!(last, Some(Section::Groove), "steady music is a groove again after the pause");
    }

    #[test]
    fn a_pause_does_not_turn_the_song_into_a_lift() {
        // as analyze.rs reports silence: −180 dB everywhere. Steady music before and after the
        // pause is a groove; the pause must not make it look louder than usual when it returns.
        for pause in [5.0, 20.0, 60.0] {
            let (mut song, mut d, mut t) = (Song::new(), Director::new(Tune::default()), 0.0);
            while t < 60.0 + pause + 60.0 {
                let a = if (60.0..60.0 + pause).contains(&t) { song.analyse([-180.0; BANDS], -180.0, 5) } else { steady(&mut song, t, -8.0) };
                let s = d.step(&a);
                if t > 60.0 + pause + 5.0 { assert_ne!(s.section, Section::Lift, "{pause} s pause, at {t:.1} s"); }
                t += TICK;
            }
        }
    }

    #[test]
    fn tune_comes_from_the_config() {
        let c = crate::config::MusicConfig { drop_jump_db: 12.0, breakdown_dip_db: 6.0, build_rise_db: 2.0, section_hold_s: 0.5, ..Default::default() };
        assert_eq!(Tune::from(&c), Tune { drop_jump_db: 12.0, breakdown_dip_db: 6.0, build_rise_db: 2.0, hold_s: 0.5 });
        assert_eq!(Tune::from(&crate::config::MusicConfig::default()), Tune::default());
        let _ = part_at(0.0);
    }
}
