# Microtonal Consonance Modelling

> **Status:** complete (the Serum target spectrum is an unfilled parameter, not a missing method — see Blocked-on)
> **Class:** TUTORING
> **Build phase:** C later-features
> **Priority:** core #7
> **Depends on:** [research/iso-lattice-math.md](iso-lattice-math.md) (the `(q,r)→lattice→pitch` map this consumes), [research/event-graph-arch.md](event-graph-arch.md) (the consonance board is a rib, not spine), [research/osc-integration.md](osc-integration.md) (the inbound "current harmony" back-channel that drives the suggestions)
> **Blocked on:** A true sensory-dissonance curve is **spectrum-dependent**, and the spectrum is Serum's — which you choose per-patch. Do not bake one spectrum in. Parameterize the model on a measured/declared partial list and treat "what is Serum playing right now" as an input. See §2 and §8.

## TL;DR

- **Consonance is not a property of an interval.** It is a relationship between a *tuning* and a *timbre*. The same dyad is rough on one spectrum and smooth on another. This is the single fact that makes the consonance-aware board possible *and* spectrum-dependent (§1).
- **Two acoustic models, both tuning-agnostic.** *Sensory dissonance* (Plomp–Levelt / Sethares) is computed from the actual partials and predicts roughness for **any** spectrum and **any** tuning. *Harmonic entropy* (Erlich) is timbre-independent and scores how unambiguously the ear can read a dyad as a simple ratio. They disagree in informative ways; use both (§2, §3).
- **Voice-leading distance** is the third, geometric metric: how few cents the voices must move. On an isomorphic board it becomes *physical key distance* — but **which** physical distance depends on which intervals the layout's axes carry (§4).
- **12-TET function harmony does not transfer.** ii–V–I, neo-Riemannian P/L/R, "the dominant" are all artifacts of the 12-note major/minor system. In 31-EDO or Bohlen-Pierce that furniture is absent. What survives is exactly the acoustic stuff above, because it is grounded in physics, not convention (§5).
- **The lattice is the board geometry**, so "harmonically related sonority" is literally "nearby point" in JI (§6). Combine the metrics into light deliberately, and keep it ambient — a board that suggests can railroad (§7).
- **It is a rib, not the spine.** Generous latency budget (frame-rate, tens of ms), so precompute the curves at tuning-load and do cheap table lookups per event (§8).

---

## 1. Consonance is not absolute: the timbre–tuning–consonance triangle

The naive model — "small-integer ratios sound good, the rest sound bad" — is wrong in a way that matters enormously here. Consonance is a **three-body relationship**:

```
        TIMBRE  (which partials, at which amplitudes)
          /  \
         /    \
   TUNING ──── CONSONANCE
   (interval sizes)   (perceived smoothness)
```

Sethares' central result: **for any tuning there exists a timbre that makes it sound consonant, and for any timbre there exists a tuning that fits it** [1][2]. Consonance is maximised when the partials of one note line up with the partials of the other — *coincidence of partials*. A harmonic spectrum (partials at 1f, 2f, 3f, …) coincides at small-integer ratios, which is *why* 12-TET-ish ratios sound good on harmonic instruments. Change the spectrum and the consonant intervals move.

Two consequences that are load-bearing for lumactl:

1. **You cannot tabulate "the consonant intervals of 31-EDO" once.** They depend on what Serum is playing. The consonance-board model must take the *current spectrum* as input (§8, Blocked-on).
2. **This is the microtonal opportunity, not a nuisance.** It is *why* Bohlen-Pierce works: BP's consonances (§5) are exactly the intervals where odd-harmonic timbres (clarinet, square wave) coincide. The board can find them from first principles, with no scale theory at all — which is the whole pitch of `MUSIC.md` §7.

---

## 2. Sensory dissonance (Plomp–Levelt / Sethares)

### The psychoacoustic root: beating and the critical band

