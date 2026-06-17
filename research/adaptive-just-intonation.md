# Adaptive Just Intonation (tutorial)

> **Status:** complete
> **Class:** TUTORING
> **Build phase:** C later-features (the adaptive layer *atop* the foundational static lattice→pitch map)
> **Priority:** core — adaptive JI is the headline positioning
> **Depends on:** [research/iso-lattice-math.md](iso-lattice-math.md) (the lattice→pitch map this animates; the 81/80 geometry), [research/consonance-model.md](consonance-model.md) (the purity / voice-leading / Tenney metrics the solver weighs), [research/mts-esp.md](mts-esp.md) (the retune-broadcast channel); ties to MUSIC.md §4 (drift)
> **Blocked on:** none

## TL;DR

- **A fixed 12-note JI tuning is pure only in its home key.** 5-limit JI has *two* whole tones — the major 9/8 (≈ 203.910 ¢) and the minor 10/9 (≈ 182.404 ¢) — whose ratio **is** the syntonic comma 81/80 (≈ 21.506 ¢). A static scale bakes one choice into each degree, so the moment you build a chord that wanted the *other* tone, it sours: a D-minor triad assembled from the C-major white-key JI pitches is **not** a pure 10:12:15. Purity in every key therefore *forces* retuning on the fly — which is exactly the job lumactl already owns as the MTS-ESP **master**, not a static layout.
- **Tuning every chord dead-pure makes the tonal center drift.** The canonical pump **C → Am → Dm → G → C**, each triad pure (major 4:5:6, minor 10:12:15) with the common tone held, lands the home C a full syntonic comma (≈ 21.5 ¢) **flat** (at 80/81). Drift is not a bug; it is the price of local purity, and it must be *managed*, not wished away.
- **Each chord change is a small optimization.** Several distinct pitch-sets all make the sounding chord just; they differ in (a) how far they move held / common tones and (b) where they push cumulative drift. Pick one by trading **purity vs. voice motion vs. drift**. Default heuristic: *minimize retuning of the note you just played.*
- **Four drift strategies, each with a cost:** let-it-drift, anchor/reset to a reference, distribute/temper the comma (adaptive *only-when-needed* meantone), and minimize-motion. This is *why* 12-TET and meantone exist as permanent compromises.
- **Prior art is three flavors of one objective:** deLaubenfels' spring / least-energy model, Hermode Tuning (commercial, in Logic/Cubase), and Sethares' consonance-gradient retuning — all weigh purity against motion, the same purity-vs-voice-leading tradeoff already formalized in [research/consonance-model.md](consonance-model.md).
- **Per-note Hz over MTS-ESP makes 7-limit, 11-limit, and non-octave periods first-class.** Globally **omnitonal**, locally **just**. The thing that does it is a hand-coded **DRIFT / TUNING node** (MUSIC.md §4) that re-publishes the MTS-ESP table *off* the spine.

This doc teaches the concepts, the arithmetic, and the algorithms. It deliberately does **not** write the retuning solver or the drift/tuning node — those are yours (CLAUDE.md HAND-CODED, like the lattice and consonance code). Everything below is a derivation or a mental model.

---

## 1. Why a fixed JI fails: the two whole tones force a choice

Build the obvious "pure C major" scale on the white keys, every interval a small whole-number ratio against C:

| degree | C | D | E | F | G | A | B |
|---|---|---|---|---|---|---|---|
| ratio | 1/1 | 9/8 | 5/4 | 4/3 | 3/2 | 5/3 | 15/8 |
| cents | 0 | 203.910 | 386.314 | 498.045 | 701.955 | 884.359 | 1088.269 |

In its home key this is gorgeous: C-E-G is `1 : 5/4 : 3/2` = a pure **4:5:6**; F-A-C and G-B-D come out just too. Now ask for the **D-minor** triad D-F-A — the `ii` chord, white keys only:

```
F / D = (4/3)/(9/8) = 32/27 = 294.135 ¢      (wanted: just minor third 6/5 = 315.641 ¢)
A / D = (5/3)/(9/8) = 40/27 = 680.449 ¢      (wanted: just fifth     3/2 = 701.955 ¢)
```

