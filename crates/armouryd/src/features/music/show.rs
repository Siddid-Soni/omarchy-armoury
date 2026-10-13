//! Scar Show: a scene per section of the song, built on the deck's stripe, the space bar, the
//! front light bar and the lid, in colours from the sound. A port of the music lab's
//! `makeShow` and `makeSoundPalette` (docs/music-lab/core.js), tuned on a G533ZW. Stateful:
//! `step` once per analysis frame (time, detection, envelopes and the scene move on even when no
//! frame is sent), `frame` when one is.
use super::analyze::{Analysis, BANDS};
use super::director::{Director, Section, State, TICK, Tune};
use super::geometry::{DISPLAY, Geometry, LOGO, Light, UNDRAWN, g533};
use super::perkey::{Frame, LEDS, Rgb};
use super::render::{Lit, hue, lerp, scale};

const BLACK: Rgb = [0, 0, 0];
const WHITE: Rgb = [255, 255, 255];
const SPACE: [u8; 4] = [130, 131, 132, 133];

fn add(a: Rgb, b: Rgb) -> Rgb { [a[0].saturating_add(b[0]), a[1].saturating_add(b[1]), a[2].saturating_add(b[2])] }
fn mean(v: &[f32; BANDS], i: usize, j: usize) -> f32 { v[i..=j].iter().sum::<f32>() / (j - i + 1) as f32 }
fn c01(v: f32) -> f32 { v.clamp(0.0, 1.0) }

/// xorshift64*: the sparks' randomness (seeded, so tests repeat).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Colours from the sound, round the whole wheel: each new section moves the hue ~0.38 of a turn
/// (sections never repeat a colour; every hue comes up over a song), the hue drifts with
/// loudness, bright sound nudges it, the accent sits a third of the wheel away. Changes glide over
/// ~1.5 s; a drop cuts to its colour.
pub(super) struct Palette { pub(super) target: f32, pub(super) h: f32, bright: f32 }

#[derive(Clone, Copy)]
struct Colours { main: Rgb, accent: Rgb, hi: Rgb }

impl Palette {
    fn step(&mut self, a: &Analysis, s: &State) -> Colours {
        let (mut c, mut sum) = (0.0, 0.0);
        for (b, v) in a.bands.iter().enumerate() { c += v * b as f32; sum += v; }
        let centroid = if sum > 0.01 { c / sum / (BANDS - 1) as f32 } else { 0.5 };
        self.bright += (centroid - self.bright) * (1.0 - (-TICK / 2.5).exp());
        if s.entered { self.target += 0.382; }
        self.target += TICK * (0.004 + 0.02 * s.intensity) + TICK * 0.01 * (self.bright - 0.5);
        let diff = (self.target - self.h + 0.5).rem_euclid(1.0) - 0.5; // the shortest way round
        self.h += if s.entered && s.section == Section::Drop { diff } else { diff * (1.0 - (-TICK / 1.5).exp()) };
        // keep both near 0..1 so hours of drift don't eat f32 precision
        let w = self.h.floor();
        self.h -= w; self.target -= w;
        Colours { main: hue(self.h), accent: hue(self.h + 1.0 / 3.0), hi: lerp(hue(self.h + 0.06), WHITE, 0.5) }
    }
}

pub struct Show {
    geo: Geometry,
    director: Director,
    pub(super) palette: Palette,
    rng: Rng,
    /// Scene time (s), wrapped every hour (the scenes only use it in slow sines).
    pub(super) t: f32,
    state: State,
    // envelopes
    kick: f32, lid: f32, bar: f32, kicks: u32, chase: u32,
    waves: Vec<(f32, Rgb)>, rings: Vec<f32>, sparks: [f32; LEDS],
    med: f32, top: f32,
    // cross-fade
    from: Option<Frame>, fade: f32,
    out: Frame,
}

impl Show {
    pub fn new(tune: Tune, seed: u64) -> Self {
        let mut rng = Rng(seed | 1);
        let h = rng.next();
        let director = Director::new(tune);
        Self {
            geo: g533(), director, palette: Palette { target: h, h, bright: 0.5 }, rng, t: 0.0,
            state: State { section: Section::Calm, secs: 0.0, entered: false, tension: 0.0, intensity: 0.0, bass_presence: 0.0, rise: 0.0, beat: false, hit: false },
            kick: 0.0, lid: 0.0, bar: 0.0, kicks: 0, chase: 0, waves: vec![], rings: vec![], sparks: [0.0; LEDS],
            med: 0.5, top: 0.8, from: None, fade: 1.0, out: Frame::default(),
        }
    }