Two pure tones (sines) close in frequency **beat** at the difference frequency. When the beating is slow (a few Hz) you hear a pleasant tremolo; as the separation grows, the beating speeds into a **rough, unpleasant rattle**; widen further and the two tones fall into separate **critical bands** on the basilar membrane and the roughness vanishes — they're heard as two clean, unrelated tones.

Plomp & Levelt (1965) measured this and found the canonical shape: dissonance is ~0 at unison, rises to a **maximum at roughly one quarter of the critical bandwidth**, then decays back toward 0 as separation approaches and exceeds a full critical band [3][6]. Critical bandwidth is *not* constant in Hz — it widens with centre frequency — so the same musical interval (a fixed *ratio*) is rougher in the bass than in the treble. Any honest model must make the dissonance peak a function of absolute frequency.

### Sethares' parametric curve (the computable form)

Sethares fitted Plomp–Levelt with a difference of two exponentials. For two partials at frequencies \(f_1 < f_2\) with loudnesses \(\ell_1, \ell_2\):

\[
d(f_1,f_2,\ell_1,\ell_2) \;=\; \ell_{12}\,\bigl(e^{-a\,s\,(f_2-f_1)} \;-\; e^{-b\,s\,(f_2-f_1)}\bigr)
\]

with the curve **slid and stretched per frequency** by

\[
s \;=\; \frac{d^\*}{s_1\,f_{\min} + s_2}, \qquad f_{\min}=\min(f_1,f_2).
\]

The constants, fitted to the Plomp–Levelt data, are [1][4][5]:

| symbol | value | role |
|---|---|---|
| \(a\) (\(=A_1\)) | 3.51 | rise rate of the roughness term |
| \(b\) (\(=A_2\)) | 5.75 | faster decay term |
| \(d^\*\) | 0.24 | dimensionless location of maximum dissonance |
| \(s_1\) | 0.0207 | frequency-scaling slope |
| \(s_2\) | 18.96 | frequency-scaling offset |

`d* = 0.24` places the peak at ~¼ of the critical bandwidth, reproducing Plomp–Levelt. The amplitude weight \(\ell_{12}\) is **\(\min(\ell_1,\ell_2)\)** in Sethares' book formulation (it matches the beat amplitude; the older "Local Consonance" paper used the product \(\ell_1\ell_2\)) [4][5]. The reference implementations also carry an overall scale \(C_1=5, C_2=-5\) so the peak is ≈1; that scale is cosmetic — only *relative* dissonance matters for ranking candidate sonorities.

### Worked example — where does a dyad beat worst?

Take a sine at \(f_1 = 440\) Hz and sweep \(f_2\) upward.

\[
s = \frac{0.24}{0.0207(440) + 18.96} = \frac{0.24}{28.07} = 0.008551.
\]

The maximum of \(e^{-a s\Delta f}-e^{-b s\Delta f}\) is where its derivative vanishes:
\(a\,e^{-a s\Delta f} = b\,e^{-b s\Delta f}\Rightarrow s\Delta f = \frac{\ln(b/a)}{b-a} = \frac{\ln(5.75/3.51)}{2.24}=0.220.\)
So \(\Delta f = 0.220/0.008551 \approx 26\) Hz. As a ratio, \(466/440\) → \(1200\log_2(1.059)\approx 99\) cents — **maximum roughness about a semitone above 440 Hz.** Below ~5 Hz and above ~100 Hz the model returns near-zero. This is the dissonance curve for *one* pair of sines; everything else is summation.

### From sines to a real sound: summing over the spectrum

A musical note is a *stack* of partials. The dissonance of an **interval** played on a given timbre is the sum of \(d(\cdot)\) over **every pair of partials present** — within each note and across the two notes [1][2]:

