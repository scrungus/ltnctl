# lumactl research/

Front-loaded **RESEARCH-zone** docs for the AI-off fluency project. This folder is the at-a-glance map of everything researched before implementation; it is loaded into context each session.

> **AI-OFF reminder.** These docs **TEACH** so Tyler implements from understanding. The architectural core is **HAND-CODED** — the `HexEvent` type, the `Node`/`Sink` traits, the serial spine, the lock-free SPSC ring buffer, the isomorphic `(q,r) -> pitch` lattice math, and the latency/jitter harness. No doc here ships copy-pasteable code for those items. See **CLAUDE.md** for the prime directive.

---

## Docs by build phase

### Phase A — foundational

| Doc | Title | Class | Priority | Status | Depends on | Blocked on |
|---|---|---|---|---|---|---|
| [lumatone-midi-input](./lumatone-midi-input.md) | Lumatone MIDI Input — 280-key addressing & poly-aftertouch | REFERENCE | P0 (gap) | complete | [midi-protocol-choice](./midi-protocol-choice.md), [lumatone-sysex](./lumatone-sysex.md), [iso-lattice-math](./iso-lattice-math.md) | Some input specifics (exact poly-AT rate, any board->host SysEx/state) may need official confirmation — mark such gaps explicitly; the human is contacting Lumatone support. |
| [iso-lattice-math](./iso-lattice-math.md) | Isomorphic-Lattice Retuning Math (tutorial) | TUTORING | core #4 | complete | [mts-esp](./mts-esp.md), [mts-sysex](./mts-sysex.md), [consonance-model](./consonance-model.md), [lumatone-midi-input](./lumatone-midi-input.md) | none |
| [mts-esp](./mts-esp.md) | ODDSound MTS-ESP API (master/client) | TUTORING+REFERENCE | core #2 | complete | [iso-lattice-math](./iso-lattice-math.md), [rust-rt-audio](./rust-rt-audio.md), [mts-sysex](./mts-sysex.md) | none |
| [rust-rt-audio](./rust-rt-audio.md) | Rust Real-Time-Audio Discipline (primer) | TUTORING | core #5 | complete | [event-graph-arch](./event-graph-arch.md), [mts-esp](./mts-esp.md) | Apple-Silicon denormal/QoS specifics may need on-hardware confirmation later — note as an open item, not a blocker for the doc. |
| [midi-protocol-choice](./midi-protocol-choice.md) | MIDI Protocol Choice — 1.0 poly-AT vs MIDI 2.0 per-note vs MPE | DECISION-SUPPORT | P1 (gap) | complete | [lumatone-midi-input](./lumatone-midi-input.md), [event-graph-arch](./event-graph-arch.md) | none |

### Phase B — architecture / ribs

| Doc | Title | Class | Priority | Status | Depends on | Blocked on |
|---|---|---|---|---|---|---|
| [event-graph-arch](./event-graph-arch.md) | Event-Graph / Audio-Plugin-Host Architectures | TUTORING | core #6 | complete | [rust-rt-audio](./rust-rt-audio.md), [clock-source](./clock-source.md), [midi-protocol-choice](./midi-protocol-choice.md) | none |
| [clock-source](./clock-source.md) | tick() Clock Source — Audio-Buffer Boundary vs Ableton Link | DECISION-SUPPORT | P0 (gap) | complete | [event-graph-arch](./event-graph-arch.md), [osc-integration](./osc-integration.md), [startup-choreography](./startup-choreography.md) | none |
| [osc-integration](./osc-integration.md) | OSC Integration — out→TouchDesigner, in←Ableton/TD | REFERENCE | P1 (gap) | complete | [clock-source](./clock-source.md), [consonance-model](./consonance-model.md), [startup-choreography](./startup-choreography.md) | TouchDesigner/Ableton OSC conventions are not universal; some address patterns may need confirmation during integration — mark as such. |
| [lumatone-sysex](./lumatone-sysex.md) | Lumatone SysEx Out — Key Config & RGB LED Control | REFERENCE | core #1 | blocked-pending-official-spec | [lumatone-midi-input](./lumatone-midi-input.md), [startup-choreography](./startup-choreography.md) | Official Lumatone SysEx opcode set is pending support; lean on TerpstraSysEx.2014 and mark every official-spec gap. |
| [tui-editor](./tui-editor.md) | TUI Board Visualizer & Editor | DESIGN — **DELEGATABLE** | dev/visualizer tool | design | [event-graph-arch](./event-graph-arch.md), [rust-rt-audio](./rust-rt-audio.md), [lumatone-sysex](./lumatone-sysex.md), [lumatone-midi-input](./lumatone-midi-input.md) | Live-push features pending official SysEx opcodes; offline rendering unblocked. |

