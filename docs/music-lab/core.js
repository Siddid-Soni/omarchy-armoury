// Music lighting lab: everything that is not DOM. Loads in the page and in node (tests).
(function (root) {
"use strict";
const B = 18, FALL = 1 / 15, TICK = 1 / 30;

// ---------- maths ----------
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const lerp = (a, b, t) => { t = clamp(t); return a.map((v, i) => Math.round(v + (b[i] - v) * t)); };
const scale = (c, k) => c.map(v => Math.round(v * clamp(k)));
const add = (a, b) => a.map((v, i) => Math.min(255, v + b[i]));
const hue = h => { const h6 = ((h % 1) + 1) % 1 * 6, f = h6 - Math.floor(h6), q = Math.round(255 * (1 - f)), t = Math.round(255 * f);
  return [[255,t,0],[q,255,0],[0,255,t],[0,q,255],[t,0,255],[255,0,q]][Math.floor(h6) % 6]; };
const rainbow = x => hue(clamp(x) * .8);
const mean = (a, i, j) => { let s = 0; for (let k = i; k <= j; k++) s += a[k]; return s / (j - i + 1); };
const gauss = (b, c, w) => Math.exp(-((b - c) ** 2) / (2 * w * w));
const WHITE = [255, 255, 255], BLACK = [0, 0, 0];
function rgb2hsv([r, g, b]) {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn;
  let h = 0;
  if (d) h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [((h / 6) + 1) % 1, mx ? d / mx : 0, mx];
}
function hsv2rgb(h, s, v) { const c = hue(h); return c.map(x => Math.round((255 - (255 - x) * s) * v)); }

// ---------- G533 layout (perkey.rs) ----------
const ROWS = [
  [[2,1],[3,1],[4,1],[5,1],[6,1]],
  [[21,1],[23,1],[24,1],[25,1],[26,1],[28,1],[29,1],[30,1],[31,1],[33,1],[34,1],[35,1],[36,1],[37,1],[38,1],[39,1],[40,1],[41,1]],
  [[42,1],[43,1],[44,1],[45,1],[46,1],[47,1],[48,1],[49,1],[50,1],[51,1],[52,1],[53,1],[54,1],[55,.7],[56,.7],[57,.7],[58,1]],
  [[63,1.5],[64,1],[65,1],[66,1],[67,1],[68,1],[69,1],[70,1],[71,1],[72,1],[73,1],[74,1],[75,1],[76,1.5],[79,1]],
  [[84,1.75],[85,1],[86,1],[87,1],[88,1],[89,1],[90,1],[91,1],[92,1],[93,1],[94,1],[95,1],[96,1],[97,.75],[98,.75],[99,.75],[100,1]],
  [[105,1.25],[106,1],[107,1],[108,1],[109,1],[110,1],[111,1],[112,1],[113,1],[114,1],[115,1],[116,1],[117,.6],[118,.6],[119,.6],[120,.5],[139,1],[121,1]],
  [[126,1.25],[127,1],[128,1],[129,1.25],[130,1.5],[131,1.5],[132,1.5],[133,1.5],[135,1],[136,1],[137,1],[159,1],[160,1],[161,1],[140,.3],[141,.3],[143,.3],[142,1]],
];
const LIGHTBAR = [174,173,172,171,170,169], LOGO = 167, DISPLAY = [176,177], KEYSTONE = 175;
const SPACE = new Set([130,131,132,133]);
const MEDIA_COL = [142,121,100,79,58,41]; // bottom → top
const MEDIA_SET = new Set(MEDIA_COL);
const NAMES = {37:"Delete",2:"Vol −",3:"Vol +",4:"Mic mute",5:"Fan",6:"Armoury Crate",21:"Esc",41:"Home",58:"Play",79:"Stop",100:"Previous",121:"Next",142:"PrtSc",126:"Left Ctrl",130:"Space bar (1/4)",131:"Space bar (2/4)",132:"Space bar (3/4)",133:"Space bar (4/4)",139:"Up",159:"Left",160:"Down",161:"Right",167:"Logo (lid)",175:"Keystone (kept off)",176:"Display bar L",177:"Display bar R"};
["left side", "bottom-left corner", "bottom, left", "bottom, right", "bottom-right corner", "right side"].forEach((w, n) => NAMES[LIGHTBAR[n]] = `Front light bar ${n + 1}/6 · ${w}`);
[[55, "Backspace"], [56, "Backspace"], [57, "Backspace"], [97, "Enter"], [98, "Enter"], [99, "Enter"], [117, "Right Shift"], [118, "Right Shift"], [119, "Right Shift"]].forEach(([i, k], n) => NAMES[i] = `${k} (${n % 3 + 1}/3)`);
Object.assign(NAMES, { 105: "Left Shift", 63: "Tab", 76: "\\", 84: "Caps Lock", 127: "Fn", 128: "Windows", 129: "Left Alt", 135: "Right Alt", 137: "Right Ctrl" });

// ---------- geometry: the dashboard's lighting tile (plugin/KeyboardPreview.qml) ----------
// Key-unit grid (1 = one key pitch), copied from ASUS's top view, with each light given its LED
// from perkey.rs. Multi-LED keys (Backspace, Enter, right Shift: 3; space bar: 4) are split.
// ISO-only LEDs and four g-helper leaves unnamed have no key here; they are listed in UNDRAWN.
const VIEW = { x0: -1.3, y0: -2.35, w: 18.95, h: 10.55 };     // the drawing, keys plus lights, plus margin
const GRID_W = 16.35;                                           // Esc to the side column
const MIN_X = -0.75, MAX_X = 17.1, MAX_Y = 7.75, BAR_T = 0.3;   // light bar extent and thickness
const K = 7.4;                                                  // scene distances are in old deck units: ~7.4 per key
const UNDRAWN = [38, 39, 40, 96, 106, 120, 136, 140, 141, 143];
const LOGO_PATH = "m5201.05 641.04c-13.53 3.96-17.03 10.03-30.44 21.5-10.8 9.23-19.91 15.78-30.39 24.8-23.98 20.65-38.04 33.42-59.13 51.15-104.65 88.04-246.64 225.21-349.23 321.27-159.15 149.02-302.58 292.53-455.26 440.74-287.94 279.51-614.24 615.13-902.44 884.6-238.17 222.69-442.45 422.69-691.34 645.32-95.12 85.08-155.04 162.58-284.55 167.06-213.73 7.38-495.66-174.55-639.84-257.27-125.99-72.28-460.62-269.07-621.94-274.53l118.19 162.36c84.51 128.95 226.6 409.82 294.84 546.49 234.45 469.54 550.96 961.22 953.8 1288.28 103 83.62 196.33 153.92 327.16 233.08 57.39 34.72 115.94 63.6 180.12 99.93 22.25 12.59 176.55 84.65 195.57 84.61-42.26-42.35-85.73-94.09-120.07-134.47-153.36-180.35-494.52-531.02-596.99-710-86.04-150.27-105.81-242.3-10.2-393.13 109.3-172.42 364.18-385.78 524.07-522.54 389.11-332.8 740.02-634.22 1147.14-950.19 192.9-149.71 393.46-302.43 600.91-450.46 203.51-145.21 408.06-285.1 620.51-425.53l320.79-204.14c29.76-17.07 321.94-191.02 326.61-196.85l285.9-157.72c96.02-54.24 189.26-99.52 290.94-154.28 298.37-160.67 890.92-422.55 1230.48-542.34 111.46-39.32 217.67-76.46 330.41-114.98l337.89-105.84c-27.34-14.06-400.68-17.93-469.46-17.94-276.82-.04-446.66 7.68-710.93 28.56-202.26 15.98-578.64 57.5-762.57 101.97-33.11 8-72.31 11.42-105.65 20.2-63.77 16.8-136.77 28.36-202.08 44.62-134.67 33.53-256.94 71.52-383.51 109.26-130.28 38.84-248.11 84.88-364.66 132.83-68.86 28.33-276.96 167.45-294.64 203.59zm2703.87 668.67 245.7-125.47c85.23-40.58 173.38-87.23 253.65-126.46 162.87-79.59 256.68-337.47 254.31-502.79-28.76 1.21-145.77 56.67-177.53 68.3-21.84 7.99-42 14.87-62.46 23.57-145.1 61.65-338.81 134.55-476.35 199.46-39.94 18.85-78.54 34.44-118.96 51.78-31.73 13.61-101.69 41.06-114.73 57.25-43.66-2.22-932.65 438.32-1043.46 495.62-157.77 81.58-356.17 179.36-507.81 263.73-17.96 9.99-480.25 254.66-498.67 278.22-30.44 5.08-347.32 193.25-397.89 221.79-627.03 353.81-1321.46 798.9-1922.06 1206.24-166.91 113.21-380.1 261.73-547.86 388.13l-134.66 100.52c-15.48 11.8-33.74 19.62-42.66 37.33 59.88 51.54 456.55 214.98 551.18 249.09 531.13 191.42 1028.25 324.79 1587.07 420.7l354.64 54.24 279.34 24.64-227.51-20.07c43.42 4.94 86.52 12 128.76 16.04 62.48 5.97 124.46 11.06 188.81 17.51 121.2 12.16 261.93 20.44 386.52 22.64 154.89 2.72 240.23 10.63 367.22-43 98.44-41.57 178.56-93.28 256.81-153.25 291.46-223.35 550.76-572.68 757.62-888.83 216.49-330.86 411.48-700.53 579.56-1066.77 85.61-186.53 165.92-381.15 241.55-579.41 38.33-100.49 71.57-197.54 106.19-304.17 19.17-59.03 88.92-274.54 94.23-322.69-79.51 10.86-1469.62 760.88-1601.89 831.89-179.39 96.31-351.17 196.63-525.22 291.16-169.14 91.87-348.06 200.44-516.36 293.98-341.95 190.05-686.31 401.75-1027.78 599.46-58.55 33.9-493.37 288.09-508.99 305.96 29.23-4.69 1407.81-596.72 1441.19-610.51 65.01-26.88 1418.57-607.72 1440.77-608.69-7.78 31.3-91.56 187.71-112.71 233.68-35.24 76.6-77.73 163.78-116.24 239.96-218.27 431.79-455.16 950.26-931.72 1141.65l-28.63 17.19c-25.54.58-95.31 28.94-126.08 37.39-46.32 12.72-91.09 21.55-137.78 31.11-219.65 44.98-551.71 21.53-780.61-14.28-261.02-40.84-443.79-86.66-696.8-147.82-60.4-14.6-496.94-137.23-522.16-153.89 14.22-24.79 263.88-184.77 285.73-199.95 483.07-335.77 1285.47-829.17 1807.31-1126.07 55.23-31.43 106.56-59.98 157.06-88.92 41.98-24.06 118.82-64.17 152.73-88.81l244.16-133.92c82.56-45.8 158.37-85.48 245.33-135.11 164.4-93.81 330.97-172.45 492.78-263.6 23.79-13.4 947.81-498.95 1005.34-515.74zm-6281.42 2534.49c-9.6-20.39-176.45-197.43-209.6-234.44-210.42-234.95-414.41-453.8-625.9-700.64-147.34-171.96-278.59-330.41-403.81-482.34-52.4-63.57-339.95-424.53-383.88-498.13-5.61 14.15 66.78 310.04 77.47 348.92 16.39 59.64 29.07 113.99 45.79 174.85 163.4 594.9 326.69 820.03 889.36 1107.54 69.31 35.41 573.16 279.12 610.57 284.24z";
const leds = [];
{
  const g = 0.14;
  // prow: rows up from the bottom, as the tile counts them
  const key = (idx, x, y, w, h, prow) => {
    const ids = Array.isArray(idx) ? idx : [idx], sw = (w - g) / ids.length;
    ids.forEach((id, i) => leds.push({ idx: id, key: true, prow, rects: [[x + i * sw + (ids.length > 1 ? .02 : 0), y, sw - (ids.length > 1 ? .04 : 0), h]], multi: ids.length > 1 }));
  };
  const line = (x, y, items, prow) => { for (const [idx, w] of items) { key(idx, x, y, w, 1 - g, prow); x += w; } };
  const run = (from, to) => { const r = []; for (let i = from; i <= to; i++) r.push([i, 1]); return r; };
  [2, 3, 4, 5, 6].forEach((idx, m) => key(idx, 1.4 + m, 0, 1, .42, 6));                 // Vol−, Vol+, mic, fan, Armoury Crate
  key(21, 0, .55, 1, .48, 5);                                                           // Esc
  [23, 24, 25, 26, 28, 29, 30, 31, 33, 34, 35, 36].forEach((idx, f) => key(idx, 1.4 + f + Math.floor(f / 4) * .25, .55, 1, .48, 5)); // F1–F12
  key(37, 14, .55, 1, .48, 5);                                                          // Delete
  key(41, 15.35, .55, 1, .48, 5);                                                       // side column: Home
  const y = 1.2;
  line(0, y, [...run(42, 54), [[55, 56, 57], 2]], 4);                                   // ` 1–0 - = Backspace
  line(0, y + 1, [[63, 1.5], ...run(64, 75), [76, 1.5]], 3);                            // Tab Q–] \
  line(0, y + 2, [[84, 1.75], ...run(85, 95), [[97, 98, 99], 2.25]], 2);                // Caps A–' Enter
  line(0, y + 3, [[105, 2.25], ...run(107, 116), [[117, 118, 119], 2.75]], 1);          // Shift Z–/ Shift
  line(0, y + 4, [[126, 1.25], [127, 1], [128, 1], [129, 1.25], [[130, 131, 132, 133], 5.5], [135, 1], [137, 1]], 0); // Ctrl Fn Win Alt Space Alt Ctrl
  [58, 79, 100, 121, 142].forEach((idx, c) => key(idx, 15.35, y + c, 1, 1 - g, 4 - c)); // side column: Play, Stop, Prev, Next, PrtSc
  key(139, 13, y + 4.18, 1, .44, 0);                                                    // Up
  [159, 160, 161].forEach((idx, a) => key(idx, 12 + a, y + 4.66, 1, .44, 0));          // Left Down Right
}
for (const l of leds) {
  const [x, y, w, h] = l.rects[0];
  l.cx = x + w / 2; l.cy = y + h / 2;
  l.row = 6 - l.prow;                       // 0 = media row … 6 = bottom row
  l.x = clamp(l.cx / GRID_W);
}
// front light bar, left → right: up the left side, an L round the bottom-left corner, two along the bottom, the mirror on the right
{
  const riseTop = 2.6, riseSplit = 5, armW = 2.4, span = MAX_X - MIN_X - 2 * (armW + .25), segW = (span - .25) / 2;
  const side = left => left ? MIN_X : MAX_X - BAR_T, foot = MAX_Y - BAR_T;
  const R = [
    [[side(true), riseTop, BAR_T, riseSplit - .25 - riseTop]],
    [[side(true), riseSplit, BAR_T, foot - riseSplit], [MIN_X, foot, armW, BAR_T]],
    [[MIN_X + armW + .25, foot, segW, BAR_T]],
    [[MIN_X + armW + .25 + segW + .25, foot, segW, BAR_T]],
    [[side(false), riseSplit, BAR_T, foot - riseSplit], [MAX_X - armW, foot, armW, BAR_T]],
    [[side(false), riseTop, BAR_T, riseSplit - .25 - riseTop]],
  ];
  LIGHTBAR.forEach((idx, i) => {
    const r = R[i], cx = r.reduce((s, q) => s + q[0] + q[2] / 2, 0) / r.length, cy = r.reduce((s, q) => s + q[1] + q[3] / 2, 0) / r.length;
    leds.push({ idx, key: false, bar: i / 5, rects: r, cx, cy });
  });
}
// display bar: two long LEDs over the right half; logo top left
[[176, 5.9, 10.9], [177, 11.2, 16.35]].forEach(([idx, a, b]) => leds.push({ idx, key: false, lid: true, rects: [[a, -1.025 - BAR_T / 2, b - a, BAR_T]], cx: (a + b) / 2, cy: -1.025 }));
leds.push({ idx: LOGO, key: false, lid: true, logo: true, rects: [[-.5, -1.75, 1.45 * 8662 / 5083, 1.45]], cx: .73, cy: -1.03 });
const byIdx = {}; leds.forEach(l => byIdx[l.idx] = l);
const keyLeds = leds.filter(l => l.key);
const SPC = { x: (byIdx[131].cx + byIdx[132].cx) / 2, y: byIdx[131].cy };

// the deck's diagonal stripe, fitted to the keys it touches on a G533ZW (by eye): M5, F5, F6, 7, 8, I, O,
// L, ;, ., /, Up, Down; it passes close to Right without touching it. The line x = 5.94 + 1.21·y with
// a 0.2-key band touches exactly those keys and clears Right by 0.18 of a key.
const STRIPE_KEYS = new Set([6, 28, 29, 49, 50, 71, 72, 93, 94, 115, 116, 139, 160]);
const STRIPE = { x0: 5.94 + 1.21 * -0.2, y0: -0.2, x1: 5.94 + 1.21 * MAX_Y, y1: MAX_Y, half: .1 };
{
  const dx = STRIPE.x1 - STRIPE.x0, dy = STRIPE.y1 - STRIPE.y0, len = Math.hypot(dx, dy), ux = dx / len, uy = dy / len;
  for (const l of leds) {
    const px = l.cx - STRIPE.x0, py = l.cy - STRIPE.y0;
    l.d = (px * uy - py * ux) * K;            // signed distance across (>0: right of the stripe)
    l.s = (px * ux + py * uy) / len;          // position along (0 top … 1 front edge)
    l.dist = Math.hypot(l.cx - SPC.x, (l.cy - SPC.y) * 1.25) * K;
  }
  const maxR = Math.max(...keyLeds.map(l => l.d)), maxL = Math.max(...keyLeds.map(l => -l.d));
  const sMin = Math.min(...keyLeds.map(l => l.s)), sMax = Math.max(...keyLeds.map(l => l.s));
  for (const l of leds) {
    l.dn = clamp(l.d > 0 ? l.d / maxR : -l.d / maxL);
    l.sn = clamp((l.s - sMin) / (sMax - sMin));
    l.onStripe = STRIPE_KEYS.has(l.idx);
  }
}

// ---------- demo song: an arrangement with known sections ----------
const BPM = 124, BEAT = 60 / BPM, BAR = BEAT * 4;
const ARR = [
  ["Intro", "calm", 8], ["Verse", "groove", 16], ["Chorus", "lift", 8], ["Build", "build", 8], ["Drop", "drop", 16],
  ["Breakdown", "breakdown", 8], ["Build", "build", 8], ["Drop", "drop", 16], ["Outro", "calm", 8],
];
const ARR_START = []; { let b = 0; for (const p of ARR) { ARR_START.push(b); b += p[2]; } }
const SONG_BARS = ARR.reduce((s, p) => s + p[2], 0), SONG_LEN = SONG_BARS * BAR;
function partAt(t) {
  const bar = (t % SONG_LEN) / BAR;
  let i = ARR.length - 1; while (ARR_START[i] > bar) i--;
  return { i, name: ARR[i][0], sec: ARR[i][1], frac: (bar - ARR_START[i]) / ARR[i][2], bar };
}
const MIX = {
  calm:      { kick: 0, bass: 0, snare: 0, hat: .12, pad: .55, lead: .15, gain: .5 },
  groove:    { kick: .85, bass: .55, snare: .6, hat: .55, pad: .4, lead: .3, gain: .75 },
  lift:      { kick: .9, bass: .6, snare: .75, hat: .8, pad: .7, lead: .8, gain: 1 },
  drop:      { kick: 1.1, bass: 1.1, snare: .85, hat: .8, pad: .5, lead: .7, gain: 1.1 },
  breakdown: { kick: 0, bass: 0, snare: 0, hat: .15, pad: 1, lead: .5, gain: .55 },
};
let noiseSeed = 7;
const rnd = () => (noiseSeed = (noiseSeed * 16807) % 2147483647) / 2147483647;
/** One analysis frame of the demo song: per-band dB (pre-AGC), RMS dB, left/right dB. */
function songFrame(t) {
  const p = partAt(t), tt = t % SONG_LEN, bi = Math.floor(tt / BEAT), ph = tt % BEAT;
  let m, riser = 0, roll = 0;
  if (p.sec === "build") {
    const f = p.frac;
    m = { kick: f < .75 ? .7 : 0, bass: .25 * (1 - f), snare: 0, hat: .4, pad: .4, lead: .2, gain: .6 + .35 * f };
    riser = f ** 1.5;
    const div = f < .25 ? 1 : f < .5 ? 2 : f < .75 ? 4 : 8, sp = BEAT / div;
    roll = (.4 + .5 * f) * Math.exp(-(tt % sp) / Math.min(.1, sp * .6));
    if (f > 15 / 16) { m.gain *= .35; roll = 0; } // the gap before the drop
  } else {
    m = { ...MIX[p.sec] };
    if (p.name === "Outro") m.gain *= 1 - p.frac * .8;
  }
  const kick = m.kick * Math.exp(-ph / .09);
  const snare = m.snare * (bi % 2 ? Math.exp(-ph / .11) : 0) + roll;
  const hp = tt % (BEAT / 2), hat = m.hat * Math.exp(-hp / .035);
  const bass = m.bass * (.8 + .2 * Math.sin(tt * 1.7));
  const amp = [];
  for (let b = 0; b < B; b++) {
    const pad = m.pad * (.6 + .3 * Math.sin(tt * .45 + b * .55)) * gauss(b, 7.5, 3);
    const lead = m.lead * (.5 + .5 * Math.sin(tt * 3.1)) * gauss(b, 10 + 2 * Math.sin(tt * .8), 1.4);
    const ris = riser * gauss(b, 11 + 5 * riser, 2.5) * (.8 + .2 * rnd());
    const v = kick * gauss(b, 1, 1.5) + bass * gauss(b, 2.5, 1.3) + snare * (gauss(b, 8, 3) * .75 + .25 * b / B) + hat * gauss(b, 15.5, 1.8) + pad + lead + ris;
    amp.push(m.gain * v * .3 + .001 * (1 + rnd()));
  }
  const rawDb = amp.map(a => 20 * Math.log10(a));
  const rmsDb = 10 * Math.log10(amp.reduce((s, a) => s + a * a, 0) / B + 1e-12) + 3;
  const pan = 2.5 * Math.sin(tt * .9);
  return { rawDb, rmsDb, lDb: rmsDb - pan, rDb: rmsDb + pan, part: p };
}

// ---------- analysis (analyze.rs: peak AGC, 0.1 dB/frame decay, −50 dB floor, fall 1/15) ----------
function makeAnalyzer() {
  let agc = -50, lagc = -50, prevBass = 0, prevMid = new Array(6).fill(0), since = 99;
  const a = { bands: new Array(B).fill(0), loud: 0, L: 0, R: 0, beat: false, hit: false, silent: true };
  return (fr, sensitivity = 5) => {
    const range = 12 + 4 * sensitivity;
    if (fr.rmsDb < -70) { a.bands.fill(0); a.loud = a.L = a.R = 0; a.beat = a.hit = false; a.silent = true; return a; }
    a.silent = false;
    agc = Math.max(Math.max(...fr.rawDb), agc - .1, -50);
    for (let b = 0; b < B; b++) a.bands[b] = Math.max(clamp((fr.rawDb[b] - (agc - range)) / range), a.bands[b] - FALL);
    lagc = Math.max(fr.rmsDb, lagc - .1, -50);
    const lv = v => clamp((v - (lagc - range)) / range);
    a.loud = Math.max(lv(fr.rmsDb), a.loud - FALL);
    a.L = Math.max(lv(fr.lDb), a.L - FALL); a.R = Math.max(lv(fr.rDb), a.R - FALL);
    const bass = mean(a.bands, 0, 2);
    since++;
    a.beat = bass - prevBass > .14 && bass > .45 && since > 7;
    if (a.beat) since = 0;
    prevBass = bass;
    let flux = 0; for (let k = 0; k < 6; k++) { flux += Math.max(0, a.bands[6 + k] - prevMid[k]); prevMid[k] = a.bands[6 + k]; }
    a.hit = flux > .9;
    return a;
  };
}

// ---------- director: which part of the song is playing ----------
const SECTIONS = ["calm", "groove", "lift", "build", "drop", "breakdown"];
const SECTION_LABEL = { calm: "Calm", groove: "Groove", lift: "Lift", build: "Build", drop: "Drop", breakdown: "Breakdown" };
const DEFAULT_TUNE = { jump: 9, dip: 8, rise: 1.2, hold: 1 };
function makeDirector(tune = DEFAULT_TUNE) {
  const al = tau => 1 - Math.exp(-TICK / tau);
  const pw = (db, i, j) => { let s = 0; for (let k = i; k <= j; k++) s += 10 ** (db[k] / 10); return 10 * Math.log10(s / (j - i + 1) + 1e-12); };
  const hist = []; // [eS, tS] for the last 4 s
  let init = false, warm = 0, eS, e4, e20, e20n = 0, peak = -14, bS, b3, relL = 2, tS, t4, lastBass = 99;
  const d = { sec: "calm", secT: 0, prev: null, prevDur: 0, tension: 0, intensity: 0, bassPres: 0, rise: 0, jump: 0, entered: false };
  // leaky vote: each frame votes for a section; votes drain with a 2 s time constant
  const votes = Object.fromEntries(SECTIONS.map(s => [s, 0]));
  const go = s => { d.prev = d.sec; d.prevDur = d.secT; d.sec = s; d.secT = 0; d.entered = true; for (const k in votes) votes[k] = 0; };
  d.step = (fr, a) => {
    d.entered = false;
    const e = fr.rmsDb, bd = pw(fr.rawDb, 0, 2), td = pw(fr.rawDb, 12, 17);
    if (!init) { eS = e4 = e; e20 = null; bS = b3 = bd; tS = t4 = td; init = true; }
    eS += (e - eS) * al(.3); e4 += (e - e4) * al(4);
    bS += (bd - bS) * al(.15); b3 += (bd - b3) * al(3);
    tS += (td - tS) * al(.3); t4 += (td - t4) * al(4);
    peak = Math.max(eS, peak - .1 * TICK, -40);
    d.intensity = clamp((eS - (peak - 18)) / 18);
    const rel = bS - eS;
    d.bassPres = rel - relL;
    // the song's usual bass level: learnt quickly over the first 8 s, then slowly (a breakdown is absorbed only after ~40 s)
    warm += TICK;
    if (eS > -60) relL += (rel - relL) * al(warm < 8 ? 1.5 : d.bassPres > -5 ? 12 : 40);
    // only learnt from sound: in silence the bass looks "present" and the usual level would sink
    const sound = eS > -60;
    lastBass = sound && d.bassPres > -4 ? 0 : lastBass + TICK;
    if (sound && d.bassPres > -5) { e20n += TICK; e20 = e20 === null ? eS : e20 + (eS - e20) * al(Math.min(20, 1 + e20n)); } // the song's usual level with the bass in
    hist.push([eS, tS]); if (hist.length > 241) hist.shift();
    const n4 = Math.min(hist.length, 121), h0 = hist[hist.length - n4], h2 = hist[hist.length - 1 - Math.floor(n4 / 2)], h8 = hist[0];
    // a build keeps rising: the average rise per 2 s over the last 4 s, counted only when both 2 s halves
    // rise a little (a step up rises in one half only, so it is not a build)
    const climb = (now, mid, old) => { const a = now - mid, b = mid - old; return Math.min(a, b) > .4 ? (a + b) / 2 : Math.min(a, b); };
    d.rise = Math.max(climb(eS, h2[0], h0[0]), climb(tS, h2[1], h0[1]));
    // or a slow climb: at least 4 dB over the last 8 s, rising in each third of it (a pad swelling and fading
    // within the window is not one); counted per 2 s
    if (hist.length > 240) {
      const q = k => hist[Math.round(k * 80)];
      const slow = i => { const p = [q(0)[i], q(1)[i], q(2)[i], (i ? tS : eS)]; return p[1] > p[0] + .3 && p[2] > p[1] + .3 && p[3] > p[2] + .3 && p[3] - p[0] >= 4 ? (p[3] - p[0]) / 4 : -9; };
      d.rise = Math.max(d.rise, slow(0), slow(1));
    }
    d.jump = bS - b3;
    d.secT += TICK;
    const T = tune;
    let want;
    if (e < -65) want = "calm";
    // a drop lasts 4–30 s: then the music is just loud, and Lift or Groove takes over
    else if (d.sec === "drop" && (d.secT < 4 || (d.secT < 30 && d.bassPres > -5 && d.intensity > .7))) want = "drop";
    else if ((d.rise > T.rise && d.jump < 3) || (d.sec === "build" && d.rise > T.rise * .3 && d.secT < 30)) want = "build";
    else if (d.bassPres < -T.dip) want = lastBass < 45 && d.intensity >= .3 ? "breakdown" : "calm";
    else if (d.intensity < .38) want = "calm";
    else if (d.intensity > .8 && d.bassPres > -5 && e20 !== null && eS - e20 > (d.sec === "lift" ? .5 : 2.5)) want = "lift";
    else want = "groove";
    // a drop needs a real build or breakdown (4 s or more) just before it: a second without bass is not one
    const primed = ((d.sec === "build" || d.sec === "breakdown") && d.secT >= 4) || ((d.prev === "build" || d.prev === "breakdown") && d.prevDur >= 4 && d.secT < 2);
    if (d.sec !== "drop" && primed && a.beat && d.intensity > .7 && d.bassPres > -3 && d.jump > T.jump) go("drop");
    else {
      for (const k in votes) votes[k] *= Math.exp(-TICK / 2);
      votes[want] += TICK;
      const best = SECTIONS.reduce((x, y) => votes[y] > votes[x] ? y : x);
      // Lift and Groove are neighbours: once in one, stay 8 s before going to the other
      const neighbours = (best === "lift" && d.sec === "groove") || (best === "groove" && d.sec === "lift");
      if (best !== d.sec && (!neighbours || d.secT >= 8) && votes[best] >= T.hold * (best === "calm" ? 1.6 : best === "build" ? 1.4 : 1) && votes[best] > votes[d.sec] + .3) go(best);
    }
    d.votes = votes;
    d.tension = d.sec === "build" ? Math.max(d.tension * .995, clamp(d.secT / 8) * .5 + clamp(d.rise / 3) * .5) : d.tension * .94;
    return d;
  };
  return d;
}

// ---------- palettes: { main, accent, hi } at full brightness ----------
/** From the sound, round the whole colour wheel: each new section moves the hue ~0.38 of a turn (so sections
 *  never repeat a colour and every hue comes up over a song), the hue drifts with loudness, bright sound nudges
 *  it, and the accent sits a third of the wheel away. Changes glide over ~1.5 s; a drop cuts to its colour. */
function makeSoundPalette() {
  let target = Math.random(), h = target, bright = .5;
  return (a, d) => {
    let c = 0, s = 0; a.bands.forEach((v, b) => { c += v * b; s += v; });
    const centroid = s > .01 ? c / s / (B - 1) : .5;
    bright += (centroid - bright) * (1 - Math.exp(-TICK / 2.5));
    if (d.entered) target += .382;
    target += TICK * (.004 + .02 * d.intensity) + TICK * .01 * (bright - .5);
    // shortest way round to the target
    let diff = ((target - h) % 1 + 1.5) % 1 - .5;
    h += d.entered && d.sec === "drop" ? diff : diff * (1 - Math.exp(-TICK / 1.5));
    return { main: hue(h), accent: hue(h + 1 / 3), hi: lerp(hue(h + .06), WHITE, .5), hue: ((h % 1) + 1) % 1 };
  };
}
/** From cover art pixels ([r,g,b] list): the most present vivid hue, a contrasting one, and a light tint. */
function paletteFromPixels(px) {
  const bins = Array.from({ length: 24 }, () => ({ w: 0, r: 0, g: 0, b: 0 }));
  let light = null, lightV = -1, vivid = 0;
  for (const p of px) {
    const [h, s, v] = rgb2hsv(p);
    if (v < .15) continue;
    if (v * (1 - s * .5) > lightV) { lightV = v * (1 - s * .5); light = p; }
    if (s < .2) continue;
    const bn = bins[Math.floor(h * 24) % 24], w = s * v;
    bn.w += w; bn.r += p[0] * w; bn.g += p[1] * w; bn.b += p[2] * w; vivid += w;
  }
  const vividOf = bn => { const [h, s] = rgb2hsv([bn.r / bn.w, bn.g / bn.w, bn.b / bn.w]); return hsv2rgb(h, Math.max(s, .8), 1); };
  const order = bins.map((b, i) => ({ ...b, i })).filter(b => b.w > 0).sort((a, b) => b.w - a.w);
  if (!order.length || vivid < px.length * .03) {
    const t = light || [220, 220, 230];
    return { main: lerp(t, WHITE, .2), accent: [120, 140, 255], hi: WHITE, mono: true };
  }
  const mainBin = order[0];
  const far = order.find(b => Math.min(Math.abs(b.i - mainBin.i), 24 - Math.abs(b.i - mainBin.i)) >= 3);
  const main = vividOf(mainBin);
  const accent = far ? vividOf(far) : hsv2rgb((mainBin.i / 24 + .1) % 1, .9, 1);
  const hi = lerp(light || main, WHITE, .45);
  return { main, accent, hi };
}

// ---------- the Scar Show: one scene per section, built on the stripe, space bar, light bar and lid ----------
function makeShow() {
  const st = { med: .5, top: .8, chasePos: 0, kick: 0, lid: 0, bar: 0, waves: [], rings: [], sparks: {}, kicks: 0, from: null, fadeT: 1, last: {} };
  // one slice of the spectrum per key row: bass on the bottom row, treble on the media row
  const rowLevel = (a, row) => {
    const g = 6 - row, lo = Math.floor(g * B / 7), hi = Math.max(lo, Math.floor((g + 1) * B / 7) - 1);
    let m = 0; for (let b = lo; b <= hi; b++) m = Math.max(m, a.bands[b]); return m;
  };
  const spine = (l, a, P, k) => { // each row's bar grows left and right from where the stripe crosses it, key by key
    const lv = rowLevel(a, l.row);
    // half the row's own level (bottom 35% ignored), half how far it stands above the median row
    const abs = clamp((lv - .35) / .65) ** 1.6;
    const rel = clamp((lv - st.med) / (st.top - st.med + .08)) ** 1.3 * st.top;
    const v = .5 * abs + .5 * rel;
    const on = clamp((v - l.dn) * 6);
    return scale(lerp(P.main, P.accent, l.dn * 1.2), on * k * (1 - .45 * l.dn));
  };
  // light bar chase: a lit segment with a fading tail runs round the six LEDs (left side → front → right side),
  // a step per kick; the bass sets its brightness
  const chase = (l, P, bass, k) => {
    const pos = st.chasePos % 6, i = Math.round(l.bar * 5);
    const back = (pos - i + 6) % 6;              // how far behind the head this LED is
    const tail = back < 3 ? [1, .45, .15][back] : 0;
    return scale(lerp(P.main, P.accent, back / 3), (tail * (.45 + .55 * bass) + .06) * k);
  };
  const scenes = {
    calm(a, d, P, t, f) {
      for (const l of keyLeds) {
        const w = .5 + .5 * Math.sin(2 * Math.PI * (l.dn * 1.3 - t * .12));
        f[l.idx] = scale(lerp(P.main, P.accent, w * .5), .05 + .22 * w * (.4 + .6 * a.loud) + (l.onStripe ? .12 : 0));
      }
      for (const l of leds) if (l.bar !== undefined) f[l.idx] = scale(lerp(P.main, P.accent, .5 + .5 * Math.sin(t * .3 + l.bar * 3)), .1 + .2 * (.5 + .5 * Math.sin(t * .9 - l.bar * 4)));
      f[LOGO] = scale(P.main, .2 + .1 * a.loud); for (const i of DISPLAY) f[i] = scale(P.accent, .14);
    },
    groove(a, d, P, t, f, lift) {
      const k = lift ? 1 : .8;
      for (const l of keyLeds) {
        let c = spine(l, a, P, k);
        if (l.onStripe) c = add(c, scale(P.hi, .15 + .5 * st.kick));
        if (SPACE.has(l.idx)) c = scale(lerp(P.main, P.hi, st.kick), .25 + .75 * st.kick);
        if (lift) for (const r of st.rings) {
          const e = Math.exp(-((l.dist - r.t * 120) ** 2) / 98) * (1 - r.t / 1.1);
          c = add(c, scale(P.accent, e));
        }
        f[l.idx] = c;
      }
      const bass = mean(a.bands, 0, 2);
      for (const l of leds) if (l.bar !== undefined) f[l.idx] = add(chase(l, P, Math.max(bass, st.kick), lift ? 1 : .85), scale(P.hi, st.bar * (lift ? .35 : .15)));
      f[LOGO] = scale(P.main, .2 + .8 * st.lid);
      const mids = mean(a.bands, 6, 11); for (const i of DISPLAY) f[i] = scale(P.accent, .15 + .7 * mids);
    },
    build(a, d, P, t, f) {
      const T = d.tension, rate = 1 + 7 * T, throb = .5 + .5 * Math.sin(2 * Math.PI * t * rate);
      const col = lerp(P.main, P.hi, T * .8), reach = .3 + .7 * T;
      for (const l of keyLeds) {
        const wall = clamp((l.dn - (1 - reach)) * 6);      // walls close in from the edges towards the stripe
        let c = scale(col, .12 + .3 * T + wall * (.45 + .55 * T) * (.7 + .3 * throb));
        if (l.onStripe) c = add(c, scale(P.accent, .3 + .7 * throb * (.3 + .7 * T)));
        const sp = st.sparks[l.idx] || 0;
        if (sp > .02) c = add(c, scale(P.hi, sp));
        f[l.idx] = c;
      }
      for (let k = 0, n = Math.floor(Math.random() + 1 + 4 * T + 2 * mean(a.bands, 12, 17)); k < n; k++) st.sparks[keyLeds[Math.floor(Math.random() * keyLeds.length)].idx] = 1;
      // light bar fills from both ends to the centre, flickering faster as tension rises
      for (const l of leds) if (l.bar !== undefined) f[l.idx] = scale(col, clamp((Math.abs(l.bar - .5) * 2 - (1 - reach)) * 3 + .2) * (.5 + .5 * throb));
      f[LOGO] = scale(col, .15 + .85 * T * throb); for (const i of DISPLAY) f[i] = scale(P.accent, .1 + .9 * T);
    },
    drop(a, d, P, t, f) {
      const flash = Math.exp(-d.secT / .35);
      const kc = st.kicks % 2 ? P.accent : P.main;
      for (const l of keyLeds) {
        let c = spine(l, a, P, .45);
        for (const w of st.waves) { const front = w.t * 2.4, e = Math.exp(-((l.dn - front) ** 2) / (2 * .09 ** 2)) * (1 - w.t / .6); c = add(c, scale(w.c, e)); }
        if (l.onStripe) c = add(c, scale(P.hi, .3 + .7 * (a.hit ? 1 : st.kick * .6)));
        if (SPACE.has(l.idx)) c = scale(lerp(kc, P.hi, st.kick), .35 + .65 * st.kick);
        f[l.idx] = lerp(c, P.hi, flash);
      }
      for (const l of leds) if (l.bar !== undefined) f[l.idx] = lerp(add(chase(l, P, 1, 1), scale(kc, .5 * st.bar)), P.hi, flash);
      f[LOGO] = lerp(scale(P.hi, st.lid), P.hi, flash);
      for (const i of DISPLAY) f[i] = lerp(scale(kc, .3 + .7 * st.lid), P.hi, flash);
    },
    breakdown(a, d, P, t, f) {
      const pad = mean(a.bands, 5, 10);
      // charges up after 4 s: walls creep in from the edges, as a build would (a drop usually follows)
      const Q = clamp((d.secT - 4) / 14) * .8;
      for (const l of keyLeds) {
        let c = l.onStripe ? scale(P.main, .2 + .45 * pad * (.75 + .25 * Math.sin(t * 1.3 + l.sn * 4))) : BLACK;
        if (Q > 0) c = add(c, scale(lerp(P.main, P.accent, l.dn), clamp((l.dn - (1 - Q)) * 5) * (.25 + .5 * Q)));
        const sp = st.sparks[l.idx] || 0; if (sp > .02) c = add(c, scale(P.accent, sp * .8));
        f[l.idx] = c;
      }
      if (a.hit || rndBool(.08 * mean(a.bands, 12, 17) + .5 * Q)) { const far = keyLeds.filter(l => l.dn > .45); st.sparks[far[Math.floor(Math.random() * far.length)].idx] = 1; }
      // light bar: a slow wave sweeping side to side; filling from both ends as it charges
      for (const l of leds) if (l.bar !== undefined) { const p = .5 + .5 * Math.sin(t * (.7 + 2 * Q)); f[l.idx] = scale(lerp(P.main, P.accent, l.bar), .08 + (.25 + .45 * pad) * Math.exp(-((l.bar - p) ** 2) / .06) + .6 * Q * clamp((Math.abs(l.bar - .5) * 2 - (1 - Q)) * 3)); }
      f[LOGO] = scale(P.main, .15 + .5 * pad); for (const i of DISPLAY) f[i] = scale(P.accent, .1 + .4 * pad);
    },
  };
  return (a, d, P, t, f) => {
    // shared envelopes
    if (a.beat) { st.chasePos++; st.kick = 1; st.lid = 1; st.bar = 1; st.kicks++; st.waves.push({ t: 0, c: st.kicks % 2 ? P.accent : P.main }); st.rings.push({ t: 0 }); }
    st.kick *= .8; st.lid *= .84; st.bar *= .78;
    for (const w of st.waves) w.t += TICK; while (st.waves.length && st.waves[0].t > .6) st.waves.shift();
    for (const r of st.rings) r.t += TICK; while (st.rings.length && st.rings[0].t > 1.1) st.rings.shift();
    for (const k in st.sparks) st.sparks[k] *= .8;
    { const rows = [0, 1, 2, 3, 4, 5, 6].map(r => rowLevel(a, r)).sort((x, y) => x - y); st.med += (rows[3] - st.med) * .15; st.top += (rows[6] - st.top) * .3; }
    if (d.entered) { st.from = { ...st.last }; st.fadeT = 0; }
    const out = {};
    if (d.sec === "lift") scenes.groove(a, d, P, t, out, true);
    else scenes[d.sec](a, d, P, t, out);
    st.fadeT += TICK;
    const mix = d.sec === "drop" ? 1 : clamp(st.fadeT / .5);
    for (const l of leds) {
      if (l.keystone) continue;
      const c = out[l.idx] || BLACK;
      f[l.idx] = mix < 1 && st.from ? lerp(st.from[l.idx] || BLACK, c, mix) : c;
    }
    st.last = f;
  };
}
const rndBool = p => Math.random() < p;

// ---------- the other styles (colour scheme as in render.rs) ----------
const cfg = { scheme: "gradient", c1: [0, 200, 255], c2: [255, 0, 64] };
const pick = (grad, band) => cfg.scheme === "gradient" ? lerp(cfg.c1, cfg.c2, grad) : cfg.scheme === "rainbow" ? rainbow(band) : cfg.c1;
const TOP = 6, ROWN = 7;
function spectrumKey(l, a, band) { const height = TOP - l.row, on = clamp(a.bands[band] * ROWN - height); return scale(pick(height / TOP, band / (B - 1)), on); }
function ambientLoud(f, a) { for (const i of [...LIGHTBAR, LOGO, ...DISPLAY]) f[i] = scale(pick(a.loud, a.loud), a.loud); }
function peakTracker() {
  const p = new Array(B).fill(0), hold = new Array(B).fill(0);
  return a => { for (let b = 0; b < B; b++) { if (a.bands[b] >= p[b]) { p[b] = a.bands[b]; hold[b] = 15; } else if (hold[b] > 0) hold[b]--; else p[b] = Math.max(0, p[b] - 1 / 40); } return p; };
}
function stereoBar(f, a) {
  const half = (lvl, order) => order.forEach((i, n) => f[i] = scale(pick(n / 2, n / 2), clamp(lvl * 3 - n)));
  half(a.L, [172, 173, 174]); half(a.R, [171, 170, 169]);
}
function mediaVU() {
  let peak = 0, hold = 0;
  return (f, a) => {
    if (a.loud >= peak) { peak = a.loud; hold = 20; } else if (hold > 0) hold--; else peak = Math.max(0, peak - 1 / 45);
    const n = a.loud * 6, ps = Math.min(5, Math.floor(peak * 6));
    MEDIA_COL.forEach((i, s) => { f[i] = scale(pick(s / 5, s / 5), clamp(n - s)); });
    if (peak > .05 && ps >= Math.floor(n)) f[MEDIA_COL[ps]] = add(f[MEDIA_COL[ps]], scale(pick(ps / 5, ps / 5), .55));
  };
}
const mirroredBand = l => Math.min(B - 1, Math.floor(Math.abs(l.x - .5) * 2 * B));
const capOn = (c, l, p, band) => (TOP - l.row) === Math.min(TOP, Math.floor(p[band] * ROWN)) && p[band] > .04 ? add(c, scale(lerp(cfg.c2, WHITE, .5), .55)) : c;

const STYLES = [
  { id: "show", name: "Scar Show", tag: ["need", "prototype"], show: true,
    what: "A show built for this chassis that follows the song's structure. It works out whether the song is in a calm part, a groove, a lift, a build, a drop or a breakdown, and plays a different scene for each, using the stripe, space bar, light bar and lid.",
    uses: ["Calm: a slow tide that rolls across the stripe", "Groove: each row is a slice of the spectrum (bass at the bottom); its bar grows left and right from the stripe; the space bar thumps", "Lift: the groove, brighter, with rings from the space bar", "Build: walls close in on the stripe, the throb speeds up", "Drop: the whole deck flashes, then a shockwave leaves the stripe on every kick", "Breakdown: only the stripe and the lid breathe; treble twinkles at the edges"] },
  { id: "spectrum", name: "Spectrum", tag: ["ship", "today"],
    what: "Today's default. 18 bands spread left to right, with bars rising from the bottom row. The ambient lights follow overall loudness.",
    uses: ["Keys: band by column, bar height by row", "Light bar, logo and display bar: loudness"],
    make: () => (a, f) => { for (const l of keyLeds) f[l.idx] = spectrumKey(l, a, Math.min(B - 1, Math.floor(l.x * B))); ambientLoud(f, a); } },
  { id: "pulse", name: "Pulse", tag: ["ship", "today"],
    what: "Today's second style. Everything brightens and dims with loudness.",
    uses: ["Every LED: loudness"],
    make: () => (a, f) => { for (const l of keyLeds) f[l.idx] = scale(cfg.scheme === "rainbow" ? rainbow(l.x) : pick(a.loud, 0), a.loud); ambientLoud(f, a); } },
  { id: "mirrored", name: "Mirrored spectrum", tag: ["frame", "frame only"],
    what: "Bass sits in the middle of the deck, over the space bar, and treble spreads out to both edges.",
    uses: ["Keys: band from distance to centre", "Ambient: loudness, as today"],
    make: () => (a, f) => { for (const l of keyLeds) f[l.idx] = spectrumKey(l, a, mirroredBand(l)); ambientLoud(f, a); } },
  { id: "diagonal", name: "Along the stripe", tag: ["frame", "frame only"],
    what: "The bars lean to match the diagonal stripe printed on the deck, and keys on the stripe glow with loudness.",
    uses: ["Keys: band from slanted column", "Keys on the stripe: loudness glow", "Ambient: loudness"],
    make: () => {
      const slope = (STRIPE.x1 - STRIPE.x0) / (STRIPE.y1 - STRIPE.y0), us = keyLeds.map(l => l.cx - l.cy * slope), lo = Math.min(...us), hi = Math.max(...us);
      return (a, f) => {
        keyLeds.forEach((l, k) => {
          let c = spectrumKey(l, a, Math.min(B - 1, Math.floor((us[k] - lo) / (hi - lo + 1e-6) * B)));
          if (l.onStripe) c = add(c, scale(lerp(cfg.c2, WHITE, .35), a.loud * .8));
          f[l.idx] = c;
        });
        ambientLoud(f, a);
      };
    } },
  { id: "caps", name: "Peak caps", tag: ["frame", "frame only"],
    what: "Today's spectrum with a dim cap over each bar that holds the peak for half a second, then drifts down.",
    uses: ["Keys: spectrum and a held peak per band", "Ambient: loudness"],
    make: () => { const peaks = peakTracker(); return (a, f) => {
      const p = peaks(a);
      for (const l of keyLeds) { const band = Math.min(B - 1, Math.floor(l.x * B)); f[l.idx] = capOn(spectrumKey(l, a, band), l, p, band); }
      ambientLoud(f, a);
    }; } },
  { id: "waterfall", name: "Waterfall", tag: ["frame", "frame only"],
    what: "Columns are bands and rows are time. The newest frame lights the bottom row and scrolls up, fading as it goes.",
    uses: ["Keys: bottom row now, top row 0.6 s ago", "Ambient: loudness"],
    make: () => { const hist = Array.from({ length: ROWN }, () => new Array(B).fill(0)); let n = 0;
      return (a, f) => {
        if (n++ % 3 === 0) { hist.unshift(a.bands.slice()); hist.pop(); } else hist[0] = a.bands.map((v, b) => Math.max(v, hist[0][b]));
        for (const l of keyLeds) { const age = TOP - l.row, band = Math.min(B - 1, Math.floor(l.x * B)), v = hist[age][band] * (1 - age * .1);
          f[l.idx] = scale(pick(v, band / (B - 1)), v * v * 1.2); }
        ambientLoud(f, a);
      }; } },
  { id: "zones", name: "One job per zone", tag: ["need", "needs stereo capture"],
    what: "The space bar thumps with the bass, the letter keys are a mid-range equaliser, treble sparkles on the F-row, the media column is a VU meter and the light bar a stereo meter.",
    uses: ["Space bar + bottom row: bass", "Letter block: bands 5–12", "F-row and media row: treble sparkle", "Media column: VU with peak hold", "Light bar: left | right", "Lid: flash on the beat"],
    make: () => { const vu = mediaVU(), sp = {}; let flash = 0;
      const top = keyLeds.filter(l => l.row <= 1 && !MEDIA_SET.has(l.idx));
      return (a, f) => {
        const bass = mean(a.bands, 0, 2), treble = mean(a.bands, 12, 17);
        flash = a.beat ? 1 : flash * .82;
        for (let k = 0, n = Math.round(treble * 5 + Math.random() * .6); k < n; k++) sp[top[Math.floor(Math.random() * top.length)].idx] = 1;
        for (const l of keyLeds) {
          if (MEDIA_SET.has(l.idx)) continue;
          if (SPACE.has(l.idx)) f[l.idx] = scale(pick(bass, 0), bass);
          else if (l.row === 6) f[l.idx] = scale(pick(bass, 0), bass * .35);
          else if (l.row >= 2) { const band = 4 + Math.min(7, Math.floor(l.x * 8)), v = a.bands[band]; f[l.idx] = scale(pick(v, (band - 4) / 7), v); }
          else { const v = (sp[l.idx] || 0); sp[l.idx] = v * .78; f[l.idx] = scale(cfg.scheme === "rainbow" ? rainbow(.65 + l.x * .35) : pick(1, 1), v); }
        }
        vu(f, a); stereoBar(f, a);
        for (const i of [LOGO, ...DISPLAY]) f[i] = scale(pick(flash, 0), flash);
      }; } },
  { id: "ripple", name: "Beat ripples", tag: ["need", "needs beat detector"],
    what: "Each kick drum sends a ring out from the space bar across the keys, along the light bar and up to the lid.",
    uses: ["All LEDs: distance from the space bar against ring radius", "Background: faint bass glow"],
    make: () => { const rings = []; let hn = 0;
      return (a, f) => {
        if (a.beat) rings.push({ t: 0, h: (hn += .13) });
        for (const r of rings) r.t += TICK;
        while (rings.length && rings[0].t > 1.1) rings.shift();
        const bass = mean(a.bands, 0, 2);
        for (const l of leds) {
          if (l.keystone) continue;
          let c = l.key ? scale(cfg.c1, bass * .08) : BLACK;
          for (const r of rings) { const e = Math.exp(-((l.dist - r.t * 120) ** 2) / 98) * (1 - r.t / 1.1);
            c = add(c, scale(cfg.scheme === "rainbow" ? hue(r.h) : cfg.scheme === "single" ? cfg.c1 : lerp(cfg.c1, cfg.c2, r.t * 1.4), e)); }
          f[l.idx] = c;
        }
      }; } },
  { id: "scar", name: "Combined", tag: ["need", "needs stereo + beat"],
    what: "The earlier suggestion: mirrored spectrum with peak caps, space-bar bass, media-column VU, stereo light bar and a beat flash on the lid.",
    uses: ["Keys: mirrored spectrum + peak caps", "Space bar: bass", "Media column: VU", "Light bar: stereo", "Lid: beat flash"],
    make: () => { const peaks = peakTracker(), vu = mediaVU(); let flash = 0;
      return (a, f) => {
        const p = peaks(a), bass = mean(a.bands, 0, 2);
        flash = a.beat ? 1 : flash * .8;
        for (const l of keyLeds) {
          if (MEDIA_SET.has(l.idx)) continue;
          if (SPACE.has(l.idx)) { f[l.idx] = scale(pick(1 - bass * .5, 0), .25 + bass * .75); continue; }
          const band = mirroredBand(l); f[l.idx] = capOn(spectrumKey(l, a, band), l, p, band);
        }
        vu(f, a); stereoBar(f, a);
        for (const i of [LOGO, ...DISPLAY]) f[i] = scale(pick(1, 0), flash);
      }; } },
];

const api = { B, FALL, TICK, VIEW, GRID_W, MIN_X, MAX_X, MAX_Y, BAR_T, UNDRAWN, LOGO_PATH, clamp, lerp, scale, add, hue, rgb2hsv, hsv2rgb, leds, keyLeds, byIdx, SPC, STRIPE, STRIPE_KEYS, NAMES, KEYSTONE, LIGHTBAR,
  BAR, ARR, ARR_START, SONG_LEN, partAt, songFrame, makeAnalyzer, SECTIONS, SECTION_LABEL, DEFAULT_TUNE, makeDirector,
  makeSoundPalette, paletteFromPixels, makeShow, cfg, pick, STYLES };
if (typeof module !== "undefined" && module.exports) module.exports = api; else root.Lab = api;
})(this);
