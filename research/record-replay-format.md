# Gesture Record/Replay File Format

> **Status:** complete (one sub-part — the exact on-disk *event body* schema — is intentionally left as a versioned decision because it couples to the HAND-CODED `HexEvent`; marked inline)
> **Class:** DESIGN+DECISION
> **Build phase:** C later-features
> **Priority:** P2 (gap)
> **Depends on:** [research/event-graph-arch.md](event-graph-arch.md), [research/lumatone-midi-input.md](lumatone-midi-input.md), [research/clock-source.md](clock-source.md)
> **Blocked on:** none external. Couples to the HAND-CODED `HexEvent` shape — the format is designed to *survive* its evolution rather than freeze it (§1, §5).

## TL;DR

- **Record the gesture stream once, at the fan-out point** — the normalized `HexEvent`s as the spine emits them — not each rib's output. One canonical log replays into the whole graph (tuning + OSC + LEDs + audio) deterministically. The Recorder is just another rib reading its own SPSC ring buffer; it sees the events in spine order already.
- **Container: append-only, length-prefixed framed records** (magic + version header, then `[varint len][record]` frames). Streaming-friendly (append as events arrive, never seek back), crash-tolerant (truncate a torn trailing frame on recovery), and trivially skippable (length lets a reader step over a record-type it doesn't understand). Reject the SMF-style "track with a length you must know up front," reject pure columnar for the *live* file (great as a derived analysis export, bad for append).
- **Timestamps: store the event's monotonic capture-time as an absolute `u64` nanoseconds-since-anchor**, with the anchor (raw monotonic value + wall-clock UTC) written once in the header. Absolute beats delta-encoding here: a corrupt frame can't desync every following timestamp, and the log stays sortable. Carry a monotonically increasing **sequence number** so a drop (rib overflow) shows up as a detectable gap.
- **Inner event body is the one part that couples to `HexEvent`.** Decide it with a *schema version* in the header, and prefer an encoding that tolerates added fields — **self-describing (MessagePack/`rmp-serde` struct-maps)** for archival robustness, or **`postcard`/`bincode` + strict per-version decoders** if you want compactness and accept writing a migration each time the type grows. The Recorder is *off-spine*, so serializer speed is not the binding constraint — longevity is.
- **Replay has three honest modes:** real-time (honor recorded timestamps against a fresh start anchor), as-fast-as-possible (ignore time, for analysis), and time-scaled (stretch/compress). Perfect reproduction additionally requires capturing the *non-gesture* inputs — `tick`/clock, RNG seeds, and the OSC state back-channel — or it isn't deterministic. Capture those as meta-records plus periodic state snapshots.
- **Versioning is layered:** the *framing* (magic, version, length, record-type tag) is format-owned and stable forever; the *event body* is schema-versioned and allowed to churn with `HexEvent`. Old readers skip unknown record-types by length; a self-describing body lets them skip unknown *fields* too.

---

## 1. What to capture

The title's goal — "a performance reconstructs perfectly" — is met by recording **the normalized gesture stream**, i.e. the same `HexEvent`s the spine fans out to the ribs, *captured at the fan-out point* (after ingest/decode, at or just before the spine's tuning node). This is the single most important design choice and it falls out of the architecture:

- Everything downstream is a *pure function of the gesture stream plus configuration* (README: "tuning is just the first transformation"). If you record the gestures and the config, you can re-derive tuning, MTS-ESP encode, OSC, LED, and audio. Recording each rib's *output* instead would capture redundant, lower-fidelity derivatives (7-bit MIDI, already-summed visuals) and could never reconstruct the others.
- The Recorder is a rib (README data-flow diagram; [event-graph-arch.md](event-graph-arch.md) §4). It reads its own SPSC ring buffer, so it *already* receives events in one total order — the spine's emission order. There is no cross-rib merge to do at capture time (see §2).

`HexEvent` is HAND-CODED (CLAUDE.md), so the format is designed around its **intent**, not a frozen struct. From the README intent-sketch and [lumatone-midi-input.md](lumatone-midi-input.md), each event record must be able to carry:

| Field (intent) | Why the recorder needs it | Notes |
|---|---|---|
| **Key identity** — opaque `key_index` and/or axial `(q, r)` | to address which hex moved | Record whichever the event *carries*. If ingest resolves `(q,r)`, store it; if it carries only the id, store the id. Don't synthesize the missing one — that re-implements HAND-CODED math and would bake a tuning/layout assumption into the archive. (Open question 3 in [lumatone-midi-input.md](lumatone-midi-input.md).) |
| **Kind** — note-on / note-off / aftertouch-sample / CC / (later) state-from-OSC | selects how `value(s)` are interpreted | A small tagged enum. New kinds must be *addable* later (§5). |
| **Value(s)** — velocity, 7-bit pressure sample, CC value | the payload of the gesture | Width is kind-dependent; keep it a small fixed scalar (or two) so no per-sample heap (the poly-AT stream is high-frequency — [lumatone-midi-input.md](lumatone-midi-input.md) §3). |
| **Monotonic timestamp** | ordering + exact-timing replay + latency-harness alignment | The load-bearing field (README). Absolute nanos since anchor — §2. |
| **Source** | once there is >1 input (keys vs. OSC back-channel) | A small id; default 0 for the Lumatone. Lets a replay route a recorded OSC-state event back to the right input. |
| **Sequence number** (format-added, *not* part of `HexEvent`) | detect drops; stable tie-break | Monotone `u64`, assigned by the recorder as it writes. A jump reveals a rib-overflow drop ([event-graph-arch.md](event-graph-arch.md) §4: the recorder is "lossy-hostile"). |

Because perfect reconstruction needs more than gestures when the graph is non-deterministic (drift nodes nudged each `tick`, RNG random-walks, OSC state arriving back), the format also reserves **meta-records** (§4, §5): a captured RNG seed, the `tick` clock log (or its cadence + start), periodic **tuning/state snapshots**, and markers/annotations. The config itself (layout, tuning, node graph) is captured by reference (a hash/version) or embedded as a header blob, so a replay knows which graph to rebuild.

## 2. Timestamping & ordering

**Clock.** The canonical time key is the event's **monotonic capture-time** — the same `Instant`-style stamp the latency harness uses (README: "monotonic, captured at ingest … keeps ordering sane across ribs"). A monotonic clock has an *arbitrary, process-local epoch*, so it is meaningless across files unless anchored. Write an **anchor once in the header**: the raw monotonic value at record-start *and* a wall-clock UTC timestamp taken at the same instant. Then every event stores `t = monotonic_now − monotonic_anchor` as nanoseconds. This gives you both: nanosecond monotonic precision for replay/analysis, and a wall-clock mapping for syncing to video.

This is deliberately **not** OSC's time-tag convention. OSC time tags are NTP 64-bit fixed-point seconds-since-1900 (32.32) — a *wall-clock* scheduling stamp [4]. Wall-clock is non-monotonic (NTP slew, leap seconds) and the wrong tool for *measuring intervals*; we keep the NTP-style UTC only in the anchor, for human/video correlation, and use monotonic nanos for everything event-level.

**Absolute vs delta encoding.** Standard MIDI Files store a *delta time* (variable-length quantity) since the previous event, with `division` = ticks-per-quarter and a tempo meta-event giving microseconds-per-quarter [1][2]. Delta-encoding is compact and is the right call when the medium is reliable and you stream strictly in order. **For this format, store absolute `u64` nanos-since-anchor instead**, because:

- The recorder rib can *drop* events on overflow ([event-graph-arch.md](event-graph-arch.md) §4). With delta-times a dropped or torn frame silently shifts *every subsequent* event in time. Absolute stamps make a drop a local, detectable gap (and the sequence number names it).
- Absolute stamps are sortable and seek-friendly with no decode-from-start. `u64` nanos spans ~584 years — never a range concern.
- The compactness loss is small and irrelevant: the recorder is off-spine, and the file can be re-encoded to a delta/columnar form for distribution (§3).

