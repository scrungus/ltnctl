# Embedded Rust Scripting & Hot-Reload (live coding)

> **Status:** complete
> **Class:** DECISION-SUPPORT
> **Build phase:** C later-features
> **Priority:** P2 (gap)
> **Depends on:** [research/event-graph-arch.md](event-graph-arch.md), [research/startup-choreography.md](startup-choreography.md)
> **Blocked on:** none

## TL;DR

- **The live-coding layer is a control-plane feature, not an RT feature.** Redefining a zone, swapping a tuning, or spawning a drift node happens at *config rate* (human keystrokes, seconds apart). None of it runs per-event on the spine. The latency budget never enters the scripting discussion — *if* the script's output reaches the spine correctly.
- **Recommendation: `rhai` for the live-coding language, with `mlua` as the fallback if you outgrow it.** Rhai is pure-Rust, sandboxed by default, embeds with no C toolchain, and is plenty fast for config-rate work. It runs entirely on a non-RT control thread.
- **The script does not *become* a node — it *describes* one.** Scripts emit declarative data (zone bounds, a tuning table, drift parameters); hand-coded native Rust nodes consume that data. This keeps the scripting VM off the hot path entirely and sidesteps every RT-safety landmine in the interpreters.
- **Reject for the user-facing path:** `mun` (effectively dormant since ~2022, pre-1.0), `wasmtime` (its superpower is sandboxing *untrusted* code — you don't have untrusted code; you pay FFI marshalling and a heavy dependency for nothing), and **dylib hot-reload as a *live performance* mechanism** (ABI-fragile, drops state, needs a full recompile). Dylib reload (`hot-lib-reloader`) is still excellent as a *developer* inner-loop tool — a different use case.
- **The handoff is the only hard part, and it's already designed.** A new/edited mapping crosses to the spine the same way ribs cross *off* it: a single SPSC ring + an atomic pointer swap. The spine picks up the new graph with one acquire-load and never blocks, never allocates, never frees on-thread.
- This whole doc is **DECISION-SUPPORT**: it compares and recommends. It does **not** write the integration — the spine, the ring, and the `Node` contract that the swap targets are hand-coded (see [CLAUDE.md](../CLAUDE.md)).

---

## 1. The requirement (MUSIC §8): rewrite mappings mid-performance

The far-edge feature is: *modify the transformation graph while playing.* Concretely (MUSIC §8, §4, §3):

- **Redefine a zone** — "the bottom-left wedge is now a CC ribbon, not a synth split."
- **Spawn a drift node on the fly** — attach a slow random-walk to a cutoff CC mid-set.
- **Rewrite a mapping** — change which transform a zone applies, or edit the tuning.

The non-negotiable constraint: **none of this touches the RT spine's hot path.** The spine is single-threaded, allocation-free, lock-free, syscall-free, and its p99/p999 tail is the whole thesis ([README](../README.md) latency model). An interpreter — *any* interpreter — allocates, may garbage-collect, and is wildly variable in latency. It must never execute inside the spine's per-event loop.

So the architecture is fixed before the candidate comparison even starts:

```
 [control thread]                          [RT spine thread]
  edit script  ──► rhai/lua VM ──► build ──► (SPSC ring) ──► spine drains at
  (REPL / file)    (interpret)     a node    + ptr swap      top of its loop,
                                   off-thread                swaps in O(1)
```

Two things are worth separating because conflating them is the classic mistake:

1. **Config-rate edits** (the §8 list above): rare, human-triggered, latency-irrelevant. *This is what the script does.*
2. **Per-event transformation** (tuning a note, shaping aftertouch): millions of events, on the spine, nanoseconds each. *This is what the script must never do.*

The design that makes (1) safe is: **scripts produce data; native nodes consume it.** A Rhai script that "spawns a drift node" doesn't hand the spine a Rhai closure to call per event — it hands it *parameters* (target, step size, clock divisor) that a hand-coded `DriftNode: Node` already knows how to run at full native speed. The live-coding language is a **configuration DSL with a REPL**, not a per-sample audio-script. (Contrast: SuperCollider/Sonic-Pi run the *language* in the synthesis loop; you deliberately do not.)

The crossing-back mechanism is the **same ring-buffer discipline already in the architecture**, just pointed the other way. The spine→rib rings have the spine as producer; this needs a *control→spine* SPSC ring with the spine as consumer, drained once at the top of each spine iteration. Same primitive (`rtrb`/`ringbuf`), same wait-free guarantees, opposite direction. That ring and the swap are **hand-coded** — this doc specifies the shape, not the code. See [event-graph-arch.md](event-graph-arch.md) §"RT↔non-RT only through lock-free FIFOs".

---

## 2. Candidates compared

### rhai (pure-Rust, sandboxed) — *recommended*

- **What it is:** a small, pure-Rust **tree-walking AST interpreter** (current `rhai` **1.25.1**). Dynamic typing; JavaScript-/Rust-flavoured syntax. No `unsafe`, no C dependency, `no_std`-capable.
- **Speed:** an AST-walker with no JIT — roughly **~2× slower than CPython** on typical workloads (Rhai's own benchmark: ~1M iterations in ~0.14 s). For config-rate work this is *irrelevantly* fast; you run it a handful of times per minute, never per event.
- **Sandboxing:** the strongest story of the candidates *for embedding trusted-but-fallible scripts*. The engine, if declared immutable, cannot mutate its host environment unless you expose functions explicitly. Built-in DoS guards: **max operations, max call-stack depth, max string/array/map/BLOB sizes, a progress callback** to abort runaway loops, and a "don't panic the host" guarantee. `unchecked` removes these for speed — you would not use it here.
- **Ergonomics:** register a Rust function/type, call it from script; `Scope` carries variables between evals (this is the seam for REPL state). Single `cargo add rhai`, no build toolchain. Dynamic values are `Rc`/`Arc` + `RefCell`/`RwLock` under the hood, so scripts *do* allocate — fine on the control thread, forbidden on the spine (which is why scripts never run there).

### mlua / rlua (Lua, fast, mature) — *the fallback*

- **What it is:** `mlua` (current **0.11.6**, Jan 2026, actively maintained) wraps real Lua — **5.4/5.3/5.2/5.1, LuaJIT, and Luau** — behind a safe Rust API. **`rlua` is now effectively a thin compatibility shim re-exporting `mlua`; use `mlua` for new code.**
- **Speed:** with **LuaJIT**, *much* faster than Rhai (true JIT, near-native on numeric loops). Standard Lua 5.4 is a fast bytecode VM. Overkill for config rate, but it future-proofs you if live-coding ever grows generative/algorithmic scripts that *do* crunch.
- **Maturity / ecosystem:** Lua is the canonical embedded language (Redis, Neovim, game engines for decades). Far more "prior art per square inch" than Rhai for live-coding REPLs.
- **RT/safety caveats:** Lua underneath is a **C library** (FFI; `mlua`'s safe wrapper is excellent but the floor is C). It has an **incremental garbage collector** with pauses — a non-issue on the control thread, a hard no on the spine. Controls that matter: **`set_memory_limit`** (hard cap → `MemoryError`; works for standard Lua via mlua's own allocator) and GC tuning (`set_pause`, incremental mode). To abort a runaway script, **`set_interrupt`** is the clean primitive but it is **Luau-only** — on standard Lua 5.4 you instead install a debug hook (**`set_hook`** with `every_nth_instruction`, erroring out of the hook) to bail. **Sandboxing is weaker than Rhai's for standard Lua**: `Lua::sandbox()` is likewise **Luau-only**; to sandbox 5.4 you manually restrict the global environment (drop `os`, `io`, `package`). Luau (Roblox's typed, sandbox-first Lua) is the strongest mlua sandbox option if that matters.

### mun (hot-reload-first, experimental) — *reject*

- **What it is:** a statically-typed language whose entire reason to exist is **native hot-reloading of functions *and data*** (it remaps struct layouts across reloads). Compiles via LLVM to native code, so reloaded functions run at native speed — conceptually the most attractive fit for "rewrite a node live."
- **Why reject:** **maturity.** Pre-1.0; the last crates.io release is **0.4.0 (Dec 2022)** with no stable release since (a `v0.5.0` *pre-release* is tagged on GitHub but was never published to crates.io); volunteer-maintained with long gaps. Adopting a dormant, pre-1.0 language as the spine-adjacent control plane of a performance instrument is exactly the "wrong mental model is expensive" risk CLAUDE.md warns against. The hot-reload idea is right; this implementation isn't a 2026-safe bet. *Watch it; don't build on it.*

### Dynamic-library hot-reload (dylib + `libloading` / `hot-lib-reloader`) — *dev tool only*

- **What it is:** compile reloadable code into a `cdylib`; `libloading` opens it; `hot-lib-reloader` (current **0.8.x**, Aug 2025) watches the file (`notify`) and swaps the loaded library when it changes. Reloadable functions need `#[unsafe(no_mangle)]` and a `dylib`/`cdylib` crate.
- **Strength:** the reloaded code is **native Rust at full speed** — no interpreter, no DSL, you write nodes in the same language as the rest of lumactl. Superb **developer inner-loop**: tweak a node, save, see it live without restarting the whole rig.
- **Why reject for the *performance* path:**
  - **Full recompile per change** — `rustc` runs (sub-second to seconds). Fine while developing; wrong feel for "rewrite a zone *while playing*."
  - **ABI fragility** — Rust has no stable ABI; reloads are `unsafe` and depend on layout staying compatible. A mismatched type across a reload is UB, not an error.
  - **State is dropped** — unloading the old library tears down its statics; you must externalize all state. (`hot-lib-reloader` explicitly is a dev-feedback tool, not a runtime plugin host.)
- **Verdict:** keep it as a **build-time productivity tool** for iterating on hand-coded nodes; do **not** expose it as the live-coding surface.

### WASM (`wasmtime`) — *reject (overkill here)*

- **What it is:** compile script logic to WebAssembly; `wasmtime` (Bytecode Alliance, actively released) JITs it via Cranelift to **near-native speed** inside a hard sandbox.
- **Strengths:** the **best isolation** of any candidate (memory-sandboxed by construction), language-agnostic (write nodes in Rust/AssemblyScript/etc.), and **execution can be bounded**: **epoch-based interruption** (fast: watch a rarely-changing global counter; *non-deterministic* about *where* it interrupts) vs **fuel** (deterministic per-op metering; ~2-3× slower instrumented code). Pre-compiled `.cwasm` modules cut startup.
- **Why reject:** the sandbox is its whole value proposition, and **you have no untrusted code** — it's you, on your living-room floor, scripting your own rig. For that you pay: a heavy dependency tree, **host↔guest FFI marshalling** for every value crossing the boundary (anything richer than scalars is serialized), instantiation that **allocates**, and a far more complex embedding than `cargo add rhai`. You'd buy isolation you don't need and inherit marshalling friction you don't want. If lumactl ever needed to run *other people's* mappings (a plugin marketplace — explicitly shelved in MUSIC §9), revisit WASM then.

---

## 3. Comparison axes

| Axis | rhai | mlua (Lua/LuaJIT/Luau) | mun | dylib + `hot-lib-reloader` | wasmtime |
|---|---|---|---|---|---|
| **Eval model** | tree-walking AST interp | bytecode VM / LuaJIT / Luau-JIT | LLVM → native | native Rust | Cranelift JIT → native |
| **Throughput** | ~2× slower than CPython; ample for config rate | fast (LuaJIT near-native) | native | native | near-native |
| **Expressiveness** | good, dynamic, JS/Rust-like | excellent, huge ecosystem | static, immature stdlib | full Rust | depends on source lang |
| **Reload semantics** | re-eval script; you hold state in a `Scope` | reload chunk; state in Lua tables/registry | **purpose-built** struct+fn hot-reload | swap `.so`; **state dropped** | swap module/instance |
| **State preservation on reload** | manual (host-side or `Scope`) | manual (host-side / registry) | best-in-class (data remap) | poor (externalize everything) | manual (host-side) |
| **RT-safety posture** | alloc + Rc; control-thread only | alloc + **GC pauses**; control-thread only | native, but unproven | native, but `unsafe` ABI | alloc on instantiate; bounded exec |
| **Sandbox (untrusted)** | strong, default DoS guards | weak for std Lua; strong via **Luau** | n/a | none (`unsafe`) | **strongest** |
| **Embedding ergonomics** | trivial (`cargo add`, no C) | easy; links a C lib | language+toolchain to learn | build-system surgery | heavy dep; marshalling |
| **Maturity in 2026** | mature, active (1.25.x) | **very** mature, active (0.11.x) | **dormant/pre-1.0** (~2022) | active dev-tool (0.8.x) | mature, active |

The decisive columns for lumactl are **RT-safety posture** (all interpreters are control-thread-only — settled by §1's architecture, so it doesn't differentiate) and **maturity + embedding ergonomics** (where Rhai and mlua pull ahead and mun falls out). Sandbox strength — WASM's headline — is **not** a real axis here because the scripts are trusted.

---

## 4. How hot-reload interacts with a running graph

The graph the spine walks is, per the build order, a small ordered structure of nodes (start as a `Vec<Box<dyn Node>>` per [README](../README.md); earn anything fancier). "Live-coding" means **replacing a node, or the node list, while the spine is mid-performance** — without a lock and without a stall. Two clean patterns; both keep the spine wait-free.

**Pattern A — atomic pointer swap (recommended for whole-graph / whole-node replacement).**
1. The **control thread** runs the script, builds the *new* node (or new node list) fully off-thread — all allocation happens here, never on the spine.
2. It publishes the new graph behind an atomic pointer (e.g. an `ArcSwap`-style or `AtomicPtr` cell). This is a single release-store.
3. The spine, at the **top of its per-event loop**, does **one acquire-load** of that pointer and uses whatever it finds. No branch into the interpreter, no lock, O(1), wait-free. Worst case it processes one more event under the old graph — musically invisible.

**Pattern B — command queue (recommended for fine-grained edits).**
1. The control thread pushes a small, fixed-size **command** ("zone 3 → CC ribbon on CC#74", "drift target = 0.6") into the **control→spine SPSC ring**.
2. The spine drains the ring once per loop iteration and applies the command to mutable-but-preallocated node state. Bounded work, no allocation if the node's storage was sized up front.

Pattern B suits parameter tweaks (drift target, transpose); Pattern A suits structural change (a *new kind* of node). They compose — use the ring for edits, the swap for re-architecting.

**The deallocation trap (the part people miss).** After a swap, the *old* node graph still exists and must be freed. **Dropping it on the spine thread is a syscall-laden, unbounded operation — forbidden.** Hand the retired `Box`/`Arc` *back* to the control thread (a return ring, or just let the control thread hold the previous `Arc` until its refcount confirms the spine has moved on) and let **the control thread** drop it. The rule, mirroring the ribs' backpressure rule in [event-graph-arch.md](event-graph-arch.md): *the spine never allocates and never frees — it only loads a pointer.*

**Startup interaction.** The live-coding REPL is itself a subsystem that must be brought up in the right order relative to the spine and the board push — it needs the control→spine ring wired and the initial graph published *before* it accepts edits. That sequencing belongs in [startup-choreography.md](startup-choreography.md); this doc only flags the dependency.

---

## 5. Feasibility verdict + recommendation

**Verdict: feasible, low-risk, and genuinely novel — but only because the hard constraint (don't touch the spine) is satisfied by architecture, not by the choice of interpreter.** Every candidate is "safe" once you accept that the VM lives on the control thread and emits data, not per-event closures. That reframing is what makes this a P2 polish feature rather than a latency hazard.

**Recommendation, in order:**

1. **Use `rhai`** as the live-coding language. Pure-Rust (no C toolchain, no FFI), sandboxed and panic-safe by default, trivial to embed, and *more than fast enough* for config-rate edits. Its only "weakness" — AST-walking speed — is irrelevant because scripts run rarely and emit parameters, not hot-path logic.
2. **Architect scripts as describing data, not executing per event.** A script call returns a zone definition / tuning table / drift-parameter struct; hand-coded `Node` implementations consume it at native speed. This is the single most important design decision and it's what keeps the whole feature off the spine.
3. **Hand off via Pattern A (pointer swap) + Pattern B (command ring)**, with retired nodes freed on the control thread. Reuse the existing SPSC primitive; add one control→spine ring.
4. **Keep `mlua` in your back pocket.** If live-coding ever grows toward *algorithmic* generation (scripts that themselves crunch numbers), switch to `mlua` + LuaJIT for the headroom and the deeper ecosystem. Migration cost is contained because, per (2), the script's *interface* is "emit a config struct" regardless of language.
5. **Use `hot-lib-reloader` (dylib) as a developer tool, not a stage tool** — fast native iteration on hand-coded nodes during build, never the live-performance surface.
6. **Do not adopt `mun` or `wasmtime`** for this. Mun is too immature to bet a performance rig on; wasmtime solves an isolation problem you don't have at a marshalling/complexity cost you don't want. (Revisit wasmtime *only* if lumactl ever runs third-party mappings.)

This is a Build-phase-C feature by definition: it presupposes a stable `Node`/`Sink` contract, a working spine, and the rib/ring discipline. Do not build the scripting layer before those exist — but when you do, the path above is clear and the risk is contained to a non-RT thread.

---

## Open questions for Tyler

- **Script-as-data vs script-as-node — how strict?** The recommendation is "scripts only emit config." Is there any case you'd *want* a script to define genuinely novel per-event behaviour (a transform no native node implements)? If yes, that's the one scenario that re-opens WASM/dylib; if no (the likely answer), Rhai-emits-config is strictly better.
- **REPL surface:** live text REPL (type Rhai at a prompt mid-set), watched script *file* (save-to-apply, dev-loop feel), or **a hex-key macro** that triggers a named script (MUSIC §6 "press three hexes → run snapshot")? These imply different UX and different startup wiring.
- **State preservation policy:** when you swap a node, what carries over — held notes, drift phase, latch state? This is a musical decision (a clean cut vs a seamless morph) that dictates whether you need Pattern-B-style in-place edits or can tolerate Pattern-A whole-node swaps.
- **Rhai vs mlua, decided now or deferred?** Committing to "script emits a config struct" lets you defer the language choice cheaply. Worth confirming you're happy to start on Rhai and keep mlua as a contingency rather than choosing up front.
- **How much of the tuning/lattice should be script-reachable?** Exposing the (hand-coded) lattice math to scripts is powerful (live tuning edits) but widens the trusted surface and couples the DSL to the math's internals. Where's the line?

## References

1. Rhai — official site and book: <https://rhai.rs/> ; benchmarks <https://rhai.rs/book/about/benchmarks.html> ; safety/sandboxing <https://rhai.rs/book/safety/index.html>
2. Rhai — crate docs (v1.25.1; `Dynamic`, `Scope`, `Shared = Rc/Arc`): <https://docs.rs/rhai/latest/rhai/> ; <https://crates.io/crates/rhai>
3. mlua — repo and API (v0.11.6, Jan 2026; Lua 5.x/LuaJIT/Luau, async): <https://github.com/mlua-rs/mlua> ; <https://docs.rs/mlua/latest/mlua/struct.Lua.html> (`set_memory_limit`, GC controls, `set_hook`; `set_interrupt` and `sandbox` are luau-gated)
4. rlua — now a compatibility shim over mlua: <https://github.com/mlua-rs/rlua>
5. Mun — site, docs, and releases (hot-reload-first; last release ~0.4.x/2022, pre-1.0): <https://mun-lang.org/> ; <https://github.com/mun-lang/mun/releases>
6. hot-lib-reloader — repo and docs (v0.8.x, Aug 2025; `libloading` + `notify`, `#[unsafe(no_mangle)]`): <https://github.com/rksm/hot-lib-reloader-rs> ; <https://docs.rs/hot-lib-reloader/latest/hot_lib_reloader/> ; write-up: <https://robert.kra.hn/posts/hot-reloading-rust/>
7. Wasmtime — embedding API, interruption (epoch vs fuel), deterministic execution: <https://docs.wasmtime.dev/api/wasmtime/> ; <https://docs.wasmtime.dev/examples-interrupting-wasm.html> ; <https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html> ; `Config` <https://docs.rs/wasmtime/latest/wasmtime/struct.Config.html>
8. lumactl internal: [research/event-graph-arch.md](event-graph-arch.md) (RT↔non-RT FIFO discipline, backpressure rule), [research/startup-choreography.md](startup-choreography.md) (subsystem bring-up order), [CLAUDE.md](../CLAUDE.md) (hand-coded zones), [MUSIC.md](../MUSIC.md) §8 (live-coding intent).
