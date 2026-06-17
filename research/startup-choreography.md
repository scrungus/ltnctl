# Startup Choreography & Config Schema

> **Status:** complete (sub-parts contingent on the SysEx and clock-source decisions are flagged inline)
> **Class:** REFERENCE+DECISION
> **Build phase:** C later-features
> **Priority:** P1 (gap)
> **Depends on:** [research/mts-esp.md](mts-esp.md), [research/clock-source.md](clock-source.md), [research/lumatone-sysex.md](lumatone-sysex.md), [research/lumatone-midi-input.md](lumatone-midi-input.md), [research/osc-integration.md](osc-integration.md), [research/midi-protocol-choice.md](midi-protocol-choice.md)
> **Blocked on:** the exact SysEx layout-push command set (synthesized in [research/lumatone-sysex.md](lumatone-sysex.md), opcodes confirmed from the firmware header below); the addressing-scheme default (open in [research/lumatone-midi-input.md](lumatone-midi-input.md)); the clock-source default (open in [research/clock-source.md](clock-source.md)).

## TL;DR
- Boot is a **dependency-ordered sequence**, not a free-for-all: load config → enumerate/open MIDI → handshake + **push the raw layout over SysEx** → register the **MTS-ESP master** and push the initial tuning table → start the **clock thread** → open the **ribs/sinks** → start the **spine RT thread last**, then signal *ready*. The spine starting last is the readiness gate — nothing flows until every downstream consumer exists.
- The single load-bearing classification is **REQUIRED vs OPTIONAL dependency.** The spine path (MIDI in from the board, MIDI out to the synth) is required → its failures **fail fast** with an actionable message. Every rib (OSC, LEDs, recorder, Link) and even libMTS is **optional** → its failure **disables that one rib and leaves the spine alive.** This is the startup-time mirror of "add a rib → spine p99 unchanged."
- Config is a **layered merge** (defaults → TOML file → `LUMACTL_*` env → CLI flags, last-wins), serde-shaped into nested sections (`[midi] [tuning] [layout] [mts] [osc] [clock] [ribs] [log]`), with `clap` providing both the flags and a few one-shot subcommands (`list-devices`, `push-layout`, `dump-config`).
- **No `.ltn` parsing** (per `CLAUDE.md`): the board is configured by *generating* a raw `(board,key)→(note,channel)` layout from `[layout]` + `[tuning]` and pushing it over SysEx. The only file inputs are the config TOML and (optionally) `.scl`/`.kbm` as a *tuning* source — never a board-layout file.
- Config describes **what exists at boot**; everything that **changes while running** (mode switch, drift, retune, zone edits, toggling a rib) is the live-coding layer — see [research/embedded-scripting.md](embedded-scripting.md). Draw that line deliberately; do not grow the config into a runtime control surface.

---

## 1. Boot order and dependencies

The sequence below is ordered by hard data dependency. Each step names what it needs from the previous one; the rationale column is why it cannot move earlier or later.

