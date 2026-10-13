# Scar Show: a section-aware music style for the G533

Agreed with the user 2026-10-14 after a browser prototype (`docs/music-lab/`) and seven
runs on the keyboard (a throwaway script that streamed the prototype's frames to the
N-KEY hidraw node). This spec is the prototype's `core.js` as it stood after those runs.
That file is the reference implementation: where this text and `core.js` disagree on a
number, `core.js` wins.

## Goal

A third music style, next to Spectrum and Pulse, made for this chassis. It works out which
part of the song is playing and gives each part its own scene, built on the deck's diagonal
stripe, the space bar, the front light bar and the lid. It is meant for listening (show
mode), not typing: big movement and contrast are fine. It must work on any genre. Drop-style
moments appear only when the music has a build or breakdown before them.

Out of scope for this version (the user chose "later"): colours from the album art (MPRIS).
The Keystone LED (175) and the firmware Keystone animation stay unused, as for every style.

## What the user sees

- `armoury music set --style scar-show` (or picking **Scar Show** on the Lighting page)
  turns it on. The colour scheme and the two colours are not used: Scar Show takes its
  colours from the sound.
- Six sections, one scene each:

| Section | Scene |
|---|---|
| Calm | A slow tide rolls across the stripe; the light bar ripples; the lid glows dimly. |
| Groove | Each key row is one slice of the spectrum (bass on the bottom row, treble on the media row). Its bar grows left and right from where the stripe crosses that row, key by key. The space bar thumps on kicks. The light bar runs a chase: a lit segment with a fading tail goes round its six LEDs, a step per kick. |
| Lift | Groove, brighter, with rings spreading from the space bar on each kick. |
| Build | The whole deck glows. Walls close in from the edges toward the stripe. The stripe throbs faster as tension rises. Dense sparks. The light bar fills from both ends. |
| Drop | A white flash on entry. Then, on every kick, a shockwave leaves the stripe in alternating colours. The light bar chases and flashes on kicks, the lid flashes too, and the stripe keys flash on snares. |
| Breakdown | Dark except the stripe and the lid, which breathe. Treble twinkles at the far edges. After 4 s it charges like a build: walls creep in, more sparks, the light bar fills. |

- Changes between scenes cross-fade over 0.5 s, except into Drop, which cuts.
- Colours come from the sound and cover the whole wheel. Each new section moves the main hue
  about 0.38 of a turn. The hue drifts with loudness, and bright sound nudges it. The accent
  sits a third of the wheel away. Changes glide over about 1.5 s; a drop cuts to its colour.
- Zones switched off for "awake" stay dark, as for the other styles. The display bar lights
  only while the lid power zone is on.

## Settings

Saved in `config.toml [music]`. Settable with `armoury music set` and with
`SetMusicConfig`. Shown on the Lighting page when Scar Show is the style.

| Setting | Config key | CLI flag | Range | Default | Effect |
|---|---|---|---|---|---|
| Sensitivity (existing) | `sensitivity` | `--sensitivity` | 1–10 | 5 | How far below the peak still lights up (bar levels). |
| Drop: bass jump | `drop_jump_db` | `--drop-jump` | 4–16 dB | 9 | How sharply the bass must come back for a drop. |
| Breakdown: bass dip | `breakdown_dip_db` | `--breakdown-dip` | 4–14 dB | 8 | How far the bass must fall below the song's usual level for a breakdown. |
| Build: rise | `build_rise_db` | `--build-rise` | 0.4–3.0 dB per 2 s | 1.2 | How fast the level must climb for a build. |
| Hold before a change | `section_hold_s` | `--hold` | 0.3–3.0 s | 1.0 | How long the readings must point at a new section before it changes. |

The four new settings are read only by Scar Show. Out-of-range values are rejected with an
error naming the range, like `sensitivity` today. Old config files without the new keys load
with the defaults (`[music]` already uses `serde(default)`).

## How sections are detected

