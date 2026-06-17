# TUI Board Visualizer & Editor (design note)

> **Status:** design — **DELEGATABLE** (the AI builds this; it is *not* AI-off fluency core)
> **Class:** DESIGN
> **Build phase:** B architecture/ribs — a live-view **rib** + an off-spine control-plane tool
> **Priority:** delegatable dev/visualizer tool — useful from milestone 1 (see the raw layout + the decode before anything sounds)
> **Depends on:** [research/event-graph-arch.md](event-graph-arch.md) (rib/spine, SPSC handoff), [research/rust-rt-audio.md](rust-rt-audio.md) (off-spine discipline, the "add a rib → p99 flat" thesis), [research/lumatone-sysex.md](lumatone-sysex.md) (LED + key-config commands it pushes), [research/lumatone-midi-input.md](lumatone-midi-input.md) (the `(note,channel)→(q,r)` decode it renders); ties to MUSIC.md §6 (self-illuminating board), [research/osc-integration.md](osc-integration.md) (a possible telemetry transport), [research/iso-lattice-math.md](iso-lattice-math.md) / [research/consonance-model.md](consonance-model.md) (pitch / zone / consonance overlays it displays)
> **Blocked on:** the **live-push** features wait on the official Lumatone SysEx opcodes (the reverse-engineered TerpstraSysEx set works now and [lumatone-sysex.md](lumatone-sysex.md) is structured to drop the official values in). **Offline rendering is blocked on nothing.**

## TL;DR
- A terminal app that renders the **280-key hex board in true colour** and gives Lumatone-Editor-*shaped* functionality: visualize the layout + per-key colour, design LED/colour schemes, mirror the board live as you play, and push config to the board over SysEx.
- **DELEGATABLE — outside the AI-off core.** It *consumes* the hand-coded core's outputs (the `(note,channel)→(q,r)` decode, the tuning fn, the LED-intent) and renders them. It never reimplements the lattice math and **never runs on the RT spine**.
- Architecturally it is **two things**: (1) a **live-view rib** — an independent consumer of the spine's event/board-state stream over a wait-free SPSC handoff, rendering at its own ~30–60 Hz cadence, never blocking the spine; and (2) a **standalone control-plane editor** — pushes LED/config SysEx to the board, offline-capable, off the hot path.
- It's the **terminal twin of the SysEx-LED feedback rib**: both paint the same *board-surface state*, one on the physical keys, one in the terminal. They should share the producer of that state.
- **Stack:** `ratatui` + `crossterm` (24-bit colour, mouse) + `midir` (SysEx). Render with offset colored cells + a half-block/braille minimap and a detail panel.
- **Build offline-first** (zero hardware): paint a generated raw layout, then add the live tap, then the control-plane push.

---

## 1. Where it sits: a monitor rib + a control-plane tool

You called it "another rib," which is right for the half that matters most — with one precision worth nailing down, because it changes the wiring.

**The live view is rib-shaped.** Exactly like the OSC→TD, SysEx→LED, and recorder ribs (`README.md`), the TUI's live view is an *independent fan-out consumer*: it reads the spine's normalized event/board-state stream and renders. It obeys the same rib discipline — the spine does **one wait-free push** into a per-rib SPSC ring buffer and moves on; the TUI drains and paints on **its own clock** (a 30–60 Hz render tick, fully decoupled from the key-rate spine); if the TUI stalls (a slow terminal, a resize), the spine **never** waits on it (drop-oldest on a full buffer is fine for a visual mirror — [rust-rt-audio.md](rust-rt-audio.md) §3). So it's covered by the "add a rib, spine p99 unchanged" thesis: it's one more cheap independent consumer.

**But it is most likely a *separate process*, so it rides a telemetry tap, not a bespoke spine edge.** A TUI is a thing you launch in another terminal (`lumactl-tui`) alongside the runtime; a separate process can't read an in-process SPSC ring buffer directly. The clean shape:

- The spine pushes events / board-state diffs into **one generic monitor (telemetry) rib** — the *same* feed a recorder or OBS overlay would use. The spine knows nothing about "the TUI."
- A small **off-spine forwarder** drains that ring and ships it over **local IPC** — a Unix-domain socket, localhost OSC (reusing [osc-integration.md](osc-integration.md)'s machinery), or shared memory.
- The TUI is just **one subscriber** to that feed. Adding it costs nothing on the spine if the telemetry rib already exists.

If you'd rather embed it (`lumactl --tui` in-process), then it's *literally* a rib thread reading the ring directly — also valid, simpler to start, but it couples the TUI's lifetime to the runtime and puts `ratatui`/`crossterm` in the runtime's address space. **In-process rib vs separate process + IPC is the one real architecture decision here** (see Open questions).

**The editor half is not a rib at all.** Pushing a raw layout, a colour scheme, or per-key LED SysEx to the board is **control-plane**: it happens at startup or on a user action, it's spine-independent, and it works with the runtime **not even running** (offline editor mode). Ribs are spine→out fan-out; this is the TUI→board side channel. So the honest one-liner is: *the live view is a rib (likely behind the telemetry tap); the editor is off-spine control-plane.*

**It's the terminal twin of the LED rib.** The physical board's LED feedback (`MUSIC.md` §6, the SysEx-LED rib) and the TUI's colour grid are two renderings of one thing: **board-surface state** (per-key colour/brightness intent, plus what's currently pressed/sounding). Design that state as a single producer (a node or the spine) and let two sinks render it — SysEx to the keys, ANSI to the terminal. The TUI then "just works" as a software mirror of the board, and during development it's a board you can see *without* the hardware.

## 2. The AI-off boundary (why this is safe to hand over)

`CLAUDE.md` marks exactly this kind of work DELEGATABLE: MIDI/SysEx scaffolding, the raw-layout generator, the `(note,channel)→hex→(q,r)` decode, and individual rib sinks. The TUI is those pieces + a display layer. The boundary to hold:

- It **consumes** the hand-coded core and renders it; it does **not** reimplement it. It calls Tyler's decode and (once it exists) his `(q,r)→pitch` tuning fn to *label* keys with their pitch/cents — it never re-derives the lattice math (that stays HAND-CODED, [iso-lattice-math.md](iso-lattice-math.md)).
- `ratatui`/`crossterm`/`midir` and the render loop are **never on the RT thread**. The TUI is control-plane; the spine stays allocation/lock/syscall-free.
- Live it as its **own crate/binary** in the workspace (`lumactl-tui`, or an `lumactl edit` subcommand) so the real-time core never takes a TUI dependency.

## 3. Rendering 280 hexes in a terminal

Terminals are character grids and hexagons don't tile on them — but the approximation is clean and the colour is real:

- **Per-key RGB is true-colour ANSI background** (`crossterm`'s `Color::Rgb`). Fully supported on **iTerm2 / kitty / WezTerm / Ghostty**. ⚠️ Apple's built-in **Terminal.app is 256-colour only** — it'll dither/approximate; recommend a true-colour terminal (detect `COLORTERM=truecolor` and warn otherwise).
- **Hex tiling** → render each key as a small colored cell with **alternate rows offset half a cell** (the standard ASCII-hex brick trick). Cell content can be a note name / channel / key-index, or nothing for a pure colour view.
- **Density** → for the full 280-key board at a glance use Unicode **half-blocks** (`▀▄`, two keys per character row) or `ratatui`'s **braille `Canvas`** (a 2×4 sub-cell grid) for a compact **minimap** that doubles as the live LED mirror.
- **Layout** → a `ratatui` multi-panel view: a board minimap + a **detail panel** for the selected key (its note/channel, `(q,r)`, colour hex, key-type, and — once the tuning fn lands — its pitch / cents / scale degree). Mouse-click or arrow-key to select (both via `crossterm` events).
- **No hardware needed.** Everything in this section renders a *generated* raw layout + a colour scheme entirely offline; the board only enters for live mirror/push.

## 4. Feature surface (Editor parity, adjusted for the raw-layout architecture)

| Lumatone Editor does… | TUI equivalent | Notes |
|---|---|---|
| Show the board + per-key colour | ✓ colour minimap + detail panel | core feature |
| Colour palettes | ✓ design/preview palettes | feeds the LED-scheme producer |
| Velocity curve editor | ✓ small `ratatui` chart/sparkline | display + edit |
| Live mode (push to board) | ✓ via `midir` SysEx | **pending official opcodes**; TerpstraSysEx set works now |
| Import mapping from board | ✓ `GET_*` SysEx, ACK/NACK handling | from [lumatone-sysex.md](lumatone-sysex.md) |
| **Assign musical note per key** | **mostly N/A** | lumactl pushes a *generated raw layout* (position-only addressing); you don't hand-author note maps |

The shift in emphasis matters: because the board is a **dumb surface** driven by a generated raw layout, the TUI's value is **LED/colour design + live inspection** (watch incoming MIDI light keys; see each key's decoded `(q,r)`, zone, and pitch as you play), **not** note-mapping. It's an Editor-shaped *visualizer/colour tool*, which is what the architecture actually needs. (It could still optionally import/export a `.ltn` for interop with the official Editor, but per `CLAUDE.md` that file format stays out of the runtime — keep any `.ltn` bridge inside this tool, not the core.)

