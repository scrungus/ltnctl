# Lumatone SysEx Out — Key Config & RGB LED Control

> **Status:** blocked-pending-official-spec
> **Class:** REFERENCE
> **Build phase:** B architecture/ribs
> **Priority:** core #1
> **Depends on:** none
> **Blocked on:** Lumatone Inc. has not published an official SysEx opcode spec. Every command byte, offset, and field below is reverse-derived from the open-source **TerpstraSysEx.2014** editor (the de-facto reference implementation the firmware was built against). Confirm against the official spec when support provides it — especially any **checksum/CRC**, **bulk/flush LED command**, **ACK flow-control timing**, and whether current shipping firmware (2.x) renumbered anything. See §7.

## TL;DR
- **Framing:** `F0` + manufacturer ID **`00 21 50`** + `boardIndex` + `commandByte` + payload + `F7`. The common command is **11 bytes on the wire** (9 data bytes between `F0`/`F7`). **No checksum** in the reference implementation.
- **Addressing:** 5 "octave boards" (sections), `boardIndex` **`0x01`–`0x05`** (`0x00` = server/global). **56 keys/board**, `keyIndex` `0`–`55`. 5 × 56 = **280 keys**. Linear index = `(boardIndex−1)·56 + keyIndex`.
- **Key config:** `CHANGE_KEY_NOTE = 0x00` sets a key's `(note/CC#, channel, keyType)` in one message. This is the primitive lumactl uses to push the raw addressing layout on startup.
- **LED:** `SET_KEY_COLOUR = 0x01`. Modern firmware (≥1.0.11) uses a **12-byte extended form** carrying full **8-bit RGB split into nibble pairs** (MIDI data bytes are 7-bit, so each channel rides as `value>>4` + `value&0xF`). **No batch command exists** in the reference firmware — a full-keyboard refresh is **280 individual messages**.
- **The board is a dumb surface.** Palettes (`.ltp`) and `.ltn` files are *editor-side only*; the board only ever receives literal per-key `(note, channel, keyType)` and per-key `(R, G, B)`. Single source of truth stays in lumactl.
- This doc specifies the wire contract only. The **raw-layout generator** and the **LED sink** are DELEGATABLE and are *not* implemented here — see §6.

---

## 1. SysEx message framing

Every message lumactl sends is a standard MIDI System Exclusive frame: a leading `F0`, a manufacturer ID, a body, and a trailing `F7`. The Lumatone uses a **3-byte extended manufacturer ID**:

```
MANUFACTURER_ID = 0x00 0x21 0x50
```

(The `0x00` prefix signals a 3-byte ID per the MIDI spec; `0x21 0x50` is the vendor-specific pair the firmware matches on. Note: this ID does **not** appear in the public MMA/StudioCode manufacturer tables in the `00 21 4F`–`00 21 51` neighbourhood — treat the formal registration as a minor gap, §7. What matters operationally is that the firmware *accepts* `00 21 50` and lumactl must send exactly those bytes.)

**Data-array byte offsets** (index `0` = first byte *after* `F0`), named exactly as the reference header defines them:

| Offset | Constant | Meaning (command) | Meaning (response) |
|---|---|---|---|
| 0 | `MANU_0` | `0x00` | same |
| 1 | `MANU_1` | `0x21` | same |
| 2 | `MANU_2` | `0x50` | same |
| 3 | `BOARD_IND` | board index (`0x00`–`0x05`) | echoed |
| 4 | `CMD_ID` | command byte | echoed |
| 5 | `MSG_STATUS` / data1 | first data byte | **answer/status code** |
| 6 | `PAYLOAD_INIT` / data2 | second data byte | first payload byte |
| 7 | data3 | third data byte | payload |
| 8 | data4 | fourth data byte | payload |

So the **standard 9-data-byte command** on the wire is:

```
F0  00 21 50  BB  CC  D1 D2 D3 D4  F7        (11 bytes total)
        └ mfr ┘  │   │  └ payload ┘
              board  cmd
```

**Checksum / CRC.** The reference message builder (`createTerpstraSysEx`) appends **no checksum** — the body is manufacturer-ID, board, command, four data bytes, done. Treat "no checksum" as **likely but unconfirmed** for current official firmware (§7).

**Acknowledgement model.** The board replies to most commands with a SysEx echoing the same manufacturer ID / board / command and carrying a **status code at offset 5** (`MSG_STATUS`):

| Code | Constant | Meaning |
|---|---|---|
| `0x00` | `NACK` | command not recognized |
| `0x01` | `ACK` | acknowledged / OK |
| `0x02` | `BUSY` | controller busy (retry) |
| `0x03` | `ERROR` | error executing |
| `0x04` | `STATE` | not in a state that accepts the command |

