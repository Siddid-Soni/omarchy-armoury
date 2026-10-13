//! Where each light sits on the G533, for Scar Show: the dashboard tile's key-unit grid
//! (plugin/KeyboardPreview.qml, 1 = one key pitch, from ASUS's top view) with each light's LED
//! from perkey.rs, and the deck's diagonal stripe. Multi-LED keys are split: Backspace, Enter
//! and right Shift into 3, the space bar into 4.

/// Keys the deck's printed stripe touches (the user, by eye, on a G533ZW): M5, F5, F6, 7, 8, I,
/// O, L, ;, ., /, Up, Down. It passes close to Right without touching it.
pub const STRIPE_KEYS: [u8; 13] = [6, 28, 29, 49, 50, 71, 72, 93, 94, 115, 116, 139, 160];
/// LEDs with no key on this layout (ISO-only keys, right Fn, four g-helper leaves unnamed): dark.
pub const UNDRAWN: [u8; 10] = [38, 39, 40, 96, 106, 120, 136, 140, 141, 143];
/// Front light bar, left → right: up the left side, round the bottom-left corner, two along
/// the front, round the bottom-right corner, up the right side.
pub const LIGHTBAR: [u8; 6] = [174, 173, 172, 171, 170, 169];
pub const LOGO: u8 = 167;
pub const DISPLAY: [u8; 2] = [176, 177];
const GAP: f32 = 0.14;
/// The stripe's centre line, x = X0 + SLOPE·y; fitted so a 0.2-key band touches exactly
/// STRIPE_KEYS and clears Right by 0.18 of a key.
const STRIPE_X0: f32 = 5.94;
const STRIPE_SLOPE: f32 = 1.21;
const STRIPE_TOP: f32 = -0.2;
const STRIPE_BOTTOM: f32 = 7.75;
/// Scene distances are in the prototype's deck units: about 7.4 per key.
const K: f32 = 7.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Key, Bar }

#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub idx: u8,
    pub kind: Kind,
    /// Key rows: 0 = media row … 6 = bottom row (keys only).
    pub row: u8,
    /// Distance across the stripe: 0 on it … 1 at the farthest key on that side (keys only).
    pub dn: f32,
    /// Position along the stripe: 0 at its top … 1 at its front end (keys only).
    pub sn: f32,
    /// Distance from the space bar's centre, in deck units (keys only).
    pub dist: f32,
    pub on_stripe: bool,
    /// Which side of the stripe: −1 left, +1 right (keys only).
    pub side: f32,
    /// Place on the front light bar: 0 left end … 1 right end (light bar only).
    pub bar: f32,
}

pub struct Geometry { pub lights: Vec<Light> }

impl Geometry {
    pub fn keys(&self) -> impl Iterator<Item = &Light> { self.lights.iter().filter(|l| l.kind == Kind::Key) }
    pub fn bar(&self) -> impl Iterator<Item = &Light> { self.lights.iter().filter(|l| l.kind == Kind::Bar) }
}

/// A key's centre before the stripe values are worked out.
struct Raw { idx: u8, row: u8, cx: f32, cy: f32 }

/// One key (or a multi-LED key split evenly) at x, y, w, h; `prow` counts rows up from the bottom, as the tile does.
fn key(out: &mut Vec<Raw>, ids: &[u8], x: f32, y: f32, w: f32, h: f32, prow: u8) {
    let n = ids.len() as f32;
    let sw = (w - GAP) / n;
    let (pad, shrink) = if ids.len() > 1 { (0.02, 0.04) } else { (0.0, 0.0) };
    for (i, &idx) in ids.iter().enumerate() {
        let (rx, rw) = (x + i as f32 * sw + pad, sw - shrink);
        out.push(Raw { idx, row: 6 - prow, cx: rx + rw / 2.0, cy: y + h / 2.0 });
    }
}

