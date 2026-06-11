# Isomorphic-Lattice Retuning Math (tutorial)

> **Status:** complete
> **Class:** TUTORING
> **Build phase:** A foundational
> **Priority:** core #4
> **Depends on:** [research/lumatone-midi-input.md](lumatone-midi-input.md) (the `(note,channel) → (q,r)` decode that feeds this stage), [research/mts-esp.md](mts-esp.md) (what consumes the cents this stage produces)
> **Blocked on:** none

## TL;DR

- A tuning is a **lattice**: pick a small set of generating intervals; every pitch you care about is an *integer* combination of them. Almost all useful tunings are **rank-2** — two generators, a **period** (usually the octave) and a **generator** (usually a fifth).
- An **isomorphic** keyboard puts that same 2-D lattice under your fingers: a chord is one fixed *shape* of integer offsets. Change the *sizes* of the two generators (re-tune) and the shape is unchanged — only the sound it produces moves. This is the structural invariant the whole instrument is built on.
- The mapping is a **two-step affine map**: physical hex coordinate `(q,r)` → abstract lattice coordinate (an integer step-count for EDO, or an integer prime-exponent vector for JI) → pitch. The board geometry and the tuning are *decoupled* — that is the entire reason isomorphism survives a tuning change.
- **EDO**: the lattice coordinate is one integer `k`; pitch class is `k mod N`, cents is `(1200/N)·k`. Worked below in 31-EDO (fifth = 18 steps).
- **JI**: the lattice coordinate is a vector of prime exponents; ratio is `∏ pᵢ^eᵢ`, cents is `1200·log₂(ratio)`. Worked below in the 5-limit Tonnetz.
- The four canonical layouts (Wicki-Hayden, Harmonic Table, Bosanquet, Classic) are just **four choices of which intervals the two hex axes carry** — different integer matrices over the *same* lattice.