For `GET_*` read commands, the requested data follows from offset 6 (`PAYLOAD_INIT`). The editor's write helpers (`sendMessageWithAcknowledge`) wait for `ACK` before sending the next message — relevant to throughput, §6/§7.

**Echo/ping mechanics** (only needed for device discovery, not for the LED/config write path, but documented for completeness): `ECHO_FLAG` lives at offset 5 and `TEST_ECHO = 0x7F` is a sentinel "should never be returned by real firmware," used to distinguish a loopback/test response from genuine MIDI feedback. `LUMA_PING = 0x33` and `GET_SERIAL_IDENTITY = 0x23` are the device-detection commands (consumed by the input/startup docs, not here). Inbound parsing of these belongs with research/lumatone-midi-input.md.

---

## 2. Key addressing in SysEx

The Lumatone is physically five **octave boards** ("sections"), each a hex sub-grid of **56 keys**:

```
BOARD_SERVER = 0x00   // global / non-key-addressed commands
BOARD_OCT_1  = 0x01
BOARD_OCT_2  = 0x02
BOARD_OCT_3  = 0x03
BOARD_OCT_4  = 0x04
BOARD_OCT_5  = 0x05
```

- **`boardIndex`** in a command is **1-based** for the five playing sections (`0x01`–`0x05`); `0x00` addresses the controller globally (used by `SAVE_PROGRAM`, macro-button colours, calibration, etc.).
- **`keyIndex`** is `0`–`55` *within* a board. Production firmware (≥1.0.3) reports `octaveSize = 56`; the oldest "55-key" prototype firmware used 55. Assume **56**.
- **Total = 5 × 56 = 280 keys.**
- **Linear key index** (the single id lumactl will likely key its tables on): `key_index = (boardIndex − 1) · 56 + keyIndex`, range `0`–`279`.

> **Off-by-one trap.** The editor's `.ltn` *file* numbers its sections `[Board0]`…`[Board4]` (0-based), but the **SysEx `boardIndex` is 1-based** (`0x01`–`0x05`). lumactl never parses `.ltn` (CLAUDE.md), so the only numbering that matters on the wire is **1-based**. Flagged so the generator (§6) doesn't inherit the file's 0-based convention by accident.

There is no single "key 0–279" address byte in the protocol — every command targets `(boardIndex, keyIndex)`. The flattening above is lumactl's convenience, applied at the generator boundary.

---

## 3. Key configuration commands (the raw-layout primitives)

### `CHANGE_KEY_NOTE = 0x00` — set one key's note/CC, channel, and type

One message fully configures a key's MIDI behaviour. Data-byte layout:

| Offset | Field | Notes |
|---|---|---|
| 3 | `boardIndex` | `0x01`–`0x05` |
| 4 | `0x00` | `CHANGE_KEY_NOTE` |
| 5 | `keyIndex` | `0`–`55` |
| 6 | `noteOrCCNum` | MIDI note number **or** CC number (depends on keyType) |
| 7 | `midiChannel` | **0-based**: firmware byte = `(channel − 1) & 0x0F` |
| 8 | `typeByte` | `(faderUpIsNull << 4) | keyType` |

**`keyType`** (`LumatoneKeyType` enum, low bits of `typeByte`):

| Value | Name | Behaviour |
|---|---|---|
| `0` | `disabledDefault` | key inert (default) |
| `1` | `noteOnNoteOff` | **standard note key** — what lumactl's raw layout uses |
| `2` | `continuousController` | emits CC (the fader/expression key mode) |
| `3` | `lumaTouch` | LumaTouch expressive mode |
| `4` | `disabled` | explicitly disabled |

`faderUpIsNull` (bit 4 of `typeByte`) flips the polarity of a CC/fader key (fader-up = 0 vs fader-up = max). Irrelevant for plain note keys (leave the high nibble `0`). Note the editor masks `keyType & 0x3` when bulk-sending, so values are effectively 2-bit in practice.

**Worked example** — board 1, key 5, MIDI note 60 (`0x3C`), channel 3, type `noteOnNoteOff`:

```
midiChannel byte = (3 − 1) & 0x0F = 0x02
typeByte         = (0 << 4) | 1   = 0x01
wire: F0  00 21 50  01  00  05  3C  02  01  F7        (11 bytes)
```

