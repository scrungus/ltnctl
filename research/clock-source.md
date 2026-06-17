# tick() Clock Source — Audio-Buffer Boundary vs Ableton Link

> **Status:** complete
> **Class:** DECISION-SUPPORT
> **Build phase:** B architecture/ribs
> **Priority:** P0 (gap)
> **Depends on:** [research/event-graph-arch.md](event-graph-arch.md), [research/osc-integration.md](osc-integration.md), [research/startup-choreography.md](startup-choreography.md)
> **Blocked on:** none

## TL;DR

- `tick(clock)` is the **proactive** hook (MUSIC §4): it lets drift/generative and state-dependent nodes evolve *while your hands are still*. It is **not** on the key-to-sound critical path, so the <10 ms / p99 latency contract is indifferent to which clock you pick.
- The real axis of the decision is **capability vs complexity**, not latency. A local periodic clock buys nothing musical but costs nothing. Ableton Link buys *shared tempo + phase with Ableton and peers* but adds a C++/FFI dependency, a network thread, UDP multicast discovery, and wifi-scale jitter.
- lumactl is MIDI/OSC middleware — **it hosts no audio device**, so "audio-buffer boundary" literally means *a free-running monotonic timer thread*, not a real audio callback. Treat Option A as "a local periodic tick"; its resolution is tied to the interval you choose, the same way a plugin's tick resolution is tied to buffer size.
- **Recommendation:** ship Option A (local monotonic cadence thread, off-spine) for the foundational drift nodes. Define the `tick(clock)` *clock value* as an abstraction rich enough to carry musical position later, so Link slots in behind the same contract in Phase C — when a feature (quantized layout mutation, "now playing", consonance sync) actually needs shared phase. Earn Link; don't pre-build it.
- A third source already exists in the architecture: the **OSC musical-state back-channel** from Ableton/TD (README I/O table). For "state-dependent layout" that is often the right clock, and it overlaps part of what Link offers.

---

## 1. What `tick()` is for

The `Node` contract has two hooks (README, *NOT FOR THE AGENT* sketch): `process(event)` — the **reactive** hook, fired when a gesture arrives — and `tick(clock)` — the **proactive** hook, fired by the passage of time regardless of whether anything is being played. `tick()` is the thing that makes MUSIC §4 possible: the stream stays reactive (you press, something happens) and *also* becomes proactive (time passes, something changes even when your hands rest).

Three consumer shapes, with different clock demands:

- **Slow parameter wander** — a detune or a cutoff-CC drifts around an aftertouch-set target, nudged each tick by a random walk / slow LFO / Perlin step. Needs only a **steady pulse and a `dt`**. Cares nothing about musical time. The integration is `value += f(dt)`, so it needs to know *how much time elapsed since the last tick*, not *what beat it is*.
- **Layout mutation over a set** — the mapping itself is mutable state (12-TET morphing to 19-EDO over 40 minutes; zones rotating). Sub-Hz cadence; wall-clock time is fine. The only reason it might want musical time is if you want mutations to **land on bar boundaries** rather than drift across them.
- **State-dependent layout** — the clock *is* musical state arriving back over OSC (current harmony, transport position). This is the consonance-aware board (§7) and "now playing" lighting (§6). Here the "tick" is really *an external event*, and what you want is precise **musical phase** so the board reacts in time, not 200 ms late.

So the consumers span a spectrum: most want a plain `dt`; a minority want true musical beat/phase; one variant is really driven by OSC, not by a timer at all. **That spread is the whole decision** — pick the clock that serves the common case cheaply and leaves a door open for the musical case.

Two structural facts that de-risk everything below:

1. **`tick()` is forgiving.** Drift is *defined* to be slow and smooth; a few ms of jitter in when the tick fires is inaudible and often invisible. Contrast the spine, where jitter is worse than a constant offset.
2. **The tick consumer need not be on the spine.** Nothing forces `tick()` to run on the RT thread. Running the cadence on a *separate, non-RT thread* keeps the spine's instruction stream fixed (O(serial nodes)) and isolates all clock complexity from the hot path. Whatever a drift node computes is then published to the spine's tuning node through the same lock-free handoff discipline used for ribs (a seqlock / triple-buffer / atomic snapshot — HAND-CODED; see [event-graph-arch.md](event-graph-arch.md)). This is the single most important architectural move in this doc: **decouple the clock from the spine**, and the clock choice can no longer threaten the latency contract.