### Phase C — later features

| Doc | Title | Class | Priority | Status | Depends on | Blocked on |
|---|---|---|---|---|---|---|
| [mts-sysex](./mts-sysex.md) | MIDI Tuning Standard SysEx (1992) + Pitch-Bend Fallback | TUTORING+REFERENCE | core #3 | complete | [mts-esp](./mts-esp.md), [iso-lattice-math](./iso-lattice-math.md) | none |
| [consonance-model](./consonance-model.md) | Microtonal Consonance Modelling | TUTORING | core #7 | complete | [iso-lattice-math](./iso-lattice-math.md), [event-graph-arch](./event-graph-arch.md), [osc-integration](./osc-integration.md) | True sensory-dissonance curves are spectrum-dependent — parameterize on a target spectrum (Serum) rather than baking one in; note this. |
| [adaptive-just-intonation](./adaptive-just-intonation.md) | Adaptive Just Intonation & Comma Drift | TUTORING | core (positioning) | complete | [iso-lattice-math](./iso-lattice-math.md), [consonance-model](./consonance-model.md), [mts-esp](./mts-esp.md) | none |
| [startup-choreography](./startup-choreography.md) | Startup Choreography & Config Schema | REFERENCE+DECISION | P1 (gap) | complete | [mts-esp](./mts-esp.md), [clock-source](./clock-source.md), [lumatone-sysex](./lumatone-sysex.md), [embedded-scripting](./embedded-scripting.md) | Depends on the SysEx and clock-source decisions; mark anything contingent on those. |
| [embedded-scripting](./embedded-scripting.md) | Embedded Rust Scripting & Hot-Reload (live coding) | DECISION-SUPPORT | P2 (gap) | complete | [event-graph-arch](./event-graph-arch.md), [startup-choreography](./startup-choreography.md) | none |
| [record-replay-format](./record-replay-format.md) | Gesture Record/Replay File Format | DESIGN+DECISION | P2 (gap) | complete | [event-graph-arch](./event-graph-arch.md), [lumatone-midi-input](./lumatone-midi-input.md) | Couples to the HAND-CODED HexEvent shape; design to be robust to its evolution and note the dependency. |

**Verification notes:** all 15 docs passed AI-OFF review (`ai_off_ok=true`); no doc is `needs-human-review`. Every verdict is `pass` or `pass-with-fixes`, and the residual items are tracked in-doc as explicitly marked gaps (notably the unpublished Lumatone poly-AT rate and the firmware-2.x SysEx opcode set). (The original 14 were batch-reviewed on 2026-06-11; **[adaptive-just-intonation](./adaptive-just-intonation.md)** was added 2026-06-14 and passed the same AI-off + numeric fact-check.)

---

## Reading order

Read **foundational (A) first**, then **B (architecture/ribs)**, then **C (later features)**. Within A, `rust-rt-audio` and `iso-lattice-math` give you the discipline and the lattice math the spine is built on; `mts-esp` and `lumatone-midi-input` define the two ends of the pipeline; `midi-protocol-choice` settles the event shape before you commit to `event-graph-arch`.

Two areas are **partially blocked pending official Lumatone support**:
- **[lumatone-sysex](./lumatone-sysex.md)** is `blocked-pending-official-spec` — reverse-derived from TerpstraSysEx.2014 with every official-spec gap marked (checksum, bulk/flush LED opcode, ACK timing, edit-mode gating, opcode renumbering). Do not treat its opcodes as final until support confirms.
- **[lumatone-midi-input](./lumatone-midi-input.md)** has specific input details still open — the exact poly-AT update rate (Hz) and whether any firmware emits unsolicited board->host SysEx. These are flagged as GAPs, not errors.

**[consonance-model](./consonance-model.md)** is deliberately parameterized: its sensory-dissonance curves need a **target Serum spectrum** to produce real numbers — it ships the model, not a baked-in spectrum.

---

Local hardware reference: **Lumatone+Manual+1.21.pdf** (in the repo root) is the canonical board manual for addressing and front-panel behaviour.
