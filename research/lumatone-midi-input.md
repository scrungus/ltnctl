# Lumatone MIDI Input — 280-key addressing & poly-aftertouch

> **Status:** complete (one sub-part — exact poly-AT update rate — blocked pending official confirmation; marked inline)
> **Class:** REFERENCE
> **Build phase:** A foundational
> **Priority:** P0 (gap)
> **Depends on:** none
> **Blocked on:** Lumatone support — exact polyphonic-aftertouch scan/update rate (Hz) and whether the board emits *unsolicited* board→host SysEx. Everything else here is confirmed from the manual + open-source firmware definitions.

## TL;DR

- A key press leaves the board as **ordinary MIDI 1.0 channel-voice messages** — Note On `0x9n`, Note Off `0x8n`, **Poly Key Pressure `0xAn`**, CC `0xBn` — where `n = channel − 1`. The ingest layer parses standard MIDI; there is nothing exotic on the wire.
- The Lumatone is a **dumb 280-key position sensor**. Each key is *configured* (over SysEx) to emit a unique `(note, channel)` that encodes **position only**. 280 > 128, so **channel is used as an address extension**. The project convention: `key_index = (channel − 1) × 128 + note`.
- The board's surface is **5 "octave boards"/sections of 56 keys** (5 × 56 = 280). Physically, SysEx addresses keys as `(board 1–5, key 0–55)`; over MIDI-in you only ever see the *logical* `(note, channel)`. **These are two different coordinate systems** — do not conflate them.
- **Polyphonic aftertouch** is true per-key `0xAn note pressure` (7-bit), spec'd for **up to 15 keys simultaneously**. A single held key emits an ongoing pressure stream — this is the "continuous sample, not a note" case the `HexEvent` must model without allocating per sample.
- Keys have **three types**: Note On/Off, Continuous Controller (a 1–127 fader), and **Lumatouch** (note that becomes a fader once you press past the aftertouch threshold). Velocity is curve-shaped per mapping.
- **Pitch/mod wheels and the two pedals each send on their own configurable channel (default 1)** — they will collide with key addresses unless moved. Decoding `(note, channel) → position` is the **delegatable** ingest step; `position → (q,r) → pitch` is **HAND-CODED** and is *not* written here.

---

## 1. Two coordinate systems — keep them separate

There are two distinct ways a key is "addressed," and the ingest layer only sees one of them:

| | Physical (config side) | Logical (input side) |
|---|---|---|
| Used by | SysEx key-config commands (`CHANGE_KEY_NOTE 0x00`, `SET_KEY_COLOUR 0x01`, …) | The note/poly-AT/CC messages the board emits when you play |
| Address | `(board index 1–5, key index 0–55)` | `(note 0–127, channel 1–16)` |
| Who sets it | lumactl, once, on startup (the "raw layout" push) | Whatever `(note, channel)` you stored in that physical key |
| Who decodes it | the SysEx layer (see `research/lumatone-sysex.md`) | the MIDI ingest layer (this doc) |

The board's firmware header confirms the physical side: the SysEx frame carries a board-index byte (at message offset `BOARD_IND` = 0x3; its value selects a physical board, `BOARD_OCT_1..5` = boards 1–5, with `BOARD_SERVER` = 0 reserved for global/server commands) and each board holds 56 keys (`BoardGeometry.cpp` builds the "56-key subset" lines; `RESET_BOARD_KEYS`, per-board GET/SET commands all key off the board index). **The note-on a key produces, however, is entirely the `(note, channel)` you wrote into it** — the firmware does no position-to-pitch logic. That is exactly the "dumb surface, smart software" model from `CLAUDE.md`.

> Practical consequence: the *layout push* writes `(note, channel)` into each physical `(board, key)`; *ingest* inverts `(note, channel)` back to a position. The two halves must agree on the same convention, but they are different code paths.

## 2. 280-key raw addressing over MIDI-in

### Per-key attributes (from the manual, Ch. 6 "The Attributes of a Key")