Both upper voices land **exactly one syntonic comma flat** of where pure D minor wants them. D-F is the Pythagorean minor third 32/27, a comma narrow of 6/5; D-A is the "grave"/wolf fifth 40/27, a comma narrow of 3/2. The chord is `1 : 32/27 : 40/27`, audibly not the pure `10:12:15` you get on C. The scale is pure in C and curdled a chord away.

**The root cause is that 5-limit JI has two different whole tones.** Stacking up from C, C→D is the **major** tone 9/8 (203.910 ¢); but D→E is the **minor** tone 10/9 (182.404 ¢), because E must land on the pure 5/4 (386.314 ¢) and `386.314 − 203.910 = 182.404`. Their ratio is the comma itself:

```
(9/8) / (10/9) = 81/80 = 21.506 ¢
```

12-TET escapes the dilemma by brute force — it **collapses both tones into a single 200 ¢ step**, tempering 81/80 to zero (this is the *syntonic temperament*; see [research/iso-lattice-math.md](iso-lattice-math.md) §2, §6). JI refuses to average, so it must **choose per context** which tone each scale degree carries — and no single fixed choice is right for every chord that degree will ever participate in. D "as the fifth of G" wants 9/8; D "as the root of a pure D minor under a held A" wants 10/9. They differ by a comma, and a frozen 12-note table can only store one of them.

The conclusion is forced, and it is the thesis of this whole doc: **to stay just in more than one key you must retune on the fly.** That is precisely why lumactl is the software *tuning master* (MTS-ESP → Serum) and not a static board layout — the tuning is a live, re-publishable table, not a preset (MUSIC.md §2; [research/mts-esp.md](mts-esp.md)).

---

## 2. Comma drift and the syntonic comma pump

If you commit to "every chord dead-pure, hold the common tone fixed," purity is local but the **tonal center walks**. The classic demonstration is a *comma pump* (a.k.a. comma drift): a chord loop that returns to its starting chord name but not its starting *pitch*.

Work the canonical `I–vi–ii–V–I` loop **C → Am → Dm → G → C**, every triad pure (major = 4:5:6, minor = 10:12:15), holding the pivot common tone fixed at each step. Track pitch classes against C = 1/1:

| step | chord | pivot held | new root (derivation) | root ratio | root cents |
|---|---|---|---|---|---|
| 0 | C major | — | C | 1/1 | 0 |
| 1 | A minor | C, E | A = C ÷ (6/5) → octave up | **5/3** | 884.359 |
| 2 | D minor | A | D = A ÷ (3/2) | **10/9** | 182.404 |
| 3 | G major | D | G = D ÷ (3/2) → octave up | **40/27** | 680.449 |
| 4 | C major | G | C = G ÷ (3/2) → octave up | **160/81** | 1178.494 |

Each step holds one pivot and rebuilds the rest pure: into A minor, C and E are common and held, fixing A at pitch-class 5/3; into D minor the pivot is A, so D = (5/3)(2/3) = 10/9; into G major the pivot is D, so G = (10/9)(2/3) → 40/27; into the closing C major the pivot is G, so C = (40/27)(2/3) → 160/81. Octave-reduce the returning C:

```
160/81 ≈ 1.97531   →   ÷2 against the home octave 2/1   →   80/81 ≈ 0.98765
1200 · log2(80/81) = −21.506 ¢
```

The home C comes back **one syntonic comma flat.** (Equivalently, the loop multiplies the root by `5/3 · 2/3 · 4/3 · 4/3 = 160/81`, which is `2/1` *minus* 81/80.) Note `G` already arrived at 40/27 in step 3 — a comma below the 3/2 it had in the opening C major — so the drift is visible mid-loop, not just at the seam. Reverse the circle (the ascending `C G D A E C` version) and it pumps a comma **sharp** instead; the direction depends on which way around you travel, but the magnitude is always 81/80. (Study of this dates to Benedetti in the 16th century.)

**The same comma, different resting place.** Often you have freedom in *where* the comma lands. Take a `C–F–G–Dm` context and the contested note D:

- **Keep D = 9/8** (its value as the 2nd degree / the fifth of G) and to make D minor pure, retune **F → 27/20** (519.551 ¢, a comma sharp of 4/3) and **A → 27/16** (905.865 ¢, a comma sharp of 5/3). The comma lands on **F and A**.
- **Keep F = 4/3 and A = 5/3** (their values from F major / the 6th degree) and instead **drop D → 10/9** (a comma below 9/8). The comma lands on **D**.

Both make D minor a pure 10:12:15; they are equally "correct"; they differ only in *which* voice absorbs the 21.5 ¢. That choice is the whole game (§3).

Perceptually, sustained drift is a **microtonal key change** — the music slides into a neighbouring tuning of itself without ever announcing a modulation. Loop it and you get an **"Escher staircase"**: an auditory illusion of endless descent (or ascent), each lap genuinely a comma lower yet *feeling* like a return home, the harmonic cousin of a Shepard–Risset glissando. Glorious as an effect; a liability the moment anything in the texture is pitched and *fixed* (§4).

---

## 3. The per-chord retuning decision problem

At each chord change there is usually **not one** just answer but a small family of them — §2 already showed two pure D minors differing by where the comma sits. Formalize the choice. Given the chord the player just sounded and the pitches currently ringing, a candidate is a complete assignment of Hz to the active notes. Score each candidate and pick the best:

```
cost(candidate) =  w_p · impurity(candidate)               # how un-just the sounding chord is
                +  w_m · motion(candidate, previous)        # cents the held/sustained voices must move
                +  w_d · drift(candidate, reference)        # how far the tonal center has wandered
choose  argmin cost                                          # ← this argmin is the SOLVER, and it is HAND-CODED
```

This is an objective surface, a mental model — **not** an algorithm to paste. The three terms encode the real tensions:

- **`impurity`** — for each sounding interval, the cents between it and its target just ratio, summed (optionally weighted by how exposed the interval is). Strict adaptive-JI wants this **zero**; allowing a little non-zero impurity is exactly the door to *tempering* (§4, §5). The target ratios come from the JI lattice in [research/iso-lattice-math.md](iso-lattice-math.md) §6; "how just" is the consonance question in [research/consonance-model.md](consonance-model.md) (Tenney height / ratio simplicity gives a cheap purity proxy).
- **`motion`** — the **voice-leading distance** from [research/consonance-model.md](consonance-model.md) §4: the aggregate cents the voices move, `Σ |Δcents|`. Weight **held, still-ringing notes** much more heavily than notes about to be re-struck — yanking the pitch of a note that is *currently sounding* is the most audible artifact an adaptive tuner can commit (an MTS-ESP master bends held notes live; see [research/mts-esp.md](mts-esp.md) §6).
- **`drift`** — the distance of the new tonal center from a chosen reference (or the *rate* of its change), the knob that bounds the Escher staircase.

The **default heuristic from the worked examples is "minimize retuning of the note just used"** — set `w_m` high on the most-recently-played / still-held voice so the solver prefers candidates that leave *that* note where the player put it and pushes the comma onto a note that is moving anyway. It is cheap, local, and musical, and it is the sensible first cut before any global optimizer. Crank `w_p` and you approach strict per-chord JI (maximal purity, maximal drift); crank `w_d` and you approach a fixed temperament (bounded drift, residual impurity); `w_m` governs how gently the surface moves between those poles. Tuning these three weights *is* choosing a tuning philosophy — which is the next section.

---

## 4. Drift-management strategies

Four postures, from "embrace it" to "engineer it away," with the tradeoffs that decide which to reach for.

**1. Let it drift (embrace the spiral).** Tune every chord pure, accept the comma walk. *Pros:* maximal consonance, every sonority a glassy just chord; the Escher-staircase slide is a genuine compositional effect. *Cons:* over a long progression the pitch center wanders audibly; murder against anything with a **fixed pitch reference** — a drone, an open string, a held pad, a **sampler playing a fixed-pitch sample**, or a second instrument not under lumactl's tuning authority. Best for **solo, melodic, fully-retunable** textures where *everything* sounds through the master and nothing anchors absolute pitch.