```
DISSONANCE of interval r, on spectrum {(f_k, ℓ_k)}:        # explanatory pseudocode, not the node
  partials_A = {(f_k,        ℓ_k)}          # the lower note
  partials_B = {(f_k · r,    ℓ_k)}          # the upper note, scaled by the interval ratio r
  all = partials_A ∪ partials_B
  total = 0
  for each unordered pair (p, q) in all with p,q distinct:
      total += d(p.freq, q.freq, p.loud, q.loud)   # the two-exponential formula above
  return total
```

Sweep \(r\) over a range (say unison→octave, or unison→tritave for BP) and you get the **dissonance curve** for that spectrum: a landscape whose *local minima are the consonant intervals of that timbre*. For a harmonic spectrum the minima land on 1/1, 6/5, 5/4, 4/3, 3/2, … For a stretched or odd-only spectrum they land somewhere else — which is the whole point.

> **Numerical-integration note.** "Sum over pairs" is \(O(N^2)\) in the partial count \(N\). For a typical 8–16 partial Serum patch that's 100–500 evaluations per interval — cheap. The expensive axis is *resolution in \(r\)*: a 1-cent sweep over an octave is 1200 points × \(N^2\). That cost is why you **precompute** (§8), not why you avoid the model.

> ⚠️ **Spectrum dependence is unavoidable (Blocked-on).** Every number above is a function of `{(f_k, ℓ_k)}`. That set is *Serum's*, and it changes with the patch, with filter cutoff, even with velocity. Do **not** hard-code a harmonic series. Parameterize the node on a partial list supplied at tuning/patch-load time; revisit it when the timbre changes materially. A first cut can use the idealised harmonic series as a placeholder, clearly labelled as such.

---

## 3. Harmonic entropy (Erlich)

Sensory dissonance asks "do the partials beat?" **Harmonic entropy** asks a different question: "**how confidently can the ear assign this interval to a simple ratio?**" It is an *information-theoretic* model of tonal fusion, and crucially it is **timbre-independent** — it operates on the bare interval, not the spectrum [7][8].

### The model (Erlich, after van Eck / Terhardt)

The ear tries to fit a heard interval \(i\) (in cents/log-frequency) to a *template* of small-integer ratios. Model the candidates as a **Farey series** \(\mathcal F_n\) — all ratios \(a/b\) with \(a,b \le n\). Each ratio \(f_j=a_j/b_j\) "owns" the band of mistunings from the **mediant below** to the **mediant above** it:

\[
r_j = \left[\frac{a_{j-1}+a_j}{b_{j-1}+b_j},\; \frac{a_j+a_{j+1}}{b_j+b_{j+1}}\right].
\]

Simple ratios sit in *wide* bands (their neighbours are far away); complex ratios are crammed into *narrow* ones. The probability that interval \(i\) is heard as ratio \(f_j\) is the mass a Gaussian of width \(\sigma\) (centred on \(i\)) places over that band [8]:

\[
p_j(i) = \frac{1}{\sigma\sqrt{2\pi}} \int_{t\in r_j} e^{-(t-i)^2 / 2\sigma^2}\, dt.
\]

The **harmonic entropy** of \(i\) is the Shannon entropy of that distribution:

\[
\boxed{\,HE(i) = -\sum_j p_j(i)\,\log p_j(i)\,}
\]

- **Low entropy ⇒ consonant.** Near a simple ratio one \(p_j\) dominates → the distribution is "peaked," entropy is low, the interval *fuses*. Far from any simple ratio many ratios share probability → high entropy, ambiguity, restlessness.
- **Parameters.** Sethares' reference figure uses \(\mathcal F_{50}\) and \(\sigma = 0.007\) (≈ 0.7% of frequency, ≈ 12 cents) [8]. Erlich more often quotes ~1% (≈ 17 cents). As Farey order \(n\) grows the curve stops changing shape — it converges. **Erlich refines the model to operate on the *logs* of the intervals and mediants**, since pitch perception is logarithmic [8]; do that.

### Why you want both metrics

