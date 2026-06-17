# MUSIC.md — what `lumactl` is *for*

This is the creative companion to `README.md`. The README is how the system is
built; this is what you can *do* with it — the configurations, outputs, and
performance modes, omnitonal throughout (see the thesis below).

The north star, stated once so it colours everything below: **one person playing
the world as a single instrument.** You on the living-room floor, Lumatone glowing,
generating music *and* visuals *and* the board's own light in one gesture — the
"Blade Runner schizophrenic maniac" performance rig, streamed to a small audience
(5–50) via Twitch / YouTube / scrungus.fun. Not a club, not a platform: a friend
playing piano at a house party, except the piano is also playing the room.

---

## The thesis: omnitonality

Everything below is one idea wearing different clothes. The organizing principle —
**omnitonality** — is that all pitch material belongs to a single continuous field:
every tuning system, temperament, and intonation framework is part of the same
infinite spectrum, available to be used, combined, or *dissolved into one another*
without hierarchy or boundary. Tuning stops being a setting you commit to and
becomes a dimension you *play*.

Most microtonal tools make you pick a tuning — load 31-EDO, commit, perform. This
instrument is built to do the opposite: to treat the space of *all* tunings as the
playable surface. That's only possible because of one rigorous result — Sethares,
Milne & Plamondon (the same lineage as the dissonance model in §7) showed that a
continuously parameterized family of tunings can be mapped onto a button-field so
the geometric shape of every interval stays constant across all keys *and* across
the whole tuning continuum, which is exactly what makes dynamic, real-time retuning
of all sounded notes possible. The omnitonality framework is the *aesthetic*
articulation of that idea; the isomorphic board plus `lumactl` is the *machine* that
makes it performable.

The thesis shows up three ways, and the rest of this doc is those three ways
elaborated:

- **Tuning as a continuous dimension, not a setting** (§2) — the tuning is software,
  swappable, and *animatable*, so it can move during a performance.
- **Tuning-as-modulation, played with the hands** (§1, §4) — because interval shapes
  stay constant across the continuum, you can slide the tuning *underneath your
  fingers* and keep playing the same shapes; the hand never relearns as the
  temperament glides. Impossible on a piano; native here.
- **The board as a map of the field, not a scale** (§7) — consonance lighting shows
  where you are in an unbounded pitch-space and what's nearby, without imposing a
  home key.

> Provenance, honestly: "omnitonality" in this sense comes from a single
> practitioner's framework (omnitonality.com), not established theory — in the
> academic literature the word still mostly means Liszt's 12-tone "every note a
> tonic" idea, which is a *smaller* concept. It's adopted here as *our* lens
> precisely because it names what the instrument already does, and it rests on real
> mathematics (the tuning-continua work above). Use it as an adopted framing, not a
> citation.

---

## 1. The instrument underneath it all

The Lumatone is 280 illuminated, velocity-sensitive hexagonal keys, **every one
with polyphonic aftertouch** (per-key continuous pressure — rare, expensive
hardware), plus expression modes and per-key RGB. Because every key is just a
programmable MIDI source, you can carve the surface into instrument zones, CC
strips, and drum pads *right next to your playing area* — automations on the same
surface as the instrument, which was the thing that hooked you in the first place.

**Isomorphism** is why it's learnable and why everything here generalizes: a chord
or scale shape is the *same shape* anywhere on the board — across keys, across
octaves, **and across tunings.** Learn a shape once; it works in 12-TET, 19-EDO,
31-EDO, or a Bohlen-Pierce scale unchanged. "Mistakes" land on harmonically
adjacent keys, so they tend to sound consonant rather than wrong. This
across-tunings invariance is the load-bearing fact for the whole omnitonal project:
because the shape doesn't change when the tuning does, you can move *through* tunings
mid-performance without your hands losing their place (§4).

---

## 2. Tunings & layouts — the continuum

If omnitonality is the thesis, this is the axis it plays on. `lumactl` is the
**tuning master** (MTS-ESP → Serum), so the tuning is software, swappable, and even
*animatable* (see Drift, §4) — a continuous dimension rather than a fixed choice.
The space:

- **Layouts:** Wicki-Hayden (melodic, whole-tone right-step — the default),
  Harmonic Table (chords cluster under the hand), Bosanquet, Classic (piano-like).
- **Tunings:** 12-TET as a baseline; 19-/31-/53-EDO; non-octave scales like
  Bohlen-Pierce; arbitrary just intonation lattices. The isomorphic shapes survive
  the tuning change — that's the wild part and the whole reason this instrument
  earns custom software.
