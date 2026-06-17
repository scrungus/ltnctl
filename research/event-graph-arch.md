# Event-Graph / Audio-Plugin-Host Architectures

> **Status:** complete
> **Class:** TUTORING
> **Build phase:** B architecture/ribs
> **Priority:** core #6
> **Depends on:** [research/rust-rt-audio.md](rust-rt-audio.md), [research/clock-source.md](clock-source.md), [research/midi-protocol-choice.md](midi-protocol-choice.md)
> **Blocked on:** none

## TL;DR

- **The edge type is decided by data, not by you.** If node B reads node A's output *for the same event*, the edge is serial and must stay inline; if it doesn't, the edge is parallel and belongs behind a ring buffer. FunDSP encodes exactly this distinction as two operators: `>>` (pipe, serial) vs `|` (stack, parallel). Steal the *distinction*, not the algebra.
- **Mature hosts never let a slow consumer touch the fast path.** JACK schedules a client only when an activation counter says all its inputs are ready, mutates the graph lock-free so connect/disconnect is glitch-free, and communicates RT↔non-RT exclusively through single-reader/single-writer lock-free FIFOs.
- **Two callback shapes recur:** `process` is *reactive* (input arrived) and `tick`/transport is *proactive* (time advanced). Audio plugins fuse them into one block call carrying `steady_time`; lumactl's events are sparse, so it must keep them separate — see [clock-source.md](clock-source.md).
- **Keep the core contract tiny.** CLAP's plugin struct is minimal and negotiates everything else through `get_extension(id)`. VST3 splits the RT processor from the non-RT controller so all process inputs arrive *as data*, never as shared state. Both are arguments for a two-method node and a separate config plane.
- **Backpressure rule: a full rib drops, never stalls.** Stalling propagates the rib's jitter into the spine tail and defeats the whole design.
- **The proof is structural:** spine cost is the sum of the serial nodes plus one bounded wait-free push per rib — it never includes a rib's *work*. So "add a rib, p99 unchanged" is true by construction.

---

## 1. Serial vs parallel edges: the data dependency *is* the edge type

The central modelling decision is not a decision at all once you ask the right question: **does this node need that node's output for the same event?**

- **Yes → serial (data-dependent) edge.** `Tuning → MTS-ESP encode → MIDI out` is a strict `A→B→C` chain: there is no pitch to encode until tuning runs, and nothing to send until the table is encoded. Serial edges must run *in order*, and because each step waits on the previous one, parallelising them buys zero concurrency and adds synchronisation cost. They stay inline on one thread — the spine.
- **No → parallel (fan-out) edge.** `OSC→TD`, `SysEx→LEDs`, `recorder` all consume the *same* finished event and never read each other. They can run on independent threads/cores with no ordering constraint between them — the ribs.

Three established systems encode this exact split, each at a different point on the static↔dynamic axis:

**FunDSP (Rust) makes it an operator algebra.** Its composition operators *are* the serial/parallel taxonomy, checked at compile time via `typenum` arities:

| Operator | Meaning | Edge kind |
|---|---|---|
| `A >> B` | pipe: A's outputs feed B's inputs | **serial** (A's output arity must equal B's input arity) |
| `A \| B` | stack: disjoint inputs/outputs, processed independently | **parallel** |
| `A & B` | bus: same input to both, outputs mixed | parallel + join |
| `A ^ B` | branch: same input, disjoint outputs | parallel fan-out |

`>>` is precisely a serial edge with an arity contract; `|` is precisely independent fan-out. This is the cleanest formal statement of the rule the README states in prose. **What to steal:** the conceptual separation, and the discipline that a serial edge has a *contract* (the upstream output must be exactly what the downstream consumes). **What not to steal:** FunDSP resolves the whole graph at compile time with type-level channel counts. lumactl routes sparse, runtime-reconfigurable *events*, not fixed-arity sample channels — a compile-time graph algebra is the wrong tool and would fight every later feature (zones, live re-routing).

**JACK makes it a runtime port-connection graph.** Clients expose ports; connections are edges; the server computes execution order from the dependency graph. Serial dependencies serialise; clients sharing the same inputs (no dependency between them) are eligible to run simultaneously on an SMP machine. This is the same spine/ribs shape, generalised to an arbitrary user-wired graph.

**CLAP/VST3 make a single node's I/O explicit.** A plugin declares audio input ports and output ports; the host owns the edges between plugins. The node itself only promises "given these inputs, I produce these outputs" — which is the right altitude for lumactl's per-node contract too.

The serial chain's *last* node is where protocol choice bites: MTS-ESP table-encode vs per-channel pitch-bend changes how much work the final spine node does and whether it touches one MIDI message or many — see [midi-protocol-choice.md](midi-protocol-choice.md).