    pub fn section(&self) -> Section { self.state.section }

    /// The current scene with the zones that are off masked out.
    pub fn frame(&self, lit: Lit) -> Frame {
        let mut f = self.out.clone();
        for (i, c) in f.0.iter_mut().enumerate() { if !lit.led(i as u8) { *c = BLACK; } }
        f
    }

    /// One analysis frame: detection, palette, envelopes, and the scene.
    pub fn step(&mut self, a: &Analysis) {
        self.t = (self.t + TICK) % 3600.0;
        self.state = self.director.step(a);
        let s = self.state;
        let p = self.palette.step(a, &s);
        if s.beat {
            self.chase += 1; self.kick = 1.0; self.lid = 1.0; self.bar = 1.0; self.kicks += 1;
            self.waves.push((0.0, if self.kicks % 2 == 1 { p.accent } else { p.main }));
            self.rings.push(0.0);
        }
        self.kick *= 0.8; self.lid *= 0.84; self.bar *= 0.78;
        for w in &mut self.waves { w.0 += TICK; }
        self.waves.retain(|w| w.0 <= 0.6);
        for r in &mut self.rings { *r += TICK; }
        self.rings.retain(|r| *r <= 1.1);
        for v in &mut self.sparks { *v *= 0.8; }
        let mut rows: Vec<f32> = (0..7).map(|r| row_level(a, r)).collect();
        rows.sort_by(f32::total_cmp);
        self.med += (rows[3] - self.med) * 0.15;
        self.top += (rows[6] - self.top) * 0.3;
        if s.entered { self.from = Some(self.out.clone()); self.fade = 0.0; }

        let mut f = Frame::default();
        match s.section {
            Section::Calm => self.calm(a, &p, &mut f),
            Section::Groove => self.groove(a, &p, &mut f, false),
            Section::Lift => self.groove(a, &p, &mut f, true),
            Section::Build => self.build(a, &s, &p, &mut f),
            Section::Drop => self.drop(a, &s, &p, &mut f),
            Section::Breakdown => self.breakdown(a, &s, &p, &mut f),
        }
        self.fade += TICK;
        let mix = if s.section == Section::Drop { 1.0 } else { c01(self.fade / 0.5) };
        if let (Some(from), true) = (&self.from, mix < 1.0) {
            for i in 0..LEDS { f.0[i] = lerp(from.0[i], f.0[i], mix); }
        }
        // silence is dark, as for Spectrum and Pulse (the unchanged frame then stops being sent)
        if a.silent { f = Frame::default(); }
        f.0[175] = BLACK;
        for u in UNDRAWN { f.0[u as usize] = BLACK; }
        self.out = f;
    }

    /// Each row's bar grows left and right from where the stripe crosses it, key by key: half the
    /// row's own level (bottom 35% ignored), half how far it stands above the median row.
    fn spine(&self, l: &Light, a: &Analysis, p: &Colours, k: f32) -> Rgb {
        let lv = row_level(a, l.row);
        let abs = c01((lv - 0.35) / 0.65).powf(1.6);
        let rel = c01((lv - self.med) / (self.top - self.med + 0.08)).powf(1.3) * self.top;
        let v = 0.5 * abs + 0.5 * rel;
        let on = c01((v - l.dn) * 6.0);
        scale(lerp(p.main, p.accent, l.dn * 1.2), on * k * (1.0 - 0.45 * l.dn))
    }

    /// Light-bar chase: a lit segment with a fading tail runs round the six LEDs, a step per kick.
    fn chase(&self, l: &Light, p: &Colours, bass: f32, k: f32) -> Rgb {
        let i = (l.bar * 5.0).round() as u32;
        let back = (self.chase % 6 + 6 - i) % 6; // how far behind the head
        let tail = [1.0, 0.45, 0.15].get(back as usize).copied().unwrap_or(0.0);
        scale(lerp(p.main, p.accent, back as f32 / 3.0), (tail * (0.45 + 0.55 * bass) + 0.06) * k)
    }

