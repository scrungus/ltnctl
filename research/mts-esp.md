# ODDSound MTS-ESP API (master/client)

> **Status:** complete
> **Class:** TUTORING+REFERENCE
> **Build phase:** A foundational
> **Priority:** core #2
> **Depends on:** [research/iso-lattice-math.md](iso-lattice-math.md), [research/rust-rt-audio.md](rust-rt-audio.md), [research/mts-sysex.md](mts-sysex.md)
> **Blocked on:** none

## TL;DR
- MTS-ESP is a **master→client tuning broadcast**, not a per-note pitch protocol. lumactl plays a **plain MIDI note** to Serum; the *frequency for that note number* is looked up by Serum from a 128-entry table that lumactl, acting as **the single master**, has set. Notes and tuning travel on **separate channels**.
- The canonical tuning lives inside a closed-source shared library, **`libMTS`**, loaded at runtime by open-source `.cpp` shims. Master calls (`MTS_SetNoteTunings`) push into it; clients read it via `MTS_NoteToFrequency`. No master present ⇒ clients silently fall back to **12-TET**.
- **Multi-channel tuning** (a separate 128-note table per MIDI channel) is the natural fit for >128 keys — but only if the *client* honours channel. **Whether Serum does is the central open question** for lumactl's 280-key reach.
- The big latency win: **for a fixed tuning the table is static**. Push it once at startup (or on a mode/drift change), then the per-note hot path is just a MIDI note-on. Keep `MTS_Set*` calls **off the spine's steady state** — `libMTS` internals are undocumented and must be assumed non-RT-safe.
- Rust binding: three routes — **`cc` + the ODDSound `.cpp` shim** (recommended), bindgen, or raw `libloading` against `libMTS`. The shim route inherits the official 12-TET fallback and null-safety for free.

---

## 1. Master/client architecture and the one-master rule

MTS-ESP solves a DAW problem: many plugins, one tuning, kept in sync without each plugin re-implementing Scala parsing. The design is deliberately asymmetric:

- A **master** *owns* the active tuning. It is whatever sets the frequency table — normally a tuning-source plugin (ODDSound's own MTS-ESP / MTS-ESP Mini, Surge XT in source mode). In lumactl, **lumactl itself is the master**: it holds the isomorphic lattice and is the single source of musical truth (consistent with the "dumb surface, smart software" model in `CLAUDE.md`).
- A **client** *consumes* the tuning. It receives MIDI note numbers as usual, then asks the master "what frequency is this note?" Serum is a confirmed client.

**The one-master rule.** Only one master may exist per session/machine-scope at a time. Registration is therefore guarded:

```c
extern bool MTS_CanRegisterMaster();   // false if a master already exists
extern void MTS_RegisterMaster();      // claim the master role
extern void MTS_DeregisterMaster();    // release it (destructor / shutdown)
extern int  MTS_GetNumClients();       // how many clients are listening
```

The intended lifecycle: in your constructor/startup, call `MTS_CanRegisterMaster()`; if true, `MTS_RegisterMaster()`. In your destructor/shutdown, `MTS_DeregisterMaster()`. If a previous master crashed without deregistering, `MTS_CanRegisterMaster()` returns false even though no master is really live — `MTS_HasIPC()` + `MTS_Reinitialize()` exist to recover that state (reset all library data; use *only* after a confirmed stale-master situation). None of these are hot-path calls — they are startup/shutdown plumbing.

"Broadcasting the tuning" is not a network send; it is **writing the table into `libMTS`**. Every client reads from the same `libMTS`, so the master never addresses clients individually.

## 2. Shared-memory broadcast / IPC; client query; 12-TET fallback

The transport is the **shared dynamic library `libMTS`** itself. Two cases:
- **Same process** (master and client in one host): `libMTS` is loaded once; the table is shared in-process. `MTS_SetNoteTunings` writes it; `MTS_NoteToFrequency` reads it.
- **Cross process** (master in lumactl, Serum in a separate DAW/host process): `libMTS` is built with **IPC** (shared memory + a small config file) so both processes see the same table. `MTS_HasIPC()` reports whether the installed `libMTS` is the IPC build. The open-source `.cpp` shims do **not** themselves create shared-memory regions — they call exported functions in `libMTS` that return pointers into `libMTS`-owned (and, in the IPC build, shared) memory. The shim caches those pointers.

**Client query path (note → frequency).** A client typically:
1. Stores its `MTSClient*` from `MTS_RegisterClient()`.
2. On note-on, and *repeatedly while the note is held*, calls `MTS_NoteToFrequency(client, note, channel)` and re-tunes its oscillators to the returned Hz.
3. Optionally calls `MTS_ShouldFilterNote(...)` first to suppress notes the master has marked unmapped.

**Fallback to 12-TET.** If `libMTS` is **not installed** or **no master is registered**, the client degrades cleanly: `MTS_HasMaster(client)` returns false, and the lookup functions return a precomputed standard equal-temperament table (`MTS_NoteToFrequency` → the 12-TET Hz for that note, `MTS_RetuningInSemitones` → 0.0, `MTS_RetuningAsRatio` → 1.0, `MTS_GetScaleName` → `"12-TET"`). This fallback is implemented in the open `Client/libMTSClient.cpp`, so **a client never crashes for lack of a master** — it just plays standard tuning. (Independently, a client can also be tuned by raw **MTS SysEx** — see [research/mts-sysex.md](mts-sysex.md) — via `MTS_ParseMIDIData`.)

## 3. Master API surface
The single-channel master surface (one 128-note table):

```c
extern void MTS_SetNoteTunings(const double *freqs);   // freqs[128], Hz per MIDI note
extern void MTS_SetNoteTuning(double freq, char midinote); // one note
extern void MTS_SetScaleName(const char *name);        // display / SysEx metadata
```

`MTS_SetNoteTunings` is the bulk push: a pointer to **128 doubles**, one absolute frequency (Hz) per MIDI note number 0–127. `MTS_SetNoteTuning` patches a single entry. Both are how the master "broadcasts."

**Keyboard-mapping / scale metadata** (optional hints clients may read; pass −1 for "not applicable"):

```c
extern void MTS_SetPeriodRatio(double periodRatio);    // e.g. 2.0 = octave
extern void MTS_SetMapSize(signed char size);          // notes per scale repetition
extern void MTS_SetMapStartKey(signed char key);       // where the map begins
extern void MTS_SetRefKey(signed char key);            // the explicitly-defined reference note
```

These mirror Scala `.kbm` concepts (map size, reference key, period). They are *descriptive* — they help a client display "31-EDO" or do clever frequency-to-note mapping — but the *authoritative* data is always the frequency table. For lumactl you can supply them from your lattice's generator/period (see [research/iso-lattice-math.md](iso-lattice-math.md)), or skip them.

**Note filtering / keyboard mapping** — tell clients to ignore notes (unmapped keys, dead positions):

```c
extern void MTS_FilterNote(bool doFilter, char midinote, signed char midichannel); // chan 0–15 or −1=all
extern void MTS_ClearNoteFilter();
```

**Multi-channel tuning (the >128-note path).** A normal table is 128 notes — fewer than the Lumatone's 280 keys. MTS-ESP lets the master maintain **a separate 128-note table per MIDI channel** (up to 16 → 2048 addressable tuned notes):

```c
extern void MTS_SetMultiChannel(bool set, signed char midichannel);            // enable channel
extern void MTS_SetMultiChannelNoteTunings(const double *freqs, signed char midichannel);
extern void MTS_SetMultiChannelNoteTuning(double freq, char midinote, signed char midichannel);
extern void MTS_FilterNoteMultiChannel(bool doFilter, char midinote, signed char midichannel);
extern void MTS_ClearNoteFilterMultiChannel(signed char midichannel);
```

ODDSound's guidance: a master that uses multi-channel should still populate the **single-channel table as a fallback** for clients that ignore channel.

### Worked example: mapping 280 keys onto MTS-ESP

lumactl's raw layout addresses each physical key as `(note, channel)` with `key_index = (channel−1)·128 + note` — channel is a *position* extension on the **ingest** side. On the **egress** side you separately choose how to present pitch to Serum. Two regimes:

- **Distinct pitches ≤ 128.** Many EDOs over the board's range collapse to few distinct frequencies (e.g. 31-EDO across ~4 octaves ≈ ~125 distinct pitches). Then you can map all 280 keys onto ≤128 MIDI note numbers on **one** egress channel, push **one** `MTS_SetNoteTunings` table, and never touch multi-channel. The spine's egress note number is a lattice→pitch-index lookup, *not* the ingest channel/note. (Beware collisions: two physical keys at the same pitch are fine; two distinct pitches forced onto one note number are not.)
- **Distinct pitches > 128** (wide JI, dense EDO). Then you genuinely need multi-channel: partition pitches into per-channel 128-note tables and emit note-ons across several egress channels. This **only works if Serum honours channel in its MTS query** — see §8 and Open Questions.

Note the two independent uses of "channel": Lumatone→lumactl (addressing) vs lumactl→Serum (tuning-table selector). They are different mappings on different links; don't conflate them. The egress channel/note assignment is a **spine decision** and part of the hand-coded lattice math — this doc deliberately does not pick it for you.

## 4. Client API surface (what Serum does)

You won't implement a client, but understanding it tells you exactly what your master must provide and how Serum behaves:

```c
extern MTSClient *MTS_RegisterClient();
extern void   MTS_DeregisterClient(MTSClient *client);
extern bool   MTS_HasMaster(MTSClient *client);

extern double MTS_NoteToFrequency(MTSClient*, char midinote, signed char midichannel);
extern double MTS_RetuningInSemitones(MTSClient*, char midinote, signed char midichannel);
extern double MTS_RetuningAsRatio(MTSClient*, char midinote, signed char midichannel);
extern bool   MTS_ShouldFilterNote(MTSClient*, char midinote, signed char midichannel);

extern char   MTS_FrequencyToNote(MTSClient*, double freq, signed char midichannel);
extern void   MTS_ParseMIDIData(MTSClient*, const signed char *buffer, int len);   // MTS SysEx
extern void   MTS_ParseMIDIDataU(MTSClient*, const unsigned char *buffer, int len);
extern bool   MTS_HasReceivedMTSSysEx(MTSClient*);
extern const char *MTS_GetScaleName(MTSClient*);
```

Key behavioural facts for lumactl:
- `MTS_NoteToFrequency` is the core lookup. The `midichannel` argument is **0–15 if known, −1 if unknown**. A client that passes a real channel is *automatically flagged as multi-channel-capable*; one that always passes −1 reads only the single-channel table. **Serum's behaviour here is the load-bearing unknown.**
- `MTS_ShouldFilterNote` is how unmapped keys go silent — it understands Scala `.kbm` style unmapped positions.
- `MTS_ParseMIDIData` lets a client be tuned by classic MTS SysEx *without any master*; that is the bridge to [research/mts-sysex.md](mts-sysex.md) and lumactl's "works against any synth" fallback.

## 5. Dynamic `libMTS` loading and platform paths

Neither the master nor the client links `libMTS` at build time. Both compile a small open-source `.cpp` shim (`Master/libMTSMaster.cpp`, `Client/libMTSClient.cpp`) that **`dlopen`/`LoadLibrary`s `libMTS` at runtime** and resolves each entry point by name into a **table of function pointers**. The pattern, concretely:

1. A global struct holds typedef'd function pointers (`RegisterClient`, `HasMaster`, `GetTuning`, `GetMultiChannelTuning`, …).
2. On first use, the shim opens `libMTS`; on success it fills the table via `dlsym`/`GetProcAddress` keyed on the C names (`"MTS_RegisterClient"`, etc.).
3. Every public wrapper is a guarded forward: *if the pointer is non-null, call it; otherwise no-op (master) or 12-TET (client).* That null-guard **is** the fallback.

**Search paths (verbatim from the shims):**

| Platform | `libMTS` path | IPC config |
|---|---|---|
| macOS | `/Library/Application Support/MTS-ESP/libMTS.dylib` | same directory |
| Linux | `/usr/local/lib/libMTS.so` | `/usr/local/etc` |
| Windows | `<Common Program Files>\MTS-ESP\LIBMTS.dll` (via `SHGetKnownFolderPath`) | — |

(On macOS the shim also tries the Linux `.so` path as an unlikely fallback.) The notarized macOS package targets 10.15+. **Crucial takeaway:** `libMTS` is a **closed-source binary** installed system-wide; the GitHub repo ships only the *headers, the loader shims, and the fallback logic*. You cannot read `libMTS`'s internals, so you cannot prove anything about its locking/allocation behaviour from source (§6, §7).

## 6. Retuning held notes; when to re-broadcast

Two distinct cadences, and getting them separated is most of the latency design:

**Client-side (Serum, not your code).** ODDSound instructs clients to query "as often as possible whilst a note is playing" — i.e. re-call `MTS_NoteToFrequency` every block, not just at note-on. This is what makes a *master* tuning change audibly bend an already-sounding note. You get this for free; you don't drive it.

**Master-side (lumactl, your decision) — re-broadcast only on change, not every frame.** Because clients re-read continuously, **the master only needs to write the table when the tuning actually changes.** For a fixed EDO/JI layout the table is computed once and pushed once at startup. Concretely:

- **Static tuning (the common case):** push the full table(s) at startup / on mode switch. Steady-state per-note work on the spine is *just the MIDI note-on* — no `libMTS` call at all. This is the cheapest and lowest-jitter path.
- **Slow modulation (drift, transpose, mode morph — see `MUSIC.md`):** re-push only the changed entries (`MTS_SetNoteTuning` / `MTS_SetMultiChannelNoteTuning`) when the parameter moves, at control rate, *not* per audio frame and *not* per note-on. Coalesce: if a control knob moves, set the affected cells once per update tick.
- **Per-note microtonal retune of the *attack* (e.g. each key gets a slightly different pitch):** technically possible by setting the cell right before the note-on — but this couples the master write and the client read across IPC with no ordering guarantee, so the client may read the *old* frequency for that exact note. **Do not rely on per-note table writes landing before the matching note-on across processes.** If you need sample-accurate per-note pitch, use the **pitch-bend-per-channel MIDI fallback** instead (the baseline path in `CLAUDE.md`), which carries pitch *with* the note rather than out-of-band.

Rule: **table = slow, broadcast on change; notes = fast, every press.** Keep the slow path off the spine's steady state.

## 7. Rust FFI options compared (think, don't paste)

> Per this project's AI-off guardrail, this section teaches *how to choose and reason about* the binding. It deliberately does **not** hand you a finished wrapper, a `bindgen` invocation, or Rust type/`extern` declarations — that surface is yours to write.

You are binding **C functions** (the headers are plain C-ABI entry points; first **confirm the `extern "C"` linkage guard** in the headers, because it decides whether names are unmangled and directly callable). Three honest routes:

**(a) `cc` + the ODDSound `.cpp` shim (recommended).** Compile `Master/libMTSMaster.cpp` (and the client shim if you ever want the fallback path) into your crate with the `cc` build-dependency, then declare the handful of entry points you actually call. Why this wins for lumactl:
- You inherit the **official runtime `dlopen` of `libMTS`, the null-guards, and the 12-TET fallback** — you don't re-implement any of it.
- Your `unsafe` surface is tiny: lumactl-as-master needs only ~6 functions (register/can-register/deregister, set-multichannel, set-(multichannel)-note-tunings, filter, scale-name).
- Cost: a C++ toolchain in the build, and you hand-write the few `extern` declarations (which is *good* — small, auditable, no generated noise).

**(b) `bindgen`.** Auto-generates declarations from the headers. Pros: nothing to type, stays in sync if ODDSound adds functions. Cons for this project: pulls a `libclang` build dependency; emits verbose generated `unsafe` you don't control; you must still compile the `.cpp` shim (bindgen binds the header, it doesn't provide the loader); and for a 6-function surface the generator earns little. Reasonable if you want the *whole* surface mechanically; overkill for a master that touches a sliver of it.