## 2. Scheduling without blocking the RT thread

The recurring lesson across every mature system: **the real-time thread must never wait for anything whose timing it does not control** — no mutex, no allocator, no syscall, no unbounded loop. Bencina's "Real-time audio programming 101" enumerates the glitch sources directly: blocking (waiting on a mutex/semaphore/other thread), poor worst-case algorithmic complexity, locking, and memory allocation. The deeper reason a lock is lethal is *priority inversion*: if a low-priority thread holds the lock the RT thread needs, the RT thread is stalled until the OS happens to schedule the low-priority thread to release it — an unbounded wait on the hot path. (Full treatment of the Rust-side primitives — `rtrb`/`ringbuf`, allocation-free patterns — is in [research/rust-rt-audio.md](rust-rt-audio.md).)

How JACK avoids it concretely (the pattern worth internalising):

- **Activation-count scheduling.** Each graph node carries a counter of how many upstream inputs it is still waiting on. When a node finishes, the counters of its successors are decremented; any successor whose counter hits zero is moved to the ready queue. This is a topological-sort-by-counter — it produces correct serial ordering *and* exposes parallelism (everything currently at zero can run at once) without any node ever taking a lock to ask "is it my turn yet?".
- **Lock-free graph access.** The graph can be read by the RT thread while it is being mutated (connect/disconnect) by another thread, so re-wiring is "glitch-free" — the audio stream is never interrupted to take a lock. lumactl's analogue is enabling/disabling a rib at runtime without the spine ever pausing.

**Control-rate vs audio-rate decoupling.** Audio DSP separates two clocks: samples flow at *audio rate* (e.g. 48 kHz) while parameters update at *control rate* (once per block). You don't re-evaluate control logic per sample. lumactl has the analogous split but the rates are different in kind:

- **Gesture rate** — sparse, event-driven. Key presses and aftertouch samples arrive when the player plays; the spine is *driven* by their arrival, it does not poll.
- **Clock rate** — the cadence for proactive nodes (drift, LFOs, generative motion) that must advance even when no key moves.

Conflating them is a classic mistake: a drift node that only updates "when an event passes through" freezes the moment the player stops playing. The cadence and source of the clock tick (audio-buffer boundary vs Ableton Link musical clock) is its own decision — [clock-source.md](clock-source.md).

## 3. Trait-boundary patterns: reactive `process` vs proactive `tick`

Two callback shapes appear in every host; lumactl's node contract is the intersection of them.

**Reactive (`process`).** "An input arrived; transform it." This is CLAP's `process()` and VST3's `IAudioProcessor::process()`. Two details from CLAP are worth carrying over:

1. **A return status, not just a side effect.** `clap_process_status` is one of `CONTINUE`, `CONTINUE_IF_NOT_QUIET`, `TAIL`, `SLEEP`, `ERROR`. The node tells the host what to do next (keep calling me / I'm idle until the next event / I failed). The transferable idea for lumactl is that a node's reaction to an event is *zero or more* output events: it may swallow an event (a filter/gate), pass one through (a transform), or emit several (one key → a chord). FunDSP nodes have a fixed arity; an lumactl node is variadic in event *count*, and the contract should make "emit zero-or-more" the natural case.
2. **All inputs arrive as parameters.** CLAP guarantees every pointer in `clap_process_t` is valid only until `process()` returns, and the host delivers input events *pre-sorted in sample order*. VST3 goes further and passes everything the processor needs inside a single `ProcessData` argument *specifically* "to avoid thread synchronization problems," because process often runs on a separate thread. The discipline to copy: the spine's process step should receive everything it needs *as data handed in*, and reach for no shared mutable global.

**Proactive (`tick`).** "Time advanced; update yourself even if nothing arrived." Here the audio world *diverges* from lumactl and the divergence is instructive. Audio plugins have no separate tick callback because `process()` is already called every block, unconditionally, carrying `steady_time` and a `transport` struct — the block boundary *is* the tick, so reactive and proactive are fused. lumactl cannot fuse them: events are sparse, so there is no guaranteed periodic call to ride on. That is the whole reason the node contract needs a *second* method — a clock-driven hook distinct from the event-driven one. This is the single most important place the audio-host mental model does **not** transfer cleanly, and it is exactly the seam the README flags as enabling drift/generative nodes.

**Keep the core contract minimal — the CLAP extension lesson.** CLAP's base plugin struct holds only lifecycle + `process`; *everything else* (parameters, latency reporting, GUI, note ports) is negotiated through `get_extension(plugin, "extension-id")`, which returns a pointer to a feature struct or null. The plugin stays light and capabilities are opt-in. The lesson for lumactl is altitude, not literal mechanism: resist fattening the node contract with params/latency/UI concerns; the hot path wants the two methods and nothing else, with optional capabilities living off to the side. (Do not build CLAP's negotiation machinery — that is mature-framework complexity lumactl has not earned; see §5.)

