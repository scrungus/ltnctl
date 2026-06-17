# MIDI Protocol Choice — 1.0 poly-AT vs MIDI 2.0 per-note vs MPE

> **Status:** complete
> **Class:** DECISION-SUPPORT
> **Build phase:** A foundational
> **Priority:** P1 (gap)
> **Depends on:** [research/lumatone-midi-input.md](lumatone-midi-input.md), [research/event-graph-arch.md](event-graph-arch.md)
> **Blocked on:** none

## TL;DR

- **The input-side decision is effectively forced: MIDI 1.0 Polyphonic Key Pressure.** The Lumatone emits 7-bit poly-AT over MIDI 1.0 today; its firmware does not yet speak MIDI 2.0/UMP ("we plan to offer MIDI 2.0 the moment we're able"), and `midir` is a MIDI 1.0 byte-stream library with no UMP path. There is no MIDI 2.0 input to choose in 2026.
- **Poly-AT is not just the default — it's the *right model* for the dumb-surface architecture.** Polyphonic Key Pressure is addressed by `(channel, note)`, which is *exactly* the raw-layout position address lumactl already uses. Per-key pressure falls out for free, with zero channel juggling.
- **MPE is the wrong model here and actively conflicts.** MPE *consumes* the channel space as a dynamic per-note expression carrier (channel rotation, master/member zones). lumactl uses channels as a *static position address*. The two meanings of "channel" are mutually exclusive — adopting MPE would throw away the addressing scheme.
- **MIDI 2.0 per-note controllers are technically superior (32-bit, per-note pitch/timbre) but irrelevant to *this* input** until Lumatone ships UMP. Keep it as a future, non-breaking upgrade path.
- **Tuning is out-of-band (MTS-ESP), so none of these protocols' per-note *pitch* features matter for lumactl's output.** The protocol question reduces to: how do we represent *pressure* (and other continuous streams), not pitch.
- **Implication handed to the hand-coded `HexEvent`:** ingest is hardware-capped at 7-bit, but do **not** bake 7-bit into the event — widen/normalize pressure at ingest so internal shaping and the OSC rib aren't double-quantized. (Decision left to Tyler below.)

---

## 1. The requirement, and how each protocol collides with the address scheme

lumactl treats the Lumatone as a **raw 280-key position sensor**. The board is configured once over SysEx so each key reports a unique `(note, channel)` encoding *position only* — `key_index = (channel − 1) × 128 + note`. 280 keys exceed 128 notes/channel, so this consumes **3 channels minimum** (⌈280 ⁄ 128⌉ = 3; you may spread across more for tidy blocks). **Channels here mean "which key," not "which timbre."**

On top of that static address, every key can emit a *continuous per-key pressure stream* (poly aftertouch — rare, expensive hardware; see `MUSIC.md` §1). The protocol question is: **what MIDI representation carries that pressure stream, given that we have already spent the channel field on addressing?**

This framing is the whole decision. A protocol that *also* wants to own the channel field (MPE) is fighting lumactl for the same bits. A protocol whose pressure message is addressed by `(channel, note)` (MIDI 1.0 poly-AT) composes for free. A protocol not yet reachable from the hardware (MIDI 2.0) is a non-option for input regardless of merit.

---

## 2. MIDI 1.0 Polyphonic Key Pressure

**Wire format.** A 3-byte Channel Voice message: status `0xAn` (n = channel 0–15), data1 = note number (0–127), data2 = pressure (0–127). Distinct from Channel Pressure (`0xDn`), which is *one* value for the whole channel. [1][2]

**Addressing.** Pressure is addressed by `(channel, note)` — the *same tuple* lumactl uses for position. A held key at `(channel c, note k)` streams `0xAn=c, k, pressure`. lumactl's ingest decode `(note, channel) → key → (q, r)` (DELEGATABLE; see [research/lumatone-midi-input.md](lumatone-midi-input.md)) handles a poly-AT sample with the *same* lookup it uses for note-on. No special case, no channel allocation table, no rotation.