Each key carries four editable attributes: **Key Type**, **Key Colour**, **Note # (0–127)**, **Channel (1–16)**. The manual is blunt about the philosophy in *"Mappings: MIDI Notes, Not Musical Notes!"* — a mapping "purposefully only assigns MIDI note numbers (0-127) to keys"; the board is **pitch-agnostic**. That is the license to treat `(note, channel)` as pure position.

### The address-extension convention

Because 280 keys exceed the 128 notes available on one MIDI channel, **channel becomes the high bits of a position index**. The project's chosen identity (from `README.md` / `CLAUDE.md`):

```
key_index = (channel − 1) × 128 + note          # forward (build the layout)
channel   = key_index // 128 + 1                 # inverse (ingest)   ← the delegatable decode
note      = key_index mod 128
```

Worked examples under this convention:

| key_index | channel | note | notes |
|---:|---:|---:|---|
| 0   | 1 | 0   | first key |
| 127 | 1 | 127 | last key that fits on ch.1 |
| 128 | 2 | 0   | rolls onto ch.2 |
| 142 | 2 | 14  | 142 − 128 = 14 |
| 255 | 2 | 127 | |
| 256 | 3 | 0   | |
| 279 | 3 | 23  | 280th key |

So 280 keys pack densely into **channels 1–3** (channel 3 uses only notes 0–23). The decode is a one-line `divmod` plus a fixed position-table lookup — see §6; it is **deliberately not written here**.

### Alternative: one-channel-per-section (the Editor's default style)

The official Lumatone Editor's *Auto-Incrementing Channels and Notes* tool builds layouts the other way: you set a starting note, **"Notes-Per-Click"** bumps the note as you click keys, and **"Channels, After Note #"** rolls to the next channel after a threshold. The manual's worked example uses **56** as that threshold, so section 1 → channel 1, section 2 → channel 2, …, section 5 → channel 5, each holding 56 keys. The manual even adds a tip: *incrementing the channel based on the size of your tuning, rather than the full 128-note range, can make tuning/mapping coordination easier.*

Both are valid raw layouts; **lumactl owns the choice because it generates and pushes the layout** (it is not bound to the Editor). The trade is: `(channel−1)×128+note` is dense (3 channels, trivial `divmod`) but its channel boundaries don't line up with the physical 56-key boards; the 56-per-channel scheme makes **channel == board/section**, leaves note headroom for transpose, and matches the firmware's physical board index — at the cost of "spending" 5 channels instead of 3. (This is surfaced as an Open Question, not decided here.)

### Invariant that matters for ingest

Whatever scheme is chosen, **every one of the 280 keys must get a globally unique `(note, channel)`**. Note Off and Poly Key Pressure both re-address a key by its `(note, channel)`, so a duplicate would make the inverse decode — and note-tracking — ambiguous. Treat uniqueness as a hard invariant of the generated layout.

## 3. Polyphonic aftertouch transmission

### Message form

The Lumatone emits **MIDI Polyphonic Key Pressure**, status `0xAn` (n = channel−1), data bytes `[note, pressure]`, with **7-bit pressure (0–127)**. This is *per-note* aftertouch — **not** Channel Pressure (`0xDn`), which is monophonic. The manual (Ch. 4) states each key "is able to engage aftertouch independently from all other keys," and the spec sheets confirm **polyphonic aftertouch for up to 15 keys simultaneously**.

Because `0xAn` re-uses the same `(note, channel)` address as the key's note-on, **aftertouch decodes to a position with the exact same logic as a note** — no separate addressing path. A held key produces: one `0x9n note vel`, then a *stream* of `0xAn note pressure` while pressure changes, then `0x8n note vel`.

### Behaviour shaped by SysEx config (affects what ingest sees)

These live in the firmware command set (detail in `research/lumatone-sysex.md`) but they change the input stream's shape, so note them here:

- **`SET_AFTERTOUCH_FLAG 0x0E`** — global enable; poly-AT (and Lumatouch) only stream if this is on.
- **`SET_AFTERTOUCH_TRIGGER_DELAY 0x3F`** — the dead time between a note-on and the *start* of aftertouch emission for that key. So the pressure stream begins slightly after the note, not coincident with it.
- A **128-entry aftertouch lookup table** (`SET_AFTERTOUCH_CONFIG 0x10`) maps raw sensor pressure → transmitted 0–127 value, plus per-board max-threshold/sensitivity (`GET_AFTERTOUCH_MAX 0x1B`, `SET_KEY_AFTERTOUCH_SENSITIVITY 0x2C`). The board does the curve; ingest receives the already-shaped 7-bit value.

### ⛔ GAP — update rate / resolution

The **exact poly-AT scan/update rate (Hz)** and any internal change-threshold/decimation are **not published** in the manual or the open-source editor. What is known: values are 7-bit, capped at **15 concurrent keys**, gated by the trigger delay. *Action:* confirm the per-key update rate with Lumatone support. Until then, size buffers for the worst case implied by the spec (see below) rather than an assumed Hz.

### Implications for the `HexEvent` / ring buffers (no per-sample alloc)

This is the architectural reason poly-AT matters (and ties to the `HexEvent` design note in `README.md`):

- A single held key is a **continuous pressure curve**, modelled as a sequence of timestamped *aftertouch-sample* events — "a sample of what a key is doing," not "a note." The event type must carry a pressure value + key address + monotonic timestamp.
- **Concurrency is bounded: ≤ 15 simultaneous pressure streams.** That is a hard, spec-given upper bound on live aftertouch sources — useful for fixed-capacity sizing of any per-key state table and of the SPSC ring buffers feeding the ribs.
- **Do not allocate per sample.** The pressure stream is high-frequency by nature; each sample must reuse a fixed-size, `Copy`-able event (no `Box`, no `String`, no per-event heap). The point of the bounded-15 fact is that *all* aftertouch state fits in a small fixed array — the hot path never grows.
- These are *design constraints to inform Tyler's `HexEvent`*, not a definition. The event type and its stream representation are **HAND-CODED**.

## 4. Continuous-controller keys, Lumatouch & velocity

The firmware key-type enum is authoritative: `noteOnNoteOff = 1`, `continuousController = 2`, `lumaTouch = 3` (plus disabled states). Per the manual (Ch. 4 / Ch. 6 "Key Types"):

- **Note On/Off** — the default. Press → `0x9n note vel`; release → `0x8n note vel` (or note-on with velocity 0). Velocity-sensitive.
- **Continuous Controller (CC)** — the key acts as a **bidirectional fader**: it "continuously reads the position of the key," sending **1 at the top position and 127 fully depressed**. Configured with a CC number + channel; on the wire it is `0xBn controller value`. Good for filter cutoff, expression, volume, etc.
- **Lumatouch** — a **hybrid**: behaves as a Note On/Off key until you press *past* the aftertouch threshold, at which point the key "converts to a continuous controller, allowing the performer to control their chosen aftertouch parameter across the full range of key travel." **Requires polyphonic aftertouch enabled**; if it isn't, Lumatouch keys silently revert to Note On/Off. A `SET_LUMATOUCH_NOTE_OFF_DELAY 0x41` governs how the note-off is timed after release.
- **Velocity Sensitivity** — all 280 keys are velocity-sensitive; the velocity *curve* is per-mapping and editable (firmware `SET_VELOCITY_CONFIG`/`SET_VELOCITY_INTERVALS`). Ingest just receives the resulting 0–127 velocity; curve shaping happened in firmware (a *second*, optional velocity-shaping node in lumactl is a separate, delegatable concern once the `Node` trait exists).

For ingest, the key types collapse to **two wire shapes**: note-style messages (`0x8n/0x9n/0xAn`, addressed by note) and CC messages (`0xBn`, addressed by CC number). The *type* of a key is layout metadata lumactl already knows from the layout it pushed; it need not be re-derived from the wire.

## 5. Channel usage across the board & what the host sees

Two independent users of the 16 channels:

1. **Keys** — channels carry *position bits* (§2). Under `(channel−1)×128+note` the host sees note/poly-AT traffic on **channels 1–3**; under 56-per-channel, on **channels 1–5**.
2. **Peripherals** — the **pitch wheel, mod wheel, expression pedal, and sustain pedal each have an independently configurable MIDI channel**, defaulting to **channel 1** (firmware `SET_PERIPHERAL_CHANNELS 0x3C`; `PeripheralChannelSettings { pitchWheel=1, modWheel=1, expressionPedal=1, sustainPedal=1 }`). On the wire these are Pitch Bend `0xEn`, Mod = CC 1, Expression = CC 11, Sustain = CC 64 (standard CC assignments), `INVERT_SUSTAIN_PEDAL 0x45` available.

> **Collision warning (actionable):** peripherals default to **channel 1**, which is *also* a key-address channel in both addressing schemes. A pitch-bend or sustain message arriving on channel 1 is indistinguishable, by channel alone, from key traffic. Mitigation: on startup, push the peripherals to a channel **outside** the key-address range (e.g. channel 16) via `SET_PERIPHERAL_CHANNELS`, so ingest can branch cleanly: "key channels" vs "peripheral channel." This is a layout/SysEx-push decision; flag it in `research/lumatone-sysex.md`.

### Board→host state

There is **no streamed board→host SysEx during play** that ingest must service — musical data is plain channel-voice MIDI. The board *does* answer SysEx **requests**: every `GET_*` command returns data, and commands return an answer code `NACK 0x00 / ACK 0x01 / BUSY 0x02 / ERROR 0x03 / STATE 0x04`. This matters to the SysEx layer (config readback, firmware version via `GET_FIRMWARE_REVISION 0x31`, serial via `GET_SERIAL_IDENTITY 0x23`), **not** to the real-time ingest path. *(Whether any firmware revision emits unsolicited state is the second item to confirm with support.)*

## 6. What ingest must decode vs. what is deferred

**Ingest layer (DELEGATABLE — but not written in this doc):**
- Parse standard MIDI 1.0 channel-voice messages off the `midir` callback: `0x8n/0x9n` (note on/off + velocity), `0xAn` (poly key pressure), `0xBn` (CC), `0xEn` (pitch bend), with `channel = n + 1`.
- Branch peripheral channel(s) away from key channels (§5).
- Invert the addressing convention `(note, channel) → key_index → position`. This is "a formula plus a small fixed table, not a parser" (`CLAUDE.md`). **It is delegatable, and intentionally left unwritten here** so the convention is documented without pre-empting the implementation.
- Stamp a **monotonic capture-time timestamp** (load-bearing for the latency harness) and hand a normalized event onward.

**Deferred / off-limits:**
- `position → (q, r)` axial hex coordinates: the inverse of the addressing convention plus the board's hex geometry — **delegatable, later** (see `research/iso-lattice-math.md` for the lattice the coordinates live in). Not written here.
- `(q, r) → pitch` under an EDO/JI tuning: **HAND-CODED.** This is the discrete-math heart of the project (`CLAUDE.md` §HAND-CODED). **Not written, not sketched.**
- The `HexEvent` type, the `Node`/`Sink` traits, the spine, the ring buffer, the latency harness: **HAND-CODED.** §3's bounded-15 / no-per-sample-alloc points are *inputs to Tyler's design*, not a definition.

Output-side channel use (MTS-ESP is channel-agnostic; the fallback pitch-bend path uses channel-per-note) is a separate concern — see `research/midi-protocol-choice.md`.

---

## Open questions for Tyler

1. **Which addressing scheme for the raw layout?** Dense `(channel−1)×128+note` (3 channels, trivial `divmod`) vs. 56-keys-per-channel (channel == physical board/section, note headroom, matches firmware board index). This decides both the layout push and the ingest decode.
2. **Which channel for peripherals?** Pick a key-free channel (e.g. 16) and push it on startup so ingest can branch peripherals vs keys unambiguously — or accept channel-1 ambiguity and disambiguate by message type only.
3. **Carry `(q,r)` at ingest or resolve later?** (Also raised in `README.md`.) The decode is cheap; the question is whether the event carries coordinates or an opaque key id that the tuning node resolves.
4. **Aftertouch sample policy.** Given the unknown native rate, will ingest pass every `0xAn` through, or decimate/threshold to cap the rate into the ribs? (Affects ring-buffer sizing and visual smoothness, not pitch.)
5. **Do we ever ingest peripheral data at all** (pitch/mod/pedals), or ignore everything except keys for v1?

