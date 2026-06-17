# lumactl

Custom real-time middleware between a **Lumatone** (280-key isomorphic hex MIDI
controller) and a stack of downstream targets. It takes one stream of gestures and
fans it into coordinated multi-modal output: retuned audio, audio-reactive visuals,
and a self-illuminating keyboard.

> **At a glance**
> - **In:** Lumatone over USB-C MIDI (note, velocity, polyphonic aftertouch, CC) + SysEx for board config.
> - **Core:** a normalized event bus → a serial *spine* (tuning) + parallel *ribs* (everything else).
> - **Out:** MTS-ESP/MIDI → Serum/Ableton (sound), OSC → TouchDesigner (visuals), SysEx → Lumatone LEDs (feedback).
> - **Constraint:** key-to-sound < ~10 ms, and *jitter is worse than a constant offset*.
> - **Language:** Rust. **Status:** design. **Build it AI-off** (see `CLAUDE.md`).

---

## The core insight

This is **not** a tuning tool with features bolted on. Tuning is just the *first
transformation* applied to an event on its way out. A hex key-press carries
`(key, velocity, aftertouch-stream, board position)`; tuning maps key → pitch, but
the same event can be transformed arbitrarily many other ways and fanned to
arbitrarily many destinations.

So the system is a **gesture-transformation pipeline**:

```
Input sources  →  normalized event bus  →  transformation graph  →  output sinks
```

Get one normalized event type and a one-method node/sink contract right, and "what
else can it do?" becomes "write another node" — you never touch the hot path again.

---

## Architecture: serial spine, parallel ribs

The graph has two kinds of edges, and the whole performance/latency story hinges on
keeping them separate.

**Serial-dependent (the SPINE).** Node B needs node A's output *for the same event*.
Tuning must produce a pitch before MTS-ESP can encode it before MIDI-out can fire:

```
key-press (hex 142, vel 90)
  → [Tuning]        hex 142 → "C#, +14¢, in 31-EDO"
  → [MTS-ESP enc]   updates the tuning table Serum reads
  → [MIDI out]      note-on, now played correctly tuned
```

This is a strict data dependency A→B→C. It runs **inline on one real-time thread**:
no queues, no locks, no allocation — a handful of function calls, nanoseconds. You
do **not** parallelize it (the steps wait on each other; threads would only add
sync cost for zero concurrency). This is the literal trading-hot-path rehearsal.

**Independent fan-out (the RIBS).** One event spawns outputs that *don't depend on
each other*:

```
same key-press, once the spine has its pitch
  ├→ OSC → TouchDesigner   (drive visuals)
  ├→ SysEx → Lumatone LEDs (glow the hex / chord map)
  └→ Recorder              (log for replay)
```

None reads another's output; nothing joins them back. So they run on their own
threads/cores. The spine writes each event into a **lock-free SPSC ring buffer**
(one per rib) with a wait-free push and moves on — it never blocks on a rib, even
if a rib stalls on a busy GPU. **Spine cost is O(serial nodes)** (tiny, fixed),
**not** O(total nodes). That is what makes "enable more ribs → spine latency
unchanged" actually true.

> The rule, in one line: **where there's a data dependency, stay serial and inline;
> where there isn't, fan out and parallelize.** Same shape as a trading system — the
> order path is a serial spine; telemetry/risk/logging are independent ribs.

---

## Data types — ⚠️ NOT FOR THE AGENT (Tyler hand-codes; sketch only)

> These are **intent sketches**, deliberately rough. They exist so the rest of this
> doc has something to point at. The real definitions are the AI-off fluency core —
> the agent must not implement or "tidy" them. Refine by hand.

### `HexEvent` — the normalized event the whole pipeline speaks

**Intent.** Everything downstream speaks this one vocabulary; that's the
extensibility hinge. It must represent not just discrete note on/off but the
*continuous* streams the Lumatone emits — polyphonic aftertouch means a single held
key is sending an ongoing pressure curve, and keys configured as expression
controllers emit CC streams. So this is closer to "a timestamped sample of what a
key is doing" than "a note."

Roughly, it needs to carry:
- *which key* — an id, and/or its axial `(q, r)` board coordinates (open question:
  resolve coords at ingest, or carry the id and resolve later?);
- *what kind* of event — note-on / note-off / aftertouch-sample / CC / (later)
  state-from-OSC;
- *the value(s)* — velocity, pressure sample, CC value, as appropriate;
- *a timestamp* — monotonic, captured at ingest. Load-bearing: it's what the
  latency harness measures against and what keeps ordering sane across ribs.
- *(maybe) the source* — once there's more than one input.

**Design tensions for Tyler to settle** (this is the fluency): one enum with
variants vs. a struct with a `kind` field; capture-time vs. processing-time
timestamp; whether board coords belong in the event or are a tuning-node concern;
how to represent a continuous aftertouch stream without allocating per sample.

### `Node` — a transformation in the graph

**Intent.** The entire plugin API, ideally one or two methods:
- `process(event)` → emit zero or more events (the reactive hook).
- `tick(clock)` → advance internal state on a clock tick (the *proactive* hook that
  makes drift/generative nodes possible — see below and `MUSIC.md`).

Nodes don't know about each other; they just transform the stream. Tuning,
quantizing, zoning, drift all implement this. Add nodes for years without touching
the runtime.

### `Sink` — an output destination

