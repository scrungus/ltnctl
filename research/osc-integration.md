# OSC Integration — out→TouchDesigner, in←Ableton/TD

> **Status:** complete (inbound address conventions partly blocked — see inline + Blocked-on)
> **Class:** REFERENCE
> **Build phase:** B architecture/ribs
> **Priority:** P1 (gap)
> **Depends on:** research/clock-source.md, research/consonance-model.md, research/startup-choreography.md
> **Blocked on:** TouchDesigner/Ableton OSC addresses are project-local conventions, not a universal spec. The outbound namespace is ours to define (stable). The inbound "current harmony" back-channel is **not** a native AbletonOSC property — it needs a Max for Live emitter whose addresses we choose. Confirm exact strings during integration.

## TL;DR
- OSC is the **control** path only. Audio→TD spectrum is a separate, parallel path that never touches lumactl (§6).
- Transport: **UDP on localhost**, one OSC packet per datagram, ~µs loopback latency, **32-bit floats** (full resolution, not 7-bit MIDI).
- **Outbound** (lumactl→TD): we own the namespace. One address per parameter (`/td/<group>/<param>`), normalized `0..1` or `-1..1`, **never summed** — separability is the whole aesthetic. Decimate continuous streams to TD's frame rate; last-value-wins makes that safe.
- **Inbound** (Ableton/TD→lumactl): AbletonOSC exposes Live's state under `/live/...` on UDP **11000 in / 11001 out** via a `get/set/start_listen/stop_listen` grammar. Tempo/beat/track-active are native; **musical harmony is not** and must come from a Max for Live device.
- The OSC sink is **DELEGATABLE**. It implements the `Sink` trait against `rosc` (`OscMessage`, `OscType`, `encoder::encode_into`). This doc specifies the wire conventions; it does not implement the sink.

---

## 1. OSC essentials relevant here

OSC ("Open Sound Control") 1.0 is a content format, not a transport. The pieces that matter for us:

**Address pattern.** An OSC-string beginning with `/`, organized as slash-separated parts forming a symbolic tree (e.g. `/td/filter/cutoff`). Names may use any printable ASCII **except** space and the reserved characters `# * , / ? [ ] { }`. A receiver's *method* is matched against the incoming pattern; patterns may contain wildcards `?` (one char), `*` (zero or more), `[abc]` / `[a-z]` / `[!…]` (character class), `{foo,bar}` (alternation). We will send fully-literal addresses outbound; wildcards matter mostly for **inbound** routing/filtering.

**Type tag string.** A comma-prefixed string naming each argument's type, in order. Standard tags: `i` int32, `f` float32, `s` OSC-string, `b` blob. Optional tags worth knowing: `T` true, `F` false, `N` nil, `I` infinitum, `t` timetag, `d` float64, `h` int64, `c` char, `m` MIDI, `r` RGBA. Our outbound traffic is overwhelmingly `,f` (one float) or `,ff…` (a few floats).

**Message.** Address pattern + type tag string + the binary arguments, in that order.

**Bundle.** The 8-byte OSC-string `#bundle`, a 64-bit time tag, then a sequence of (`int32` size, element bytes) pairs. Each element is itself a message or a nested bundle. Bundling groups messages for **atomic delivery** (they arrive and are applied together).

**Time tag.** 64-bit fixed point, NTP format: high 32 bits = seconds since 1900-01-01, low 32 bits = fractional second. The reserved value **`1`** (63 zero bits then a 1) means **"immediately."** For a realtime localhost rig we use *immediately* — we are not scheduling the future, we are minimizing latency. See §4 for why TD's timetag handling means you should not rely on future-scheduling anyway.

**Alignment.** Every atomic unit is a multiple of 4 bytes; OSC-strings and blobs are null-padded to the next 4-byte boundary; total packet size is always a multiple of 4. `rosc` handles all padding — listed here only so byte sizes in a packet capture read sanely.