    fn calm(&self, a: &Analysis, p: &Colours, f: &mut Frame) {
        let t = self.t;
        for l in self.geo.keys() {
            let w = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * (l.dn * 1.3 - t * 0.12)).sin();
            f.0[l.idx as usize] = scale(lerp(p.main, p.accent, w * 0.5), 0.05 + 0.22 * w * (0.4 + 0.6 * a.loudness) + if l.on_stripe { 0.12 } else { 0.0 });
        }
        for l in self.geo.bar() {
            f.0[l.idx as usize] = scale(lerp(p.main, p.accent, 0.5 + 0.5 * (t * 0.3 + l.bar * 3.0).sin()), 0.1 + 0.2 * (0.5 + 0.5 * (t * 0.9 - l.bar * 4.0).sin()));
        }
        f.0[LOGO as usize] = scale(p.main, 0.2 + 0.1 * a.loudness);
        for i in DISPLAY { f.0[i as usize] = scale(p.accent, 0.14); }
    }

    fn groove(&self, a: &Analysis, p: &Colours, f: &mut Frame, lift: bool) {
        let k = if lift { 1.0 } else { 0.8 };
        for l in self.geo.keys() {
            let mut c = self.spine(l, a, p, k);
            if l.on_stripe { c = add(c, scale(p.hi, 0.15 + 0.5 * self.kick)); }
            if SPACE.contains(&l.idx) { c = scale(lerp(p.main, p.hi, self.kick), 0.25 + 0.75 * self.kick); }
            if lift {
                for r in &self.rings {
                    let e = (-((l.dist - r * 120.0).powi(2)) / 98.0).exp() * (1.0 - r / 1.1);
                    c = add(c, scale(p.accent, e));
                }
            }
            f.0[l.idx as usize] = c;
        }
        let bass = mean(&a.bands, 0, 2);
        for l in self.geo.bar() {
            f.0[l.idx as usize] = add(self.chase(l, p, bass.max(self.kick), if lift { 1.0 } else { 0.85 }), scale(p.hi, self.bar * if lift { 0.35 } else { 0.15 }));
        }
        f.0[LOGO as usize] = scale(p.main, 0.2 + 0.8 * self.lid);
        let mids = mean(&a.bands, 6, 11);
        for i in DISPLAY { f.0[i as usize] = scale(p.accent, 0.15 + 0.7 * mids); }
    }

    fn build(&mut self, a: &Analysis, s: &State, p: &Colours, f: &mut Frame) {
        let tn = s.tension;
        let throb = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * self.t * (1.0 + 7.0 * tn)).sin();
        let col = lerp(p.main, p.hi, tn * 0.8);
        let reach = 0.3 + 0.7 * tn;
        for l in self.geo.keys() {
            let wall = c01((l.dn - (1.0 - reach)) * 6.0); // walls close in from the edges towards the stripe
            let mut c = scale(col, 0.12 + 0.3 * tn + wall * (0.45 + 0.55 * tn) * (0.7 + 0.3 * throb));
            if l.on_stripe { c = add(c, scale(p.accent, 0.3 + 0.7 * throb * (0.3 + 0.7 * tn))); }
            let sp = self.sparks[l.idx as usize];
            if sp > 0.02 { c = add(c, scale(p.hi, sp)); }
            f.0[l.idx as usize] = c;
        }
        let n = (self.rng.next() + 1.0 + 4.0 * tn + 2.0 * mean(&a.bands, 12, 17)) as usize;
        let keys: Vec<u8> = self.geo.keys().map(|l| l.idx).collect();
        for _ in 0..n { let i = keys[(self.rng.next() * keys.len() as f32) as usize % keys.len()]; self.sparks[i as usize] = 1.0; }
        // light bar fills from both ends to the centre, flickering faster as tension rises
        for l in self.geo.bar() { f.0[l.idx as usize] = scale(col, c01(((l.bar - 0.5).abs() * 2.0 - (1.0 - reach)) * 3.0 + 0.2) * (0.5 + 0.5 * throb)); }
        f.0[LOGO as usize] = scale(col, 0.15 + 0.85 * tn * throb);
        for i in DISPLAY { f.0[i as usize] = scale(p.accent, 0.1 + 0.9 * tn); }
    }

    fn drop(&self, a: &Analysis, s: &State, p: &Colours, f: &mut Frame) {
        let flash = (-s.secs / 0.35).exp();
        let kc = if self.kicks % 2 == 1 { p.accent } else { p.main };
        for l in self.geo.keys() {
            let mut c = self.spine(l, a, p, 0.45);
            for (wt, wc) in &self.waves {
                let e = (-((l.dn - wt * 2.4).powi(2)) / (2.0 * 0.09f32.powi(2))).exp() * (1.0 - wt / 0.6);
                c = add(c, scale(*wc, e));
            }
            if l.on_stripe { c = add(c, scale(p.hi, 0.3 + 0.7 * if s.hit { 1.0 } else { self.kick * 0.6 })); }
            if SPACE.contains(&l.idx) { c = scale(lerp(kc, p.hi, self.kick), 0.35 + 0.65 * self.kick); }
            f.0[l.idx as usize] = lerp(c, p.hi, flash);
        }
        for l in self.geo.bar() { f.0[l.idx as usize] = lerp(add(self.chase(l, p, 1.0, 1.0), scale(kc, 0.5 * self.bar)), p.hi, flash); }
        f.0[LOGO as usize] = lerp(scale(p.hi, self.lid), p.hi, flash);
        for i in DISPLAY { f.0[i as usize] = lerp(scale(kc, 0.3 + 0.7 * self.lid), p.hi, flash); }
    }

    fn breakdown(&mut self, a: &Analysis, s: &State, p: &Colours, f: &mut Frame) {
        let pad = mean(&a.bands, 5, 10);
        // charges up after 4 s: walls creep in from the edges, as a build would (a drop usually follows)
        let q = c01((s.secs - 4.0) / 14.0) * 0.8;
        let t = self.t;
        for l in self.geo.keys() {
            let mut c = if l.on_stripe { scale(p.main, 0.2 + 0.45 * pad * (0.75 + 0.25 * (t * 1.3 + l.sn * 4.0).sin())) } else { BLACK };
            if q > 0.0 { c = add(c, scale(lerp(p.main, p.accent, l.dn), c01((l.dn - (1.0 - q)) * 5.0) * (0.25 + 0.5 * q))); }
            let sp = self.sparks[l.idx as usize];
            if sp > 0.02 { c = add(c, scale(p.accent, sp * 0.8)); }
            f.0[l.idx as usize] = c;
        }
        if s.hit || self.rng.next() < 0.08 * mean(&a.bands, 12, 17) + 0.5 * q {
            let far: Vec<u8> = self.geo.keys().filter(|l| l.dn > 0.45).map(|l| l.idx).collect();
            let i = far[(self.rng.next() * far.len() as f32) as usize % far.len()];
            self.sparks[i as usize] = 1.0;
        }
        // light bar: a slow wave sweeping side to side; filling from both ends as it charges
        let at = 0.5 + 0.5 * (t * (0.7 + 2.0 * q)).sin();
        for l in self.geo.bar() {
            let fill = 0.6 * q * c01(((l.bar - 0.5).abs() * 2.0 - (1.0 - q)) * 3.0);
            f.0[l.idx as usize] = scale(lerp(p.main, p.accent, l.bar), 0.08 + (0.25 + 0.45 * pad) * (-((l.bar - at).powi(2)) / 0.06).exp() + fill);
        }
        f.0[LOGO as usize] = scale(p.main, 0.15 + 0.5 * pad);
        for i in DISPLAY { f.0[i as usize] = scale(p.accent, 0.1 + 0.4 * pad); }
    }
}