**Related global commands** (board `0x00`, not per-key):
- `SAVE_PROGRAM = 0x02` — persist the current mapping to a preset slot (arg: preset index `0`–`9`). Optional for lumactl, which re-pushes on every startup; see §5.
- The full `GET_*` read-back set (`GET_NOTE_CONFIG = 0x17`, `GET_CHANNEL_CONFIG = 0x16`, `GET_KEYTYPE_CONFIG = 0x18`, the three `GET_*_LED_CONFIG = 0x13/0x14/0x15`, etc.) lets lumactl *verify* what's on the board. Read parsing is an input-side concern (research/lumatone-midi-input.md); lumactl's design treats them as optional confirmation, since it owns the truth.

---

## 4. LED control commands (per-key RGB)

### `SET_KEY_COLOUR = 0x01` — modern extended form (firmware ≥ 1.0.11)

Full **8-bit-per-channel** RGB. Because a MIDI data byte is 7-bit (`≤ 0x7F`), each channel is split into two **4-bit nibbles**: `upper = value >> 4`, `lower = value & 0x0F`. The message is therefore **12 data bytes** (14 on the wire):

| Offset | Field |
|---|---|
| 3 | `boardIndex` |
| 4 | `0x01` (`SET_KEY_COLOUR`) |
| 5 | `keyIndex` |
| 6 | `redUpper` (`R >> 4`) |
| 7 | `redLower` (`R & 0xF`) |
| 8 | `greenUpper` |
| 9 | `greenLower` |
| 10 | `blueUpper` |
| 11 | `blueLower` |

```
F0  00 21 50  BB  01  KK  Ru Rl  Gu Gl  Bu Bl  F7        (14 bytes total)
```

**Worked example** — board 2, key 17 (`0x11`), colour `#B6A600` (R=182, G=166, B=0):

```
R 0xB6 → Ru=0x0B Rl=0x06
G 0xA6 → Gu=0x0A Gl=0x06
B 0x00 → Bu=0x00 Bl=0x00
wire: F0  00 21 50  02  01  11  0B 06  0A 06  00 00  F7        (14 bytes)
```

### Legacy form (pre-1.0.11) — for awareness only

Older firmware used the **9-byte** standard frame with `SET_KEY_COLOUR` and **one 7-bit byte per channel** (`red`, `green`, `blue`, each clipped to `0x7F`) — i.e. only **7-bit colour resolution**. lumactl targets current firmware and should use the **extended nibble form** for full 8-bit colour. (Detect via `GET_FIRMWARE_REVISION = 0x31` if you must support both; otherwise assume modern.)

### No batch / flush command (in the reference firmware)

There is **no "set all LEDs" / RGB-flush opcode** in TerpstraSysEx.2014. The editor refreshes a whole board by looping `keyIndex = 0..55` and sending **one `SET_KEY_COLOUR` per key** (`sendAllParamsOfBoard`); a full keyboard is **280 messages**. This is the single most important performance fact for the LED rib (§6) and the **#1 thing to confirm against the official spec** — current firmware may add a bulk/flush command (§7).

### Macro-button colours (global)

`MACROBUTTON_COLOUR_ON = 0x05` / `MACROBUTTON_COLOUR_OFF = 0x06` set the dedicated macro buttons' active/inactive colour. Same nibble encoding, board `0x00`, **no `keyIndex`** (6 colour nibbles directly at offsets 5–10). Not part of the 280-key surface; documented so the LED sink can optionally drive them.

### Palettes

The Lumatone **editor** has a palette concept (`.ltp` files, e.g. `Presets/Palettes/Technicolor.ltp`), but palettes are **purely an editor-side authoring convenience**. There is **no "upload palette to board" SysEx** — the board only ever receives literal per-key `(R,G,B)`. lumactl computes colours in software (consonance lighting, zone maps, etc.) and emits raw `SET_KEY_COLOUR`; it does **not** push palettes.

---

## 5. The raw addressing layout lumactl pushes on startup

Per CLAUDE.md the board is a **raw 280-key position sensor with an RGB display**. On startup lumactl writes a layout where **every key reports a unique `(note, channel)` encoding position only** — no pitch, no scale. The board carries *zero* musical meaning.

**Why channels are an address extension.** 280 keys > 128 notes/channel, so one MIDI channel cannot uniquely name every key. Using `C` channels gives `128·C` addresses; the encoding CLAUDE.md sketches is `key_index = (channel − 1)·128 + note`. With the 280-key surface, **3 channels suffice** (`3·128 = 384 ≥ 280`), though lumactl may pick a scheme (e.g. one or more channels per section) that makes the ingest decode cleanest. The choice of encoding is the generator's (and an open question, below) — *this doc only fixes the wire primitive it compiles to.*