| | Sensory dissonance (Sethares) | Harmonic entropy (Erlich) |
|---|---|---|
| Inputs | full spectrum + tuning | bare interval only |
| Mechanism | beating / critical band (physiology) | ratio ambiguity (cognition) |
| Spectrum-dependent? | **yes** (its strength and its burden) | no |
| Good at | roughness, why odd timbres love BP | fusion/tonalness, why 3/2 is special even on a sine |
| Blind spot | needs a spectrum you may not have | ignores actual roughness of the timbre |

They are complementary, not redundant. A dyad can be smooth (low roughness) yet tonally vague (high entropy), e.g. a slightly-detuned wide interval on a soft timbre. Sethares himself notes harmonic entropy often predicts *chordal* consonance (e.g. ranking the clusters 4:5:6:7 vs 1/7:1/6:1/5:1/4) better than sensory dissonance does [8]. For the board, treat them as two channels you can weight or even display differently (§7).

---

## 4. Voice-leading distance: a tuning-agnostic smooth-move metric

The third metric is *geometric*, not acoustic, and it is the one `MUSIC.md` §7 leans on hardest. Tymoczko's "Three Conceptions of Musical Distance" formalises it: pitches live in **log-frequency space** with the ordinary metric on \(\mathbb R\); the **size of a voice leading** between two chords is the **aggregate distance the voices move** — "roughly, the aggregate physical distance traveled by the fingers on a piano keyboard" [9].

Concretely, to move from chord \(X=(x_1,\dots,x_k)\) to \(Y=(y_1,\dots,y_k)\) with voices paired up, the displacement multiset is \(\{y_i-x_i\}\) (in cents), and its size is a norm of that multiset — the **taxicab / \(L^1\) norm** \(\sum_i |y_i-x_i|\) is the standard "smoothness" measure; \(L^2\) and \(L^\infty\) are alternatives Tymoczko also treats. Two properties make it perfect here:

- **Tuning-agnostic.** It is just "cents moved." It has no opinion about scales, keys, or EDO — it works identically in 12-TET, 31-EDO, and Bohlen-Pierce. Nothing to port.
- **It becomes board geometry — with a caveat.** On an isomorphic board, "move a voice by \(x\) cents" is "slide a finger along an axis." So small voice leadings ≈ short slides ≈ **nearby keys glowing**. *But which physical distance corresponds to voice-leading distance depends on the layout's axes* (see [iso-lattice-math.md](iso-lattice-math.md)): on a **melodic** layout (Wicki-Hayden, piano-like) the axes carry small steps, so physical adjacency ≈ small cents ≈ smooth voice leading. On a **Harmonic-Table / Tonnetz** layout the axes carry *consonant* intervals (third, fifth), so physical adjacency ≈ *acoustic* affinity (§6), which is a different metric — a fifth is one key but 700 cents of voice motion. The board renders *both* of Tymoczko's conceptions as geometry; you choose which by choosing the layout.

This dual reading is exactly Tymoczko's headline: voice-leading distance and acoustic (lattice) distance are "in principle quite distinct" yet "in practice surprisingly interrelated" [9]. The isomorphic board is a physical object where that interrelation is visible.

---

## 5. Why 12-TET function harmony fails microtonally

The temptation is to light "the next chord" using common-practice theory. Almost all of it is **non-transferable**, because it encodes the contingent furniture of the 12-note major/minor system, not acoustics:

- **Functional harmony (ii–V–I, "the dominant," secondary dominants)** is defined by the diatonic scale degrees of 12-TET and the tritone-resolution of the dominant seventh. In **31-EDO** there are 31 degrees and several distinct "fifth-ish" and "seventh-ish" intervals; "*the* dominant" is not well-defined. In **Bohlen-Pierce** there is **no octave at all** (the period is the tritave 3:1), so the entire scale-degree / tonic-octave scaffolding is absent.
- **Neo-Riemannian P/L/R** are operations on the **consonant major/minor triad**: *P*arallel, *L*eittonwechsel, *R*elative each move one voice by a semitone or tone between a major and its related minor triad. They are *defined only* for that triad pair and that semitone grid. BP has no major/minor triad; its central sonority is the **3:5:7** chord (§6), which P/L/R simply cannot address. The moves are locked to 12-TET's objects.
- **A learned statistical matrix** ("what usually follows what, from my playing") is a non-starter for a different reason: it needs hundreds of hours of *your* microtonal play before it predicts anything, and it would just relearn your habits — the opposite of surfacing moves you wouldn't have thought of (`MUSIC.md` §7).