/// One slice of the spectrum per key row: bass on the bottom row (6), treble on the media row (0).
fn row_level(a: &Analysis, row: u8) -> f32 {
    let g = 6 - row as usize;
    let (lo, hi) = (g * BANDS / 7, ((g + 1) * BANDS / 7).saturating_sub(1).max(g * BANDS / 7));
    a.bands[lo..=hi].iter().copied().fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::demo::{Song, bar_time, SONG_BARS};
    use super::super::geometry::{LIGHTBAR, g533};

    /// Plays the demo song; calls `look` with each frame and the section.
    fn watch(sensitivity: u8, mut look: impl FnMut(&Frame, Section)) {
        watch_secs(sensitivity, |f, s, _| look(f, s));
    }
    /// As `watch`, with the seconds spent in the section.
    fn watch_secs(sensitivity: u8, mut look: impl FnMut(&Frame, Section, f32)) {
        let (mut song, mut show, mut t) = (Song::new(), Show::new(Tune::default(), 1), 0.0);
        while t < bar_time(SONG_BARS as f32) {
            show.step(&song.frame(t, sensitivity));
            look(&show.frame(Lit::default()), show.section(), show.state.secs);
            t += TICK;
        }
    }
    fn lit(c: &Rgb, over: u8) -> bool { c.iter().any(|v| *v > over) }

    #[test]
    fn how_much_of_the_deck_each_section_lights() {
        let g = g533();
        for sens in [5, 10] {
            let mut share: std::collections::HashMap<Section, (f32, f32)> = Default::default();
            watch(sens, |f, s| {
                let on = g.keys().filter(|l| lit(&f.0[l.idx as usize], 60)).count() as f32 / g.keys().count() as f32;
                let e = share.entry(s).or_default(); e.0 += on; e.1 += 1.0;
            });
            let avg = |s| share.get(&s).map(|(a, n)| a / n).unwrap_or(f32::NAN);
            assert!(avg(Section::Build) > 0.8, "build {} (sensitivity {sens})", avg(Section::Build));
            assert!((0.3..0.65).contains(&avg(Section::Groove)), "groove {} (sensitivity {sens})", avg(Section::Groove));
            assert!(avg(Section::Calm) < 0.2, "calm {} (sensitivity {sens})", avg(Section::Calm));
            assert!(avg(Section::Breakdown) < 0.45, "breakdown {} (sensitivity {sens})", avg(Section::Breakdown));
        }
    }

    #[test]
    fn row_bars_never_skip_a_key() {
        // in Groove (after its 0.5 s cross-fade from the last scene, which may light the edges
        // first), on each side of the stripe, lit keys run from the stripe outward without gaps
        let g = g533();
        let mut skips = 0;
        watch_secs(5, |f, s, secs| {
            if s != Section::Groove || secs < 0.5 { return; }
            for row in 0..7u8 {
                for side in [-1.0f32, 1.0] {
                    let mut keys: Vec<_> = g.keys().filter(|l| l.row == row && !l.on_stripe && !SPACE.contains(&l.idx) && l.side == side).collect();
                    keys.sort_by(|a, b| a.dn.total_cmp(&b.dn));
                    let mut dark = false;
                    for l in keys { if lit(&f.0[l.idx as usize], 60) { if dark { skips += 1; break; } } else { dark = true; } }
                }
            }
        });
        assert_eq!(skips, 0);
    }
    #[test]
    fn silence_is_dark() {
        // like Spectrum and Pulse: once analyze.rs reports silence, the keyboard goes dark (and,
        // the frame no longer changing, the worker stops sending)
        let (mut song, mut show) = (Song::new(), Show::new(Tune::default(), 1));
        for k in 0..900 { show.step(&song.frame(k as f32 * TICK, 5)); }
        for _ in 0..60 { show.step(&song.analyse([-180.0; BANDS], -180.0, 5)); }
        assert!(show.frame(Lit::default()).0.iter().all(|c| *c == [0, 0, 0]));
        for k in 0..60 { show.step(&song.frame(30.0 + k as f32 * TICK, 5)); }
        assert!(show.frame(Lit::default()).0.iter().any(|c| *c != [0, 0, 0]), "lights again when the music returns");
    }

    #[test]
    fn keystone_and_undrawn_leds_stay_black() {
        watch(5, |f, _| {
            assert_eq!(f.0[175], [0, 0, 0]);
            for u in UNDRAWN { assert_eq!(f.0[u as usize], [0, 0, 0], "{u}"); }
        });
    }

    #[test]
    fn zones_switched_off_stay_dark() {
        let (mut song, mut show) = (Song::new(), Show::new(Tune::default(), 1));
        for k in 0..2400 { show.step(&song.frame(k as f32 * TICK, 5)); }
        let f = show.frame(Lit { keyboard: true, lightbar: false, logo: false });
        for i in LIGHTBAR.iter().chain(&DISPLAY).chain([LOGO].iter()) { assert_eq!(f.0[*i as usize], [0, 0, 0], "{i}"); }
        let all = show.frame(Lit::default());
        assert!(LIGHTBAR.iter().any(|i| lit(&all.0[*i as usize], 10)), "the bar is lit when its zone is on");
    }

    #[test]
    fn the_light_bar_moves() {
        // over a groove the six bar LEDs don't hold one pattern
        let mut seen = std::collections::HashSet::new();
        watch(5, |f, s| { if s == Section::Groove { seen.insert(LIGHTBAR.map(|i| f.0[i as usize][0] / 32)); } });
        assert!(seen.len() > 6, "{} patterns", seen.len());
    }

    #[test]
    fn colours_cover_the_wheel() {
        let mut twelfths = std::collections::HashSet::new();
        let (mut song, mut show, mut t) = (Song::new(), Show::new(Tune::default(), 1), 0.0);
        while t < bar_time(SONG_BARS as f32) { show.step(&song.frame(t, 5)); twelfths.insert((show.palette.h.rem_euclid(1.0) * 12.0) as u32); t += TICK; }
        assert_eq!(twelfths.len(), 12, "{twelfths:?}");
    }

    #[test]
    fn palette_hue_stays_bounded() {
        let (mut song, mut show) = (Song::new(), Show::new(Tune::default(), 1));
        for k in 0..30 * 60 * 30 { show.step(&song.frame((k as f32 * TICK) % bar_time(SONG_BARS as f32), 5)); } // 30 minutes
        assert!((-1.0..2.0).contains(&show.palette.h) && (-1.0..2.0).contains(&show.palette.target), "{} {}", show.palette.h, show.palette.target);
        assert!(show.t < 1.0e4, "scene time wraps: {}", show.t);
    }
}