**Resolution.** 7-bit → 128 steps, ~0.79% each. For pressure→filter-cutoff this is coarse enough to produce audible "zipper" stepping if mapped raw. But note: this is a **hardware ceiling**, not a protocol choice — the Lumatone transmits 7-bit poly-AT and nothing finer is available over MIDI 1.0. No alternative *input* protocol recovers resolution the board never sent.

**Channel semantics.** Poly-AT leaves the channel field meaning whatever you already decided it means. That neutrality is precisely why it fits the dumb-surface model: the board is a sensor, the message is `(where, how-hard)`, and lumactl owns interpretation.

**Downstream caveat (does not bite us).** Many synths historically ignore poly-AT. Irrelevant here: lumactl is the broker. The pressure becomes a `HexEvent`, and lumactl re-emits it however each target wants — to Serum as poly-AT/CC/mod, to TouchDesigner as a full-resolution OSC float, to LEDs as brightness. The input protocol does not constrain the output protocol.

---

## 3. MPE (MIDI Polyphonic Expression)

**Model.** MPE (MMA/AMEI RP, v1.0, 2018) achieves per-note control *within MIDI 1.0* by **giving each sounding note its own channel for its lifetime**. The channel space is split into **Zones**: a *Lower Zone* = Master Channel 1 + Member Channels rising from 2; an *Upper Zone* = Master Channel 16 + Members falling from 15. One zone can claim up to **15 Member Channels**. Zones are configured via the MPE Configuration RPN (RPN 0x06). [3][4]

**Per-note expression.** On a Member Channel, a note carries three dimensions: **Pitch Bend** (left/right; default range **±48 semitones** per-note, vs ±2 on the Master), **CC #74** (timbre, front/back), and **Channel Pressure** (finger pressure). Notably, **MPE sends per-note pressure as *Channel* Pressure on the member channel — Polyphonic Key Pressure is permitted only on the Master Channel, not on Member Channels.** [3][4]

**Why it conflicts with lumactl.** MPE's entire premise is that **the channel encodes "which note's expression this is," dynamically allocated by voice rotation.** lumactl's premise is that **the channel encodes "which physical key," statically.** These are the same 4 bits asked to mean two incompatible things:

- MPE would need to *rotate* notes across member channels — destroying the fixed `(channel, note) → position` map that the raw layout exists to provide.
- One MPE zone eats nearly the whole 16-channel space for *one* timbre, leaving no room to address 280 distinct positions.
- Per-note pressure arriving as **Channel Pressure** means pressure is no longer addressed by `(channel, note)` but by "whichever note currently owns this channel" — exactly the indirection the dumb-surface design removes.