**Ordering, and why cross-rib ordering is a non-problem at capture.** Because there is a *single* recorder tapping the *single* spine-emission stream, the file is already one total order — the order the spine produced events. We are not merging N rib outputs. The only ordering subtlety is *replay*: when a recorded stream is re-injected and fans back out to live ribs, each rib must receive events in the recorded order with the recorded inter-event timing. That is guaranteed by replaying from the single ordered log through the same fan-out, so no rib can reorder relative to another beyond what live play already does. Keep `(timestamp, sequence)` as the sort key so equal-timestamp events (possible at ns granularity for a chord burst) have a stable, reproducible order.

## 3. Container choice

**Decision: an append-only stream of length-prefixed, type-tagged binary frames, behind a fixed file header.** This is the journal/append-log pattern [6]: a magic number marks a known start, each frame carries a type and a payload length, and recovery just replays to the last intact frame.

On-disk shape (this is the *format*, not a Rust type — `HexEvent`/sinks stay HAND-CODED/DELEGATABLE):

```
FILE  := HEADER  FRAME*
HEADER:= magic "LTNR" | u16 format_version | u16 schema_version
       | u64 monotonic_anchor_ns | u64 wallclock_utc_unix_ns
       | varint config_len | config_blob[config_len]      // layout+tuning+graph id/blob
FRAME := varint payload_len | u8 record_type | payload[payload_len-1]
```

`record_type` distinguishes **Event**, **Meta** (seed, tick, state-snapshot, marker/annotation), and future kinds. Crucial property: because every frame is length-prefixed, **a reader that does not recognise a `record_type` skips it by length** and keeps going — forward-compatibility for whole record kinds (§5). A frame torn by a crash mid-write is detected (short read / length runs past EOF) and the file is truncated to the last good frame on open.

Why this over the alternatives:

| Option | Verdict | Reasoning |
|---|---|---|
| **Length-prefixed framed log** (chosen) | ✅ | Append-only (no seek-back to patch a track length), crash-truncatable, skippable, streamable to disk as events arrive. Matches the recorder-as-rib model and the lossy-hostile drop semantics. |
| **SMF-like** (header declares track count; track chunk has a length; delta-times) | ❌ for live capture | You must know the track byte-length before writing it [1][7]; that fights append. 7-bit values and MIDI-channel framing can't represent `(q,r)`, ns timestamps, or arbitrary `HexEvent` kinds without abuse. *Borrow* its good idea — a self-describing tagged-record stream with a tempo/clock map — not its container. |
| **Columnar** (Arrow/Parquet: one array per field) | ❌ live / ✅ derived | Columnar is excellent for *analysis* (scan all pressure samples, vectorize) but wants the whole column before flush and is hostile to incremental append + partial-write recovery. Recommendation: keep the live file as the framed log; provide an *offline exporter* to columnar for analysis/remix. |
| **Text (JSON/CSV per line)** | ⚠️ debug only | Human-readable and trivially appendable (NDJSON), but bulky for high-rate poly-AT and lossy for exact floats. Fine as an opt-in debug sink; not the archival format. |

**Inner-body serde format.** The framing above is format-owned. The *event payload* needs a serde codec, and this is the one place coupled to `HexEvent`:

- **`bincode`** — fastest, smallest-effort, but not self-describing and fixed-layout: adding a field or enum variant silently breaks old data unless you version-gate the decoder [3-class].
- **`postcard`** — `no_std`, compact (~70% of bincode size [5]), varint-encoded; enum variant = `varint(u32)` discriminant + fields. Explicitly **not self-describing**; "backwards/forwards compatibility … is outside the scope of the wire format" and adding fields/variants (or `serde(skip)` in the wrong place) breaks decode [3]. Great for transport, risky for decade-long archives unless paired with strict schema versions.
- **MessagePack (`rmp-serde`)** — self-describing; with struct-as-map it tags fields by name, so an old reader can **skip unknown fields** and a new field defaults cleanly. Larger on the wire and a bit slower, but that cost is invisible off-spine and buys archival durability.