**2. Anchor / reset to a reference tonic.** Let the chord be pure locally, but periodically (at a phrase boundary, a bar line, a cadence) snap the tonal center back to a fixed reference, hiding the accumulated comma in a single jump where a transient or a chord change will mask it. *Pros:* keeps absolute pitch honest over a set; compatible with drones if you reset often enough. *Cons:* the reset is itself a (small) retuning of held notes — place it where it won't be heard. This is the practical default for performing **against fixed-pitch material**.

**3. Distribute / temper the comma (adaptive, only-when-needed).** Instead of dumping the full 21.5 ¢ at a seam, **spread** it as a few cents of impurity across several intervals so no single chord is noticeably off and the center barely moves. Smear it evenly and permanently across *all* fifths and you have literally re-derived **quarter-comma meantone** (each fifth flat by 1/4 comma so four fifths make a pure 5/4); smear a *different* fraction and you get the rest of the meantone family; smear it across *all twelve* fifths and you get **12-TET**. The deep point: **12-TET and meantone are the static answers to this exact problem** — permanent, uniform comma distribution chosen once so you never have to retune. Adaptive JI's move is to temper **only when and where the music actually pumps**, staying pure the rest of the time. *Pros:* drift-bounded *and* mostly-just — the best of both. *Cons:* needs lookahead or a tolerance policy; "a few cents off everywhere" is a real (if tiny) departure from pure.

**4. Minimize motion (spread the detuning across voices).** Rather than asking "where does the comma land," ask "what is the **smallest total pitch movement** that keeps the chord just enough" — the `w_m`-dominant regime of §3 — and let the residual error distribute itself across whichever voices move least audibly. *Pros:* the gentlest possible surface; nothing lurches. *Cons:* it is a compromise (chords may be a hair impure, center may still creep slowly); it is the most computation per chord.

These are not exclusive — a real engine blends them (pure within a phrase, reset at boundaries, temper when a pump is detected, always preferring least motion). Which blend is the default is an Open Question.

---

## 5. Prior art & algorithms (teach, don't implement)

Three named systems solve §3's objective; understanding them tells you what your hand-coded solver is choosing among. All three are weighted compromises between **purity** and **motion** — the very tradeoff [research/consonance-model.md](consonance-model.md) draws between acoustic consonance and voice-leading distance.

**John deLaubenfels — the spring / least-energy model (≈ 1999–2002, with Paul Erlich).** Model the sounding texture as a mechanical network of springs and let it relax to minimum total tension ("pain"). Two kinds of spring:

- **Tuning springs** connect simultaneously (or recently) sounding notes and pull each interval toward its nearest pure ratio — the `impurity` term made physical.
- **Grounding / anchoring springs** tie each note back to a fixed or prior pitch and resist its being moved — the `motion` + `drift` terms made physical.

Each spring is a quadratic penalty; the **equilibrium that minimizes total spring energy is exactly the `argmin` of §3** (springs ⇒ a least-squares compromise). Stiffen the tuning springs and you approach strict JI; stiffen the grounding springs and you approach a fixed tuning. Run it note-by-note and it is adaptive; run it once over a whole piece and the same minimization yields a single best fixed scale — deLaubenfels' **COFT** (Calculated Optimum Fixed Tuning), the non-adaptive limit. (His writeups and sound examples are at adaptune.com; the academic restatement is Stange–Wilfling et al.)

**Hermode Tuning — the commercial real-time engine (Werner Mohrlok).** The same chord-by-chord re-justification lumactl would do, shipped inside **Logic Pro** and **Cubase** (and church organs). Hermode **analyzes the active notes to recognize the chord's fifths and thirds (optionally sevenths), tunes those intervals to pure ratios** (fifth 3:2, major third 5:4) *independent of any fixed key*, then **shifts the whole chord's global pitch so its deviation from 12-TET is minimized** — i.e. it bakes in strategy #2/#3, re-justifying locally while actively zeroing average drift so successive chords don't crawl. Continuous and key-free, it is the closest existing product to lumactl's tuning brain; the difference is that lumactl is master for an *isomorphic* surface and an *omnitonal* palette, not a 12-note DAW track.