## 5. Stack & data sharing

- **`ratatui` + `crossterm`** — the standard maintained Rust TUI; immediate-mode widgets, 24-bit colour, mouse, resize. macOS-native via `crossterm`.
- **`midir`** — the project's MIDI layer (CoreMIDI on macOS); SysEx out (LED/config push) and MIDI in (live key-lighting).
- **Shared with the runtime:** the **raw-layout generator**, the **`(note,channel)→(q,r)` decode**, and the **SysEx command set** (all DELEGATABLE, all in the research docs). Factor these into a shared crate (`lumactl-board` or similar) that both the runtime and the TUI depend on, so there's one source of truth for addressing and opcodes.
- **Telemetry transport (if separate process):** local Unix-domain socket, localhost OSC ([osc-integration.md](osc-integration.md)), or shared memory — see Open questions.

## 6. Build order

1. **Offline true-colour renderer (zero hardware).** Generate a raw layout, paint all 280 keys in the hex minimap, select/inspect a key in the detail panel, load/apply a colour scheme. Proves the entire rendering question in one sitting.
2. **Live mirror.** Subscribe to the runtime's telemetry feed (or run in-process); light keys on incoming MIDI and reflect the current LED state. Confirms the rib discipline (TUI cadence decoupled; spine untouched).
3. **Control-plane push.** Send colour schemes / the raw layout / per-key LED SysEx to the board via `midir`. This is the part gated on the official opcodes; build against TerpstraSysEx now.

## Open questions for Tyler

- **In-process rib vs separate process + IPC?** Embedded (`lumactl --tui`, reads the ring directly) is simplest to start; a separate `lumactl-tui` process (behind the telemetry tap) decouples lifetimes and keeps TUI deps out of the runtime. This is the one load-bearing decision.
- **Telemetry transport** if separate: UDS vs localhost OSC (reuse) vs shared-memory ring. OSC is the cheapest reuse; shared-memory is the lowest-latency mirror.
- **How faithful a mirror?** Exactly replicate the physical LED state, or show *richer* dev overlays the board can't (per-key `(q,r)`/pitch/cents/zone/consonance heat)? Probably both, as toggleable layers.
- **Does it own the LED-scheme designer** that *also* feeds the physical LED rib (one producer, two sinks), or is it a separate concern?
- **Render cadence & input model** — fixed 30–60 Hz tick vs event-driven repaint; mouse-first vs keyboard-first navigation of 280 keys.

## References

1. `ratatui` — Rust TUI library (maintained tui-rs successor). <https://ratatui.rs> · <https://docs.rs/ratatui>
2. `crossterm` — cross-platform terminal manipulation (raw mode, mouse, 24-bit colour). <https://docs.rs/crossterm>
3. `midir` — cross-platform MIDI I/O incl. SysEx (CoreMIDI on macOS). <https://docs.rs/midir>
4. `hsstraub/TerpstraSysEx.2014` — the open-source Lumatone/Terpstra Editor (C++/JUCE); reference for the SysEx command set, key attributes, and board geometry. <https://github.com/hsstraub/TerpstraSysEx.2014>
5. `tangybbq/dlb-lumatone` — Rust Lumatone mapping + SVG generator; reference for the addressing convention and hex geometry. <https://github.com/tangybbq/dlb-lumatone>
6. Sibling docs: [event-graph-arch.md](event-graph-arch.md), [rust-rt-audio.md](rust-rt-audio.md), [lumatone-sysex.md](lumatone-sysex.md), [lumatone-midi-input.md](lumatone-midi-input.md).
