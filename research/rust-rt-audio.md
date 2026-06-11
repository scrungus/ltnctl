# Rust Real-Time-Audio Discipline (primer)

> **Status:** complete
> **Class:** TUTORING
> **Build phase:** A foundational
> **Priority:** core #5
> **Depends on:** [research/event-graph-arch.md](event-graph-arch.md) (spine/rib bus this discipline governs), [research/mts-esp.md](mts-esp.md) (the spine's terminal encode step)
> **Blocked on:** none. (One sub-part — Apple-Silicon denormal & QoS behaviour — is marked *needs on-hardware confirmation* inline; it does not block the doc.)

## TL;DR
- The spine is a soft-real-time thread: correctness includes *finishing on time, every time*. Anything that can make it **wait** for the OS — a lock, `malloc`/`free`, a syscall, a page fault — can blow the p999 tail even though it "usually works." This is Bencina's rule.
- **Wait-free** (bounded steps regardless of other threads) is the guarantee you actually want for the spine's push, not merely **lock-free** (system-wide progress, but an individual operation can retry unboundedly). A correctly-built **SPSC** ring buffer push/pop is wait-free *for free* — no CAS retry loop.
- **One SPSC queue per rib** is the whole trick: the spine is the single producer into each, the rib is the single consumer of one. You never need an MPSC queue (and its CAS loops) on the hot path.
- Handoff needs only **Release on publish / Acquire on observe**; `SeqCst` is a stronger global ordering you don't need here (and never cheaper — see §5 for the per-arch detail). Each side reads *its own* index `Relaxed`.
- The tail is the product. **Optimize p99/p999, not the mean** — the mean is dominated by the bulk and hides the rare stalls that are exactly the audible glitches. The architecture's proof ("add a rib, spine p99 unchanged") is a *tail-percentile* claim and must be measured as one.
- Two RT footguns on Apple Silicon: **denormals** (FPCR `FZ` bit is *per-thread and not inherited* — unlike x86 MXCSR) and the fact that **QoS / `THREAD_TIME_CONSTRAINT_POLICY` are best-effort**, not a hard guarantee.

---

## 1. Why real-time waits for nothing

Ross Bencina's framing: a real-time audio callback has a **deadline**. The audio I/O thread must hand back a full buffer of samples before the hardware needs them; miss it and you get a dropout — an audible click, not a "slow" result. For a 64-sample buffer at 44.1 kHz the budget is ~1.45 ms; "5 ms is already a large buffer." Lateness is a *failure*, not a degradation, and that reframes correctness: **a routine that is fast on average but occasionally slow is wrong**, because the occasional slow run is the glitch.

"Blocking the audio thread" means *making the audio code wait for something else in the system*: acquiring a contended mutex, waiting on a semaphore, waiting for disk, waiting for a socket — and, the one people forget, **waiting for the memory allocator**. The operations Bencina flags as "may block" / not real-time safe:

- **Memory allocation/deallocation** — `malloc`/`free`, and therefore Rust's `Box::new`, `Vec` growth, `String`, `format!`, `collect`, boxing into `dyn` that allocates, `Arc::new` on the hot path. The global allocator takes an internal lock and can sleep to ask the kernel for pages; its timing is unbounded and data-dependent.
- **Locks** that can be contended — any `Mutex`/`RwLock` whose other side is held by a thread the scheduler might not run promptly.
- **Syscalls in general** — they cross into the kernel, may sleep, and have unbounded worst-case latency. Logging, `println!`, file I/O, allocation-that-hits-the-kernel, anything that touches a device.
- **Page faults** — touching memory the kernel hasn't backed yet (lazy commit, swap). Mitigation is to pre-touch / lock pages, and to preallocate so the working set is resident.
- **Third-party / OS code that might do any of the above internally** — "it is critical to avoid calling code that could block internally," because you can't see the `malloc` hiding three layers down.

For ltnctl, note the spine is **not** literally Serum's CoreAudio render callback — Serum runs inside the DAW. ltnctl's spine is its *own* latency-critical thread, woken by MIDI input, that must encode tuning + emit MIDI/MTS-ESP before the key-to-sound budget (~10 ms) expires. The discipline is identical even though the deadline source differs: the spine still must never wait on the OS. The terminal MTS-ESP write is a shared-memory store (see [research/mts-esp.md](mts-esp.md)), which is exactly the kind of bounded, non-blocking operation the spine is allowed to do.

## 2. Non-blocking vs lock-free vs wait-free

Precise definitions (Anthony Williams / *Just::Thread* taxonomy):

- **Non-blocking:** an operation that never causes the calling thread to be *suspended by the OS* (no mutex wait). A weak property — it says nothing about progress under contention.
- **Lock-free:** non-blocking, *and* "if any thread performing an operation is suspended at any point, the other threads accessing the structure must still be able to complete their tasks." Guarantee is **system-wide progress**: *some* thread always advances. The tradeoff: an *individual* operation may be forced to **retry an unbounded number of times** under contention (the classic CAS-loop "I lost the race, try again"). So lock-free bounds the system, not the worst-case latency of one call.
- **Wait-free:** lock-free *and* "every thread can complete its operation within a **bounded number of steps**, regardless of the behaviour of other threads." This is the strongest guarantee — no starvation, no unbounded retry. The tradeoff: wait-free algorithms are usually more complex and can have a *higher average* cost than a lock-free one that's fast in the common case.

**Why wait-free matters for the spine push.** The spine's whole reason to exist is a bounded *tail*. Lock-free is a throughput/liveness property; wait-free is a *latency* property. A push whose worst case is "retry until the contending thread happens to get descheduled" is exactly the unbounded p999 spike the latency contract forbids. You want the spine's write into a rib to take the same handful of instructions on the 1st event and the 10-millionth, with no other thread able to extend it. The good news (§3): you get wait-free *without* writing a clever algorithm, by choosing the SPSC shape.

## 3. SPSC vs MPSC, and the one-queue-per-rib design

A **ring buffer** (bounded circular FIFO) is the canonical RT handoff. The concurrency class depends on how many threads touch each side:

- **SPSC** — one producer, one consumer. Each index has exactly one writer: the producer owns `tail` (write position), the consumer owns `head` (read position). Because no index is ever contended for writing, push and pop need only *plain atomic loads/stores* — **no CAS, no retry loop, hence wait-free**. This is the cheapest correct cross-thread queue that exists.
- **MPSC / MPMC** — multiple producers (or consumers) share an index, so publishing requires a CAS loop to claim a slot: **lock-free but not wait-free** (unbounded retry under contention), plus more coherence traffic.

**Why one SPSC per rib suffices.** The spine fans out, but it is a *single* writer; each rib is a *single* reader of *its own* queue. So the fan-out is N independent SPSC queues, not one shared MPSC. The spine writes event→queue-A, event→queue-B, … each a wait-free O(1) store, and moves on. You never pay MPSC's CAS tax, and the ribs can't contend with each other because they don't share a queue. This is precisely why "add a rib" adds one more cheap, independent push rather than more contention on a shared structure (§8).

**The empty-vs-full distinction trick.** With `head == tail` meaning *empty*, a full buffer *also* has `head == tail` — the two states are indistinguishable. The two standard fixes:
1. **Sacrifice one slot:** declare "full" when advancing `tail` would hit `head`, so a capacity-N allocation holds N−1 elements. Simple, costs one slot.
2. **Indices mod 2·capacity:** let `head`/`tail` count monotonically and wrap at `2·capacity` instead of `capacity`. Then **empty = (head == tail)** and **full = (distance(head,tail) == capacity)** are distinct, and you use the full N slots. This is what both `rtrb` and `ringbuf` do internally.

**Spine-side design decision (Tyler's call):** what does the producer do when a rib's queue is *full* (the rib stalled, e.g. on a busy GPU)? The spine must **not** block. Options: drop the newest event, drop/overwrite the oldest (`ringbuf` exposes `push_overwrite`), or coalesce. For telemetry/visual/LED ribs, dropping is acceptable; for a recorder you may prefer a deeper buffer. Decide per-rib; never let "rib backpressure" reach across into the spine.

## 4. The `rtrb` and `ringbuf` crates (described, not implemented)

Both are SPSC ring buffers fit for the spine→rib edge. Use one of these as your primitive *or* study them as a reference for the one you hand-build — but per the AI-off rule this doc does **not** hand you a buffer to paste.

**`rtrb`** — "a realtime-safe single-producer single-consumer (SPSC) ring buffer." Documented guarantees: reading and writing are **lock-free *and* wait-free**; "all reading and writing functions return immediately." A fixed-capacity buffer is allocated **once at construction; after that no more memory is allocated** (unless `T` allocates internally). Surface: `RingBuffer::new(cap)` splits into a `Producer` and `Consumer`; `Producer::push` / `Consumer::pop` for single elements (return `Err` on full/empty rather than blocking); `write_chunk` / `read_chunk` for batch, in-place access to contiguous slots; `slots()` to query available space. `Consumer::is_abandoned()` returns true once the `Producer` is dropped — a crude "no more data will be produced" signal. Internally it uses the mod-`2·capacity` index scheme and **cache-pads** the `head`/`tail` atomics (`CachePadded`) to avoid false sharing (§5/§8), loading the *other* side's index with `Acquire` and storing its own with `Release`.

**`ringbuf`** — also SPSC, lock-free, real-time oriented, same mod-`2·capacity` empty/full scheme. Distinctive surface: storage flavours — **`HeapRb`** (heap-allocated, sized at runtime) vs **`StaticRb`** (capacity in the type, can live in a `static`/stack with **zero heap allocation**, attractive if you want the spine's queues provably alloc-free), plus `LocalRb` (single-thread, no cross-core sync, slightly faster). `.split()` hands out `Producer`/`Consumer`; batch ops `push_slice`/`pop_slice`/`pop_iter`; `push_overwrite` for drop-oldest behaviour; and async producer/consumer variants (via the companion `async-ringbuf` crate, built on the same core) if you want an event-wait rib consumer (§7).

Rough guidance: reach for `rtrb` when you want the tightest, explicitly *wait-free* SPSC and like its chunk API; reach for `ringbuf` when you want `StaticRb`'s zero-alloc-by-construction or its overwrite/async ergonomics. Either is a legitimate primitive under the spine — the *fluency* is in understanding why their guarantees hold, which is what §2–§5 teach.

## 5. Memory ordering essentials

Rust's atomics (`Ordering::{Relaxed, Acquire, Release, AcqRel, SeqCst}`) inherit the C++11 memory model. For an SPSC handoff you need exactly the **release/acquire** pair:

- The producer **writes the element into the slot, then stores the new `tail` with `Release`.** `Release` is a one-way barrier: no prior write may be reordered *after* it. This *publishes* the data.
- The consumer **loads `tail` with `Acquire`**, then reads the slot. `Acquire` is the matching one-way barrier: no later read may be reordered *before* it, and — critically — it forms a *synchronizes-with* / happens-before edge so that everything the producer wrote *before* its `Release` store is guaranteed visible after the `Acquire` load. Symmetric on the other side (consumer `Release`s `head`, producer `Acquire`s it for "is there space").
- Each side reads **its own** index with **`Relaxed`** — there is only one writer of that index and a thread always sees its own latest write, so no synchronization is needed there.

**Why not `SeqCst`?** `SeqCst` additionally imposes a single *global total order* over all `SeqCst` operations across the whole program, which you don't need for a point-to-point handoff. It is also *never cheaper* than Acquire/Release and is strictly more expensive on several common targets: on **x86** a `SeqCst` store lowers to a locked `xchg` (or `mov; mfence`) versus a plain `mov` for a `Release` store; on **ARMv7** it needs `dmb ish` barriers around plain loads/stores; and for read-modify-write ops generally. (One nuance worth knowing so you don't over-claim: on **AArch64 / Apple Silicon** a *plain* `SeqCst` load/store lowers to the **same `ldar`/`stlr`** one-way-barrier instructions as Acquire/Release, so there the per-instruction cost is equal — though an Acquire *load* can still use the cheaper `ldapr` (RCpc, ARMv8.3+) where `SeqCst` must use `ldar`.) Rule: **use the weakest ordering that is still correct** — here, Acquire/Release: it expresses intent precisely and is never slower. Getting this exactly right (and *understanding* why Relaxed-on-own-index is safe) is part of the hand-coded ring-buffer exercise; the above is the reasoning, not the code.

## 6. Priority inversion and denormals

**Priority inversion.** A high-priority RT thread tries to take a lock held by a low-priority thread; a *medium*-priority thread preempts the low one, so the lock is never released, so the RT thread stalls — potentially unboundedly. (The canonical real-world case is the Mars Pathfinder reset.) OS mitigations exist — **priority inheritance** (Linux/Android PI-futexes temporarily boost the lock holder; see Android's *Avoiding priority inversion*) — but for audio the robust answer is **structural: the RT thread takes no lock it can contend on.** Timur Doumler's guidance: the audio thread should *only ever* `try_lock()` and fall back on failure — and even that is subtle, because a `std::unique_lock` destructor calls `unlock()`, which can syscall to wake waiters. A backoff spinlock (spin → `pause` → yield) is a *last resort*; the default is lock-free FIFOs and immutable/owned data so the question never arises. For ltnctl this is automatic: the spine→rib SPSC queues mean the spine holds no lock at all.

**Denormals (subnormals).** When a float drifts below the smallest normal magnitude (~1e-38 for `f32`), the FPU switches to *subnormal* handling, which on most CPUs is **10–100× slower per operation** (microcode assist). This bites in *feedback paths* — filter tails, reverb/delay decay — where a signal decaying toward silence parks values in the denormal range and silently turns a cheap multiply into a deadline-blowing stall. Even if ltnctl's spine is integer/MIDI-dominated, any DSP-style rib (or future consonance/dissonance math) is exposed. The fix is **flush-to-zero (FTZ)** — tell the FPU to treat subnormals as 0:
- **x86/x86-64:** the `MXCSR` register's **`FTZ`** (flush results) and **`DAZ`** (denormals-are-zero on inputs) bits. Crucially these are **inherited across `pthread_create`** (the `crtfastmath.o` static constructor from `-ffast-math` sets them process-wide), so setting once tends to "stick."
- **ARM64 / Apple Silicon:** controlled by the **`FZ` bit of `FPCR`**, which is **per-thread and *not* inherited by child threads.** So every RT/worker thread you spawn starts with denormal handling *on* and must set `FZ` itself. This is a documented real-world footgun (e.g. Mixxx issue #16126: missing `FZ` on the ARM64 audio thread produced full-volume noise/stalls with stacked feedback effects). **[NEEDS ON-HARDWARE CONFIRMATION]** the exact Rust-side mechanism to set `FPCR.FZ` on each spawned thread on Apple Silicon (inline asm vs a crate vs relying on a `-ffast-math`-style build flag) should be verified on Tyler's actual M-series machine before relying on it; treat it as an open hardware item, not a blocker for this primer.

## 7. macOS thread scheduling for audio

macOS gives three escalating levers; none is a *hard* real-time guarantee.

- **QoS classes** (`USER_INTERACTIVE` down to `BACKGROUND`) — a coarse scheduling *hint* affecting priority band, timer coalescing, and P-core vs E-core placement. Necessary but nowhere near sufficient for an audio deadline; a JUCE/Apple-forum refrain is that "QoS or real-time thread attributes are *useless* for [meeting the audio deadline] — but you must set them to be able to join a workgroup."
- **`THREAD_TIME_CONSTRAINT_POLICY`** via `thread_policy_set` — promotes a thread into the real-time band by *declaring its timing shape* with four fields: **period** (the cadence, e.g. the buffer interval), **computation** (CPU time the thread needs each period), **constraint** (the wall-clock window from start to deadline; must be ≥ computation — `constraint − computation` is your slack), and **preemptible** (whether that compute may be split). The kernel then schedules to *try* to honour it. This is the standard CoreAudio I/O-thread mechanism and the right tool if ltnctl's spine is a periodic RT thread.
- **Audio Workgroups** (`os_workgroup`, WWDC20 "Meet Audio Workgroups") — the Apple-Silicon-era mechanism for *multiple* threads that must finish within the *same* audio cycle to be co-scheduled and accounted against one deadline. You join the CoreAudio device's workgroup (or create one), mark work-interval begin/end each cycle, and the kernel co-locates and co-schedules the threads. Relevant if a rib ever needs to be RT-co-scheduled with the spine.

**Limits to internalize:** all of these are *best-effort*. The kernel can still preempt; thermal throttling can drop clocks; E-core demotion, timer coalescing, and other tenants of the machine all add tail. A time-constraint thread that *overruns* its declared computation can be demoted. So scheduling policy *reduces* the probability and size of tail spikes — it does not eliminate them, which is exactly why you still measure the tail (§8) rather than trusting the policy. For ltnctl specifically, whether the spine should even be a *periodic* time-constraint thread or an *event-driven* (MIDI-woken) high-priority thread is a real design choice — periodic fits the CoreAudio model but the spine is actually driven by sporadic key events. **[Apple-Silicon QoS/workgroup specifics — confirm on-hardware.]**

**Rib consumer wait strategy (Tyler's decision).** Independent of the spine, each rib's consumer must decide what to do when its queue is empty: **busy-spin** (poll the SPSC, lowest wakeup latency, burns a core and battery) vs **event-wait/park** (block on a condvar/`eventfd`/`ringbuf` async until the producer signals — saves power, adds wakeup latency, and the wake is a syscall — *but that syscall is on the rib side, never the spine*, so it's allowed). A middle path is spin-then-park (spin briefly, then sleep). This is a genuine tradeoff to settle per rib; the constraint is only that *the spine* never waits.

## 8. Measuring jitter: percentiles, and the "add a rib" proof

**Why the mean lies.** Key-to-sound latency is a *right-skewed, often multi-modal* distribution: a dense bulk plus a thin tail of rare large stalls (a page fault, a scheduler preemption, a denormal storm). The mean is dragged around by the bulk and *hides* the tail; but the tail *is* the audible glitch — one 12 ms outlier in 10,000 is inaudible to a mean and very audible to an ear. So report **percentiles**: p50 (typical), **p99** (1-in-100), **p999** (1-in-1000), and `max`. The latency contract is a statement about p99/p999, so the measurement must be too.

**Measurement pitfalls.**
- **Coordinated omission** (Gil Tene): if you only time work that *started*, a long stall that delays many subsequent events is counted *once* instead of many times, so your tail looks far better than reality. Sample against the *intended* schedule (when the event *should* have been serviced), not just when you got around to it.
- **The harness perturbing the subject (Heisenberg):** never `println!`, allocate, lock, or format on the path you're timing — that's a syscall/alloc you just added to the hot path. Record raw timestamps into a *preallocated* buffer and analyze offline. An `HdrHistogram`-style structure records across a wide dynamic range with fixed memory and O(1) record, which suits in-thread tail capture (use it as a *concept*; the harness itself is hand-coded per the AI-off rule).
- **Other gotchas:** discard warm-up (cold caches/JIT-of-the-allocator), measure on a *representative* load not an idle box, mind timer resolution (use a monotonic high-res clock; `mach_absolute_time`/`Instant`), and beware that the first touch of the timestamp buffer can itself page-fault — pre-touch it.

**Framing the "add a rib, p99 stays flat" proof.** The thesis is that spine cost is O(serial nodes), independent of fan-out width. Operationalize it: measure the spine's *event-to-MIDI-out* latency distribution with **0 ribs**, then with **1, 2, … N ribs** attached and actively consuming, on the same input trace, and show **p99 and p999 are statistically unchanged** (overlay the CDFs / compare percentile points with confidence intervals — a moved *mean* with a flat tail is still a pass; a moved p999 is the real signal). The mechanism that *makes* it true: each added rib is one extra wait-free O(1) push (§2–§3) on an independent SPSC queue, and the rib runs on another core. The things that could *break* flatness — and therefore what to watch for — are **false sharing** (spine and rib indices on the same cache line → coherence ping-pong; `rtrb`'s `CachePadded` exists precisely to prevent this), **memory-bandwidth/last-level-cache contention** from busy ribs, the small but nonzero cost of the producer's `Release` store, and any rib that *allocates* and thereby contends the shared global allocator the spine also touches. A clean flat-tail result is evidence the spine is truly decoupled; a tail that creeps with rib count is a *bug report* pointing at one of those four.

## 9. Tooling that enforces the contract (mention only)

- **`assert_no_alloc`** — a `#[global_allocator]` shim with a thread-local "allocations forbidden" counter; wrap a scope and any `malloc`/`free` inside **aborts (or warns)**, catching accidental allocation on the spine. Debug-only by default (the `disable_release` default feature makes it a no-op in `--release`; opt into release checking with `--no-default-features`), and `permit_alloc` is an escape hatch for code you *know* must allocate. Ideal as a *test-time guard* around the spine; do not ship it on the hot path.
- **Adjacent tooling, for awareness, not wiring-up now:** `dhat`/heaptrack for allocation profiling; macOS **Instruments** (Time Profiler, System Trace, the *Audio* / *Thread State* instruments) for preemption and scheduling tails; `cargo flamegraph` for hot-path attribution; Clippy lints; and **RealtimeSanitizer (`rtsan`)** in modern LLVM, which flags `malloc`/lock/syscall in functions marked real-time — currently a C/C++ Clang feature, *not* readily available on stable Rust, so treat as a thing to track rather than adopt.
- **Rust-specific hygiene the spine must follow** (from §1, made concrete): preallocate everything; no `Box`/`Vec`-growth/`String`/`format!`/`collect` on the path; prefer arrays/`StaticRb`/arena over heap; atomics over `Mutex`; avoid `dyn` dispatch that boxes; mark hot leaf calls `#[inline]`. None of this is exotic — it's the same discipline §1 states, enforced at the type and allocation level.

## Open questions for Tyler

- **Build vs. adopt the SPSC primitive.** Hand-roll the ring buffer (the fluency goal) and/or validate it against `rtrb`/`ringbuf` as oracles? The hand-coded version is the point; the crates are the reference and the fallback.
- **Spine thread model.** Periodic `THREAD_TIME_CONSTRAINT_POLICY` thread (fits CoreAudio's mental model) vs. event-driven high-priority thread woken by MIDI input (fits the spine's *sporadic* reality)? They schedule differently and tail differently.
- **Per-rib backpressure policy.** When a rib's queue fills: drop-newest, drop-oldest/overwrite, or coalesce — chosen per rib (visuals/LEDs can drop; recorder maybe not)?
- **Rib consumer wait strategy.** Busy-spin (latency) vs park/event-wait (power) vs spin-then-park — per rib. Only constraint: never the spine.
- **Queue capacities.** Sized for worst-case burst (chords + dense aftertouch streams) so the spine effectively never sees a full queue — pick from measured burst data, not a guess.
- **Apple-Silicon RT hardening** *(carry-over, needs on-hardware confirmation)*: the concrete way to set `FPCR.FZ` per spawned thread, and whether Audio Workgroups buy anything for a control-rate (non-audio-callback) spine.

## References

1. Ross Bencina, "Real-time audio programming 101: time waits for nothing." http://www.rossbencina.com/code/real-time-audio-programming-101-time-waits-for-nothing
2. Ross Bencina, "Some notes on lock-free and wait-free algorithms." http://www.rossbencina.com/code/lockfree
3. Anthony Williams (Just Software Solutions), "Definitions of Non-blocking, Lock-free and Wait-free." https://www.justsoftwaresolutions.co.uk/threading/non_blocking_lock_free_and_wait_free.html
4. Timur Doumler, "Using locks in real-time audio processing, safely." https://timur.audio/using-locks-in-real-time-audio-processing-safely
5. `rtrb` crate documentation. https://docs.rs/rtrb — and source: https://github.com/mgeier/rtrb
6. `ringbuf` crate documentation. https://docs.rs/ringbuf
7. `assert_no_alloc` crate documentation. https://docs.rs/assert_no_alloc
8. Android Open Source Project, "Avoiding priority inversion." https://source.android.com/docs/core/audio/avoiding_pi
9. Dan Luu, "Some latency measurement pitfalls." https://danluu.com/latency-pitfalls/ ; and Gil Tene on coordinated omission (HdrHistogram). https://github.com/HdrHistogram/HdrHistogram
10. Apple, "Mach Scheduling and Thread Interfaces" (Kernel Programming Guide). https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/KernelProgramming/scheduler/scheduler.html
11. Apple, "Understanding Audio Workgroups" + "Meet Audio Workgroups" (WWDC20). https://developer.apple.com/documentation/audiotoolbox/workgroup_management/understanding_audio_workgroups/ ; https://developer.apple.com/videos/play/wwdc2020/10224/
12. Mixxx issue #16126, "ARM64: Audio thread missing flush-to-zero (FPCR FZ bit) causes full-volume digital noise." https://github.com/mixxxdj/mixxx/issues/16126
13. "Subnormal number," Wikipedia (denormal slowdown; FTZ/DAZ vs FZ background). https://en.wikipedia.org/wiki/Denormal_number
14. Rust `std::sync::atomic` / C++ memory model (Acquire/Release/SeqCst semantics). https://doc.rust-lang.org/std/sync/atomic/enum.Ordering.html