/// A row of keys from x, each `(LEDs, width)`.
fn line(out: &mut Vec<Raw>, x: f32, y: f32, items: &[(Vec<u8>, f32)], prow: u8) {
    let mut x = x;
    for (ids, w) in items { key(out, ids, x, y, *w, 1.0 - GAP, prow); x += w; }
}

/// One-key-wide keys `from..=to`.
fn run(from: u8, to: u8) -> Vec<(Vec<u8>, f32)> { (from..=to).map(|i| (vec![i], 1.0)).collect() }

fn keys() -> Vec<Raw> {
    let mut k = Vec::new();
    for (m, idx) in [2, 3, 4, 5, 6].into_iter().enumerate() { key(&mut k, &[idx], 1.4 + m as f32, 0.0, 1.0, 0.42, 6); } // Vol−, Vol+, mic, fan, Armoury Crate
    key(&mut k, &[21], 0.0, 0.55, 1.0, 0.48, 5); // Esc
    for (f, idx) in [23, 24, 25, 26, 28, 29, 30, 31, 33, 34, 35, 36].into_iter().enumerate() {
        key(&mut k, &[idx], 1.4 + f as f32 + (f / 4) as f32 * 0.25, 0.55, 1.0, 0.48, 5); // F1–F12
    }
    key(&mut k, &[37], 14.0, 0.55, 1.0, 0.48, 5); // Delete
    key(&mut k, &[41], 15.35, 0.55, 1.0, 0.48, 5); // side column: Home
    let y = 1.2;
    let cat = |parts: Vec<Vec<(Vec<u8>, f32)>>| parts.concat();
    line(&mut k, 0.0, y, &cat(vec![run(42, 54), vec![(vec![55, 56, 57], 2.0)]]), 4); // ` 1–0 - = Backspace
    line(&mut k, 0.0, y + 1.0, &cat(vec![vec![(vec![63], 1.5)], run(64, 75), vec![(vec![76], 1.5)]]), 3); // Tab Q–] \
    line(&mut k, 0.0, y + 2.0, &cat(vec![vec![(vec![84], 1.75)], run(85, 95), vec![(vec![97, 98, 99], 2.25)]]), 2); // Caps A–' Enter
    line(&mut k, 0.0, y + 3.0, &cat(vec![vec![(vec![105], 2.25)], run(107, 116), vec![(vec![117, 118, 119], 2.75)]]), 1); // Shift Z–/ Shift
    line(&mut k, 0.0, y + 4.0, &[(vec![126], 1.25), (vec![127], 1.0), (vec![128], 1.0), (vec![129], 1.25), (vec![130, 131, 132, 133], 5.5), (vec![135], 1.0), (vec![137], 1.0)], 0); // Ctrl Fn Win Alt Space Alt Ctrl
    for (c, idx) in [58, 79, 100, 121, 142].into_iter().enumerate() { key(&mut k, &[idx], 15.35, y + c as f32, 1.0, 1.0 - GAP, 4 - c as u8); } // Play, Stop, Prev, Next, PrtSc
    key(&mut k, &[139], 13.0, y + 4.18, 1.0, 0.44, 0); // Up
    for (a, idx) in [159, 160, 161].into_iter().enumerate() { key(&mut k, &[idx], 12.0 + a as f32, y + 4.66, 1.0, 0.44, 0); } // Left Down Right
    k
}