**What survives is precisely §§2–4, because it is acoustic, not conventional:**

- **31-EDO** approximates 7-limit just intonation extremely well: its major third is 10 steps = 387.10 cents, **~0.8 cents from just 5/4 (386.31 c)**; its fifth is 18 steps = 696.77 cents [10][11]. The dissonance/entropy models *find* these near-just intervals with zero scale theory.
- **Bohlen-Pierce** divides the tritave (1901.955 c) into 13 equal steps of ≈146.3 cents; it has no octave, and its consonances are the **odd-harmonic** ratios — the **3:5:7** "major" chord and 5:7:9, which a Sethares curve on an odd-partial timbre lights up directly [12][13].

The slogan: **delete the theory, keep the physics.** Function harmony is a layer of convention on top of 12-TET's acoustics; microtonally the convention evaporates and only the acoustic layer (roughness minima, ratio fusion, voice-leading smoothness, lattice adjacency) is left — and it generalises perfectly.

---

## 6. JI lattice neighbours as geometric consonance

When the tuning is **just intonation**, consonance has a *third* face that is purely geometric and free to compute: a JI pitch is an integer vector of prime exponents (the lattice coordinate from [iso-lattice-math.md](iso-lattice-math.md) §6), e.g. \(3/2 = (-1,1,0)\) over primes (2,3,5). "Harmonically related" then means **adjacent in the lattice** — one step along a prime axis is a multiply-by-that-prime, i.e. the *simplest possible* ratio change. This is Tymoczko's second conception (the Tonnetz / "tuning lattice") made literal [9]: the chromatic Tonnetz has pure fifths on one axis and pure major thirds on the other; neighbours are acoustically akin even when far apart in pitch.

The beautiful part for lumactl: **on a Harmonic-Table / Tonnetz layout the JI lattice *is* the board's physical geometry.** The map from the hex grid to the prime-exponent lattice is the affine map \(M\) from [iso-lattice-math.md](iso-lattice-math.md) §3. So "light the lattice neighbours of the current sonority" is a small, fixed neighbourhood scan in \((q,r)\) — a handful of hex offsets — and it is *visually* the local cluster around your hand. Geometric consonance, board geometry, and hand position collapse into one object. (Tenney height — \(\log(a\cdot b)\) for ratio \(a/b\) — gives a cheap scalar "complexity" to rank those neighbours, and it correlates with both entropy and lattice taxicab distance.)

---

## 7. Combining the metrics and mapping to light

You now have up to four numbers per candidate sonority: **sensory dissonance** (roughness, needs spectrum), **harmonic entropy** (tonal ambiguity, timbre-free), **voice-leading distance** (cents the hand must move), and **lattice/Tenney distance** (geometric relatedness, JI only). The design question — *deliberately left to Tyler, this doc does not choose* — is how to fuse and display them. A sane vocabulary, matching `MUSIC.md` §7:

| visual channel | natural mapping | metric |
|---|---|---|
| **hue** | role / family of the move | lattice direction or interval class |
| **brightness** | reachability — how close under the hand | voice-leading / physical key distance |
| **warm ↔ cool** | tension ↔ repose | sensory dissonance and/or harmonic entropy |
| (optional) saturation | confidence / how strongly suggested | combined score |

Practical fusion notes (teaching, not prescription):