| # | Step | Needs | Produces | Why here |
|---|---|---|---|---|
| 0 | **Resolve config** (CLI + file + env merge) | nothing | the effective `Config` | Everything below is parameterized by it. |
| 1 | **Enumerate MIDI** (`midir`) | device-name patterns from `[midi]` | concrete in/out port handles | Can't open or handshake a port you haven't resolved. Substring-match the Lumatone input and the synth output; fail here if a *required* port is missing. |
| 2 | **Open ports + board handshake** | port handles | confirmed live board + firmware rev | `LUMA_PING 0x33` / `GET_FIRMWARE_REVISION 0x31` round-trips prove the board is present and answering (`ACK 0x01`) before you push 280 keys at it. |
| 3 | **Push raw addressing layout** (SysEx) | board handle, `[layout]`+`[tuning]` | board in the exact `(note,channel)` state lumactl's ingest expects | Must precede any musical input: ingest decodes `(note,channel)→position`, so the board must hold the convention lumactl will invert. Also push peripheral channels (`SET_PERIPHERAL_CHANNELS 0x3C`) and aftertouch flag (`SET_AFTERTOUCH_FLAG 0x0E`) here. |
| 4 | **Register MTS-ESP master + push initial tuning** | `MTS_CanRegisterMaster()` true; lattice from `[tuning]` | active frequency table(s) in `libMTS` | Must precede the first note-on reaching Serum, or early notes play 12-TET until the table lands. Push once (static tuning); see [research/mts-esp.md](mts-esp.md) §6. |
| 5 | **Start clock source** | `[clock]` | running `tick()` cadence (off-spine) | Drift/generative nodes need a clock before the graph runs. Local monotonic thread by default; Link is opt-in (see [research/clock-source.md](clock-source.md)). |
| 6 | **Open ribs / sinks** | `[osc] [ribs]`; each rib's SPSC ring buffer | running consumer threads draining their buffers | Open *before* the spine pushes, so the consumer side is live. Bind OSC inbound socket, send AbletonOSC `start_listen` subscriptions, open OSC-out to TD, open the SysEx-LED sink and recorder. |
| 7 | **Start the spine RT thread** | all of the above | the hot path | Started **last**, with elevated priority. Once it's running, key-presses flow end to end. This is the *ready* signal. |

Dependency graph in one line: **config ▸ (MIDI ports ▸ board handshake ▸ layout push) ∥ (libMTS ▸ master ▸ tuning) ∥ clock ∥ ribs ▸ spine.** The three middle strands are independent of each other and could be parallelized, but at startup there is no latency budget to defend, so a simple serial walk is clearer and easier to fail-report. The only strict orderings are: layout-push *before* spine; master+tuning *before* spine; ribs *before* spine.

> Contingency: step 3's exact frame set (which opcodes, whether to `RESET_BOARD_KEYS 0x4B` first, per-key vs bulk, ACK-gating/backoff) is specified in [research/lumatone-sysex.md](lumatone-sysex.md). This doc fixes the *position* of the layout push in the sequence and its failure handling; the command choreography itself is that doc's job.

### SysEx framing (confirmed, for the handshake/layout steps)

From the open-source firmware header: every command is wrapped `F0 <00 21 50> <BOARD_IND> <CMD> <MSG_STATUS> <payload…> F7`. The manufacturer ID is **`0x00 0x21 0x50`**; `BOARD_IND` is `0x00` (server) or `0x01–0x05` (the five 56-key octave boards); responses carry one of `NACK 0x00 / ACK 0x01 / BUSY 0x02 / ERROR 0x03 / STATE 0x04`. Handshake/identify uses `LUMA_PING 0x33`, `GET_FIRMWARE_REVISION 0x31`, `GET_SERIAL_IDENTITY 0x23`; the layout push uses `CHANGE_KEY_NOTE 0x00` (and key-type/colour), with `SET_PERIPHERAL_CHANNELS 0x3C` and `SET_AFTERTOUCH_FLAG 0x0E` as the board-wide setup. These bytes are inputs to the layout generator (DELEGATABLE per `CLAUDE.md`), surfaced here only to make the handshake/push steps concrete.

## 2. Failure modes and graceful handling

Classify each dependency once, then the policy writes itself: **REQUIRED** (spine path) → fail fast with a specific, fixable message; **OPTIONAL** (a rib, the clock-sync, the tuning broadcast) → log a warning, disable that strand, keep the spine alive.