- **The headline is adaptive JI, not a fixed grid.** Pure intervals retuned
  chord-by-chord, with the syntonic-comma *drift* a steerable parameter — the
  "globally omnitonal palette, locally just" idea. EDO/meantone stay in the palette
  and carry the invariance math, but dynamic just intonation is the thesis. See
  [research/adaptive-just-intonation.md](research/adaptive-just-intonation.md).

---

## 3. The feature surface (node catalogue, as music)

Every musical capability is "a node" technically; here's what they *do*. Grouped by
ambition.

**Reshaping what your hands do (cheap, immediate):**
- **Zone splits** — synth here, filter-cutoff strip there, drum pads in the corner,
  a CC ribbon along an edge. The same physical board is many instruments at once.
- **Scale / chord quantization** — snap to a scale, or bloom single keys into chords
  in the current tuning.
- **Velocity & pressure shaping, transpose, capo, latch, arpeggiation** — the
  expressive fine-tuning layer.

**Coordinating other media (the cross-modal core):**
- **Gesture → visuals (OSC → TouchDesigner)** — your playing drives the visual
  world directly. *This is "playing the world."* §5.
- **Board LED feedback (SysEx)** — the keyboard lights itself in response to system
  state. The board becomes a display, not just an input. §6.
- **Record / replay** — capture the full gesture stream so a performance
  reconstructs perfectly later (video, analysis, remixing).

**Novel territory (nobody in the Lumatone world has built these):**
- **Drift / generative layouts** — the instrument changes itself over time. §4.
- **Consonance-aware board** — the board suggests where to go next, microtonally. §7.
- **Live-coding hooks** — rewrite mappings *while playing*. §8.

---

## 4. Drift & generative performance

Most Lumatone setups are *static* — the Lumatone Editor writes one frozen layout for
a whole set. A **drift node** breaks that: it holds state that evolves on an internal
clock, independent of your playing, and folds that evolving state into how it
transforms events. The stream stays reactive (you press, something happens) and
becomes *proactive* (time passes, something changes even when your hands are still).
Three flavours:

- **Slow parameter wander.** A value — a detune, a cutoff CC going to the visuals —
  drifts around a target you set with aftertouch, nudged each tick by a random walk
  / slow LFO / Perlin noise. Nothing is ever quite static; the world breathes while
  your hands rest.
- **Layout mutation over a set.** The *mapping itself* is the mutable state. Over 40
  minutes the tuning imperceptibly morphs (12-TET → 19-EDO by the end), or the root
  shifts, or zones rotate. This morphing *is* the central omnitonal gesture —
  dissolving one tuning into another with no boundary between them, exactly what the
  thesis describes, and playable precisely because the fingerings don't move while
  the tuning does. Because the same node also drives LED feedback, **the board
  visibly recolours as it drifts** — the instrument reconfigures under your hands
  across the performance. The Editor literally cannot express this.
- **State-dependent layout.** The clock is *musical state* arriving back over OSC —
  the board responds to what's actually playing. The richest version of this is the
  consonance-aware board (§7).

---

## 5. Playing the world (gesture-driven visuals)

The "DJ plays the world" idea from the Heart notes lives here: **world parameters —
particle density, fog, lighting, geometry, camera, NPC behaviour — are just more OSC
destinations.** Music and environment become the same signal stream rendered into
different modalities. One gesture, many coordinated outputs: aftertouch on one key
→ filter cutoff in Serum *and* particle density in TD *and* a stream-overlay colour
in OBS, each with its own transformation.

### Gesture-driven vs sound-reactive — and why you want both

There are two ways visuals can move, and they capture genuinely different
information (see `README.md` for the signal-topology version):

- **Gesture-driven (OSC, from lumactl)** reacts to **the act** — what you did,
  instantly, before the sound even exists. It's tight (a particle bursts *on* the
  keystroke, not 20 ms behind a smeared FFT), separable (aftertouch → fog, filter →
  camera, independently — nothing is summed), and it can carry **silent gestures**
  (a held pressure that drives only a visual, making no sound at all). This is the
  *lock* between hand and image — the thing that makes it feel like you're *playing*
  the visuals, not the visuals chasing the audio.
- **Sound-reactive (audio → TD spectrum, not through lumactl)** reacts to **the
  result** — bass energy, brightness, the resonant howl a high-resonance filter
  produces that your control values didn't explicitly contain. It's about what it
  *sounds like*, including emergent stuff you didn't directly control.