**Sethares — consonance-gradient adaptive tuning.** Sethares' "Adaptive Tunings for Musical Scales" (generalized in *Tuning, Timbre, Spectrum, Scale*) drops the table of named ratios entirely. It computes the **sensory-dissonance curve** for the *actual spectrum* being played ([research/consonance-model.md](consonance-model.md) §2) and does **gradient descent**: nudge each pitch downhill toward the nearest consonance minimum, balanced by a spring back to the pitch the player intended. Because a harmonic timbre's minima sit at the simple ratios, this **rediscovers JI from physics** — no key, no tonal center, no ratio list — and for inharmonic or stretched timbres it finds *their* consonances instead (the Bohlen-Pierce / odd-harmonic story of `consonance-model.md` §1, §5). It is the "delete the theory, keep the physics" principle of that doc turned into a retuning rule — the spectrum-aware generalization of deLaubenfels' fixed-ratio springs.

All three reduce to: **a purity reward, a motion penalty, a drift bound, minimized together.** deLaubenfels gives the cleanest mental model (springs), Hermode the proof it works in real time at scale, Sethares the version that survives leaving 12-TET and the octave behind — which is exactly where lumactl lives.

---

## 6. Beyond 5-limit: the omnitonal palette

Nothing above is limited to primes 2, 3, 5. Because lumactl hands Serum a **per-note frequency in Hz** through MTS-ESP, *arbitrary* primes and *non-octave* periods are first-class — nothing in the pitch path hard-codes 12, or even the octave (the lattice machinery keeps `period` a free parameter; [research/iso-lattice-math.md](iso-lattice-math.md) §1).

- **7-limit** adds the harmonic seventh **7/4 ≈ 968.826 ¢** — about 31 ¢ flatter than 12-TET's 1000 ¢ minor seventh. It is the note that makes the **barbershop** dominant seventh lock: the `4:5:6:7` chord, ringing and beatless in a way no tempered seventh can. 7-limit also brings the septimal whole tone 8/7, the subminor third 7/6, and a palette of "blue"-leaning intervals.
- **11-limit** adds the genuinely *neutral* colors that sit between major and minor: the neutral third **11/9 ≈ 347.408 ¢** (midway between 6/5 and 5/4) and the super-fourth **11/8 ≈ 551.318 ¢** — the "dark," vocal, Appalachian / maqam-adjacent sonorities that have no 12-TET spelling at all.

The adaptive engine generalizes without change: the `impurity` term simply targets these higher-prime ratios when the music asks for them, and a *new* prime is a *new axis* on the JI lattice — a new direction to step. This is the **"globally omnitonal, locally just"** framing: across a performance the tonal center, the prime-limit, even the period can roam the entire pitch continuum, while **each instant stays grounded by low-integer consonance**. You are never "in a scale"; you are always near *some* simple ratio, and which one is free to change.

Be precise about the words, because three nearby ideas are not the same thing:

- **"Omnitonality"** as used here and in MUSIC.md is an **adopted aesthetic stance** (from omnitonality.com): *all* tunings as one continuous, boundary-less field to be played and dissolved into one another. It is a framing, not established theory.
- The **textbook** sense of "omnitonality" is **smaller** — Liszt / late-Romantic "every note can be a tonic," still inside 12-TET. Don't conflate the two.
- **Wyschnegradsky's *pansonority* (la pansonorité)** is the rigorous historical ancestor: a sound space of "an infinity of sounds arranged at an infinitely small distance," ultrachromatic and explicitly **non-octaviating**, "all space resounding." It is the continuum *as a compositional ideal*.
- The mathematical backbone that makes roaming the continuum *playable* is the **dynamic-tonality** result (Milne–Sethares–Plamondon: invariant fingering over a tuning continuum), already carried in [research/iso-lattice-math.md](iso-lattice-math.md) §2 and the MUSIC.md thesis.

Adaptive JI is what keeps "locally just" *true* while "globally omnitonal" *roams*: the continuum is the whole field, but at every moment the sounding chord is snapped to consonance.

---

## 7. How this lands in lumactl