| Failure | Class | Detection | Graceful handling |
|---|---|---|---|
| **Board absent** (no matching input port, or no `ACK` to `LUMA_PING`) | REQUIRED by default | step 1 enumeration / step 2 handshake timeout | Default **fail fast**: print the resolved vs available port names and exit non-zero. Provide `--no-board` / a `dry-run` subcommand for development against a virtual input — that downgrades the board to OPTIONAL and skips steps 3 + the LED rib. |
| **Layout push partial failure** (some keys `NACK`/`ERROR`, transient `BUSY`) | REQUIRED | per-frame answer code at step 3 | On `BUSY 0x02`, retry with backoff. On persistent `NACK`/`ERROR`, log the offending `(board,key)` and abort — a half-written layout makes ingest decode garbage. Optional `GET_*` readback verification is a config flag. |
| **libMTS missing / not installed** | OPTIONAL | the master shim's `dlopen` fails (paths in [research/mts-esp.md](mts-esp.md) §5); `MTS_Register*` no-ops | Warn: "no libMTS — tuning will not reach Serum via MTS-ESP." Either continue (clients fall back to 12-TET cleanly) or, if configured, switch the egress to the **pitch-bend fallback** ([research/midi-protocol-choice.md](midi-protocol-choice.md)). Never crash for a missing master. |
| **`MTS_CanRegisterMaster()` == false** (another master live, or a crashed stale master) | OPTIONAL | step 4 guard | Refuse to stomp a *live* master: warn and continue without MTS broadcast. Offer `MTS_Reinitialize()` **only** behind an explicit `--mts-force-reinit` flag, and only after a confirmed-stale situation (`MTS_HasIPC()` true but no real master). Do not auto-reinit. |
| **MIDI port busy** (synth out or board in held exclusively by another app) | REQUIRED (out) / REQUIRED (in) | `midir` open error | Report which port and by-name suggest the conflict ("close the DAW's direct grab / pick another `--midi-out`"). List available ports. A `list-devices` subcommand exists precisely to diagnose this without a full boot. |
| **OSC inbound bind fails** (listen port in use) | OPTIONAL | step 6 socket bind | Disable the inbound back-channel rib, warn, keep going. Outbound OSC needs no bind (ephemeral source), so TD output can still run. Allow a config port override. |
| **Ableton/AbletonOSC absent** (no replies to `start_listen`) | OPTIONAL | no notifications arrive | Non-fatal — the musical-state nodes simply have no state yet; they no-op until data appears. No handshake/ack in OSC ([research/osc-integration.md](osc-integration.md) §4). |
| **Link enable fails / no peers** | OPTIONAL | step 5 | Fall back to the local monotonic clock; drift runs free. Per [research/clock-source.md](clock-source.md) §3, Link is never on the spine, so this can't touch latency. |

The symmetry worth internalizing: **a rib that fails to *open* and a rib that is *disabled* in config are the same state to the spine** — absent. That is the architecture's promise reused at boot time. Make "rib failed to open" downgrade to "rib disabled," not "process dead."

## 3. Config surface (serde shape + CLI args)

### What is configurable

- **Tuning** — the active tuning: an EDO (`{ edo = 31 }`), an explicit JI ratio set, or a `.scl`(+`.kbm`) import path; reference pitch (`a4 = 440.0`); optional MTS map metadata (period ratio, map size, ref key — [research/mts-esp.md](mts-esp.md) §3). This is a *tuning source*, not a board file.
- **Layout** — the addressing scheme (`dense` = `(channel−1)*128+note`, or `section` = 56-keys-per-channel) and key-type defaults. (Default **TBD** — open question in [research/lumatone-midi-input.md](lumatone-midi-input.md).)
- **MIDI** — Lumatone input name pattern, synth output name pattern (or a virtual-port name to create), peripheral channel target (move pitch/mod/pedals off key channels), aftertouch enable + trigger delay.
- **MTS** — master on/off, multi-channel on/off, scale name, and the egress strategy (`mts-esp` vs `pitch-bend` fallback).
- **OSC** — `td_target = "127.0.0.1:PORT"`, inbound `listen = "127.0.0.1:PORT"`, `ableton = "127.0.0.1:11000"` (replies on 11001). Namespace conventions live in [research/osc-integration.md](osc-integration.md).
- **Clock** — `source = "local" | "link"`, tick rate (Hz), Link quantum.
- **Ribs** — per-rib enable flags (`osc`, `leds`, `recorder`, `obs`).
- **Log** — level/format; latency-harness on/off.

### serde schema shape (illustrative, *not* drop-in)