- The metrics are on different scales; **normalise** (e.g. rank-based or z-scored within the candidate set) before combining, or they will not co-exist on one display.
- **Disagreements are signal, not noise.** A move that is voice-leading-close but entropy-high is "easy to reach, harmonically spicy" — exactly the *unexpected good move* §7 wants to surface. Consider lighting the *disagreement*, not the consensus.
- The candidate set is the **lattice neighbourhood of what's currently sounding**, which arrives over the inbound OSC "current harmony" back-channel ([osc-integration.md](osc-integration.md)) — note that channel is **not** a native AbletonOSC property and needs a Max-for-Live emitter, so the suggestion engine inherits that doc's Blocked-on.

> **The "suggest, don't railroad" caution (design directive from `MUSIC.md` §7).** A bright "press here" prompt *leads*, and leading sands off the weirdness that is the whole point. Keep it an **ambient, dim, optional underglow** you can ignore; aim it at moves you *wouldn't* have found, not the obvious ones. This is a values constraint on the lighting node, and the lighting node is **HAND-CODED** — this doc deliberately stops at the metrics and the vocabulary; it does not implement the fusion or the LED logic.

---

## 8. Computational considerations: precompute vs realtime, and the rib budget

**The consonance board is a RIB, not the spine** ([event-graph-arch.md](event-graph-arch.md)). It never sits between a key-press and a sound, so it is **exempt from the <10 ms / p99-tail contract** that governs the tuning spine. Its output is a SysEx LED push, whose perceptual budget is "feels responsive" — tens of milliseconds, effectively the board's LED refresh / SysEx bandwidth, not microseconds. This completely changes the engineering posture: you optimise for *not perturbing the spine* (wait-free handoff over the SPSC ring buffer, all work on the rib's own thread) rather than for raw latency.

The cost structure splits cleanly into two phases:

- **Precompute (at tuning-load / patch-load, off the hot path).** The dissonance curve and the harmonic-entropy curve are functions of *(spectrum, tuning)* only, not of the live gesture. Compute them **once** when the tuning or the Serum patch changes, into lookup tables:
  - *Dissonance curve:* sweep interval \(r\) at your chosen resolution, \(O(\text{points}\times N^2)\) in partial count \(N\) (§2). Seconds of work, done on a normal thread.
  - *Harmonic entropy:* \(HE(i)\) over a 1-cent grid (Farey \(\mathcal F_{50}\), \(\sigma\approx0.007\)–0.01). Also a one-time table; it doesn't depend on the spectrum at all, so it can even be a static asset.
  - *Lattice neighbourhood:* a small fixed set of \((q,r)\) offsets — no real computation.
- **Realtime (per event, on the rib).** When the sounding harmony changes, the rib does only **cheap table lookups + a bounded neighbourhood scan**: for each of a handful of candidate keys, look up its interval(s) against the current root in the precomputed curves, combine, map to a colour. No integration, no allocation in the inner loop. This is comfortably within a frame.

Design implications:

1. **Invalidate the tables on spectrum/tuning change**, not per note. Tie precompute to the drift node's tuning mutations (`MUSIC.md` §4) and to patch changes.
2. **Rate-limit the SysEx output.** The board's LED update path has finite bandwidth; coalesce updates to a frame rate and send diffs, not full 280-key refreshes, on every event. (See the Lumatone SysEx LED reference doc.)
3. **Keep the heavy model off the audio path entirely.** Even the precompute should run on a non-RT thread; only the lookup-and-light step rides the rib.

---

## Open questions for Tyler