**Transport: UDP on localhost.** Each OSC packet is exactly one UDP datagram (no framing needed; the datagram boundary *is* the packet boundary). Loopback (`127.0.0.1`) transit is microseconds and never hits a NIC. macOS `lo0` MTU is 16384, so a packet of a few hundred bytes — even a bundle of dozens of messages — never fragments. UDP is connectionless and unreliable *in principle*; on loopback the only realistic loss is **socket buffer overflow under burst** (§4).

**Control-rate floats, not 7-bit.** This is the headline reason OSC exists in this rig. A MIDI CC is 7-bit (128 steps); aftertouch likewise. OSC carries native `f32`, so an aftertouch-driven fog density or filter-cutoff visual gets ~24 bits of usable resolution and no stair-stepping. Send the *transformed* value at full float precision; do not quantize to MIDI ranges on the way to TD.

---

## 2. Outbound: lumactl → TouchDesigner

This namespace is **ours to define and keep stable** — TD just receives whatever addresses we send. Treat it like a public API: pick it deliberately, version it, don't churn it.

**Address naming convention.** Hierarchical, literal, one address per parameter:

```
/td/<group>/<param>
```

Examples: `/td/filter/cutoff`, `/td/particles/density`, `/td/camera/dolly`, `/td/fog/amount`, `/td/color/hue`. Keep `<group>` aligned to TD's scene structure so the receiving network reads cleanly. Reserve a top-level `/td/` prefix so a single `Strip Prefix Segments = 1` on the TD side turns `/td/filter/cutoff` into the channel `filter/cutoff` (rendered `filter_cutoff`).

**Value ranges / normalization.** Normalize at the sink boundary so TD never has to know our internal units:
- Continuous magnitudes (cutoff, density, brightness): **`0.0 .. 1.0`**.
- Bipolar / centered (pan, dolly, tilt, detune-amount): **`-1.0 .. 1.0`**.
- Leave any final scaling/curve to a TD `Math`/`Lookup` CHOP. Sending normalized keeps the contract tuning- and patch-independent.

**Per-parameter separability — never summed.** Each gesture→visual mapping is its **own address with its own value stream.** Aftertouch→fog and filter→camera travel as `/td/fog/amount` and `/td/camera/dolly` independently; nothing is added together into a shared channel. This is the "gesture lock" aesthetic from `MUSIC.md` §5 — the visuals must be separable back to the acts that drove them. Two gestures may ride in one *bundle* (atomic frame), and several floats may ride in one *message* if they're facets of one parameter (e.g. `/td/color/hsv ,fff`), but distinct musical gestures never collapse into one summed value.

**Silent-gesture channels.** Some OSC streams have **no audio consequence at all** — a held pressure mapped only to a visual. These are first-class: they are simply addresses the spine's tuning/MIDI path never touches, fanned out on the OSC rib only. Nothing about the OSC convention distinguishes them; they're "silent" purely because no audio sink subscribes to that gesture. Name them in their own group if it helps (e.g. `/td/silent/<param>`) so the TD patch documents which controls make no sound.

**Update rates.** Lumatone poly-aftertouch and CC keys can emit dense continuous streams (hundreds of samples/s per key). TD renders at a fixed frame rate (commonly 60 fps). Sending faster than TD consumes only fills queues and fattens the jitter tail for no visible benefit. On the OSC rib, **coalesce/decimate continuous parameters to ~TD frame rate** (e.g. 60–120 Hz), sending the latest value per address per tick. Because TD's OSC In CHOP is **last-value-wins** (a channel holds its last received value until the next message; "Pulse Mode" is the opt-out for one-shot reads), decimation is lossless for continuous controls — you only ever wanted the newest value. Discrete events (a trigger, a snapshot confirm) are sent as they happen, not decimated.