**Separate the RT plane from the control plane — the VST3 split.** VST3 deliberately splits a plugin into `IAudioProcessor`/`IComponent` (the RT processing part) and `IEditController` (GUI/parameters), so the host can run them in different threads or even processes, and so the processor never blocks on UI state. lumactl already has this split latent: the spine is the processor plane (RT), and config/CLI/`tokio` I/O is the controller plane (non-RT). The pattern to honour is that the controller plane reaches the processor plane only by *handing data across a boundary* (mirroring `ProcessData`), never by sharing a lock the spine might touch.

## 4. The spine-to-rib handoff: SPSC ring buffers and backpressure

Each rib hangs off the spine through its **own** single-producer/single-consumer lock-free ring buffer: the spine is the sole writer, the rib thread the sole reader. SPSC is the cheapest and strongest case — wait-free on both ends, no CAS contention — which is exactly why JACK's inter-thread plumbing is built on a single-reader/single-writer lock-free FIFO. One ring *per rib* keeps every consumer independent and keeps each buffer SPSC rather than forcing a more expensive MPSC primitive. The implementation of that buffer is hand-coded and out of scope here; the ecosystem primitives (`rtrb`, `ringbuf`) and the wait-free-push reasoning live in [rust-rt-audio.md](rust-rt-audio.md).

**Backpressure is where the architecture is won or lost.** When a rib's buffer is full — the consumer fell behind (a GPU stall in TouchDesigner, a disk hiccup in the recorder) — the spine has two options:

- **Stall** (block/spin until space frees up). *This is wrong.* It imports the rib's worst-case timing directly into the spine's p99/p999. The entire point of the ring buffer was to decouple them; stalling re-couples them through the back door. A stall means a janky GPU can make a key sound late — never acceptable.
- **Drop** (the push fails fast and the spine moves on). *This is correct.* The spine's push is bounded and wait-free regardless of consumer state; an overflow is the rib's problem, logged, not the spine's.

Drop *policy* is per-rib and is a genuine design tension, not a one-size answer:

- **Control/visual ribs (OSC→TD, LEDs)** are latest-value-wins: a dropped cutoff frame is harmlessly superseded by the next one. Drop-oldest (overwrite) or drop-newest are both fine; the visual just misses one intermediate sample.
- **The recorder rib** is lossy-hostile: a dropped event is gone from the log. You cannot fix this by stalling. You fix it by sizing the buffer for the worst-case burst and treating a true overflow as a logged error condition — the recorder is allowed to be "best effort with a big buffer," but it is *never* allowed to back-pressure the spine. Whether any rib is permitted to be lossless at all is an open question (below).

The invariant, stated once: **the spine's write into a rib is wait-free and timing-independent of the consumer.** Everything downstream of the ring buffer can be as slow and jittery as it likes.

## 5. The anti-goal, made concrete

The temptation, having just read the JACK and FunDSP sections, is to build *that*: a graph scheduler, a worker pool, a typed composition algebra. **Do not.** Those frameworks earned their complexity over years and hundreds of plugins. lumactl has two serial nodes and three ribs.

Start with the simplest thing that is still correct: **a linear `Vec<Box<dyn Node>>` that the spine walks in order**, threading each node's emitted events into the next. The shape (described, not coded, because the `Node` trait and the spine are hand-coded core): hold an ordered list of boxed nodes; for each incoming event, call `process` on node 0, feed its output to node 1, and so on; the last node's output goes out. The `dyn` dispatch is one vtable indirection per node — a few predictable nanoseconds for a handful of nodes, utterly fine against a 10 ms budget, and trivially replaceable later if profiling ever says so.