**Recommendation:** because the Recorder is off the spine (serializer latency is irrelevant) and these files are *archives that must outlive `HexEvent`*, lean to a **self-describing body (MessagePack struct-maps)** *or* keep `postcard`/`bincode` and commit to a strict `schema_version` + a decoder-per-version. Either is defensible; the framing + `schema_version` make the choice reversible. State it as an open question, below.

## 4. Replay semantics

Replay reads the header, rebuilds the graph from the captured config (or a referenced config), then walks frames:

- **Real-time replay (default).** Take a fresh start `Instant`; for each event, sleep/schedule until `new_start + recorded_t`, then inject it at the fan-out point exactly as ingest would. This reproduces inter-event timing faithfully. (Note: replay's *own* latency to sound is a fresh measurement — you are reproducing *gestures and their timing*, not the original machine's jitter.)
- **As-fast-as-possible.** Ignore timestamps; feed events in order. For offline analysis, columnar export, batch re-render.
- **Time-scaled.** Multiply `recorded_t` by a factor for slow-motion study or tempo-shifted remix.

**Determinism — the honest caveat.** Pure gesture replay reproduces the performance **iff the graph is a deterministic function of the recorded inputs.** It is *not*, by default, because of three non-gesture inputs flagged across the docs:

1. **`tick`-driven drift / generative nodes** ([clock-source.md](clock-source.md), MUSIC §4) evolve on a clock, with random walks. Replaying gestures alone re-runs the drift from scratch, diverging.
2. **RNG** seeds inside those nodes.
3. **The OSC state back-channel** (README I/O table) — harmony/transport arriving from Ableton/TD — which the original run consumed but which won't exist on replay.

Two strategies, and the format supports both via meta-records:

- **Input capture (compact, requires determinism):** record the RNG seed(s), the `tick` log (or cadence + anchor), and inbound OSC-state events (as `source`-tagged events). Replay re-drives the same deterministic graph → bit-identical tuning. Smallest file; brittle if any node is non-deterministic or the binary changes.
- **State capture (robust, larger):** additionally write **periodic tuning/state snapshots** (a Meta record: "at `t`, the active tuning table was X"). Replay can *resync* to the nearest snapshot instead of trusting determinism, and an analyzer can read the actual tuning at any instant without simulating the graph. Recommended belt-and-suspenders: input-capture as primary, periodic snapshots as ground-truth checkpoints.

Determinism is a property of the *graph*, not the file — so the file's job is to capture *enough* to make replay possible under either strategy and to *verify* it (compare replayed snapshots to recorded ones).

## 5. Versioning & extensibility (surviving `HexEvent` evolution)

`HexEvent` is HAND-CODED and explicitly expected to change (CLAUDE.md "hand-code first decision"). The format must not die when it does. Layered versioning:

1. **`format_version` (u16 in header)** — the *framing* grammar (magic, frame = `len|type|payload`, header layout). This should change almost never; it is format-owned and independent of `HexEvent`.
2. **`schema_version` (u16 in header)** — the *event/meta body* schema. Bump it whenever `HexEvent`'s recorded shape changes. A reader matches `schema_version` to the right decoder; refuses (clearly) versions it predates.
3. **`record_type` tag (u8 per frame)** — lets you add *new kinds of record* (a new event kind, a new meta type, annotations, chapter markers) without touching old readers: unknown types are length-skipped (§3). Reserve a range for experimental/user types.
4. **Field-level tolerance** — choose the inner codec so *adding a field* to an existing record is non-breaking: self-describing (MessagePack) skips unknown fields natively; with `postcard`/`bincode`, achieve the same by appending new fields at the **end** within a `schema_version`, or by bumping `schema_version` and keeping the old decoder. Never reorder or retype an existing field within a version — that is the silent-corruption trap both non-self-describing formats share [3].