The detector takes each analysis frame's per-band level in dB before automatic gain and the
frame's RMS level in dB. It runs 30 times a second. Kicks and snare hits are found from band
levels it gains itself with a fixed 32 dB range (the lab's, at sensitivity 5). So the
sensitivity setting changes how much the bars show, not what counts as a kick, and sections
come out the same at every sensitivity.

**Readings**, from smoothed levels (exponential, time constant in brackets):

- **Loudness against the song**: level (0.3 s) against the song's peak so far. The peak falls
  0.1 dB/s and starts at −14 dB. 0 at 18 dB below the peak, 1 at the peak.
- **Bass presence**: bass bands 0–2 (0.15 s) relative to the overall level, minus the song's
  usual value of that. The usual value is learnt with a 1.5 s time constant for the first 8 s
  of sound, then 12 s while the bass is present (within 5 dB) and 40 s while it is not.
- **Rise**, per 2 s. Either: over the last 4 s, both 2 s halves rose more than 0.4 dB (their
  average counts); or: over the last 8 s, all three thirds rose more than 0.3 dB and the total
  is at least 4 dB (a quarter of the total counts). Taken for both the overall level and the
  treble bands 12–17, whichever is larger. A single step up is not a rise.
- **Bass jump**: bass now (0.15 s) against bass over 3 s.
- **Usual level with the bass in**: the overall level over 20 s, updated only while the bass
  is present, settling over the first second it is.

**Wanted section**, checked in this order:

1. Below −65 dB: Calm.
2. In a Drop: stay for at least 4 s and at most 30 s, while bass presence > −5 and loudness > 0.7.
3. Rise above the build setting with bass jump under 3 dB, or already in Build with rise above
   30% of the setting (for up to 30 s): Build.
4. Bass presence below minus the dip setting: Breakdown if the bass was present in the last
   45 s and loudness ≥ 0.3; otherwise Calm.
5. Loudness < 0.38: Calm.
6. Loudness > 0.8, bass presence > −5, and the level more than 2.5 dB above the usual level
   (0.5 dB to stay): Lift.
7. Otherwise: Groove.

**Changing section**: each frame votes for the wanted section, and votes fade with a 2 s
time constant. The leader takes over once its votes reach the hold setting (×1.6 for Calm,
×1.4 for Build) and are 0.3 ahead of the current section's. Lift and Groove must hold for
8 s before changing to each other.

**Drop**: switches at once, on a beat, when loudness > 0.7, bass presence > −3, the bass jump
is above the drop setting, and a build or breakdown of at least 4 s is current or ended less
than 2 s ago.

**Build tension** (0–1) rises with time in the build (full at 8 s) and with rise (full at
3 dB per 2 s). It eases off outside a build.

## Structure

All in `crates/armouryd/src/features/music/`:

- `geometry.rs` (new): where each light sits on the G533. It uses the dashboard tile's
  key-unit grid (`plugin/KeyboardPreview.qml`), gives each light its LED from `perkey.rs`, and
  splits multi-LED keys (Backspace, Enter and right Shift into 3; the space bar into 4). It
  also holds the stripe: the line x = 5.94 + 1.21·y, and the set of keys it touches (6, 28,
  29, 49, 50, 71, 72, 93, 94, 115, 116, 139, 160), as the user reported. For every light it
  works out the derived values the scenes use: distance across the stripe (normalised per
  side), position along it, distance from the space bar, row, and place on the light bar.
  LEDs with no key on this layout (38, 39, 40, 96, 106, 120, 136, 140, 141, 143) stay dark in
  Scar Show.
- `director.rs` (new): the section detector above, plus the beat and snare-hit flags (bass and
  mid-band rises between frames, as `core.js` `makeAnalyzer`). It is pure: frame in, section
  state out.
- `show.rs` (new): the six scenes, the cross-fade, the envelopes (kick, lid, light bar,
  shockwaves, rings, sparks, chase position), and the sound palette. A small xorshift
  generator supplies the sparks' randomness, so no new dependency is needed and tests can
  seed it.
- `analyze.rs`: `Analysis` also carries the per-band dB before automatic gain and the frame's
  RMS dB, which the detector needs. Nothing else changes.
- `render.rs`: Scar Show keeps state between frames, unlike Spectrum and Pulse. The worker
  owns a `Show` and calls `show.step(&analysis)` on every analysis chunk (so time and
  detection advance even when no frame is sent), then `show.frame(lit)` when it sends.
  Spectrum and Pulse are unchanged.
- `worker.rs`: creates and steps the `Show` when the style is Scar Show, and resets it when
  the style or the detection settings change. Frame pacing, direct-mode entry, repaint,
  silence, idle and the Keystone animation follow are unchanged.
- `proto`: `MusicStyle::ScarShow` (`scar_show`), and four optional fields on
  `SetMusicConfig`.
- `config.rs`: the four fields, defaults and range checks.
- `ipc.rs`: applies the new fields. `armoury` CLI: the four flags, and `armoury music` prints
  them.
- Plugin: the Lighting page offers **Scar Show** in the style list. With it, the page hides
  the scheme and colour pickers and shows the four detection sliders next to sensitivity.
  The dashboard's lighting preview keeps drawing its live bars for Scar Show; it does not
  draw the scenes.
- `docs/music-lab/` is committed as the reference and a tuning tool.

## Testing

Unit tests, with no hardware, using a synthetic song like the lab's (`songFrame`: an
arrangement with known sections at 124 BPM):

- Drops are detected within 1 s of each real drop (the lab: ~0.5 s, about one beat). A step up in level (a verse
  arriving) is never a build or a drop. A one-second bass gap never leads to a drop.
- Drops end by about 30 s (33 s at most, with the vote to move on).
- Sections and their timing are the same at sensitivity 1, 5 and 10. Lift and Groove never swap within 8 s.
- A pad that swells and fades over 7 s never primes a drop: it may read as Build while it
  rises (that can't be told from a short build without hearing the future), but never for 4 s.
- Per-row bars never skip a key: on each side of the stripe, lit keys run from the stripe out.
- Build lights more than 80% of the keys. Groove lights 30–65%, Calm under 20%, and
  Breakdown (which charges up) under 45%, on the synthetic song at sensitivity 5 and 10.
- The sound palette reaches all 12 twelfths of the colour wheel over the synthetic song.
- The Keystone LED and the undrawn LEDs are always black. Zones switched off stay dark.
- Config: the new keys round-trip and reject out-of-range values. Old files load with the
  defaults. Proto: wire format of `scar_show` and the new fields.

On the G533ZW (manual): play music with Scar Show selected. Check there are no blackouts
(direct mode is entered once), that drops land, that build-ups light the deck, and that the
settings change detection live.