TOML is the on-disk form. Shape only — the real structs are DELEGATABLE leaf work, written later:

```toml
[midi]
input  = "Lumatone"           # substring match
output = "Serum"              # or virtual = "lumactl-out"
peripheral_channel = 16

[tuning]
edo = 31                      # xor { scala = "path.scl", kbm = "path.kbm" }
a4  = 440.0

[layout]
scheme = "dense"              # | "section"

[mts]
master = true
multi_channel = false
fallback = "pitch-bend"

[osc]
td_target = "127.0.0.1:7000"
listen    = "127.0.0.1:9000"
ableton   = "127.0.0.1:11000"

[clock]
source = "local"             # | "link"
tick_hz = 100

[ribs]
osc = true
leds = true
recorder = false
```

serde idioms that this shape leans on (describe, don't generate the structs):
- `#[serde(default)]` on every section and most fields so a sparse file is valid and CLI/env can fill gaps — this is what makes the layered merge clean.
- An **untagged or internally-tagged enum** for the `[tuning]` source (`edo` vs `scala`/`kbm`) so exactly one form parses.
- `#[serde(rename_all = "kebab-case")]` to match CLI/file ergonomics; `skip_serializing_if = "Option::is_none"` on override-only fields so `dump-config` round-trips cleanly.
- Keep every field an owned, validated value resolved **once** at boot — no `Option` soup leaking into the runtime.

### CLI args (clap) and layering

`clap` (derive) provides global flags, per-section overrides, and a few one-shot subcommands. Sketch of the *surface*, not the derive code:

- **Global:** `--config <path>`, `-v/--verbose`, `--log-level <lvl>`.
- **Overrides** (mirror config keys, highest precedence): `--lumatone <name>`, `--midi-out <name>`, `--tuning <edo|scl>`, `--td <addr>`, `--listen <addr>`, `--clock <local|link>`, `--no-leds`, `--no-osc`, `--no-board` / `--dry-run`, `--mts-force-reinit`.
- **Subcommands:** `run` (default — the full boot above); `list-devices` (enumerate MIDI ports and exit — the port-busy diagnostic); `push-layout` (steps 1–3 only, then exit — one-shot board configuration); `dump-config` (print the effective merged config and exit).

**Precedence (last-wins):** `defaults → TOML file → LUMACTL_* env → CLI flags`. A `figment`-style loader expresses this directly — `Serialized` for clap defaults, `Toml::file(...)`, `Env::prefixed("LUMACTL_")`, merged in order — or fold clap into the loader by hand. Either is fine; the *contract* (this precedence, these sections) is what's load-bearing, the merge mechanism is DELEGATABLE.

## 4. Where config ends and runtime/live-coding begins

The boundary is **time-of-binding**, not subject matter:

- **Config = "what exists at boot."** Read once, in step 0, frozen into an effective `Config`. Device bindings, the initial tuning, which ribs exist, the clock source. Changing any of these is *expensive* — it can mean re-pushing 280 SysEx frames, re-registering the MTS master, or re-binding a socket. They are deliberately not live knobs.
- **Live-coding = "what changes while running."** Mode switches, drift parameters, retunes (push a new MTS table per [research/mts-esp.md](mts-esp.md) §6), zone edits, enabling/muting a rib on the fly, swapping graph nodes. This is the embedded-scripting surface — see [research/embedded-scripting.md](embedded-scripting.md). It mutates the live state that config merely *initialized*.

A useful middle rung exists: a **`SIGHUP`/`reload-config`** that re-reads the TOML and re-applies the *cheap* deltas (OSC targets, drift rates, log level) while refusing the *expensive* ones (device rebinds, layout-scheme change) without a restart. Treat that as an optional convenience, not the live-control story. The real live layer is scripting; do not let the config file metastasize into a runtime control protocol — that is exactly the seam [research/embedded-scripting.md](embedded-scripting.md) owns.

## 5. Note: no `.ltn` file parsing

Per `CLAUDE.md`'s "dumb surface, smart software" model, **lumactl never parses a `.ltn` file.** The board's state is *generated* — the layout generator turns `[layout].scheme` + `[tuning]` into the `(board,key)→(note,channel)` mapping and pushes it over SysEx in step 3, so the board is always in the state lumactl expects rather than trusting whatever the official Editor last loaded. No config field names a `.ltn` path. The only file inputs are the config TOML and, optionally, a `.scl`/`.kbm` as a **tuning source** (a frequency/mapping input to the lattice, not a board-layout file). The `.ltn` format is at most a footnote — you *could* hand-author one in the Editor once for comparison, but generating + pushing over SysEx removes the file from the project entirely.

## Open questions for Tyler
- **Board-absent policy:** hard fail-fast by default (the board *is* the instrument), or default-degrade into a virtual-input dev mode? This doc recommends fail-fast + an explicit `--dry-run`; confirm.
- **Layout addressing default:** `dense` (3 channels, trivial decode) vs `section` (channel == physical board, note headroom) — the open question from [research/lumatone-midi-input.md](lumatone-midi-input.md). The config must expose both; which is the default?
- **Clock-source default:** `local` (recommended, [research/clock-source.md](clock-source.md)) vs `link`. Confirm `local` ships first.
- **Verify-after-push:** always read back the pushed layout via `GET_*` for correctness, or trust `ACK` and skip the round-trips for faster boot?
- **Stale-master recovery:** is auto-`MTS_Reinitialize()` ever acceptable, or always gated behind an explicit flag (recommended)?
- **Config vs live boundary:** which deltas does `reload-config` legitimately apply hot, and which force a restart? This pre-figures the [research/embedded-scripting.md](embedded-scripting.md) contract.
- **Merge mechanism:** `figment` (clean layering, extra dep) vs hand-folding clap → serde defaults. Surface is the same either way.

## References
1. Lumatone firmware SysEx definitions — manufacturer ID `00 21 50`, frame layout (`BOARD_IND`, `CMD_ID`, `MSG_STATUS`), answer codes `NACK/ACK/BUSY/ERROR/STATE`, `LUMA_PING 0x33`, `CHANGE_KEY_NOTE 0x00`, `SET_PERIPHERAL_CHANNELS 0x3C`, `SET_AFTERTOUCH_FLAG 0x0E`, `GET_FIRMWARE_REVISION 0x31`, `GET_SERIAL_IDENTITY 0x23`, `RESET_BOARD_KEYS 0x4B` — https://raw.githubusercontent.com/hsstraub/TerpstraSysEx.2014/master/Source/LumatoneFirmwareDefinitions.h
2. ODDSound MTS-ESP master lifecycle (`MTS_CanRegisterMaster` / `MTS_RegisterMaster` / `MTS_Reinitialize` / `MTS_HasIPC`, `dlopen` search paths, 12-TET fallback) — https://github.com/ODDSound/MTS-ESP (synthesized in [research/mts-esp.md](mts-esp.md))
3. Ableton Link startup model (`enable()`, peer discovery, quantized launch) — https://ableton.github.io/link/ (synthesized in [research/clock-source.md](clock-source.md))
4. AbletonOSC `start_listen` subscription grammar, ports 11000/11001 — https://github.com/ideoforms/AbletonOSC/blob/master/README.md
5. `clap` derive tutorial (args + subcommands) — https://docs.rs/clap/latest/clap/_derive/
6. `serde` field attributes (`default`, `rename_all`, `skip_serializing_if`, untagged enums) — https://serde.rs/field-attrs.html
7. `figment` layered-config model (`Serialized`/`Toml`/`Env` providers, last-wins `merge`) — https://docs.rs/figment/latest/figment/
8. `midir` MIDI port enumeration / open semantics — https://docs.rs/midir/latest/midir/
9. Steezeburger, "Hierarchical configuration in Rust with clap + figment" (defaults → TOML → CLI worked example) — https://steezeburger.com/2023/03/rust-hierarchical-configuration/