**Rule of thumb:** the *frame envelope* is forever; the *body* is versioned and allowed to churn with `HexEvent`. Because the envelope carries length and type, a five-years-newer file still *parses structurally* on an old reader (it can count frames, read timestamps, skip bodies it can't decode) even when it can't fully interpret every payload. That graceful degradation is the whole point of separating the two layers.

## Open questions for Tyler

- **Inner codec: self-describing vs. compact-versioned?** MessagePack struct-maps (durable, skips unknown fields, larger) vs. `postcard`/`bincode` + strict `schema_version` decoders (compact, fast, brittle). The framing makes this reversible; pick the default. (Leaning MessagePack for archives given the recorder is off-spine.)
- **Capture point: pre-tuning gesture stream, or also a parallel "post-tuning" tap?** Recording only the raw gesture stream is the minimal, fully-reconstructing choice — but do you also want a redundant post-tuning record for forensic comparison against replay? (Couples to where the Recorder rib taps the spine.)
- **Determinism strategy: input-capture, state-capture, or both?** Whether drift/generative nodes are required to be deterministic-from-seed, or whether periodic state snapshots are the contract. This is really a *node-design* decision the format merely serves.
- **`(q,r)` vs `key_index` in the record** — mirrors [lumatone-midi-input.md](lumatone-midi-input.md) OQ3. Store whatever the `HexEvent` carries; do not synthesize the other (that crosses into HAND-CODED lattice math).
- **Drop policy in the file:** on a recorder-rib overflow, write an explicit "dropped N here" meta-record, or rely solely on the sequence-number gap? Explicit is friendlier to analysis tools.
- **Config: embed or reference?** Inline the full layout/tuning/graph blob in the header (self-contained archive) vs. store a content hash and resolve against a config store (smaller, but the archive isn't standalone).

## References

1. CCRMA — *Standard MIDI File Structure* (header/track chunks; `division` = ticks-per-quarter; delta-time as variable-length quantity; meta-events `FF type len data`; tempo = µs/quarter). https://ccrma.stanford.edu/~craig/14q/midifile/MidiFileFormat.html
2. MD_MIDIFile — *MIDI Beat Time Considerations* (delta-time relative to previous event; ticks-per-quarter + tempo meta-event). https://majicdesigns.github.io/MD_MIDIFile/page_timing.html
3. The Postcard Wire Specification — *Wire Format* (not self-describing; shared schema required; enum = `varint(u32)` discriminant; backward/forward compat is out of scope; `serde(skip)` caveat). https://postcard.jamesmunns.com/wire-format.html ; jamesmunns/postcard README. https://github.com/jamesmunns/postcard
4. OpenSoundControl 1.0 Specification — OSC Time Tag = 64-bit NTP fixed-point (32 s since 1900 . 32 fraction); bundle scheduling semantics. https://opensoundcontrol.stanford.edu/spec-1_0.html
5. LogRocket — *Rust serialization: what's ready for production* (bincode fastest; MessagePack smallest/most-interop; postcard compromise + embedded). https://blog.logrocket.com/rust-serialization-whats-ready-for-production-today/
6. Append-only / journal log patterns — magic-number frame start, frame type + payload length, sequence numbers, replay-to-last-consistent-point recovery; Log-structured storage. https://en.wikipedia.org/wiki/Log-structured_file_system ; http://blog.notdot.net/2009/12/Damn-Cool-Algorithms-Log-structured-storage
7. Somascape — *MIDI file technical specification* (chunk = 4-char id + 32-bit length; track length must be known/declared). http://www.somascape.org/midi/tech/mfile.html

*Cross-links:* [research/event-graph-arch.md](event-graph-arch.md) (Recorder as a lossy-hostile rib; backpressure/drop semantics), [research/lumatone-midi-input.md](lumatone-midi-input.md) (`HexEvent` fields, poly-AT no-per-sample-alloc, `(q,r)` vs id), [research/clock-source.md](clock-source.md) (`tick`/drift determinism, what makes replay non-deterministic).
