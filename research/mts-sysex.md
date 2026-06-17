# MIDI Tuning Standard SysEx (1992) + Pitch-Bend Fallback

> **Status:** complete
> **Class:** TUTORING+REFERENCE
> **Build phase:** C later-features
> **Priority:** core #3
> **Depends on:** [research/mts-esp.md](mts-esp.md), [research/iso-lattice-math.md](iso-lattice-math.md)
> **Blocked on:** none

## TL;DR
- **MTS SysEx (MMA, 1992; Rich & Scholz)** is the *out-of-band* way to retune a synth: you send a message that says "MIDI note `kk` now means frequency `f`," then play ordinary notes. It is the direct ancestor of MTS-ESP — same idea (note number → frequency table), but MTS-ESP replaces the slow, device-specific SysEx push with a shared-memory broadcast.
- Everything rides on **Universal SysEx framing**: `F0 7E` = non-real-time, `F0 7F` = real-time, then a device ID, **sub-ID#1 = `08`** (= "MIDI Tuning Standard"), a **sub-ID#2** that names the exact message, payload, and `F7`.
- The load-bearing math is one **3-byte frequency word**: `[xx yy zz]` = *(nearest 12-TET semitone at or below f)* + a *14-bit fraction of 100 cents*. Resolution = **100 / 2¹⁴ ≈ 0.0061 cents**. Worked both directions below.
- **Bulk Tuning Dump** = all 128 notes + 16-char name + checksum (the "set a whole table" message). **Single Note Tuning Change** = retune *N* named notes, and the real-time form (`7F 08 02`) can bend notes *while held*. **Scale/Octave Tuning** = a cheap 12-value-per-octave shortcut for synths with only one user scale.
- **Pitch-bend-per-channel** is the universal fallback for synths that understand *none* of the above: one note per channel, one pitch-bend per channel → an arbitrary microtonal pitch, capped at **16 (realistically 15) simultaneous distinct pitches**. This is the "works against any synth" baseline in `CLAUDE.md`.

This is a **reference + tutorial** doc. Per the guardrail it teaches the byte layout and the encoding math with worked numbers, but it does **not** write a SysEx constructor/parser or the pitch-bend voice-routing logic — those are yours.

---

## 1. Universal SysEx framing

Every tuning message is a *Universal System Exclusive* message — a block the MMA reserved so non-manufacturer-specific features (tuning, MMC, sample dump, GM-on) have a home. The skeleton:

```
F0  <ID>  <device ID>  <sub-ID#1>  <sub-ID#2>  ...payload...  F7
```

| Field | Value(s) | Meaning |
|---|---|---|
| `F0` | `0xF0` | Start of SysEx |
| `<ID>` | `0x7E` or `0x7F` | **`7E` = Universal Non-Real-Time**, **`7F` = Universal Real-Time** (these sit where a manufacturer ID would normally go) |
| `<device ID>` | `0x00`–`0x7F` | Target device's SysEx channel; **`0x7F` = "all devices" (broadcast)** |
| `<sub-ID#1>` | `0x08` | **MIDI Tuning Standard** (the whole family lives under this one byte) |
| `<sub-ID#2>` | see §below | which tuning message this is |
| `F7` | `0xF7` | End of SysEx |

**`7E` vs `7F` is semantic, not cosmetic.** Non-real-time (`7E`) means "load this into a memory slot for later" — a dump you store and then *select*. Real-time (`7F`) means "apply this *now*, to sounding and future notes" — the only kind that can microtune a note already ringing. Same sub-ID#2 under `7E` vs `7F` is a *different message* (e.g. a Scale/Octave message is "store it" under `7E` and "do it live" under `7F`).

All payload bytes are 7-bit (`0x00`–`0x7F`); bit 7 is reserved to mark status bytes, so any value ≥128 has to be split across bytes. That single constraint is *why* a 14-bit fraction is shipped as two bytes, and why there is a checksum mask (§2).

### The sub-ID#2 map

The **1992 core** defined only three messages: Bulk Dump Request, Bulk Dump (reply), and the real-time Single Note Tuning Change. The bank, key-based, and scale/octave messages are **later addenda** (CA-019/020/021, RP-020, late 1990s) folded into the "MIDI Tuning (Updated Specification)." Consolidated:

| ID | sub-ID#2 | Message | Notes |
|---|---|---|---|
| `7E` | `00` | Bulk Tuning Dump **Request** | "send me program *tt*" |
| `7E` | `01` | **Bulk Tuning Dump** (reply) | full 128-note table + name + checksum — §2 |
| `7E` | `03` | Bulk Dump Request (with bank) | adds a bank-select byte |
| `7E` | `04` | Key-Based Tuning Dump | bank + program + 128 notes |
| `7E` | `05` | Scale/Octave Tuning Dump, 1-byte | stored octave scale |
| `7E` | `06` | Scale/Octave Tuning Dump, 2-byte | stored octave scale, hi-res |
| `7E` | `07` | Single Note Tuning Change (with bank) | non-real-time variant |
| `7E` | `08` / `09` | Scale/Octave Tuning, 1-/2-byte (store) | §5 |
| `7F` | `02` | **Single Note Tuning Change** (real-time) | §3 — the 1992 live retune |
| `7F` | `07` | Single Note Tuning Change w/ bank (RT) | adds bank byte |
| `7F` | `08` / `09` | **Scale/Octave Tuning, 1-/2-byte (live)** | §5 |

(Confirm the exact set your *target* device implements; coverage is famously spotty — most hardware does Bulk Dump + maybe real-time Single Note, and that's it.)

---

## 2. Bulk Tuning Dump (non-real-time, `7E … 08 01`)

The "set the entire 128-note table at once" message. Layout:

```
F0  7E  <device ID>  08  01  tt  <16 name bytes>  <freq[0]> <freq[1]> ... <freq[127]>  cs  F7
        \____________________/    \____ASCII____/  \________ 128 × 3 bytes = 384 ________/
```

| Field | Bytes | Meaning |
|---|---|---|
| `tt` | 1 | tuning **program number** 0–127 (which slot this table loads into) |
| name | 16 | tuning name, ASCII, space-padded (note: *16*, not 7 — some web write-ups mis-state this) |
| freq[n] | 128 × 3 | the 3-byte frequency word (§4) for MIDI note *n*, n = 0…127 |
| `cs` | 1 | checksum |

Total payload is fixed: `5 + 16 + 384 + 1` = 406 bytes between `F0` and `F7`. Every one of the 128 notes must be present (it is a *full* table); the reserved word **`7F 7F 7F` = "no change / undefined"** for a note left at its existing tuning.

**Checksum.** XOR every byte from the ID through the last frequency byte — i.e. `7E`, device ID, `08`, `01`, `tt`, the 16 name bytes, and all 384 frequency bytes — then `& 0x7F` so the result is a legal 7-bit data byte. The `F0`, the checksum itself, and `F7` are excluded. (Sources differ slightly on whether the `7E` ID byte is included; the MMA definition includes it. If a device rejects your dump, that off-by-one in the XOR range is the first thing to check.)

The pairing: `7E … 08 00 tt F7` is the **request** ("dump me program *tt*"); the device answers with the `01` reply above. lumactl as a *sender* never needs the request — it pushes tables, it doesn't ask for them.

---

## 3. Single Note Tuning Change (real-time `7F … 08 02`)

Retune a *subset* of notes without re-sending 128 entries — and, in the real-time form, **bend notes that are currently sounding**. This is the 1992 spec's live-performance message.

```
F0  7F  <device ID>  08  02  tt  ll  [kk xx yy zz] [kk xx yy zz] ...  F7
                                 |   \___ one change, repeated ll times ___/
                                 ll = number of changes (1–127)
```

| Field | Bytes | Meaning |
|---|---|---|
| `tt` | 1 | tuning program being edited |
| `ll` | 1 | **number of note changes** that follow (1–127) |
| `kk` | 1 | MIDI key number to retune (0–127) |
| `xx yy zz` | 3 | the new frequency for that key (§4); `7F 7F 7F` = "no change" |

So one message carries `ll` independent `[kk xx yy zz]` records. The **non-real-time** sibling (`7E … 08 07`) inserts a bank byte and means "store these edits"; the real-time `02` means "apply now," which is how a master can *glide* a held note by repeatedly resending its `[kk xx yy zz]` with a moving frequency.

**Why this matters for lumactl's hot path:** the real-time Single Note Change is the closest MTS-SysEx analogue to per-note attack microtuning, but it has the same cross-process ordering hazard noted for MTS-ESP table writes in [research/mts-esp.md](mts-esp.md) §6 — the retune and the note-on are *separate* events, and a synth may apply them in either order. For sample-accurate per-note pitch, the pitch-bend fallback (§7), which carries pitch *with* the note, is more reliable.

---

## 4. The 3-byte frequency word — the encoding math

This is the one piece of arithmetic worth fully internalising, because both MTS SysEx and the human-readable side of MTS-ESP speak it.

A frequency `f` (Hz) is encoded relative to the **12-TET grid anchored at A4 = note 69 = 440 Hz**. Define the *fractional MIDI note value*:

```
        v(f) = 69 + 12 · log2(f / 440)        ← a real number, e.g. 63.8631
```

Then split `v` into an integer semitone and a 14-bit fraction-of-a-semitone:

```
  xx = floor(v)                     ← byte 1: nearest semitone at or BELOW f  (0–127)
  frac = v − xx                     ← in [0, 1) semitones  (= [0, 100) cents)
  F14 = round(frac × 2^14)          ← 14-bit fraction, 0 … 16383
  yy = F14 >> 7                     ← byte 2: high 7 bits
  zz = F14 & 0x7F                   ← byte 3: low 7 bits
```

Decoding is the exact inverse:

```
  F14 = (yy << 7) | zz
  v   = xx + F14 / 2^14
  f   = 440 · 2^((v − 69) / 12)
```

**Resolution.** One step of `F14` = `100 / 2^14` = **0.0061035 cents**. Across the octave that is 12 × 16384 = **196 608 equal divisions** — far finer than any human or synth oscillator cares about, so MTS pitch error is effectively just your own rounding.

> **Off-by-one warning (16384 vs 16383).** The clean definition divides 100 cents into `2^14 = 16384` steps (so a full semitone would be `F14 = 16384`, which instead increments `xx`). Some encoders (e.g. the SuperCollider/technogems example) scale by `2^14 − 1 = 16383` instead, which shifts the top of the range by one LSB. The difference is ~0.006 cents — inaudible — but it means two "correct" encoders can emit byte triples differing by 1 in `zz`. Pick 16384 (the textbook form) and don't lose sleep over matching a particular tool bit-for-bit.

### Worked example — Hz → bytes (a just major third above middle C)

Target: a **5/4 just major third** above middle C (261.6256 Hz). f = 261.6256 × 5/4 = **327.0320 Hz**.

1. `v = 69 + 12·log2(327.0320 / 440) = 63.86314`  (a JI M3 is 386.31 cents = 3.8631 semitones above C = note 60).
2. `xx = floor(63.86314) = 63` → `0x3F`.
3. `frac = 0.86314` semitones (= 86.314 cents above note 63).
4. `F14 = round(0.86314 × 16384) = 14142`.
5. `yy = 14142 >> 7 = 110` → `0x6E`; `zz = 14142 & 0x7F = 62` → `0x3E`.

**Result: `3F 6E 3E`.** Decoding it back: `F14 = (110<<7)|62 = 14142`; `v = 63 + 14142/16384 = 63.86316`; `f = 440·2^((63.86316−69)/12) = 327.0324 Hz` — an error of **0.0004 Hz ≈ 0.002 cents**, i.e. within one quantisation step. (Verified numerically.)

A second sanity check: middle C itself (261.6256 Hz) → `v = 60.000`, `xx = 60 = 0x3C`, `F14 = 0` → **`3C 00 00`**; and A440 → `v = 69.000` → **`45 00 00`**. Exact 12-TET notes always land on `xx 00 00`.

For lumactl this is exactly the bridge from [research/iso-lattice-math.md](iso-lattice-math.md): the lattice produces a pitch in cents (or Hz); `v(f)` turns that into the 3-byte word, with `xx` being the integer semitone and `(yy,zz)` the fractional remainder.

---

## 5. Scale/Octave tuning messages (1-byte and 2-byte forms)

Many cheap synths expose only **one 12-note user scale that repeats every octave**. The Scale/Octave messages target exactly that: instead of 128 arbitrary frequencies, you send **12 cent-offsets**, one per pitch class (C, C♯, D … B), applied identically in every octave. There is no name and no program — instead a **channel bitmask** says which MIDI channels the scale applies to.

Real-time forms: `F0 7F <dev> 08 08 …` (1-byte) and `… 08 09 …` (2-byte). Both begin with **3 channel-mask bytes** (7 bits each → 16 usable channel bits), then the 12 tuning values:

```
F0  7F  <dev>  08  08  bb1 bb2 bb3   d0 d1 d2 ... d11   F7     (1-byte form)
F0  7F  <dev>  08  09  bb1 bb2 bb3   D0 D0' ... D11 D11' F7     (2-byte form)
```

**Channel mask** (each set bit = "apply to this channel"):

| Byte | Bits used | MIDI channels |
|---|---|---|
| `bb1` | bits 1–0 | channels 16, 15 |
| `bb2` | bits 6–0 | channels 14 … 8 |
| `bb3` | bits 6–0 | channels 7 … 1 |

**1-byte form data** `d0…d11`: one byte per pitch class, value 0–127 in **1-cent steps**, where `0x40` (64) = 0 cents → range **−64 … +63 cents**. Coarse but tiny.

**2-byte form data** `D D'` per pitch class: a 14-bit value (MSB then LSB), where **`0x2000` (i.e. bytes `40 00`) = 0 cents**, `0x0000` = −100 cents, `0x3FFF` ≈ +100 cents → range **±100 cents** at resolution `200 / 2^14 ≈ 0.0122 cents`. (Note this is *twice* the bulk-dump LSB size because the field spans 200 cents, not 100.)

**Hard limitation for lumactl:** Scale/Octave tuning is **octave-periodic and only 12 classes wide**. It cannot express an isomorphic lattice whose pitches don't fold into 12 per-octave classes (any EDO ≠ 12, any non-octave period, any JI comma drift). It is useful only as a degenerate fallback for a 12-note subset; the **Bulk Dump** (128 arbitrary frequencies) or **MTS-ESP** (128/channel, re-pushable) are the only MTS routes that can carry a general Lumatone tuning. Don't design around Scale/Octave.

---

## 6. How MTS-ESP extends (not replaces) this

MTS-ESP keeps the *mental model* of MTS SysEx and discards the *transport*. See [research/mts-esp.md](mts-esp.md) for the full API; the mapping:

| MTS SysEx (1992) | MTS-ESP (ODDSound) | What changed |
|---|---|---|
| 128-note **Bulk Tuning Dump** | `MTS_SetNoteTunings(double[128])` | A C call writing a shared-memory table instead of a 406-byte SysEx blob; no checksum, no 7-bit packing, full `double` Hz precision (no 0.006-cent quantisation). |
| **Single Note Tuning Change** | `MTS_SetNoteTuning(freq, note)` | One-cell patch; same "retune one note" idea, but in-process. |
| per-channel scope | `MTS_SetMultiChannel…` | Per-channel 128-note tables — the same "channel as table selector" idea, formalised (the >128-key path for the Lumatone). |
| device-specific dump request | master/client registration | No polling; clients *continuously* read `MTS_NoteToFrequency`, so a table change bends held notes for free. |
| classic MTS SysEx still accepted | `MTS_ParseMIDIData(client, …)` | An MTS-ESP client can *also* be tuned by raw MTS SysEx — the bridge between the two worlds. |

So MTS SysEx is not dead weight: it's the **interop floor**. Any synth that predates MTS-ESP but understands MTS SysEx (and `MTS_ParseMIDIData` shows ODDSound clients still parse it) can be reached with the byte format above. MTS-ESP is the preferred path *when the synth is a client*; MTS SysEx is the path when it merely speaks MIDI tuning; pitch-bend (§7) is the path when it speaks neither.

---

## 7. Pitch-bend-per-channel fallback

The universal floor. **Every** synth ever made understands note-on and pitch-bend, so this path "just works" against a synth that supports neither MTS-ESP nor MTS SysEx. This is the baseline path flagged DELEGATABLE in `CLAUDE.md` and is the modern **MPE** idea (MPE is just this pattern standardised, with channel 1 reserved as a global "master" channel and notes spread across 2–16).

**The mechanism.** A pitch-bend message is per-channel and 14-bit: `En ll mm` where `n` = channel, `(mm<<7)|ll` is the bend value, **`0x2000` (8192) = no bend (center)**. The synth maps that to ± a configurable *pitch-bend range* (set once per channel via RPN 0: `Bn 65 00 / 64 00 / 06 <semitones>`; default ±2 semitones). To place one note at an arbitrary microtonal frequency:

1. Pick a **carrier MIDI note** near the target (e.g. the nearest 12-TET semitone, `round(v(f))`).
2. Compute the residual offset in semitones: `δ = v(f) − carrier`.
3. Convert to a bend value: `bend = 8192 + round( (δ / range_semitones) × 8192 )`, clamped to 0…16383.
4. Send the **bend first, then the note-on**, both on a channel dedicated to that voice.

Sending the bend *before* the note-on matters: if the note sounds at the carrier pitch and *then* bends, you get an audible glissando on the attack. Bend-then-note starts it in tune.

**Resolution / range trade.** With ±2 semitones, 8192 units span 200 cents → **0.0244 cents/unit** — plenty. Widen the range (e.g. ±48 for full-keyboard bends) and resolution coarsens proportionally; ±2 is the sweet spot for microtuning, but the carrier must then be within 2 semitones of the target (true if you pick the nearest semitone).

**The polyphony ceiling — the catch.** Because pitch-bend is *per channel*, and each simultaneously sounding note needs its *own* bend, **you get at most 16 distinct simultaneous pitches** (15 under MPE, which reserves channel 1). Two keys that happen to share a pitch can share a channel; two distinct pitches cannot. For the Lumatone's 280 keys this is fine for *played* polyphony (you don't hold 280 keys), but it is a hard wall for anything that wants many independent voices at once. It is the opposite trade from MTS-ESP/Bulk-Dump (which tune *all* 128/280 note numbers up front but can't retune two voices on the same note number independently).

**When lumactl would use it.**
- Against a plain synth with **no MTS-ESP and no MTS SysEx** — the only universal microtuning route.
- As a **baseline to develop and latency-test the spine** before the MTS-ESP path matures (`CLAUDE.md`), since it needs no `libMTS`, no shared memory, just MIDI out.
- When you need **sample-accurate per-note attack pitch**: bend+note is one ordered MIDI burst on one channel, with none of the cross-process ordering hazard of an out-of-band table write ([research/mts-esp.md](mts-esp.md) §6).

The hard part here is **voice allocation** — assigning each new note to a free channel and recycling channels on note-off (a round-robin or free-list voice allocator, exactly the MPE problem). Per the guardrail, this doc deliberately does not write that allocator or the bend-encoding routine; it gives you the math and the constraints so you can.

---

## Open questions for Tyler
- **Which fallback is "the" fallback?** MTS Bulk Dump (tunes all note numbers, 16-voice-on-same-note limit irrelevant, but octave-/table-static and out-of-band) vs pitch-bend-per-channel (per-note accurate, 16-pitch ceiling)? They fail in opposite directions — pick per *use case* (sustained drone pad → Bulk Dump; expressive lead → pitch-bend).
- **Pitch-bend range choice:** fix ±2 semitones with nearest-semitone carriers (best resolution), or a wider range to reduce carrier bookkeeping? Decides the bend LSB precision.
- **Channel budget under pitch-bend:** how many simultaneous distinct pitches does the music actually demand (`MUSIC.md`)? If ≤15, pitch-bend is viable as a *primary* path, not just a fallback.
- **Do you even need MTS SysEx at all,** or is MTS-ESP (clients) + pitch-bend (everything else) a complete two-path cover, leaving MTS SysEx as documentation-only? Bulk Dump matters only for a synth that does MTS SysEx but not MTS-ESP — enumerate whether any target synth is in that gap.
- **16384 vs 16383 fraction scaling** — pick one convention project-wide so encode/decode round-trips are exact internally (irrelevant to audio, relevant to tests).

## References
1. *MIDI Tuning (Updated Specification)* — MIDI Manufacturers Association (incorporates the 1992 standard + CA-019/020/021, RP-020). https://midi.org/midi-tuning-updated-specification
2. "MIDI tuning standard" — Wikipedia (frequency formula, resolution = 100/2¹⁴ cents, message overview). https://en.wikipedia.org/wiki/MIDI_tuning_standard
3. "MICROTUNING AND ALTERNATIVE INTONATION SYSTEMS" — MIDI.org (Rich & Scholz, 1992 adoption; 0.0061-cent resolution). https://midi.org/microtuning-and-alternative-intonation-systems
4. Joseph Monzo, "MIDI Tuning" tutorial — Tonalsoft (frequency-encoding walkthrough; 196 608 divisions). http://www.tonalsoft.com/monzo/miditune/miditune.aspx
5. "Using the MIDI Tuning Specification (MTS) standard in SuperCollider" — TechnoGems (worked Bulk Dump bytes, checksum XOR rule, note-50→670 Hz = `4C 23 69` example showing the 16383 scaling). http://technogems.blogspot.com/2018/07/using-midi-tuning-specification-mts.html
6. `unremarkablegarden/scala2mts` — Scala-file → MTS 1.0 SysEx converter (base note / base freq conventions). https://github.com/unremarkablegarden/scala2mts
7. Scala — Huygens-Fokker Foundation (`.scl`/`.kbm` source tunings feeding MTS). https://www.huygens-fokker.org/scala/
8. MIDIUtil tuning docs (real-time single-note change API; "implementation is spotty" caveat). https://midiutil.readthedocs.io/en/1.1.3/tuning.html
9. MPE / pitch-bend-per-channel: MMA MIDI Polyphonic Expression spec (per-channel bend, channel-1-master, 14-bit bend, 0x2000 center). https://midi.org/midi-polyphonic-expression-mpe
10. Cross-references: [research/mts-esp.md](mts-esp.md), [research/iso-lattice-math.md](iso-lattice-math.md).