**How TD receives it (OSC In CHOP).** UDP (or multicast UDP), one listen **port**, connectionless (accepts many senders at once). Each incoming address becomes a **channel**; remaining slashes become `_`. `Strip Prefix Segments = N` drops N leading address segments. `OSC Address Scope` filters which channels are created using the same wildcard syntax as §1 (e.g. `^*debug*` to exclude a debug group). `Queued` mode buffers bursts to avoid loss under load. (For string/structured payloads, TD's **OSC In DAT** is the right operator — see §3.)

---

## 3. Inbound: Ableton/TD → lumactl (musical-state back-channel)

This feeds **state-dependent nodes**: the drift node's "musical clock" (`MUSIC.md` §4) and the consonance-aware board (§7, see research/consonance-model.md). lumactl opens a listen socket and treats inbound OSC as another event source folded into the pipeline (the `HexEvent` sketch in `README.md` already anticipates a `state-from-OSC` kind).

**AbletonOSC (ideoforms/AbletonOSC).** A MIDI Remote Script that exposes the Live Object Model over OSC. It **listens on UDP 11000** and **sends replies on 11001** (replies go to the originating IP). Grammar:

```
/live/<object>/get/<property>            [params]   → one-shot query
/live/<object>/set/<property> <value>    [params]   → mutate
/live/<object>/start_listen/<property>   [params]   → subscribe
/live/<object>/stop_listen/<property>    [params]   → unsubscribe
```

A subscription's notifications arrive at the **corresponding `get` address**, carrying the identifying params then the value. Properties relevant to our back-channel:

| Address (subscribe via `start_listen`) | Notify address | Args | Use |
|---|---|---|---|
| `/live/song/start_listen/beat` | `/live/song/get/beat` | `int` beat# | musical clock for drift `tick` (see research/clock-source.md) |
| `/live/song/start_listen/tempo` | `/live/song/get/tempo` | `float` bpm | tempo-locked drift / LFO rates |
| `/live/song/start_listen/is_playing` | `/live/song/get/is_playing` | `int 0/1` | gate generative behaviour to transport |
| `/live/track/start_listen/output_meter_level <id>` | `/live/track/get/output_meter_level` | `id, float` | "track active / energy" lighting (`MUSIC.md` §6) |
| `/live/track/start_listen/mute` / `/solo` `<id>` | `/live/track/get/mute` etc. | `id, int` | which voices are live |
| `/live/clip/start_listen/is_playing <t> <c>` | `/live/clip/get/is_playing` | `t, c, int` | "now playing" hex lighting |

Track floats like `volume`/`panning` are normalized `0..1` / `-1..1`; `output_meter_level` is a `0..1` float meter. Subscriptions are registered **once at startup** (see research/startup-choreography.md) and torn down on shutdown.

> **GAP — current harmony is not native.** AbletonOSC exposes transport, tempo, track/clip state, and device *parameters* — **not** a "current chord / active pitch set." For the consonance/drift nodes' richest mode ("the clock is musical state," `MUSIC.md` §4/§7) you need a **Max for Live** device that observes the notes actually sounding (or the held pitch set) and emits them over OSC. Max does OSC via `udpsend`/`udpreceive` + an OSC-route object (or CNMAT's `OSC-route`); the device computes the pitch set and sends, e.g., `/state/harmony ,iii…` (active pitch classes) or `/state/root ,i`. **We choose these addresses** — they are not standardized. Treat the whole `/state/*` namespace as a lumactl-defined contract the M4L device implements, parallel to how `/td/*` is our contract that TD implements. Confirm/finalize during integration (Blocked-on).

**TD as an inbound source.** If a value originates in TouchDesigner (an LFO, an analyzed visual feature), TD's **OSC Out CHOP** sends channel→address (channel name becomes the address; it timestamps outgoing messages with frame time). For non-numeric or variable state (a chord-name string, a scene label), use the **OSC Out DAT** (sender) / **OSC In DAT** (receiver) — DATs carry arbitrary/variable messages where CHOPs carry fixed numeric channels. lumactl listens identically regardless of sender; the address namespace is what matters.

---

## 4. Bundling, timing, init/handshake, packet loss

**Bundling.** Group messages that must apply on the same visual frame into one **bundle** so they arrive and update together (e.g. all `/td/*` params for one gesture-tick). Use the **immediate** time tag (`1`). Bundling also amortizes syscall overhead — one `sendto` per frame instead of one per parameter — which trims tail jitter on the rib.