**Startup push = a loop of `CHANGE_KEY_NOTE`:** for each of the 280 keys, emit one `CHANGE_KEY_NOTE` with:
- `(boardIndex, keyIndex)` = the physical address,
- `noteOrCCNum` = the position-encoded note,
- `midiChannel` = the position-encoded channel (sent 0-based, §3),
- `keyType = noteOnNoteOff (1)` for all playable keys.

That's **280 messages**; LED initialization (if any) adds up to **280 more** `SET_KEY_COLOUR`. The full ordering/handshake (when to send relative to opening ports, whether to `SAVE_PROGRAM`, ACK pacing) is the subject of **research/startup-choreography.md** — cross-link, do not duplicate. Two notes that belong here:
- **Persistence is optional.** lumactl re-pushes the raw layout every startup, so it does *not* need `SAVE_PROGRAM` — the board is always coerced into the expected state regardless of what the official Editor last loaded. Persisting is a convenience, not a requirement.
- **Edit-mode gating is unverified.** The editor's `sendSysEx` carries an `overrideEditMode` flag, hinting there may be a state in which config writes are gated. Whether the *board* requires an "enter edit/config mode" handshake before accepting `CHANGE_KEY_NOTE` is **unconfirmed** (§7) — verify during bring-up so startup-choreography sequences it correctly.

---

## 6. Mapping to downstream DELEGATABLE work

This is a REFERENCE doc; the two consumers below are **DELEGATABLE and are not implemented here** (CLAUDE.md). What they need from this reference is purely the byte contract.

**(a) Raw-layout generator** (the "what used to be `.ltn` handling" remnant). Contract it must satisfy:
- Input: lumactl's `(boardIndex 1..5, keyIndex 0..55)` ↔ `(note, channel)` encoding decision (the inverse of the ingest decode in research/lumatone-midi-input.md — the two **must** agree; they are one convention written twice).
- Output: for each of 280 keys, a `CHANGE_KEY_NOTE` frame per §3 — board, `0x00`, keyIndex, note, `(channel−1)&0xF`, `typeByte = noteOnNoteOff`.
- It is **mechanical once the encoding is chosen**: a fixed 280-entry emission, no parsing, no allocation concerns (runs once at startup, off the spine).

**(b) LED sink** (the live-feedback rib, a leaf `Sink`). Contract:
- Input per update: `(boardIndex, keyIndex, r8, g8, b8)`.
- Output: one extended `SET_KEY_COLOUR` frame per §4 — board, `0x01`, keyIndex, then the six nibbles `r>>4, r&0xF, g>>4, g&0xF, b>>4, b&0xF`.
- **Runs on its own rib behind the SPSC ring buffer; never on the spine.** The spine does a wait-free push of a tiny `(key, colour)` value; the rib thread builds and sends the SysEx. (Like the OSC sink — see research-level guidance in `research/osc-integration.md` §5 for the same rib/Sink discipline.)
- **Rate is the design constraint, not correctness.** With no batch opcode (§4), "light the whole board" is 280 messages; the firmware ACKs each in the editor's flow. The LED rib should therefore **coalesce per-key (last-value-wins) and cap its send rate**, and almost certainly **fire-and-forget without blocking on ACK** (it's a non-critical rib; dropping/aging a frame is fine). Exact safe throughput is unknown (§7) — instrument it.

Both consumers depend only on the **byte layouts in §3 and §4**. Nothing in lumactl's hot path (HexEvent, spine, ring buffer, lattice) is touched here.

---

## 7. Gaps table — pending official spec

Structured so official values drop straight into the relevant cell. Until then, the TerpstraSysEx.2014-derived values above are the working assumption.