This doc teaches the structure. It deliberately does **not** hand you the `(q,r) → pitch` function — that is yours to derive (CLAUDE.md HAND-CODED #5).

---

## 1. Fundamentals: lattices, generators, periods

### The geometric picture

Pitch, perceptually, is logarithmic: doubling frequency is "one octave" no matter where you start. So work in **cents** (1200 cents = one octave, `cents = 1200·log₂(f/f_ref)`) or equivalently in log-frequency, where intervals **add** instead of multiply. In that additive space a tuning system is a set of points on a line (1-D), and the question is: how do you *name* and *generate* those points economically?

A **lattice** is the answer: choose a few **generating intervals** (basis vectors) and take all integer combinations. The number of independent generators is the **rank**.

- **Rank 1** — one generator. N-EDO is rank 1 *as a pitch set*: every pitch is `k` steps of size `1200/N` cents. (We'll see it becomes rank 2 the moment you give it a keyboard.)
- **Rank 2** — two generators. This is the sweet spot, and where essentially all the interesting layouts live. Pitch `= a·P + b·g` for integers `a,b`, where `P` is the **period** and `g` is the **generator**.

### Period vs generator

- The **period** is the interval at which the *pattern repeats*. Almost always the **octave** (2:1, 1200 ¢). It can be a unit fraction of the octave (e.g. 600 ¢ for a half-octave period), or — crucially for this project — a **non-octave** interval.
- The **generator** is the small interval you stack to walk through the scale within one period. The canonical generator is a **fifth** (~700 ¢). Stacking fifths and folding back into one octave (mod the period) is how you get all twelve chromatic notes of 12-TET, all 31 of 31-EDO, etc.

**Non-octave periods are first-class here.** Bohlen-Pierce uses the **tritave** (3:1, ≈ 1901.955 ¢) as its period, divided into 13 equal steps (≈ 146.30 ¢ each) — *there is no octave in the scale at all* (MUSIC.md §2). Nothing in the lattice machinery cares: "period" is just "whichever interval the layout repeats at." Keep `period` a free parameter, never a hard-coded 1200.

### Algebraic picture

A rank-2 tuning is the image of a map `ℤ² → ℝ`:

```
pitch(a, b) = a·P + b·g          (cents, relative to a reference pitch)
```

`(a,b)` are the **lattice coordinates** (how many periods, how many generators). `P` and `g` are real numbers (cents). **The integers are the structure; the reals are the tuning.** Hold that thought — it is the whole trick (§2).

> Equal temperaments are the special case where `P` and `g` are both integer multiples of one tiny step `s = 1200/N`. Then `pitch = (a·n_P + b·n_g)·s` collapses to a *single* integer `k = a·n_P + b·n_g` times `s` — rank-2 generation of a rank-1 set. 31-EDO: `s = 38.71¢`, period `n_P = 31`, generator `n_g = 18` (§5).

---

## 2. Why isomorphic shapes are tuning-invariant

This is the conceptual heart, so go slowly.

An **isomorphic keyboard** is a 2-D grid of keys where each of the two physical axes is assigned one lattice generator. Moving `+1` along axis u always means "+1 generator of type u," *regardless of where you are*. Formally the key grid is itself a `ℤ²` lattice, and the keyboard map is a **lattice homomorphism** onto the tuning lattice: it preserves addition of coordinates.

Two invariances fall straight out of that one fact:

1. **Transpositional invariance (same shape across keys/octaves).** A chord is a *set of coordinate offsets* `{(Δa₁,Δb₁), (Δa₂,Δb₂), …}` from its root. Because the map is additive, playing that same offset-set from a different root produces the same *intervals* — `pitch(root + Δ) − pitch(root) = Δa·P + Δb·g`, which doesn't mention `root`. A major chord is one rigid hand-shape that works **everywhere on the board**, in every key and octave. (This is the property that makes the instrument learnable — MUSIC.md §1.)

2. **Tuning invariance (same shape across tunings).** Now re-tune: change `P` and/or `g` to new real values `P'`, `g'`. The *coordinates* `(Δa, Δb)` of every chord shape are **unchanged** — they were integers, and integers don't depend on the cent-sizes. Only the *sounded* interval changes, from `Δa·P + Δb·g` to `Δa·P' + Δb·g'`. So the **fingering is invariant over a continuum of tunings**; you slide `g` from a 12-TET fifth (700 ¢) to a 31-EDO fifth (696.77 ¢) and the major chord under your hand is *still the same three keys*, just now sounding in 31-EDO. This is Milne–Sethares–Plamondon's "invariant fingering over a tuning continuum" [1][2].

The reason it works is the decoupling in §1: **structure (integers) lives on the board; tuning (reals) lives in software.** ltnctl is exactly that split — the board is a dumb position sensor, all pitch lives in the tuning node (CLAUDE.md "dumb surface, smart software"). The board never needs reflashing to change tuning; you change two numbers.

> **The "syntonic" caveat — what invariance does *not* promise.** A given shape only keeps its *musical meaning* while the temperament's defining comma stays vanished. The fifth-generated meantone family is the **syntonic temperament**, in which the **syntonic comma 81/80 (≈ 21.5 ¢) is tempered out** — i.e. four fifths up *equals* a major third [1][3]. As you slide the generator, the shapes are invariant across the **valid 5-limit range** of the syntonic fifth, roughly **686 ¢ (7-EDO) to 720 ¢ (5-EDO)** [3]. Outside that window the major third stops being "four fifths," the comma un-vanishes, and a shape that was a major triad degenerates. Invariance is *within a temperament's valid range*, not literally all tunings. Wicki-Hayden is specifically optimal across the whole valid syntonic range [4].

---

## 3. Hex coordinates: axial `(q,r)` and the affine map to the lattice

### Axial hex coordinates

A hex grid is addressed by **axial coordinates** `(q, r)` — two integer axes 60° (or 120°) apart instead of the 90° of a square grid. Each hex has **six** neighbours, which group into **three axis-pairs**: `±(1,0)`, `±(0,1)`, and `±(1,−1)` (or `±(1,1)` depending on orientation convention). That third pair is the key fact: **a hex grid carries three natural directions, not two**, and each direction is some integer combination of the two basis vectors. This is why hex layouts can place three useful intervals (e.g. a third, a fourth, a fifth) all as nearest-neighbour moves — a square grid can't.

### From raw addressing to `(q,r)`

ltnctl treats the Lumatone as 280 keys each reporting a unique `(note, channel)` that encodes **position only** (CLAUDE.md). Ingest inverts that convention — `key_index = (channel−1)·128 + note`, then `key_index → (q,r)` via a small fixed table/formula. **That decode is DELEGATABLE and documented in [research/lumatone-midi-input.md](lumatone-midi-input.md)** — it is *not* the lattice math. By the time pitch logic runs, you have clean integer `(q,r)`.

### The affine map `(q,r) → lattice coordinate`

A **layout** is a choice of what interval each hex axis carries. Algebraically it's an integer **2×2 matrix** `M` (the columns are the two axes' lattice-vectors) plus an origin offset for the root key:

```
lattice_coord = M · (q, r)ᵀ  +  origin
```

- **For an EDO**, the lattice coordinate is a single integer step-count `k` (everything is multiples of one step), so `M` flattens to a row `(α, β)` and `k = α·q + β·r + k₀`. Here `α` = "EDO-steps per +1 in q," `β` = "steps per +1 in r."
- **For JI**, the lattice coordinate is a **vector of prime exponents** (§6), so `M`'s columns are the prime-exponent vectors of the two axis intervals, and the product is a vector add.

This map is **affine** (linear part `M` + constant `origin`); the constant just says which physical key is the root and at which octave. **`M` is the layout; `P`,`g` (or the prime list + the EDO step size) are the tuning. They compose but never touch** — re-tune by changing the tuning side, re-layout by changing `M`. That separation is the thing to internalize before you write a single line.

---

## 4. The pitch pipeline, conceptually

End to end, the tuning node turns a board coordinate into a pitch in four conceptual hops:

```
(q,r)  ──affine map M──▶  lattice coordinate  ──reduce mod period──▶  scale degree
        (§3)                (k, or exponent vector)                    + which period (octave#)
                                                              │
                                                    interpret in tuning
                                                              ▼
                                              pitch in cents  ──▶  Hz  (and/or MIDI note + ¢ offset)
```

1. **`(q,r) → lattice coordinate.** Apply `M` and the origin (§3).
2. **Reduce into one period (modular arithmetic).** The *scale degree* is `coord mod period`; the *period number* (which octave) is the integer quotient. For EDO: `degree = k mod N`, `octave = k div N`. This `mod` is exactly the "fold the stack of fifths back into one octave" operation. (For JI you reduce the **ratio** into `[1, period)` by multiplying/dividing by the period — same idea, multiplicative.)
3. **Interpret the degree in the active tuning → cents.** EDO: `cents_within_period = degree·(1200/N)` (or `degree·period_cents/N` for non-octave). JI: look the degree's ratio up in the lattice and take `1200·log₂(ratio)`.
4. **Add the period offset and reference → absolute pitch.** `total_cents = octave·period_cents + cents_within_period + root_cents`. Convert to Hz (`f = f_ref·2^(total_cents/1200)`) or to the representation MTS-ESP wants (a per-MIDI-note frequency / a note + cents deviation).

What hop 3–4 produce is exactly the input the next spine stage needs: **see [research/mts-esp.md](mts-esp.md)** for how a per-note frequency table is broadcast to Serum, and **[research/mts-sysex.md](mts-sysex.md)** for the 1992 MTS SysEx fallback path that encodes the same cents as note + 14-bit fraction.

---

## 5. EDO tunings (worked: 31-EDO with a fifth generator)

**N-EDO divides the period into N equal steps** of `s = period_cents / N`. For an octave period, `s = 1200/N`. To generate the scale you still pick a **generator** measured in steps; stacking it `mod N` must visit all N degrees, which happens iff `gcd(n_g, N) = 1`.

**Worked example — 31-EDO, fifth generator:**

| quantity | value |
|---|---|
| step `s` | `1200 / 31 = 38.710 ¢` |
| period | octave = **31 steps** = 1200 ¢ |
| generator (fifth) | **18 steps** = `18·38.710 = 696.774 ¢` (just 3/2 = 701.955 ¢, so 5.18 ¢ flat — meantone) |
| `gcd(18, 31) = 1` | ✓ 18 fifths visit all 31 degrees |

Derive the other intervals as integer combinations of `period = 31` and `generator = 18` (this is the meantone chain — "raise by a fifth, drop octaves as needed"):

| interval | derivation | steps | cents | just target | error |
|---|---|---|---|---|---|
| whole tone (M2) | 2 fifths − 1 octave = 2·18 − 31 | **5** | 193.55 | 9/8 = 203.9 | meantone tone |
| major third (M3) | 4 fifths − 2 octaves = 72 − 62 | **10** | 387.10 | 5/4 = 386.31 | **+0.78 ¢** |
| perfect fourth (P4) | octave − fifth = 31 − 18 | **13** | 503.23 | 4/3 = 498.04 | +5.18 ¢ |
| minor third (m3) | fifth − M3 = 18 − 10 | **8** | 309.68 | 6/5 = 315.64 | −5.96 ¢ |

The near-perfect major third (0.78 ¢!) is *why* 31-EDO exists: it's quarter-comma-meantone-grade. Notice the major third arrives as **four fifths** — the syntonic comma has vanished (§2). On the board, a Wicki-Hayden major chord is one shape; in 31-EDO that shape now sounds the just-third triad with no relearning. To plug into the §4 pipeline: `degree = k mod 31`, `octave = k div 31`, `cents = degree·38.710 + octave·1200 + root`.

---

## 6. JI tunings (worked: the 5-limit Tonnetz)

Just intonation builds pitches from **small whole-number frequency ratios**. A **p-limit** JI uses only primes up to `p`. The lattice basis is the **primes themselves** (octave-reduced): each lattice axis is "multiply by prime `p`."

A lattice coordinate is an integer **exponent vector** `(e₂, e₃, e₅, …)`, and

```
ratio = 2^e₂ · 3^e₃ · 5^e₅ · …          cents = 1200 · log₂(ratio)
```

`e₂` (the octave exponent) is usually solved-for *after* the others, to fold the ratio into one period `[1, 2)`. So in practice the **5-limit lattice** is 2-D in `(e₃, e₅)` — the classic **Tonnetz** — with `e₂` chosen to octave-reduce.

**Worked example — 5-limit, a major triad as lattice moves:**

| note | `(e₃, e₅)` move | raw ratio | octave-reduced | cents |
|---|---|---|---|---|
| root | (0, 0) | 1/1 | 1/1 | 0.000 |
| fifth | (+1, 0) | 3/1 | 3/2 | 701.955 |
| major third | (0, +1) | 5/1 | 5/4 | 386.314 |
| minor third (third hex dir) | (−1, +1) | 5/3 | 6/5 | 315.641 |

So a JI **Harmonic-Table** board (§7) literally *is* the Tonnetz: one axis multiplies by 3 (the fifth, +701.955 ¢), the other by 5 (the major third, +386.314 ¢), and the hex's third direction is their difference `5/4 ÷ 3/2 = 5/6` → octave-reduced **6/5**, the minor third. Major and minor triads become the two orientations of one small triangle — exactly the harmonic-table selling point, and the geometry the **consonance lighting** exploits ("JI lattice neighbours = nearby keys", MUSIC.md §7; see [research/consonance-model.md](consonance-model.md)).

**The comma, geometrically.** Stack four fifths in pure JI: `(e₃,e₅) = (4,0)` → `81/64` = **407.82 ¢** (the Pythagorean ditone). The just major third `5/4` is at `(0,1)` = **386.31 ¢**. The gap, `81/64 ÷ 5/4 = 81/80` = **21.506 ¢**, is the **syntonic comma** — the exact amount meantone (§5) tempers each fifth down by (a quarter-comma each, four fifths) so that `(4,0)` and `(0,1)` *collapse to the same key*. JI keeps them distinct (the lattice is "open"); EDO/meantone glues them (the lattice "wraps"). Same comma, two attitudes toward it.

> Practical note: pure JI lattices are *infinite and unbounded* — every new direction is a genuinely new pitch. A board has 280 keys, so a JI layout is a **finite window** onto an infinite lattice, and you must decide where the window's edges are and whether they wrap. That's a design decision (Open Questions), not a math fact.

---

## 7. The four canonical layouts on the hex grid

Each layout is a choice of **which interval each hex axis carries** — i.e. a different matrix `M` (§3) over the *same* lattice machinery. The three nearest-neighbour directions and their intervals (in 12-TET semitones, but the *shapes* hold across the tuning continuum) summarize each:

| layout | axis A | axis B | third (hex) direction | character / consequence |
|---|---|---|---|---|
| **Wicki-Hayden** (Lumatone "Melodic") | major 2nd (2) | perfect 4th (5) | perfect 5th (7) = A+B | Melodic; whole-tone runs along one diagonal, fifths stacked vertically, fourths the other diagonal [4][8]. Optimal across the full valid syntonic range [4]. The project default (MUSIC.md §2). |
| **Harmonic Table** (Lumatone "Harmonic") | perfect 5th (7) | major 3rd (4) | minor 3rd (3) = A−B | Triads are compact triangles; chords cluster under the hand. Topologically the Tonnetz [5][6]. Great for harmony/voice-leading, the consonance board. |
| **Bosanquet / "generalized keyboard"** | (a chain of fifths laid in a slanted column; one axis ≈ one EDO step / comma, the other the fifth) | — | — | Pitch ↔ horizontal position, number-of-generators ↔ vertical; octaves are slanted rows. Purpose-built for meantone/31-EDO; the canonical microtonal keyboard since Bosanquet (1870s), extended by Wilson [7]. The standard 31-EDO Lumatone preset. |
| **Classic** (Lumatone "Classic", piano-like) | semitone / chromatic step | (an octave-ish vertical) | — | Adjacent keys are chromatic neighbours, mimicking a piano's left-to-right pitch order; most familiar, least "isomorphic-feeling" but still position-invariant. |

Notes that matter:

- **Wicki-Hayden vs Harmonic Table is a fifth-vs-third trade.** WH makes *scales and melodic motion* ergonomic (whole tones in a line); HT makes *chords* ergonomic (triangles). Both are syntonic-family rank-2 layouts; they're related by a **shear** of the lattice [5], which is why the same tuning math drives both — only `M` differs.
- **Bosanquet** is the layout that historically *proved* the point: it was designed in the 1870s precisely so that one fixed fingering serves all keys in a **regular (meantone-family) temperament** — transpositional invariance, decades before "isomorphic" was a word [7]. (Bosanquet's own flagship "enharmonic harmonium" was tuned to **53-EDO**, with a separate quarter-comma-meantone instrument; the *same* generalized-keyboard principle handles the 31-EDO meantone the modern Lumatone preset uses [7].)
- **Orientation is cosmetic.** The Lumatone's Wicki-Hayden is *rotated* relative to a concertina's, so "vertical = fifth" on the board vs "horizontal = whole tone" in textbooks. The **topology** (which integer combos are neighbours) is what's invariant; the visual angle is not. Don't hard-code a picture; hard-code the matrix.

> The matrices/step-vectors above are **published reference facts** — fair to use. The function that *applies* a chosen `M` and reduces to pitch is yours to write (CLAUDE.md #5).

---

## 8. Explanatory pseudocode (illustrative, NOT runnable)

This is a **conceptual skeleton of the stages**, deliberately abstract — no Rust, no types, no real function you can paste. It exists so you can see the data flow before designing the real thing; it intentionally omits the representation choices (fixed-point vs float, table layout, error handling) that are the actual fluency exercise.

```
GIVEN once (the layout + tuning, chosen at config time, not per key):
    M, origin        # affine map: which intervals the two hex axes carry  (§3)
    period_cents     # 1200 for octave; 1901.955 for a tritave; etc.       (§1)
    tuning           # EDO: (N, step_cents)   |   JI: (prime list, exponent reduction rule)
    root_cents, f_ref

TO TURN one (q, r) into a pitch  (conceptually — do NOT implement this for him):
    1. lattice_coord ← M · (q, r) + origin                     # §3 affine map
    2. split lattice_coord into (within_period_part, period_index)   # §4 modular reduction
                                                               #   EDO: degree = k mod N ; octave = k div N
                                                               #   JI : reduce ratio into [1, period) ; count periods
    3. within_cents ← interpret(within_period_part, tuning)    # §4 hop 3
                                                               #   EDO: degree * step_cents
                                                               #   JI : 1200 * log2(ratio_of(exponent_vector))
    4. total_cents ← period_index * period_cents + within_cents + root_cents
    5. emit pitch as needed: Hz = f_ref * 2^(total_cents/1200), or (MIDI note + cents) for MTS-ESP
```

### Where precomputation / caching matters for the real-time spine

The spine is allocation-free, lock-free, syscall-free, and tail-latency-bound (CLAUDE.md). Nothing above should compute transcendental functions on the hot path:

- **There are only 280 keys.** For a *fixed* layout+tuning, the entire `(q,r) → pitch` relation is a **bounded, finite table of 280 entries**. The map is pure (same input → same output until the tuning changes), so it is a textbook precompute-once / lookup-on-the-hot-path situation. The hot path becomes an index, not arithmetic.
- **`log₂` / `pow` belong in the precompute, never the spine.** Cents→Hz and JI ratio→cents are the expensive parts; do them when the table is *built* (config time, or when a **drift** node re-tunes — MUSIC.md §4), not per keystroke.
- **Re-tuning = rebuild a table, then hand it over.** When tuning changes (drift, a layout morph, a preset switch), the new 280-entry table is computed **off** the spine and published to it without locking or allocating on the spine side. *How* that handoff happens — double-buffer / atomic pointer swap / your SPSC ring — is the lock-free-concurrency fluency core (CLAUDE.md #4); this doc only flags that the boundary exists.
- **Modular arithmetic is cheap and exact; keep it integer.** Steps (k mod N) and prime exponents are integers — do the structure in integers and only cross into reals (cents/Hz) at the very last, precomputed, step. That keeps the invariants of §2 exact and the rounding controlled.

The takeaway: **the lattice math is "expensive" but rare (per re-tune); the hot path is "cheap" and constant (a 280-entry lookup).** Designing that split well *is* the exercise.

---

## Open questions for Tyler

These are decisions this math *surfaces* but does not make for you:

1. **Coordinate resolution timing.** Resolve `(note,channel) → (q,r)` (and even `(q,r) → pitch`) at ingest, or carry the raw id down the spine and resolve in the tuning node? (Mirrors the `HexEvent` open question in README.md.)
2. **JI window & wrapping.** A JI lattice is infinite; the board is 280 keys. Where do the window edges sit, and do they **wrap** (re-tune-style) or just **end**? Affects both layout `M` and the consonance-neighbour logic.
3. **Pitch representation handed to the next stage.** Absolute Hz, or (nearest-MIDI-note + cents deviation)? MTS-ESP and the MTS-SysEx fallback want subtly different forms — coordinate this with [research/mts-esp.md](mts-esp.md) / [research/mts-sysex.md](mts-sysex.md).
4. **Layout abstraction granularity.** Is a "layout" a literal 2×2 integer matrix + origin (general, derive everything), or a hand-authored 280-entry table per preset (concrete, less elegant, trivially fast)? The matrix is the *understanding*; the table is the *runtime*. You probably want the matrix to *generate* the table.
5. **Non-octave periods in the type system.** Make `period` a free parameter from day one (Bohlen-Pierce has no octave) — or hard-code octave and refactor later? The math says don't hard-code; ergonomics may tempt you.
6. **Drift re-tuning granularity.** When tuning animates (MUSIC.md §4), do you rebuild the whole 280-entry table per tick, or interpolate cents continuously? The former is simpler and bounded; the latter is smoother but moves `log`/`pow`-ish work closer to the hot path.

## References

1. Milne, A., Sethares, W., Plamondon, J. — *Isomorphic Controllers and Dynamic Tuning: Invariant Fingering over a Tuning Continuum.* Computer Music Journal 31(4):15–32, 2007. DOI 10.1162/comj.2007.31.4.15. <https://oro.open.ac.uk/21503/>
2. Sethares, W. et al. — *Invariance of Controller Fingerings across a Continuum of Tunings* (companion PDF). <https://sethares.engr.wisc.edu/paperspdf/InvariantFingering.pdf>
3. *Dynamic tonality* — Wikipedia (syntonic temperament, 81/80, 686–720 ¢ valid range). <https://en.wikipedia.org/wiki/Dynamic_tonality>
4. *Isomorphic keyboard* — Wikipedia (Wicki-Hayden optimality; layout smallest-interval pairs). <https://en.wikipedia.org/wiki/Isomorphic_keyboard>
5. *Harmonic table note layout* — Wikipedia (axes: fifth vertical, major third / minor third diagonals; Tonnetz equivalence by shear). <https://en.wikipedia.org/wiki/Harmonic_table_note_layout>
6. C-Thru Music — Harmonic Table layout reference. <https://www.c-thru-music.com/cgi/?page=layout>
7. *Generalized keyboard* — Wikipedia (Bosanquet: fifth-chain generation, pitch→lateral, generator-count→vertical, octave rows). <https://en.wikipedia.org/wiki/Generalized_keyboard>
8. Lumatone — *Play Modes* (Classic / Melodic = Wicki-Hayden / Harmonic mode descriptions). <https://www.lumatone.io/playmodes>
9. *31edo* — Xenharmonic Wiki (step 38.71 ¢, fifth = 18 steps = 696.77 ¢, meantone). <https://en.xen.wiki/w/31edo>
10. *Lumatone mapping for 31edo* — Xenharmonic Wiki (Bosanquet preset for 31-EDO on the Lumatone). <https://en.xen.wiki/w/Lumatone_mapping_for_31edo>