**Timing semantics / why not future-schedule.** OSC's time tag *can* request future invocation, but this only works if the receiver implements a scheduler honoring it. TD's OSC In CHOP processes messages **on arrival** (frame-rate sampled), and our entire premise is *minimum* latency on localhost. So: send immediate, schedule nothing, let the value land on TD's next frame. Time tags are used for **atomic grouping**, not deferral. (Clock alignment across processes belongs in research/clock-source.md, not in OSC time tags.)

**Init / handshake / discovery.** OSC 1.0/1.1 defines **no discovery**. Endpoints are configured, not found: lumactl's config carries `td_target = 127.0.0.1:<port>`, an inbound `listen = 127.0.0.1:<port>`, and `ableton = 127.0.0.1:11000` (replies arrive on 11001). Startup choreography (research/startup-choreography.md): (1) bind the inbound socket; (2) send AbletonOSC `start_listen` subscriptions for beat/tempo/track state; (3) optionally emit a one-shot `/td/hello`/heartbeat so the TD patch can confirm the link and initialize defaults. A real discovery layer (**OSCQuery**, a separate HTTP+WebSocket protocol) exists but has only partial TD/Ableton support — treat as optional, not a dependency.

**Packet loss.** UDP does not retransmit. On loopback, loss is essentially zero except under burst overflowing the OS socket buffer. Design so loss is self-healing:
- **Continuous params** are last-value-wins; a dropped packet is corrected by the *next* update (≤ one decimation tick later). Fire-and-forget is correct here.
- **Discrete edges** (triggers, one-shot state changes) are unrecoverable if dropped. Make them **idempotent and periodically refreshed**: re-send current full state on a low-rate heartbeat (e.g. every 250 ms) so a missed edge resolves within one heartbeat. Prefer "here is the current state" messages over "here is a delta."
- Mitigate bursts: enlarge socket send/recv buffers and enable TD's **Queued** mode on the receiver. Keep packet sizes well under the loopback MTU (trivial at our payloads).

---

## 5. The `rosc` crate surface (for the DELEGATABLE sink)

The OSC sink is a leaf implementation of Tyler's `Sink` trait (non-blocking `send` on the spine side; the sink runs on its own rib behind the SPSC ring buffer). It is **not written in this doc** — this is the API map it will be built against. Relevant `rosc` surface:

- **`OscPacket`** — enum: `Message(OscMessage)` | `Bundle(OscBundle)`.
- **`OscMessage`** — `{ addr: String, args: Vec<OscType> }`.
- **`OscBundle`** — `{ timetag: OscTime, content: Vec<OscPacket> }`.
- **`OscType`** — the argument enum: `Int(i32)`, `Float(f32)`, `String(String)`, `Blob(Vec<u8>)`, `Time(OscTime)`, `Long(i64)`, `Double(f64)`, `Char(char)`, `Color(OscColor)`, `Midi(OscMidiMessage)`, `Bool(bool)`, `Array(OscArray)`, `Nil`, `Inf`. Outbound we use `Float` almost exclusively; inbound we pattern-match `Int`/`Float`/`String`.
- **`OscTime`** — `{ seconds: u32, fractional: u32 }`, NTP epoch; implements `From<SystemTime>`. For "immediately," the spec value is `1`.
- **`encoder::encode(&OscPacket) -> Result<Vec<u8>, OscError>`** — convenient but **allocates a fresh `Vec` per call.**
- **`encoder::encode_into(&OscPacket, &mut impl Output) -> Result<usize, OscError>`** plus the **`Output`** trait (and `WriteOutput` wrapper) — writes into a **caller-owned buffer**. Prefer this in the sink: keep one reusable scratch buffer per rib and `encode_into` it, so steady-state operation does no heap allocation. (Ribs *may* allocate per the architecture — the no-alloc rule is the spine's — but reusing the buffer still flattens the rib's own jitter tail, which is good hygiene given the project's tail-latency thesis.) There is also `encode_into_tcp` (length-prefixed) — not needed for UDP.
- **`decoder::decode_udp(&[u8]) -> Result<(&[u8], OscPacket), OscError>`** — for the **inbound** listener: parse a received datagram into an `OscPacket`, returning any trailing bytes. (`decode_tcp` / `decode_tcp_vec` exist for stream transports — not used here.)
- **`address`** module — `OscAddress` / matcher utilities for testing an incoming address against our `/live/*` and `/state/*` patterns when routing inbound state into the right node.

The non-realtime socket I/O (binding, `sendto`/`recv`) belongs to the rib's own thread and may use `std::net::UdpSocket` directly or `tokio` (`CLAUDE.md`: `tokio` only for non-RT I/O, never the spine). The spine's only contact with OSC is a wait-free push of a small value into the rib's ring buffer.

---

## 6. Explicit: the audio/spectrum path bypasses lumactl

OSC is the **control** path only. The sound-reactive path — Ableton master → TouchDesigner `Audio Device In` CHOP → `Audio Spectrum` CHOP — is a **separate, parallel** route that **never passes through lumactl** (`README.md` "two parallel paths into TouchDesigner"; `MUSIC.md` §5). TD computes its own spectrum from the rendered audio. Do **not** route audio back through lumactl to re-derive control values: that adds a full audio-buffer round-trip for zero benefit, and it cannot exist before Serum has rendered sound, whereas the OSC gesture path fires *before the sound exists*. The two paths answer different questions — "what you did" (OSC, instant, separable, can be silent) vs "what it sounds like" (audio, emergent) — and neither reconstructs the other. lumactl owns only the gesture/control half.

---

## Open questions for Tyler

- **Outbound namespace shape.** Lock `/td/<group>/<param>` (and a `/td/silent/*` convention?) now and treat it as frozen API, or let it grow per scene and rely on `Strip Prefix Segments`/`Address Scope` on the TD side to adapt?
- **Inbound `/state/*` contract.** What exactly does the consonance/drift back-channel need — full sounding pitch set, root + quality, or a precomputed candidate set? That decision (research/consonance-model.md) determines the Max for Live device's emitted addresses and types.
- **Clock authority.** Is the drift node's master clock Ableton's `beat` over OSC, lumactl's own monotonic clock, or both with one as truth? (research/clock-source.md.)
- **Heartbeat / refresh rate** for discrete state idempotency — is 250 ms acceptable latency for "now-playing" lighting, or does it need to feel immediate (smaller period, more traffic)?
- **One sink or many?** A single OSC sink multiplexing all `/td/*` addresses, vs. separate sinks per destination (TD, OBS, future targets) each with its own port and ring buffer.

## References

1. The Open Sound Control 1.0 Specification — https://opensoundcontrol.stanford.edu/spec-1_0.html (address patterns, type tags, bundles, time tags, alignment, immediate value).
2. OSC 1.0 examples — https://opensoundcontrol.stanford.edu/spec-1_0-examples.html
3. The Open Sound Control 1.1 Encoding Specification, CNMAT — https://cnmat.berkeley.edu/content/open-sound-control-11-encoding-specification
4. TouchDesigner OSC In CHOP — https://docs.derivative.ca/OSC_In_CHOP (port, UDP/multicast, Strip Prefix Segments, OSC Address Scope, Queued, Pulse Mode).
5. TouchDesigner OSC Out CHOP — https://docs.derivative.ca/OSC_Out_CHOP (channel→address, frame-time timestamping).
6. TouchDesigner OSC In DAT — https://docs.derivative.ca/OSC_In_DAT (string/variable messages).
7. ideoforms/AbletonOSC README — https://github.com/ideoforms/AbletonOSC/blob/master/README.md (get/set/start_listen grammar, ports 11000/11001, song/track/clip properties).
8. AbletonOSC: A unified control API for Ableton Live (Jones, NIME 2023) — https://nime.org/proceedings/2023/nime2023_60.pdf
9. rosc crate docs — https://docs.rs/rosc (OscPacket/OscMessage/OscBundle/OscType/OscTime, encoder::encode + encode_into + Output, decoder::decode_udp, address matching).
10. Cycling '74 Max — OSC via `udpsend`/`udpreceive` + OSC-route (CNMAT) — referenced for the Max for Live harmony emitter.