## 2. Option A — local periodic clock ("audio-buffer boundary")

In a hosted audio plugin, `tick()` is naturally driven once per audio buffer: the host hands you a buffer, you advance state, you fill samples. Free, regular, hardware-locked, and *local*. lumactl is not a plugin and opens no audio device, so the faithful analog is a **dedicated monotonic-timer thread** that wakes every *T* and calls `tick()` on the registered nodes. (You would only ever open an audio device to *get a clock* if you had a reason to — you don't; that would add a buffer's worth of latency and a `cpal` dependency for nothing.)

Properties:

- **Simplicity.** No new dependency, no network, no FFI. A thread, `std::time::Instant`, a sleep-until loop. The whole thing is a dozen lines and it is yours to reason about completely.
- **Low latency / locality.** The clock is in-process; reading "now" is a `clock_gettime` (`CLOCK_MONOTONIC`/`mach_absolute_time`) with no I/O. There is no peer to wait for. A tick fires and the drift node sees it immediately.
- **Deterministic and debuggable.** Replay is trivial: the recorder (a rib) can log tick timestamps alongside events, and a replay can re-issue them. There is no hidden global session state to reconcile.
- **Resolution tied to the interval** — the exact stand-in for "tied to buffer size." Pick *T* = 5–20 ms (50–200 Hz) and parameter wander feeding OSC visuals stays smooth; the same loop serves the 40-minute mutation by handing nodes `dt` and letting *them* scale it. One cadence, every consumer scales to its own rate.
- **Jitter source: OS scheduling only.** A userspace timer thread on macOS will jitter by tens to a few hundred µs typically, occasionally into low single-digit ms under load. For drift this is cosmetic. (If you ever wanted tighter, you'd raise the thread's priority or use a higher-resolution timer — but for drift you won't need to.)

What it **cannot** do: it has no idea what tempo Ableton is at, what beat it's on, or whether transport is rolling. A mutation scheduled "on the next downbeat" is impossible without that information. That is exactly and only what Option B adds.

There is a sample-clock-vs-system-clock subtlety worth naming even though it does not bite lumactl: audio hardware crystals drift (~±100 ppm is typical), so over a long set the *audio* timeline and the *system* timeline diverge slowly. Because lumactl's drift nodes run on the system monotonic clock and never touch sample time, this divergence is invisible to Option A. It becomes relevant only the moment you want to align to Ableton's musical grid — which, again, is Option B's job, and Link solves it with a `HostTimeFilter` (see below).

## 3. Option B — Ableton Link

Link synchronizes **musical beat, tempo, and phase** (and optionally start/stop) across applications on a LAN, with **no master/client roles** — any peer can propose a tempo and all peers adopt the latest proposal. Apps discover each other automatically over **UDP multicast**.

The data model is a *session state* — conceptually a triple `(beat, time, tempo)` defining a bijection between beats and host time. Useful primitives (`Link.hpp`):

- `beatAtTime(hostTime, quantum)`, `timeAtBeat(beat, quantum)`, `phaseAtTime(hostTime, quantum)` → `[0, quantum)`. **Phase** is the key product: with a shared `quantum` (e.g. 4 beats = a bar), all peers agree on where you are *within the bar*, not just the tempo.
- `tempo()` / `setTempo()`, `isPlaying()` / `setIsPlaying()`, `numPeers()`.
- `clock()` and a `HostTimeFilter` that runs a **512-point linear regression** between sample time and host time so audio-callback timestamps are accurate despite buffer jitter.

What it buys lumactl:

- **Tempo + phase shared with Ableton and any Link peer.** Layout mutations can land on the downbeat. "Now playing" lighting and consonance suggestions can be phase-accurate. Drift can breathe *in tempo*. This is the only way to get true musical alignment without parsing MIDI clock.
- **Quantized launch** — start a generative process on the next bar with a count-in, the standard Link UX.

What it costs:

- **A C++ dependency over FFI.** Link is header-only C++. From Rust you go through the official `abl_link` C wrapper, e.g. the [`rusty_link`](https://github.com/anzbert/rusty_link) crate (which also ports `HostTimeFilter` and is thread-safe except for capture/commit). That is a real build-system and audit surface for a feature you may not use for months.
- **A network thread + discovery.** UDP multicast, peer negotiation, a background thread you don't control. More moving parts in startup ([startup-choreography.md](startup-choreography.md): `enable()`, wait for peers, quantized first downbeat) and more failure modes (no peers, wrong subnet, firewall).
- **Network-scale jitter.** Link's *clock-relationship* math is good, but transport over the LAN is only as steady as the LAN. Wired Ethernet is tight; **wifi adds tens of ms** and Ableton exposes a manual *Latency* slider precisely because device-to-device offset is real (users report ~15–45 ms end-to-end depending on setup). For drift this is tolerable; the point is it's strictly *more* timing uncertainty than a local clock, not less.
- **RT-safety has rules.** Link splits its API: `captureAudioSessionState` / `commitAudioSessionState` are **realtime-safe but not thread-safe** (audio thread only); `captureAppSessionState` / `commitAppSessionState` are **thread-safe but may block** (app thread only). You must pick one pairing per integration and not mix them. `clock()`, `phaseAtTime` reads, `numPeers`, `isEnabled` are RT-safe; `enable()` and `setTempoCallback` are not. If a Link read ever touches the spine it must be the audio-thread, capture-once pattern — but per §1 you should keep it off the spine entirely.

## 4. Latency / jitter / alignment tradeoffs vs spine and ribs

| Concern | Option A (local timer) | Option B (Ableton Link) |
|---|---|---|
| Effect on key-to-sound p99 | **None** (off-spine) | **None** if kept off-spine; risk only if a Link read is placed inline |
| Tick jitter | µs–low-ms (OS scheduler) | Local read µs; **musical phase carries LAN jitter** (wired ~ms, wifi tens of ms) |
| Musical alignment (beat/phase) | **Impossible** | **Native** (the whole point) |
| New dependencies | none | C++ via FFI (`abl_link`/`rusty_link`), network stack |
| Startup complexity | trivial (spawn thread) | discovery, peer wait, quantized launch |
| Determinism / replay | trivial | global session state; harder to reproduce |
| Failure modes | none meaningful | no peers, subnet/firewall, wifi congestion |

The load-bearing observation: **neither option touches the latency contract, provided the tick consumer stays off the spine.** The spine is `MIDI in → tuning → MTS-ESP → MIDI out`, allocation-/lock-/syscall-free, and its instruction stream is fixed by the *serial* nodes only. A drift node's `tick()` runs on the cadence thread (a rib-class, non-RT thread); when it changes state, it publishes a snapshot that the spine's tuning node reads lock-free. So adding *either* clock leaves "add a rib → spine p99 unchanged" intact — which is the thesis you're trying to prove (README, *Latency model & the proof*).

Where Link *could* hurt you is only if you let it: reading session state from the spine thread, or worse, blocking the spine on a non-RT Link call. The rule writes itself — **Link lives on the cadence/app thread, never on the spine.** Its RT-safe `phaseAtTime`/`clock()` reads exist mainly for apps that *are* the audio host; lumactl isn't, so it doesn't need them inline.

Relationship to the OSC ribs ([osc-integration.md](osc-integration.md)): the architecture already has an **Ableton/TD → lumactl OSC back-channel** (README I/O table) for "musical-state back-channel (e.g. current harmony)." That is a *third* clock source and, for the *state-dependent layout* / consonance use cases, often the right one — it can carry arbitrary musical state Link cannot (what chord is sounding), and Ableton can also push transport/beat over OSC via Max for Live. Link's narrow advantage over the OSC back-channel is **precise, low-jitter, sample-aligned phase** without you building a transport-tracking protocol on top of OSC. If you only ever need "react to the current harmony," OSC suffices; if you need "fire exactly on the downbeat," Link earns its keep.

## 5. Recommendation, and what it implies for `tick(clock)`

**Recommendation: Option A now, Link-ready by design.**

Concretely:

1. **Drive `tick()` from a single off-spine monotonic cadence thread** (50–200 Hz, sleep-until loop on `CLOCK_MONOTONIC`). This serves every foundational drift node and never threatens the spine. This matches the build-order discipline (README): don't add the network/FFI/jitter of Link before a node demonstrably needs musical phase. Earn it on the *second* musical feature, not speculatively.
2. **Make the `clock` value an abstraction, not a raw integer.** This is the only forward-looking decision that matters, because it's the thing that lets Link (or the OSC back-channel) slot in later *without changing any `Node`*. If `tick()` takes a `u64` of nanoseconds, you've welded yourself to Option A; if it takes a small value/handle that *can* expose musical position, the source becomes swappable.

The trait and `tick()` are HAND-CODED — this doc does **not** define them. What it does do is surface the **semantics the clock value should carry**, for Tyler to shape:

- **Monotonic time** — always present. The universal substrate; the latency harness already mints ingest timestamps from the same clock (README `HexEvent`), so drift state and event latency share one timeline.
- **A `dt` / elapsed-since-last-tick** — the field the common case (random walk, LFO integration) actually consumes. Deriving it once in the clock is cleaner than every node subtracting its own last timestamp.
- **Optional musical position** — beat, phase-within-quantum, tempo, `is_playing`. *Absent* under Option A; *present* under Link or an OSC-derived transport. The open question is the representation: an always-present field that is "unsynced" under Option A, vs. a richer clock type that only exists when a musical source is configured, vs. an `Option`-shaped "musical context" a node may ignore.

The semantic contract that falls out: **`process()` reacts to a gesture; `tick(clock)` reacts to elapsed time, reading whatever the clock can tell it about *that* moment — at minimum monotonic now and a `dt`, at most full musical phase — and a node consumes only the fields it needs.** Build-phase A/B nodes read `dt`; the Phase-C musical features (quantized mutation, consonance sync, "now playing") read phase, and *that* is the feature that justifies wiring Link in behind the same hook.

## Open questions for Tyler

- **Clock-value shape.** Always-present musical fields (flagged unsynced), an `Option<MusicalContext>`, or two distinct clock types? This is a `Node`-contract decision and is yours.
- **One cadence or per-node rates?** Single global tick at 50–200 Hz with nodes scaling via `dt`, vs. letting nodes declare a desired tick rate. Single cadence is simpler and recommended, but the trait shape forces the call.
- **When (if ever) does Link cross from "Phase C nice-to-have" to "required"?** Name the first feature that genuinely needs shared *phase* (quantized layout mutation? bar-locked LED pulse?) — that feature, not a calendar date, is the trigger to integrate `rusty_link`.
- **Link vs OSC back-channel for musical state.** For state-dependent/consonance nodes, do you take transport from Link or from the Ableton OSC back-channel you already need? They overlap; picking one avoids two sources of truth. See [osc-integration.md](osc-integration.md).
- **Cadence-thread → spine handoff.** Which lock-free publish primitive carries drifted state (e.g. a mutated tuning) to the spine's tuning node (seqlock / triple-buffer / atomic snapshot)? HAND-CODED; flagged here only so the clock decision accounts for it.

## References

1. Ableton Link — Documentation (concepts: tempo, beat, phase, quantum, session state, capture/commit). https://ableton.github.io/link/
2. Ableton Link — `Link.hpp` public API and per-method *Thread-safe / Realtime-safe* annotations (capture/commit audio vs app, `clock()`, `phaseAtTime`, `beatAtTime`, `timeAtBeat`, `isPlaying`). https://github.com/Ableton/link/blob/master/include/ableton/Link.hpp
3. Ableton Link — `HostTimeFilter.hpp` (512-point linear regression, `sampleTimeToHostTime`, `kNumPoints`). https://github.com/Ableton/link/blob/master/include/ableton/link/HostTimeFilter.hpp
4. Ableton Link — repository README and `TEST-PLAN.md` (header-only C++, platform macros, "play in sync without hijacking a jam's tempo"). https://github.com/Ableton/link
5. Ableton — "Synchronizing with Link, Tempo Follower, and MIDI" (Reference Manual v12) and Link Audio FAQ (latency = audio buffer + network; manual Latency slider; wired vs wifi). https://www.ableton.com/en/manual/synchronizing-with-link-tempo-follower-and-midi/ ; https://help.ableton.com/hc/en-us/articles/25425913328924-Link-Audio-FAQ
6. `rusty_link` — Rust wrapper over the official `abl_link` C wrapper (HostTimeFilter port; thread-safe except capture/commit). https://github.com/anzbert/rusty_link ; https://docs.rs/rusty_link/
7. F. Goltz, "Ableton Link — A technology to synchronize music software," Linux Audio Conference 2018 (design overview; clock-relationship synchronization). https://lac.linuxaudio.org/2018/pdf/42-paper.pdf
8. Audio clock-drift background (crystal accuracy ~±100 ppm; system-vs-sample-clock divergence over long sessions). https://www.dsprelated.com/thread/5162/clock-drift-and-compensation