**(c) `libloading` directly against `libMTS`.** Skip the ODDSound `.cpp` entirely and `dlopen` `libMTS` yourself at the platform paths in §5. Pros: zero C compilation, fully runtime, ergonomic `libloading` API. **Cons (why this is the trap):** you would be loading the **undocumented, closed-source** `libMTS` ABI directly and **re-implementing the function-pointer table, the null-guards, and the 12-TET fallback by hand** — exactly the work the official shim already did and tested. You take on ABI/version risk for no benefit. Use `libloading` only if you have a hard reason to forbid a C++ build step.

**RT-safety discipline (applies to every route).** The FFI call itself is just a pointer indirection — cheap. The cost is *inside* `libMTS`, which is a black box: assume `MTS_Set*` **may lock, allocate, or touch shared memory**, and therefore **never call it on the spine's steady-state hot path** (§6). Additional hot-path hygiene, consistent with [research/rust-rt-audio.md](rust-rt-audio.md):
- Pass tuning data from a **pre-allocated, reused `[f64; 128]`** (or per-channel buffers). Never build a `Vec` per update — that allocates.
- Match the C types exactly: `midinote` is `char` (signed-ness is platform-defined → treat as `c_char`), `midichannel` is `signed char` (`c_schar`, valid 0–15 or −1). Getting the channel sign wrong silently mis-tunes.
- **Registration/deregistration are not RT operations.** Register the master once at startup; deregister at shutdown — *not* from a `Drop` that might run on the audio thread. RAII (a guard type whose `Drop` deregisters, as `mtsespy`'s context managers do in Python) is fine *only* because that guard lives on the non-RT control thread.
- Enforce the one-master rule in your own type system: a single owner that proves `MTS_CanRegisterMaster()` succeeded, so you can't double-register.

## 8. Real-world masters and clients (reference)

- **Masters:** ODDSound **MTS-ESP Suite** and the **free MTS-ESP Mini** (loads `.scl`/`.kbm`/`.tun`/MTS SysEx; up to 128 scales switchable live). **Surge XT** (≥1.2) can act as an MTS-ESP **source/master**. The Surge Synth Team's **`tuning-note-claps`** CLAP plugin makes the whole **Bitwig Studio** device set MTS-ESP-aware.
- **Clients (confirmed/early adopters):** **Xfer Serum** (your target), U-He **Hive 2**, Modartt **Pianoteq**, TAL-Sampler, Audio Damage (Continua, Quanta, Phosphor), CWITec TX16Wx, DMGAudio, Surge, and others.
- **Binding references:** `narenratan/mtsespy` — note this is a **Python/pybind11** binding, *not* Rust (the project brief's "Rust FFI" label is inaccurate). It is still a useful *shape* reference: it wraps ~30 functions and uses **context managers for register/deregister lifetime** (the RAII pattern §7 recommends). The **MTS-ESP-Max-Package** demonstrates continuous client retuning and multi-channel usage from a non-C host.

**Serum caveat (the one to actually test):** Serum is a confirmed *single-instance* synth; whether its MTS-ESP client passes a real `midichannel` (→ multi-channel-capable) or always `−1` (single-channel only) is undocumented here and **determines whether lumactl can reach all 280 keys through one Serum instance**. Verify empirically before committing to the multi-channel egress design.

## Open questions for Tyler
- **Does Serum's MTS-ESP client honour MIDI channel?** If yes → multi-channel egress reaches all 280 keys via one instance. If no → you're capped at one 128-note table per instance and must choose: collapse to ≤128 distinct pitches, run multiple Serum instances (one per channel block), or use the pitch-bend fallback for the overflow. Test before designing.
- **Static vs modulated tuning.** Is the tuning fixed per session (push once) or continuously morphing (drift/mode-morph per `MUSIC.md`)? This decides whether the spine ever calls `libMTS` after startup, and thus the whole hot-path shape.
- **Egress note/channel assignment** — the lattice→(note,channel) mapping for Serum is hand-coded lattice math ([research/iso-lattice-math.md](iso-lattice-math.md)); decide whether it reuses or is independent of the ingest addressing.
- **MTS-ESP vs pitch-bend baseline.** Which is the primary path and which the fallback? MTS-ESP is cleaner for static tunings; per-note attack microtuning argues for pitch-bend ([research/mts-sysex.md](mts-sysex.md)).
- **Binding route:** `cc`+shim (recommended) vs accepting bindgen's `libclang` build dependency.

## References
1. ODDSound MTS-ESP repository (README, headers, loader shims) — https://github.com/ODDSound/MTS-ESP
2. `Master/libMTSMaster.h` (master API) — https://raw.githubusercontent.com/ODDSound/MTS-ESP/master/Master/libMTSMaster.h
3. `Client/libMTSClient.h` (client API) — https://raw.githubusercontent.com/ODDSound/MTS-ESP/master/Client/libMTSClient.h
4. `Client/libMTSClient.cpp` (dynamic loading, platform paths, 12-TET fallback) — https://raw.githubusercontent.com/ODDSound/MTS-ESP/master/Client/libMTSClient.cpp
5. `Master/libMTSMaster.cpp` (master shim, function-pointer table) — https://raw.githubusercontent.com/ODDSound/MTS-ESP/master/Master/libMTSMaster.cpp
6. `narenratan/mtsespy` — Python/pybind11 binding (lifetime via context managers) — https://github.com/narenratan/mtsespy
7. ODDSound MTS-ESP Suite / Mini product + master manual — https://oddsound.com/mtsespsuite.php , https://oddsound.com/dl/ODDSound_MTS_ESP_Suite_Master_Manual.pdf
8. Surge Synth Team Tuning Guide (Surge XT as master; `tuning-note-claps` for Bitwig) — https://surge-synthesizer.github.io/tuning-guide/
9. CDM, "Inside MTS-ESP" (background, adopter list) — https://cdm.link/inside-mts-esp-the-new-tuning-tool-from-oddsound-and-aphex-twin/
10. `rust-bindgen` user guide & dynamic-loading support; `libloading` docs — https://rust-lang.github.io/rust-bindgen/ , https://docs.rs/libloading/
