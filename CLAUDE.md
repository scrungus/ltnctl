# CLAUDE.md — Agent guide for `lumactl`

> This file is read by an AI coding agent (Fable 5) working on this repo.
> Its single most important job is to tell you **what NOT to write**.

## What this project is

`lumactl` is a custom real-time middleware that sits between a Lumatone (280-key
isomorphic hex MIDI controller) and a stack of downstream targets (Serum via
MTS-ESP, TouchDesigner via OSC, the Lumatone's own LEDs via SysEx). It transforms
a stream of gestures into coordinated multi-modal output. Architecturally it is a
**gesture-transformation pipeline**: a serial, latency-critical *spine* with
parallel, independent *ribs* fanning off it. See `README.md` for the full
architecture and `MUSIC.md` for the creative intent.

## Board model: dumb surface, smart software

lumactl treats the Lumatone as a **raw 280-key position sensor with an RGB display**,
not as an instrument that knows its own tuning. The board is configured once — over
SysEx, on startup — with a **"raw layout"**: each key reports a unique
`(note, channel)` that encodes *position only*, no pitch or scale (280 keys exceed
the 128 notes per MIDI channel, so channels are used purely as an address extension,
e.g. `key_index = (channel − 1) × 128 + note`). **All** musical meaning — tuning,
zones, drift, consonance lighting — lives in lumactl. This is the single-source-of-
truth architecture; do **not** split musical logic between board firmware and lumactl.

Consequences that matter for what you build:
- lumactl talks to the board over **MIDI in + SysEx out**, *never through a `.ltn`
  file.* There is no `.ltn` parsing in this project.
- The board's input job is reduced to addressing; lumactl decodes
  `(note, channel) → hex → (q, r)` and owns everything after.
- The raw layout can be **generated and pushed by lumactl over SysEx on startup**, so
  the board is always in the state lumactl expects rather than trusting whatever was
  last loaded by the official Editor.

## Prime directive: this is an AI-OFF fluency project

The human (Tyler) is building this **by hand, deliberately**, as a low-latency /
systems-engineering fluency exercise (the skills map directly onto a trading hot
path: lock-free structures, deterministic latency, no allocation on the hot path).
The *point* is the struggle. If you write the hard parts for him, you destroy the
entire value of the project.

Therefore the codebase is divided into three zones. **Respect the zones.**

- **HAND-CODED** — Tyler writes this. You do not write it, scaffold it, or
  "helpfully" sketch an implementation. If asked to, decline and remind him this
  is in the AI-off zone.
- **DELEGATABLE** — your territory. Boilerplate, known-shape plumbing, individual
  leaf nodes/sinks *once the trait contract exists*.
- **RESEARCH / TUTORING** — produce reference docs, derivations, and explanations
  so Tyler implements from understanding. You teach; he types.

There is a hard time element: **a frontier model (Fable 5) is available until
22 June 2026.** Front-load the RESEARCH zone in that window — it is the highest-
leverage use of the model, because starting with a wrong mental model of a file
format or protocol is expensive. The hand-coding can happen any time after.

---

## ❌ HAND-CODED — do NOT write or pre-empt

These are the fluency core. They are also where the architecture lives, so getting
them right is the whole exercise.

1. **The core event type (`HexEvent`).** The normalized internal event that the
   entire pipeline speaks. This is *the* architectural decision; everything
   composes off it. Do not define it. (A rough intent-sketch exists in `README.md`
   labelled **NOT FOR THE AGENT** — it is for Tyler to refine, not for you to
   implement.)
2. **The `Node` and `Sink` trait definitions.** The plugin contract (`process` +
   `tick` for nodes, non-blocking `send` for sinks). Tyler defines these.
3. **The serial spine.** The data-dependent chain (tuning → MTS-ESP encode →
   MIDI out) running inline on one real-time thread. No allocation, no locks.
   This is the literal "trading hot path" rehearsal. Hands off.
4. **The lock-free ring-buffer handoff** from spine to ribs (SPSC, wait-free push
   on the spine side). This is the load-bearing concurrency primitive and the
   thing that makes "add a rib → spine p99 unchanged" true. Tyler writes it.
5. **The isomorphic-lattice retuning math.** Hex axial coords → pitch under an
   arbitrary EDO/JI tuning. Lattice + modular arithmetic. The discrete-math heart
   of the project. Do not implement the mapping. (You MAY tutor the math — see
   RESEARCH.)
6. **The latency measurement / tail-analysis harness.** Instrumenting
   event-to-output latency, building the distribution, attacking the jitter tail.
   This is the reasoning muscle *and* the blog post. Tyler builds it.

If a request would have you touching any of the above, stop and say so.

---

## ✅ DELEGATABLE — your territory

Fair game. Mostly known-shape work where the typing is friction, not learning.

- **MIDI I/O scaffolding** (`midir`): enumerate devices, open ports, parse
  standard MIDI messages (note on/off, poly-aftertouch, CC), the boring plumbing
  that feeds the spine. *You may build the ingest scaffolding; you may NOT build
  the spine it feeds.*
- **Raw-layout generator + startup SysEx push** — emit the minimal raw addressing
  layout (each key → a unique `(note, channel)` = position) and push it to the board
  over SysEx on startup. Mechanical once the SysEx command set is known (see
  RESEARCH). This is the *entire* remnant of what used to be "`.ltn` handling."
- **The `(note, channel) → hex → (q, r)` decode** at ingest — inverting the raw
  addressing convention. A formula plus a small fixed table, not a parser. (The
  *next* hop, hex → pitch via the lattice, is HAND-CODED — see above. Don't cross
  that line.)
- **Config layer, CLI args, logging, project skeleton, test harness scaffolding.**
  All friction, no fluency.
- **Individual rib sinks** — once the `Sink` trait is defined by Tyler. An OSC sink
  (`rosc`), a SysEx-LED sink, a recorder sink, an OBS sink are leaf implementations
  of a contract you didn't design. Fine to write.
- **Boilerplate leaf nodes** — once the `Node` trait exists: velocity/pressure
  curve shaping, transpose/capo, simple latch. Mechanical given the trait.
- **A reference pitch-bend-per-channel MIDI fallback** — a "just works against any
  synth" path Tyler can use as a baseline while the MTS-ESP path matures.

Rule of thumb: if it's *implementing a contract Tyler already designed* or *typing
out a known API*, it's yours. If it's *deciding the contract* or *the hot path*,
it's his.

---

## 🔬 RESEARCH / TUTORING — front-load before 22 June

Highest-leverage use of the frontier window. Produce reference docs and
derivations; do not produce the implementation.

1. **Lumatone SysEx command set.** The protocol lumactl *actually* uses to talk to
   the board: per-key RGB LED control (for the live feedback rib) and the config
   commands (set a key's channel/note/function) needed to write the raw layout on
   startup. Assemble the opcode/command reference into one doc. **This replaces the
   old `.ltn`-file research** — lumactl never parses `.ltn`; the board is driven over
   SysEx. (The `.ltn` *file* is at most a footnote: you could hand-author a raw
   layout in the official Editor once, but generating + pushing it over SysEx is
   cleaner and removes the file from the project entirely.)
2. **MTS-ESP API surface** (ODDSound) — master/client model, the shared-memory
   broadcast, how a master sets the active tuning. Serum is a confirmed client.
3. **MIDI Tuning Standard (MTS) SysEx format** — the older 1992 spec, for the
   fallback path and for understanding what MTS-ESP replaced.
4. **Isomorphic-lattice retuning math — tutorial grade.** Generators, periods,
   how Wicki-Hayden / Bosanquet / Harmonic-Table layouts sit on the hex grid, how
   axial coords map to pitch in an arbitrary EDO or JI tuning. **Teach the
   structure so Tyler implements from understanding.** Do not hand him the function.
5. **Rust real-time-audio discipline primer** — lock-free / wait-free patterns,
   the `rtrb` / `ringbuf` ecosystem, why allocation/locks/syscalls on the audio
   thread are forbidden, SPSC vs MPSC tradeoffs. Principles, not his ring buffer.
6. **Event-graph / audio-plugin-host architectures** — how JACK, modular DAWs,
   `cpal`/`fundsp` structure their graphs and their serial-vs-parallel edges.
   Steal proven patterns for the bus design.
7. **Microtonal consonance modelling** — Sethares' *Tuning, Timbre, Spectrum,
   Scale* dissonance curve for arbitrary spectra/tunings; computing consonance
   from just-ratio proximity. Underpins the consonance-aware board (`MUSIC.md`).
   Tutoring only — the node that uses it is Tyler's lattice/consonance code.

---

## Working conventions

- **Language:** Rust. Crates in play: `midir` (MIDI), `rosc` (OSC), `rtrb`/`ringbuf`
  (lock-free SPSC), `serde` (config), `tokio` only for the *non-real-time*
  I/O (never on the spine).
- **The latency contract:** key-press-to-sound must stay under ~10 ms, and
  **jitter is worse than a constant offset.** The spine is single-threaded,
  allocation-free, lock-free, syscall-free. Optimize the *tail* (p99/p999), not the
  mean.
- **Spine vs ribs:** serial data dependencies stay inline on the spine; independent
  fan-out goes to ribs over ring buffers. Never multi-thread the spine (the steps
  depend on each other — threads would just block). Never block the spine on a rib.
- **Build order — do not violate.** Linear chain first (Lumatone in → tuning →
  MTS-ESP → Serum), end to end, latency-measured. *Then* add the first rib
  (OSC→TD) over a ring buffer and confirm the spine's p99 didn't move. Do **not**
  build a graph framework, worker pool, or DAG scheduler speculatively — the
  extensibility must fall out of writing the *second* node, not precede the first.
- **When unsure whether something is HAND-CODED or DELEGATABLE: ask Tyler.** Default
  to assuming it's his. The cost of you wrongly writing a fluency-core piece is
  high; the cost of asking is nothing.