## Blocked / to confirm with Lumatone support

- **Exact polyphonic-aftertouch update rate (Hz)** and any internal change-threshold/decimation per key.
- Whether the **15-simultaneous-keys** figure is a hard firmware cap or a sensing guideline, and what happens at the 16th.
- Whether any firmware revision emits **unsolicited board→host SysEx** (state/key events) that ingest would need to tolerate.

## References

1. **Lumatone User's Guide, Version 1.21 (Fall 2024)** — local: `research/Lumatone+Manual+1.21.pdf`. Ch. 1 *General Overview* (280 keys, all velocity-sensitive, poly-AT over MIDI); Ch. 4 *Features and Functions* (Note On/Off, Continuous Controller, Lumatouch, Velocity Sensitivity, Polyphonic Aftertouch, Sections = 5×56 keys, Key Colour, Mappings, Preset Buttons); Ch. 6 *Creating Mappings* — *"Mappings: MIDI Notes, Not Musical Notes!"*, *Assign Keys* (5 sections of 56), *The Attributes of a Key* (Key Type / Colour / Note 0–127 / Channel 1–16), *Auto-Incrementing Channels and Notes*, *Key Types*, *A Word About Lumatouch*.
2. **Lumatone — Features and Specs.** https://www.lumatone.io/features ("280 rising hexa-keys assignable to any MIDI note or channel"; "Polyphonic Aftertouch for up to 15 keys simultaneously"; "Velocity sensitive with customizable curves"; 5-pin MIDI DIN In/Thru/Out + USB Type-B).
3. **Lumatone — Details + Specifications.** https://www.lumatone.io/details-specs (confirms 280 keys; poly-AT "up to 15 keys simultaneously"; per-key Note/Channel MIDI values).
4. **TerpstraSysEx.2014 — `Source/LumatoneFirmwareDefinitions.h`** (open-source Lumatone Editor). https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/LumatoneFirmwareDefinitions.h — SysEx opcode set (`CHANGE_KEY_NOTE 0x00`, `SET_AFTERTOUCH_FLAG 0x0E`, `SET_AFTERTOUCH_TRIGGER_DELAY 0x3F`, `SET_LUMATOUCH_*`, `SET_PERIPHERAL_CHANNELS 0x3C`, `GET_*` readbacks); answer codes `NACK/ACK/BUSY/ERROR/STATE`; `LumatoneKeyType` enum (`noteOnNoteOff=1, continuousController=2, lumaTouch=3`); `PeripheralChannelSettings` defaults (all channel 1); `BOARD_IND` physical board addressing.
5. **TerpstraSysEx.2014 — `Source/TerpstraMidiDriver.cpp`.** https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/TerpstraMidiDriver.cpp — aftertouch enable/trigger-delay/lookup-table command framing; per-board addressing.
6. **TerpstraSysEx.2014 — `Source/BoardGeometry.cpp`.** https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/BoardGeometry.cpp — "56-key subset" octave-board geometry (5 boards × 56 = 280).
7. **tangybbq/dlb-lumatone** (Rust layout generator). https://github.com/tangybbq/dlb-lumatone — `.ltn` raw-layout examples (e.g. `factory-10-56.ltn`, single-channel vs multi-channel layouts) and group/key fill regions, corroborating the section/channel addressing in practice.
8. **MIDI 1.0 channel-voice message reference** (status bytes `0x8n`–`0xEn`; Poly Key Pressure `0xAn` is per-note, Channel Pressure `0xDn` is monophonic). The MIDI Association. https://midi.org/summary-of-midi-1-0-messages

*Cross-links:* `research/lumatone-sysex.md` (the config/LED command set and the layout push), `research/iso-lattice-math.md` (position → (q,r) → pitch lattice), `research/midi-protocol-choice.md` (output-side channel/MTS-ESP decisions).