**Earn the architecture from the *second* node, not before it.** The real seams only become visible when a second node exists and disagrees with the first: does it need `tick` as well as `process`? does it emit multiple events from one? does it need state that survives between events? You cannot answer those by guessing in advance, and a framework built on guesses will have the seams in the wrong places. The README build order is law: linear chain end-to-end and latency-measured *first*; the first rib *second* (and confirm the spine p99 didn't move); the second node *third*, where extensibility must *fall out* of a correct trait boundary rather than be pre-installed. A pre-built DAG scheduler, worker pool, or graph framework before there is a second consumer that needs it is the named anti-goal.

## 6. The latency proof by construction

The thesis — *add a rib and the spine's tail does not move* — is provable from structure, not measurement. Decompose the spine's per-event cost:

```
spine_cost(event) = Σ process_cost(serial node i)        ← the data-dependent chain
                  + Σ push_cost(rib j)                    ← one wait-free push per rib
```

The first sum is fixed by the number of *serial* nodes (currently three) and is independent of how many ribs exist. The second sum grows with rib count, but each `push_cost` is a **bounded, wait-free, jitter-free constant** — a few index updates and a copy into a ring slot — and crucially it does **not** include the rib's actual work. The OSC packet build, the `sendto` syscall, the GPU upload, the disk write all happen on the *far* side of the ring buffer, on the rib's own thread, and never enter `spine_cost`.

A worked example (illustrative magnitudes, to be replaced by the harness — not measurements):

| Configuration | Serial work | Rib pushes | Spine cost | Rib's own work (off-spine) |
|---|---|---|---|---|
| 0 ribs | ~200 ns (50+100+50) | 0 | **~200 ns** | — |
| 1 rib (OSC) | ~200 ns | 1 × ~30 ns | **~230 ns** | OSC build + `sendto`: µs, jittery |
| 3 ribs (OSC, LED, rec) | ~200 ns | 3 × ~30 ns | **~290 ns** | GPU/disk: ms, very jittery |

The spine moves from ~200 ns to ~290 ns going from zero to three ribs — a flat, bounded, jitter-free delta — while the genuinely tail-inducing work (syscalls, GPU, disk: the things Bencina names as glitch sources) is entirely quarantined behind the ring buffers. That is *why* p99 stays flat: the operations that blow up a tail are structurally incapable of reaching the spine. The latency harness exists precisely to confirm this prediction empirically (and that harness is hand-coded core — see CLAUDE.md).

A precise restatement of the README's slogan: spine cost is `O(serial nodes) + O(ribs × constant_push)`, and because the push is a wait-free constant and the rib's variable work is off-spine, the fan-out term contributes no tail. The thing that would break the proof is exactly the §4 mistake — letting a full rib stall the spine, which re-injects `O(rib work)` into `spine_cost` and collapses the guarantee.

## Open questions for Tyler

- **Is any rib allowed to be lossless?** If the recorder must never drop, that constraint cannot be met by stalling the spine — it forces a worst-case buffer size and an explicit overflow-error policy. Decide whether "best-effort with a big buffer" is acceptable for every rib, or whether one rib genuinely needs an at-least-once guarantee handled off-spine.
- **Drop-oldest vs drop-newest per rib.** Latest-value-wins ribs (OSC/LED) probably want drop-oldest (overwrite-stale); does any rib want drop-newest instead? This is a per-rib property, possibly part of the rib's registration.
- **Does `process` return zero-or-more events, and how is "more than one" represented without allocating on the spine?** (One key → a chord is the motivating case.) This bears directly on the `HexEvent`/`Node` shape and is squarely hand-coded.
- **One ring per rib vs one shared fan-out structure.** Per-rib SPSC keeps consumers independent and the primitive cheapest; revisit only if rib count grows enough that N pushes per event becomes measurable.
- **Where does the clock tick come from, and at what cadence?** Determines how the proactive `tick` half of the node contract is driven — deferred to [clock-source.md](clock-source.md).

## References

1. Letz, Fober, Orlarey — *jackdmp: Jack server for multi-processor machines* / *JACK Audio Server for Multi-Processor Machines* (Linux Audio Conference 2005). Data-flow activation model, lock-free graph access, parallel-client scheduling. https://hal.science/hal-02158993v1 (paper PDF access-restricted at fetch time; activation-count and lock-free-graph claims corroborated via the abstract and secondary summaries below).
2. JACK2 codebase (activation-count scheduling, single-reader/single-writer lock-free ringbuffer). https://github.com/jackaudio/jack2
3. CLAP — `clap/plugin.h` (lifecycle, `[main-thread]`/`[audio-thread]` annotations, `get_extension` model). https://github.com/free-audio/clap/blob/main/include/clap/plugin.h
4. CLAP — `clap/process.h` (`clap_process_status`: CONTINUE / CONTINUE_IF_NOT_QUIET / TAIL / SLEEP / ERROR; `clap_process_t` fields incl. `steady_time`, sorted `in_events`). https://github.com/free-audio/clap/blob/main/include/clap/process.h
5. Steinberg — VST 3 API Documentation (IAudioProcessor / IComponent vs IEditController split; `ProcessData` passed as parameter to avoid thread sync). https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/API+Documentation/Index.html
6. SamiPerttu — FunDSP README (`>>` pipe / `|` stack / `&` bus / `^` branch operators; `typenum` compile-time arity checking; AudioNode vs AudioUnit). https://github.com/SamiPerttu/fundsp
7. Ross Bencina — *Real-time audio programming 101: time waits for nothing* (forbidden ops on the audio thread; priority inversion; lock-free ring-buffer FIFOs for RT↔non-RT). http://www.rossbencina.com/code/real-time-audio-programming-101-time-waits-for-nothing