Sound-reactivity alone always feels like visuals *chasing* the music. The gesture
lock is the aesthetic. Use both: gesture for the direct-control elements, audio
spectrum for the sound-follows elements (reverb tails, spectral wash). Different
visual elements, different sources.

---

## 6. The self-illuminating board (closed loop)

Via SysEx LED feedback, the board reflects system state back at you:
- **"Now playing" lighting** — Ableton reports a track is live over OSC; the board
  lights the relevant hexes.
- **Macros & snapshots** — "press these three hexes together → save the current
  TouchDesigner + Ableton state, and colour those hexes to confirm." Build a
  performance vocabulary in your own terms.
- **Drift made visible** — as the layout mutates (§4), the colours move with it.

The board stops being a one-way input and becomes a responsive surface — closed-loop
between what you play, what the system does, and what the keys show.

---

## 7. The consonance-aware board (microtonal, the good one)

The upgrade from *reactive* (light the notes currently sounding) to *suggestive*:
**the board lights viable places to go next, and you can get creative with how.**
Framed by the thesis, this isn't imposing a key or a hierarchy — it's drawing a
*map of the continuous field*: where you are in an unbounded pitch-space and what's
reachable from here. That distinction is what keeps a suggestion engine compatible
with "no privileged centre."

The catch that makes this interesting: the obvious version — function harmony,
ii-V-I, neo-Riemannian moves — is **all 12-TET theory.** In 31-EDO or Bohlen-Pierce
there is no "dominant," often no octave; that furniture doesn't exist. (And a
statistical learned matrix is a non-starter — it needs hundreds of hours of your
play before it's useful.) What *survives*, and survives *better* microtonally
because it's grounded in acoustics rather than convention:

- **Voice-leading distance** (tuning-agnostic) — light candidate sonorities by how
  few cents the voices must move to reach them. On an isomorphic board this ≈
  physical distance, so smooth moves are literally nearby keys glowing.
- **Computed consonance in the actual tuning** — from first principles: proximity to
  simple frequency ratios, or a Sethares-style dissonance curve for arbitrary
  spectra/tunings. In 31-EDO it finds the near-just third; in Bohlen-Pierce it
  highlights the 3:5:7 sonorities that *are* that scale's consonances. This is the
  microtonal-correct "what could come next," with no scale theory at all.
- **JI lattice neighbours** — if you're in a just-intonation lattice, "related
  sonorities" is geometric: adjacent points in the tuning lattice. And the lattice
  *is* the board's geometry, so it's visually gorgeous.

**How it lights** is open creative space: by function/role (hue), by tension
(consonant = cool, spicy = hot), by voice-leading proximity (brightness). Because
chord *shapes* are constant on an isomorphic board, lighting a candidate root means
your hand already knows the gesture to get there — **the board teaches you its own
geography while you play.**

> One caution worth designing around: a board that suggests can also *lead*. Bright
> "press here" prompts will railroad you toward the expected and sand off the
> weirdness that's your whole identity. Keep it ambient and optional — a dim
> underglow you can ignore — and aim it at lighting **unexpected good moves you
> wouldn't have thought of**, not the obvious ones you already know.

---

## 8. Live coding (the far edge)

Modify the transformation graph *while playing* via an embedded scripting layer —
the architecture's "Rust core + embedded scripting + hot-reload" payoff. Rewrite a
mapping mid-set, spawn a drift node on the fly, redefine a zone live. The community
research flagged that **nobody has done live-coding integration for the Lumatone**,
so this is genuinely open ground.

---

## 9. Where this sits in the larger practice

`lumactl` is the routing brain of the **Lumatone + Ableton + TouchDesigner**
performance rig — the near-term, solo-buildable thing (months to a streamable
prototype), separate from the long-arc K-Scape / full-dive vision. Some of the
Heart's conceptual DNA persists here: the DJ-plays-the-world architecture, world-
parameters-as-CCs, TouchDesigner-as-substrate, cross-modal gestural performance. The
population side (NPCs, audience, marketplace) is shelved; the *performance practice*
is what starts now.

**What's novel about it** (per the community research — these are open territory):
no one has built a custom performance runtime, live-coding integration, chord/
consonance tooling, or drift/generative layouts for this instrument. The Lumatone
world is small and weird enough that there's no standard performance environment;
people roll their own. This is yours.