- **Which metrics, and how weighted?** Sensory dissonance *and* harmonic entropy, or one? Fixed weights, a performance-time knob (aftertouch?), or display them on separate channels? This doc gives the ingredients, not the recipe.
- **Which physical distance is "smooth"?** On a Harmonic-Table layout, physical adjacency = acoustic affinity; on Wicki-Hayden, ≈ voice-leading smoothness (§4). Do you want the lighting metric to *follow the active layout*, or to always mean voice-leading regardless of axes?
- **Amplitude weighting in Sethares:** \(\min(\ell_1,\ell_2)\) (book) vs product (paper)? Minor, but pick one and know why.
- **Harmonic-entropy parameters:** \(\sigma\) (≈12 c vs ≈17 c) and Farey order — these shift which intervals read as consonant. Tune to taste against *your* tunings.
- **Where does the "current spectrum" come from?** A per-patch declared partial list, an offline analysis of the Serum patch, or a coarse live spectral read? (Note: live audio analysis lives in TouchDesigner, *not* lumactl — see [osc-integration.md](osc-integration.md) §6 / README "two parallel paths".)
- **Triadic+ consonance:** the dyadic models above don't directly score 3+ note chords. Sum-of-pairwise dissonance extends naturally; harmonic entropy does not (Voronoi-cell generalisation is "work in progress" [8]). How far up the chord do you go?

## References

1. W. A. Sethares, *Relating Tuning and Timbre* (a.k.a. "consemi"), sethares.engr.wisc.edu/consemi.html — conceptual presentation of the local-consonance / dissonance-curve method.
2. W. A. Sethares, *Tuning, Timbre, Spectrum, Scale*, 2nd ed., Springer, 2005 — the book; the "for any tuning a timbre / for any timbre a tuning" thesis and the full model.
3. R. Plomp & W. J. M. Levelt, "Tonal Consonance and Critical Bandwidth," *J. Acoust. Soc. Am.* 38 (1965), 548–560 — the original roughness measurements; max dissonance at ~¼ critical band.
4. "Sethares dissmeasure function in Python," endolith gist, https://gist.github.com/endolith/3066664 — reference implementation; constants \(D^\*{=}0.24, s_1{=}0.0207, s_2{=}18.96, A_1{=}3.51, A_2{=}5.75\), `min`-amplitude weighting.
5. supercollider-quarks `TuningLib/DissonanceCurve.sc`, https://github.com/supercollider-quarks/TuningLib/blob/master/DissonanceCurve.sc — independent reproduction of the same constants/formula.
6. Xenharmonic Wiki, "Plomp–Levelt dissonance curve," https://en.xen.wiki/w/Plomp–Levelt_dissonance_curve.
7. Tonalsoft Encyclopedia / P. Erlich, "Harmonic Entropy" (original ideas), http://www.tonalsoft.com/enc/e/erlich/harmonic-entropy_original.aspx.
8. W. A. Sethares, "Harmonic Entropy" (Appendix J, after Erlich/van Eck/Terhardt), https://sethares.engr.wisc.edu/paperspdf/HarmonicEntropy.pdf — Farey-series mediants, \(p_j(i)\) Gaussian integral, \(HE(i)=-\sum_j p_j\log p_j\), \(\mathcal F_{50}\), \(\sigma=0.007\).
9. D. Tymoczko, "Three Conceptions of Musical Distance," in *Mathematics and Computation in Music*, Springer, 2009, 258–273; https://dmitri.mycpanel.princeton.edu/files/publications/distance.pdf — voice-leading (log-frequency aggregate / taxicab) vs acoustic (Tonnetz/tuning-lattice) vs interval-content metrics.
10. Wikipedia, "31 equal temperament," https://en.wikipedia.org/wiki/31_equal_temperament — major third 387.10 c, fifth 696.77 c, 7-limit accuracy.
11. Xenharmonic Wiki, "5/4," https://en.xen.wiki/w/5/4 — just major third = 386.31 cents.
12. Wikipedia, "Bohlen–Pierce scale," https://en.wikipedia.org/wiki/Bohlen%E2%80%93Pierce_scale — tritave 3:1, 13 equal steps ≈146.3 c, 3:5:7 "major" chord, odd-harmonic timbres, no octave.
13. Xenharmonic Wiki, "Bohlen-Pierce scale," https://en.xen.wiki/w/Bohlen-Pierce_scale.