/// The G533's lights: every key with its place against the stripe, and the six light-bar LEDs.
pub fn g533() -> Geometry {
    let raw = keys();
    let at = |i: u8| raw.iter().find(|r| r.idx == i).unwrap();
    let (spc_x, spc_y) = ((at(131).cx + at(132).cx) / 2.0, at(131).cy);
    let (x0, x1) = (STRIPE_X0 + STRIPE_SLOPE * STRIPE_TOP, STRIPE_X0 + STRIPE_SLOPE * STRIPE_BOTTOM);
    let (dx, dy) = (x1 - x0, STRIPE_BOTTOM - STRIPE_TOP);
    let len = dx.hypot(dy);
    let (ux, uy) = (dx / len, dy / len);
    // signed distance across the stripe (>0: right of it) and position along it
    let across = |r: &Raw| ((r.cx - x0) * uy - (r.cy - STRIPE_TOP) * ux) * K;
    let along = |r: &Raw| ((r.cx - x0) * ux + (r.cy - STRIPE_TOP) * uy) / len;
    let max_r = raw.iter().map(&across).fold(f32::MIN, f32::max);
    let max_l = raw.iter().map(|r| -across(r)).fold(f32::MIN, f32::max);
    let s_min = raw.iter().map(&along).fold(f32::MAX, f32::min);
    let s_max = raw.iter().map(&along).fold(f32::MIN, f32::max);
    let mut lights: Vec<Light> = raw.iter().map(|r| {
        let d = across(r);
        Light {
            idx: r.idx, kind: Kind::Key, row: r.row,
            dn: (if d > 0.0 { d / max_r } else { -d / max_l }).clamp(0.0, 1.0),
            sn: ((along(r) - s_min) / (s_max - s_min)).clamp(0.0, 1.0),
            dist: (r.cx - spc_x).hypot((r.cy - spc_y) * 1.25) * K,
            on_stripe: STRIPE_KEYS.contains(&r.idx),
            side: if d > 0.0 { 1.0 } else { -1.0 },
            bar: 0.0,
        }
    }).collect();
    lights.extend(LIGHTBAR.iter().enumerate().map(|(i, &idx)| Light {
        idx, kind: Kind::Bar, row: 0, dn: 0.0, sn: 0.0, dist: 0.0, on_stripe: false, side: 0.0, bar: i as f32 / 5.0,
    }));
    Geometry { lights }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_once_and_none_of_the_undrawn() {
        let g = g533();
        let mut idx: Vec<u8> = g.keys().map(|l| l.idx).collect();
        let n = idx.len();
        idx.sort(); idx.dedup();
        assert_eq!(idx.len(), n, "no LED twice");
        assert_eq!(n, 98, "media 5, F-row 15 (Esc, F1–F12, Delete, Home), number row 16, Tab row 14, Caps row 15, Shift row 14, bottom row 10, side column 5, arrows 4");
        for u in UNDRAWN.iter().chain([175u8].iter()) { assert!(!idx.contains(u), "{u}"); }
        assert_eq!(g.bar().map(|l| l.idx).collect::<Vec<_>>(), LIGHTBAR);
    }

    #[test]
    fn the_stripe_runs_from_m5_to_between_up_and_down() {
        let g = g533();
        let l = |i: u8| g.lights.iter().find(|l| l.idx == i).unwrap().clone();
        // the stripe keys, M5 first and Down last, come in order along it
        assert!(STRIPE_KEYS.windows(2).all(|w| l(w[0]).sn < l(w[1]).sn), "in order from M5 to Down");
        assert!(l(160).sn > 0.85, "Down is near the stripe's front end");
        for k in STRIPE_KEYS { assert!(l(k).dn < 0.12, "{k} is on the stripe: {}", l(k).dn); }
        assert!(l(126).dn > 0.99 && l(21).dn > 0.4, "left Ctrl is the farthest key left; Esc is well off it");
        assert!(l(161).dn > 0.0 && !l(161).on_stripe, "Right arrow is close but off it");
        assert!(l(131).dist < 6.0 && l(21).dist > 50.0, "space bar centre and far Esc");
        assert_eq!((l(130).row, l(2).row, l(21).row), (6, 0, 1));
        assert_eq!((l(21).side, l(41).side), (-1.0, 1.0), "Esc left of the stripe, Home right of it");
    }

    #[test]
    fn distance_across_grows_outward_along_a_row() {
        // per-row bars rely on it: further from the stripe = larger dn, key by key
        let g = g533();
        for row in 0..7 {
            let mut keys: Vec<_> = g.keys().filter(|l| l.row == row).collect();
            keys.sort_by(|a, b| a.dn.total_cmp(&b.dn));
            assert!(keys.windows(2).all(|w| w[0].dn <= w[1].dn));
        }
    }
}