**Intent.** `send(event)` — and crucially **non-blocking on the spine side**. MIDI,
OSC, SysEx, recorder all implement it. New output target = new sink, no core change.
The spine's push into a sink's ring buffer must be wait-free.

---

## Data flow

```
            ┌─────────── Lumatone (USB-C MIDI) ────────────┐
            │  note · velocity · poly-aftertouch · CC      │
            ▼                                              │ SysEx (LEDs)
   ┌──────────────────┐                                    ▲
   │  MIDI ingest     │  (DELEGATABLE)                     │
   │  → HexEvent      │                                    │
   └────────┬─────────┘                                    │
            ▼                                              │
   ╔═══════════════════════════ SPINE (serial, RT thread) ═╗
   ║  [Tuning] → [MTS-ESP encode] → [MIDI out] ────────────╫────→ Serum ──→ AUDIO
   ╚════════╤══════════════════════════════════════════════╝        │
            │ wait-free push into per-rib SPSC ring buffers         │
   ┌────────┼──────────────┬───────────────────┐                    │
   ▼        ▼              ▼                   ▼                    │
 [OSC→TD] [SysEx→LEDs] [Recorder]        [OBS overlay] … (RIBS)     │
   │                                                                │
   ▼                                                                ▼
TouchDesigner  ◄───────────── AUDIO (separate, parallel path) ──────┘
 (gesture-driven visuals)        (sound-driven / spectrographic visuals)
```

### The two parallel paths into TouchDesigner

A distinction that matters and is easy to blur:

- **Gesture path (OSC, from lumactl).** "What you *did*" — `/td/filter/cutoff 0.73`.
  Control-rate, 32-bit float (effectively continuous resolution; not 7-bit MIDI),
  localhost UDP (µs transport). **Instant** (before the sound even exists),
  **separable** (each parameter is still its own clean stream — never summed), and
  it can carry **silent gestures** (a pressure mapped only to a visual, with no
  audio consequence). lumactl owns this path.

- **Sound path (audio, NOT through lumactl).** "What it *sounds like*." Ableton master
  → TouchDesigner `Audio Device In` → `Audio Spectrum` CHOP. This is where
  spectrographic data comes from, and it can only exist *after* Serum renders the
  audio. TouchDesigner computes the spectrum itself; **lumactl is not in this path.**

They answer different questions and neither reconstructs the other. Do **not** route
audio back through lumactl to re-derive control — that adds a full audio-buffer
round-trip for no benefit over letting TD analyze the audio directly. lumactl is the
**control** broker; audio goes straight to TD in parallel. (See `MUSIC.md` for what
each buys you musically.)

---

## Latency model & the proof

- Budget: **< ~10 ms** key-to-sound; **jitter worse than offset**, so optimize the
  *tail* (p99/p999), not the mean.
- Spine: single-threaded, allocation-free, lock-free, syscall-free.
- **The proof the architecture works** (and the blog post): add a rib, and show the
  spine's p99 stays flat. "I added a consumer and the tail didn't move" is the
  whole thesis — serial spine cost is independent of fan-out width.

---

## I/O reference — who speaks what

| Edge | Protocol | Direction | Notes |
|---|---|---|---|
| Lumatone → lumactl | MIDI (USB-C) | in | note, velocity, **poly-aftertouch**, CC |
| lumactl → Lumatone | SysEx | out | per-key RGB LED control |
| lumactl → Serum | MTS-ESP (+ MIDI note-ons) | out | middleware is the MTS-ESP **master**; Serum is a client |
| lumactl → TouchDesigner | OSC (UDP) | out | control-rate floats, named addresses |
| Ableton/TD → lumactl | OSC (UDP) | in | musical-state back-channel (e.g. current harmony) for state-dependent nodes |
| Ableton → TouchDesigner | audio | out | **bypasses lumactl**; TD derives spectrum |

---

## Build order (milestones)

1. **Linear chain, end to end.** Lumatone in → Tuning → MTS-ESP → Serum. Hear a
   correctly-tuned note. Hand-coded.
2. **Latency harness.** Measure key-to-sound distribution. Attack the tail.
3. **First rib.** OSC → TouchDesigner over a ring buffer. **Confirm spine p99
   unchanged.** This is the architecture validated.
4. **Second node.** Prove extensibility falls out — adding a node should be cheap
   *because* the trait boundary is right, not because a framework was pre-built.
5. Then, as appetite dictates: zone splits, drift nodes, SysEx LED feedback,
   recorder, consonance-aware board, live-coding hooks. (See `MUSIC.md`.)

> Anti-goal: building a graph framework / worker pool / DAG scheduler before there's
> a second node that needs it. Start with a linear `Vec<Box<dyn Node>>`. Earn the
> architecture.

---

## Tech stack

Rust. `midir` (MIDI), `rosc` (OSC), `rtrb`/`ringbuf` (lock-free SPSC ring buffers),
`serde` (config + `.ltn`). `tokio` only for non-real-time I/O — **never** on the
spine. MTS-ESP via ODDSound's API; Serum is a confirmed MTS-ESP client.

## Open design decisions

- `HexEvent` shape (enum vs struct; coord resolution; aftertouch-stream
  representation) — **hand-code first decision.**
- Output target: MTS-ESP (chosen — cleaner, no channel juggling) with a pitch-bend
  fallback for non-MTS-ESP synths (delegatable).
- Clock source for `tick()`: audio-buffer boundary vs. Ableton Link musical clock.