| # | Gap | Working assumption (from TerpstraSysEx.2014) | What the official spec must confirm |
|---|---|---|---|
| G1 | **Checksum / CRC** | None — body ends after the 4 data bytes. | Does current firmware append a checksum/CRC byte before `F7`? If so, algorithm + position. |
| G2 | **Bulk / flush LED command** | Does not exist; 280 individual `SET_KEY_COLOUR`. | Is there an "all-LEDs" / RGB-flush / per-board batch opcode? (Huge for the LED rib's rate budget.) |
| G3 | **ACK flow-control timing** | Editor waits for `ACK` per write. | Min inter-message gap; can config/LED writes be streamed without per-message ACK? Does `BUSY` (`0x02`) require backoff, and how long? |
| G4 | **Sustained LED throughput** | Unknown; ~14 bytes/msg over USB-MIDI. | Max keys/sec the firmware repaints without dropping or `BUSY`. Sets the rib's coalescing/decimation rate. |
| G5 | **Edit/config-mode gating** | `overrideEditMode` flag exists in the editor; board-side requirement unknown. | Must the board be put into a config/edit mode before `CHANGE_KEY_NOTE` is accepted? Any unlock/handshake command? |
| G6 | **Command renumbering in 2.x firmware** | Command bytes per the table (firmware ≤1.2.0). | Have any opcodes changed/been added in current shipping firmware? Confirm `0x00`/`0x01` are stable. |
| G7 | **Manufacturer ID registration** | `00 21 50` (firmware matches it). | Formal MMA/registry owner of `00 21 50` (absent from public tables near `00 21 4F`/`00 21 51`). Cosmetic; the bytes are fixed regardless. |
| G8 | **8-bit nibble vs 7-bit colour cutoff** | Extended 12-byte form ≥1.0.11; 7-bit 9-byte form before. | Confirm current firmware's accepted form(s); whether legacy 7-bit `SET_KEY_COLOUR` is still honoured. |
| G9 | **`keyType` semantics for non-note keys** | `0 disabled-default / 1 note / 2 CC / 3 lumaTouch / 4 disabled`; `faderUpIsNull` = bit 4. | Exact CC/LumaTouch behaviour; whether the raw layout needs anything beyond `keyType = 1`. |
| G10 | **`SAVE_PROGRAM` semantics** | Persist current config to preset `0`–`9`. | Whether persistence interacts with the live mapping lumactl pushes (probably irrelevant since lumactl re-pushes). |

---

## Open questions for Tyler
- **`(note, channel)` encoding scheme.** `(channel−1)·128 + note` (3 channels, dense) vs. a per-section channel scheme (e.g. one channel per board, cleaner ingest decode)? Whatever you pick, the **generator (§6a) and the ingest decode (research/lumatone-midi-input.md) are the same convention written twice** — define it once.
- **Verify before assuming.** Should bring-up start by *reading back* the board (`GET_NOTE_CONFIG`/`GET_CHANNEL_CONFIG`/…) to confirm the push landed, or trust fire-and-forget writes? Cheap insurance vs. simpler startup.
- **LED rib rate policy.** With no flush command (G2), what's the coalescing rate and per-tick key budget for "live consonance/chord lighting"? Fire-and-forget vs. ACK-paced — decide once G3/G4 are measured.
- **Persist or always re-push?** Re-push every startup (board is disposable state) vs. `SAVE_PROGRAM` once and trust it. Re-push is the CLAUDE.md default; confirm.
- **Edit-mode handshake (G5).** Does the board need an unlock step before config writes? Resolve early — it reshapes startup-choreography.

## References
1. hsstraub/TerpstraSysEx.2014 — `Source/LumatoneFirmwareDefinitions.h` (manufacturer ID, board/offset constants, command bytes, `LumatoneKeyType`, ACK codes, firmware versions). https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/LumatoneFirmwareDefinitions.h
2. hsstraub/TerpstraSysEx.2014 — `Source/TerpstraMidiDriver.cpp` (`sendKeyFunctionParameters`, `sendKeyLightParameters`, `createTerpstraSysEx`, `createExtendedKeyColourSysEx` — exact byte layouts and nibble split). https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/TerpstraMidiDriver.cpp
3. hsstraub/TerpstraSysEx.2014 — `Source/LumatoneController.cpp` (`sendAllParamsOfBoard`, `sendCompleteMapping` — the per-key push loop, 56 keys/board × 5 boards). https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/LumatoneController.cpp
4. hsstraub/TerpstraSysEx.2014 — repo root + `LumatoneSetupToolDocumentation.doc` (editor/firmware reference). https://github.com/hsstraub/TerpstraSysEx.2014
5. x31eq/lumatone_utils — README (tones/limmas Bosanquet addressing; `.ltn` colour-scheme model; per-section channel assignment, e.g. `--channels 1 1 1 5 5`). https://github.com/x31eq/lumatone_utils
6. tangybbq/dlb-lumatone — README + sample `.ltn` (confirms `[Board0]…[Board4]` 0-based file sections and `Key_n` / `Chan_n` / `Col_n=RRGGBB` field semantics that map 1:1 to the SysEx params). https://github.com/tangybbq/dlb-lumatone
7. Lumatone Software & Firmware Downloads / Support (official channel for the pending SysEx spec — §7 gaps). https://www.lumatone.io/support/software
8. Lumatone Manual 1.21 — conceptual model (key colour, sections, mappings). `research/Lumatone+Manual+1.21.pdf`
9. StudioCode — MIDI manufacturer ID list (used to check the `00 21 50` registration gap, G7). https://studiocode.dev/doc/midi-manufacturers/