MPE is excellent for *its* problem (an expressive surface driving an MPE-aware synth directly). lumactl is deliberately not that: it is a transform broker that owns musical meaning in software. MPE on the **input** side would be a category error. (MPE could in principle resurface as one possible *output* encoding to a non-MTS-ESP, MPE-aware synth — but the README's chosen output path is MTS-ESP, with a pitch-bend-per-channel fallback, so even there it is not on the critical path.)

---

## 4. MIDI 2.0 / Universal MIDI Packet (UMP)

**What it offers.** UMP carries Channel Voice messages with vastly more resolution and genuine per-note addressing *without* spending channels:

- **Per-Note Registered Controllers (256) and Per-Note Assignable Controllers (256)**, plus **Per-Note Pitch Bend** and a **32-bit Poly Pressure** — all keyed by note number on a single channel. [5][6]
- **Per-Note Pitch Bend** is a 32-bit bipolar value centered at `0x80000000`. [6]
- A Note On can carry a **Pitch 7.9 attribute**: 16-bit fixed point (7 bits semitone + 9 bits fraction ≈ 1/512 semitone ≈ 0.195¢) for direct microtonal pitch. [5]

In principle this is the *ideal* per-key-pressure carrier: 32-bit pressure, per-note, no channel contention — it would dissolve the resolution ceiling and even offer a second pitch path.

**The 2026 reality (why it's not the input):**

- **The Lumatone does not emit UMP yet.** Manual 1.21, Appendix B ("Midi 2.0 and Other Approaches") states only intent: *"Midi 2.0 is also bringing many new opportunities… and we plan to offer MIDI 2.0 for Lumatone the moment we're able."* No firmware date. [7]
- **`midir` is MIDI 1.0 byte-stream only** — no UMP type, no MIDI 2.0 mention; its own roadmap note is merely that a higher-level *MIDI 1.0* message API "might be added." Adopting UMP input would mean leaving the project's chosen MIDI crate. [8]
- **OS support has arrived but the *device* end hasn't.** macOS CoreMIDI has carried the UMP/MIDI 2.0 API since macOS 11 (Big Sur, 2020); Windows MIDI Services reached **general availability in Feb 2026** (Win 11 24H2/25H2); Linux has ALSA UMP (kernel 6.5+, refined through 6.12) and PipeWire UMP transport. But host/DAW workflows still lag, and — decisively — **a MIDI 2.0-capable OS cannot manufacture UMP from a MIDI 1.0 controller.** The bottleneck is the Lumatone, not the platform. [9][10][11]

**Verdict for input:** a future, non-breaking upgrade. Worth designing *toward* (don't hard-code 7-bit assumptions), but not a 2026 option.

---

## 5. Recommendation, and what it hands the hand-coded `HexEvent`

### Recommendation

**Input: MIDI 1.0 Polyphonic Key Pressure.** It is the only protocol the hardware speaks, *and* it is the architecturally correct one — its `(channel, note)` addressing is the raw-layout position address, so per-key pressure composes for free. MPE is rejected: it fights lumactl for the channel field. MIDI 2.0 is parked as a future upgrade, gated on Lumatone firmware, not on lumactl.

**Output is decoupled.** Tuning rides MTS-ESP out-of-band (see [research/event-graph-arch.md](event-graph-arch.md) for where the encode sits on the spine), so no per-note *pitch* protocol is needed downstream. Pressure is re-emitted per-target by the ribs. The input choice imposes nothing on output.

### Implications the protocol analysis *hands to* `HexEvent` (Tyler decides; this doc does not define the type)

| Concern | What the protocol analysis establishes | The decision left to Tyler |
|---|---|---|
| **Pressure field resolution** | Ingest is hardware-capped at **7-bit**. But the OSC→TD rib wants continuous float (`README.md`), and internal curve-shaping double-quantizes if the event stores 7-bit. | Whether to widen/normalize pressure at ingest (e.g. a wider int or a 0..1 float) so the event is **resolution-agnostic** — which also makes a future MIDI 2.0 32-bit input non-breaking. The analysis *recommends* widening; the representation is his. |
| **Coords at ingest vs later** | The channel field carries **no expression meaning** — it is pure position. So `(note, channel) → (q, r)` is a lossless, side-effect-free lookup safe to do at ingest. (Contrast MPE, where channel is dynamic and you could *not* resolve position early.) | Whether to resolve `(q, r)` at ingest or carry an id and resolve in the tuning node. The protocol removes the *obstacle* to early resolution; the latency/ownership tradeoff is his (`README.md` flags this as an open `HexEvent` tension). |
| **Event "kind"** | Poly-AT is a **continuous stream** addressed identically to note-on; it is "a timestamped sample of what a key is doing," not a note. | How to model kinds (enum variant vs `kind` field) and how to stream aftertouch samples **without per-sample allocation** on the spine. His call. |
| **Source / protocol tag** | Input is single-source MIDI 1.0 today; plausible future inputs are a UMP path and the OSC state back-channel. | Whether to carry a `source`/protocol tag now so downstream stays protocol-agnostic, or defer until a second input exists. The analysis says the *need* is real but not yet urgent. |

---

## Open questions for Tyler

- **Pressure representation:** normalize to a float `0..1`, or keep an integer wider than 7-bit (e.g. fixed-point) for determinism on the spine? (Both keep you MIDI-2.0-ready; they differ in arithmetic discipline on the hot path.)
- **Where pressure smoothing lives:** 7-bit stepping wants a slew/interpolation somewhere. Ingest-side (so every rib benefits) vs per-node (so each target chooses)? This is a node-graph placement question, not a protocol one.
- **Coordinate resolution timing:** resolve `(q,r)` at ingest (cheap, but bakes board geometry into the event) vs carry id and resolve in the tuning node (keeps the event geometry-free). The protocol permits either; pick on latency/coupling grounds.
- **Do you want an MPE *output* fallback at all,** beside the pitch-bend-per-channel fallback already planned, for MPE-aware synths — or is MTS-ESP + simple pitch-bend enough forever?
- **MIDI 2.0 trigger:** what concretely makes you revisit input — Lumatone firmware shipping UMP, or a `midir` successor (e.g. a UMP-capable crate) landing first?

## References

1. RecordingBlogs — *MIDI Key Pressure message* (status `0xA0`–`0xAF`, note + pressure data bytes). https://www.recordingblogs.com/wiki/midi-key-pressure-message
2. MIDI Association — *About MIDI Part 3: MIDI Messages* (Channel Voice message set incl. Poly Key Pressure vs Channel Pressure). https://midi.org/about-midi-part-3midi-messages
3. MMA/AMEI — *MIDI Polyphonic Expression (MPE) Specification v1.0*, March 2018 (zones, master/member channels, ±48 vs ±2 semitone bend defaults, Channel Pressure for per-note pressure, poly key pressure only on master, CC74). https://d30pueezughrda.cloudfront.net/campaigns/mpe/mpespec.pdf
4. JUCE — *Tutorial: Understanding MPE zones* (lower/upper zone channel assignment, member-channel per-note messages). https://juce.com/tutorials/tutorial_mpe_zones/
5. AMEI/MMA — *Universal MIDI Packet (UMP) Format and MIDI 2.0 Protocol, v1.0* (per-note registered/assignable controllers ×256, Note On Pitch 7.9 attribute). https://amei.or.jp/midistandardcommittee/MIDI2.0/MIDI2.0-DOCS/M2-104-UM_v1-0_UMP_and_MIDI_2-0_Protocol_Specification.pdf
6. MIDI Association — *Per-Note Pitch Bend / 32-bit controller resolution* (per-note pitch bend bipolar, centered `0x80000000`). https://midi.org/midi/forum/4811-midi-2-0-protocol-control-change
7. Lumatone — *Manual 1.21*, Appendix B "Microtonal Compatibility / Midi 2.0 and Other Approaches" + Ch.2 polyphonic aftertouch description. (`research/Lumatone+Manual+1.21.pdf`)
8. Boddlnagg — *midir* (Rust realtime MIDI; MIDI 1.0 byte-stream, no UMP). https://github.com/Boddlnagg/midir
9. MIDI Association — *The State of MIDI 2.0… Update Feb 2026* (USB/UDP transports adopted; tooling vs OS-support framing). https://midi.org/the-state-of-midi-2-0-high-resolution-performance-and-the-rise-of-profiles-update-feb-2026
10. Microsoft / Windows Experience Blog — *Windows MIDI Services GA*, Feb 2026 (Win 11 24H2/25H2; high-res, per-note articulation). https://blogs.windows.com/windowsexperience/2026/02/17/making-music-with-midi-just-got-a-real-boost-in-windows-11/
11. The Linux Kernel documentation — *MIDI 2.0 on Linux* (ALSA UMP sequencer, USB MIDI 2.0). https://docs.kernel.org/sound/designs/midi-2.0.html