This is a **DRIFT / TUNING node** in the MUSIC.md §4 sense — state that evolves with the music and folds back into how events are tuned. Its shape:

1. **Read the current sounding sonority.** Either derive it from the normalized **event stream** (which keys are down, from the `HexEvent` flow) and/or take it from the **musical-state OSC back-channel** from Ableton / TouchDesigner (README.md's inbound "current harmony" edge; [research/consonance-model.md](consonance-model.md) §7 uses the same channel). Which source — derive locally vs. trust the back-channel — is an Open Question.
2. **Choose pitches** per the §3 decision problem under the §4 strategy you've selected: maximize purity, minimize motion of held notes, bound drift. This chooser *is* the adaptive solver — **hand-coded**, the analogue of the lattice and consonance code (CLAUDE.md). This doc gives you the objective and the prior art; it does not write the optimizer.
3. **Re-publish the MTS-ESP tuning table** off the spine. This is the critical systems constraint and it is already specified in [research/mts-esp.md](mts-esp.md) §6: clients (Serum) re-read the table continuously, so the **master only writes on change** — push changed cells (`MTS_SetNoteTuning` / multi-channel variants) at **control rate**, coalesced per update tick, **never per audio frame and never per note-on**, and **never on the spine's steady-state hot path** (assume `libMTS` may lock/allocate). Retuning a held note is a feature here — bending a ringing voice toward purity — but it travels out-of-band through the table, so honor that doc's warning that a per-note write may not land before its matching note-on across IPC; sample-accurate attack microtuning is the pitch-bend fallback's job, not this node's.

The decision surface and the drift are **visualized on the Tonnetz** via the LED rib / consonance-aware board ([research/consonance-model.md](consonance-model.md), MUSIC.md §6–§7). This is geometrically exact and pretty: on a JI / Harmonic-Table layout the board *is* the Tonnetz (Euler's fifth × third lattice; [research/iso-lattice-math.md](iso-lattice-math.md) §6, §7), so **one syntonic comma of drift = stepping to an adjacent lattice cell** — the 81/80 that is a "small step to a neighbouring point" in the lattice is, on the board, a neighbouring hex lighting up. The comma pump literally *walks across the board*, and the LED rib can show the walk. (The board is a rib, off the spine, on the generous frame-rate budget of `consonance-model.md` §8 — never let the tuning solver's per-chord cost leak into the spine's latency contract; that budget tension is an Open Question.)

Keep the node, the solver, and the drift logic firmly in the **hand-coded** column. This document is the map; the territory is yours to build.

## Open questions for Tyler

- **Default drift strategy.** Which of §4's four (or which blend) ships as the default — let-it-drift for solo/melodic, anchor-and-reset for playing against fixed-pitch material, distribute/temper when a pump is detected, minimize-motion always? Is it a performance-time knob (aftertouch?), or fixed per session?
- **Where does the sounding harmony come from** — derived from the local event stream, or trusted from the OSC back-channel ([research/consonance-model.md](consonance-model.md) inherits this same dependency, and the back-channel is *not* native AbletonOSC)? Local derivation is self-contained but only knows what lumactl itself sounded; the back-channel knows the whole Ableton session but adds latency and a Max-for-Live emitter.
- **Per-chord solver cost vs. the rib latency budget.** The tuning solver runs at control rate off the spine — but how heavy can it get before its output (the re-broadcast + the LED repaint) feels laggy against the LED rib's "tens of ms" budget? Local least-motion heuristic (cheap) vs. a global spring relaxation with lookahead (deLaubenfels-grade, more expensive)?
- **How aggressively to bound drift.** A hard leash (reset every bar) keeps absolute pitch honest but can audibly jerk; a loose leash (only reset on full-comma accumulation) is smoother but wanders. What's the threshold, and is it musical (phrase/cadence-triggered) or numeric (cents-of-accumulated-drift-triggered)?
- **Prime-limit policy.** Does the engine target a *fixed* limit (5-limit pure-triad JI) or open up to 7- and 11-limit when the played chord implies them (the barbershop 4:5:6:7, the neutral 11/9)? Auto-detecting the intended limit from a sounded chord is its own small inference problem.
- **Held-note retuning tolerance.** How many cents may a *currently ringing* note be bent for purity before it's more disturbing than the impurity it fixes? This sets the `w_m` weight on held voices and interacts with the MTS-ESP "re-broadcast on change" cadence ([research/mts-esp.md](mts-esp.md) §6).

## References

1. *Comma pump* — Wikipedia (definition; the `C G D A E C` syntonic-comma example; Benedetti, 16th c.). <https://en.wikipedia.org/wiki/Comma_pump>
2. *Syntonic comma* — Wikipedia (81:80 ≈ 21.51 ¢; the I–vi–ii–V–I / C-Am-Dm-G-C pump; tempered out in 12-edo). <https://en.wikipedia.org/wiki/Syntonic_comma>
3. *Five-limit tuning* — Wikipedia (the two whole tones 9/8 vs 10/9; white-key JI ratios; wolf intervals from comma mismatch). <https://en.wikipedia.org/wiki/Five-limit_tuning>
4. *Adaptive just intonation* — Xenharmonic Wiki ("keeps the ratios of simultaneous sounds exactly in just-intonation while reducing retuning motion to fractions of a comma by spreading the motion among all the chord changes"). <https://en.xen.wiki/w/Adaptive_just_intonation>
5. *Adaptive tuning* — Tonalsoft Encyclopedia (deLaubenfels & Erlich, 1999; spring model; least-"pain" relaxation). <http://www.tonalsoft.com/enc/a/adaptive-tuning.aspx>
6. *Calculated Optimum Fixed Tuning (COFT)* — Tonalsoft Encyclopedia (deLaubenfels' fixed-tuning limit of the spring method). <http://www.tonalsoft.com/enc/c/coft.aspx>
7. J. deLaubenfels — *Adaptive Tuning* site (spring method writeups, sound examples). <http://www.adaptune.com>
8. T. Stange, C. Wilfling, et al. — "Playing Music in Just Intonation: A Dynamically Adapting Tuning Scheme," *Computer Music Journal* 42(3), 2018 (spring-network restatement; drift compensation toward a reference). <https://arxiv.org/abs/1706.04338>
9. Hermode Tuning — official site (Werner Mohrlok; real-time dynamic JI; pure 3:2 / 5:4 per analyzed chord; global-pitch correction minimizing deviation from 12-TET). <https://www.hermode.com>
10. *Hermode Tuning in Logic Pro for Mac* — Apple Support (settings; "classic"/depth; orchestral use). <https://support.apple.com/guide/logicpro/hermode-tuning-lgcpa88a63e7/mac>
11. W. A. Sethares — "Adaptive Tunings for Musical Scales" (real-time, consonance-maximizing, spectrum-tailored, no key/tonal-center knowledge). <https://sethares.engr.wisc.edu/papers/adaptun.html>
12. W. A. Sethares — *Tuning, Timbre, Spectrum, Scale* (the consonance-curve / adaptive-tuning framework; ties to [research/consonance-model.md](consonance-model.md)). <https://sethares.engr.wisc.edu/ttss.html>
13. *Tonnetz* — Wikipedia (Euler 1739; fifth × major-third lattice; JI = open lattice / 12-TET = torus; neighbouring cells = comma-related pitches). <https://en.wikipedia.org/wiki/Tonnetz>
14. *Harmonic seventh* — Wikipedia (7/4 ≈ 968.826 ¢; the barbershop `4:5:6:7` dominant seventh). <https://en.wikipedia.org/wiki/Harmonic_seventh>
15. *Dynamic tonality* — Wikipedia (Milne–Sethares–Plamondon tuning continuum; syntonic temperament; the math that makes roaming the continuum playable). <https://en.wikipedia.org/wiki/Dynamic_tonality>
16. *La loi de la pansonorité* — Wyschnegradsky (Éditions Contrechamps): the ultrachromatic, non-octaviating sound continuum / "pansonority." <https://books.openedition.org/contrechamps/789>
17. *Omnitonality* — the adopted aesthetic framing (all tunings as one continuous field; distinct from the textbook Lisztian sense). <https://omnitonality.com>
