# Canvas performance baseline

Measured on 2026-10-04. This host is a provisional baseline, not an agreed representative minimum-spec machine.

## Machine and measurement method

- Windows 11 Home, version 10.0.26200.
- Intel Core i7-14700F, 20 cores / 28 logical processors.
- Physical RAM: 34,055,766,016 bytes.
- NVIDIA GeForce RTX 4070 SUPER, driver 32.0.15.9186; display 3840×2160.
- Rust profiles and actual Slint scale/graphics API are reported by each harness. Native rendering explicitly selects winit/femtovg.

`tests/support/large_fixture.rs` constructs 5,000 UUID-stable people and 10,000 distinct forward-only parentages without randomness. Saved positions form a 100×50 grid with 400×300 world-unit spacing; LayoutEngine preserves them. Relations enumerate offsets 100, 101, and then 102 (adjacent grid generations), wrapping the offset sequence for general fixture sizes. This is a deterministic distributed synthetic workload, not a claim about every real document.

The central viewport is 1920×1080 at zoom 1 with pan (-19040, -6960). The existing buffer expands by one **screen width** on every side, so the queried region is 5760×4920 world units. Node limits include this buffer. Small pans retain the cached scene while translating existing model rows; larger scripted pans cross buffer boundaries and exercise reculling. Selected offscreen nodes are retained by policy, so the ≤400 fixture bound is measured at fixed zoom 1 with no offscreen selection; it is not an unconditional all-zoom limit.

Scene timing measures 300 warmed `SceneBuilder::build` calls and gates nearest-rank p95 ≤33 ms. Controller pan timing includes model publication but is not rendered FPS. SQLite load/save, layout, index creation, selection, and completed drags are additional observations, without invented thresholds.

The native harness shows a real MainWindow, warms up for one second, then pans sinusoidally for ten seconds **at fixed zoom 1** and terminates itself. Its timer updates only pan; it does not measure zoom FPS. It validates the resize-callback-updated canvas size as 1920×1080 (±1 logical pixel per dimension) at sampling start, every measured timer tick, and completion. Invalid size stores a failure and quits the event loop before asserting outside the callback. `AfterRendering` notifications count completed render callbacks; intervals include scheduling and presentation gaps. Separate BeforeRendering→AfterRendering durations exclude buffer swap, as documented by Slint 1.18. Neither measurement proves scanout/presentation FPS. This pan-only gate requires ≥30 completed rendered callbacks per second, ≤400 published nodes, and no index rebuild during pan.

## Reproduction

Run each native test alone on an interactive desktop. All builds use one Cargo job:

```powershell
cargo test --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture
cargo test --release -j 1 --lib performance_photo_cold_cache -- --ignored --nocapture
cargo test --release -j 1 --test canvas_render_performance rendered_pan_5000 -- --ignored --nocapture --test-threads=1
cargo test --release -j 1 --test canvas_render_performance rendered_zoom_5000 -- --ignored --nocapture --test-threads=1
```

For dev-build runtime diagnostics, set `FAMILY_TREE_FRAME_TELEMETRY=1` before running `slint_app`. Only debug builds install this opt-in notifier. It reports median/p95 intervals for batches of 120 rendered callbacks; idle periods may appear in the intervals. These rolling diagnostics do not count a complete ten-second zoom workload or establish its FPS. Release builds contain no runtime telemetry module.

### Zoom performance qualification — PENDING

All native FPS results below are **pan-only**, not a pan-and-zoom pass. No measured zoom FPS or existing zoom-performance run command is available. Before deletion, implement and execute the separate measurement specified in [acceptance ZP1](acceptance/slint-parity-checklist.md#zp1--measured-zoom-qualification-pending): on the agreed Windows machine, use 5,000 people / 10,000 relationships and actual 1920×1080 canvas; drive timed Ctrl+wheel-equivalent 0.3→3.0→0.3 sweeps through all LOD bands, warm up, then count rendering notifications over ten measured seconds and require ≥30 completed rendered callbacks/sec. Record size/profile/renderer, source/command, FPS/frame p95 and workload validation. The existing pan commands and functional zoom/LOD tests cannot satisfy this pending gate; no all-zoom ≤400 node requirement is implied.

## Evidence

### Historical approved native dev run — workload qualification invalidated

`cargo test -j 1 --test canvas_render_performance rendered_pan_5000 -- --ignored --nocapture --test-threads=1` ran with desktop escalation approval and exited 0. The process printed pid 5592, backend winit, renderer femtovg, GraphicsAPI::NativeOpenGL, dev profile, scale 1, logical window 2650×1182, and an initial controller viewport of 1920×1080 **before the event loop**. Review found that later resize callbacks replace this size. A strengthened approved rerun with the same window request proved the actual canvas was **1920×1060**, and rejected it before sampling. The prior 1920×1080 claim is invalid; these historical rates are reference only and do not qualify the target workload. One background single-job release dependency build was active.

- 452 AfterRendering callbacks in the ten-second sampling window: **45.20 rendered callbacks/sec**, not a qualified 1920×1080 gate result.
- Frame intervals: 451 samples, median **21.948 ms**, p95 **24.522 ms**.
- BeforeRendering→AfterRendering: 452 samples, median **16.996 ms**, p95 **19.233 ms**, excluding buffer swap.
- Maximum people rows **255** including buffer, nine reculls, zero index rebuilds.
- Whole test 26.27 s, including SQLite fixture validation/load, one-second warmup, and ten-second rendered pan. Separate semantic fixture validation passed in 7.48 s in the dev profile.

An earlier exploratory sandbox run used offsets 1/2/3, making an artificial 5,000-generation chain. It rendered 443 callbacks / ten seconds (44.30/sec), frame interval median 22.349 ms / p95 26.659 ms, rendering callback median 17.379 ms / p95 21.393 ms, and maximum 255 people / nine reculls / zero index rebuilds. Whole test 108.48 s; its process reached 102.48 CPU seconds and approximately 218.8 MB working set near the start of rendering, mostly ancestry validation. Those observations motivated the final adjacent-generation fixture; they are not the final fixture baseline.

### Release baseline before the photo optimization

`cargo test --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture` exited 0 (one ignored gate explicitly run; 4.11 s test runtime). Existing scene construction already passed the ≤33 ms gate; no failing result was manufactured. An unused test import warning was subsequently removed.

| Measured operation | Samples | Minimum (ms) | Median (ms) | p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Scene build | 300 | 0.051 | 0.065 | 0.082 |
| Buffered pan with model publication | 300 | 0.001 | 0.021 | 0.021 |
| Selection with inspector/model sync | 100 | 5.487 | 5.603 | 5.817 |
| Completed drag with commit/model sync | 100 | 1.687 | 2.252 | 2.966 |

SQLite save 1291.222 ms / load 887.941 ms; layout 6.189 ms; bulk indexes 5.312 ms. Visible maxima were 255 people / 577 edges. Buffered pan made zero reculls and index rebuilds, 76,245 people-row and 172,523 edge-row change notifications, and zero structural/reset notifications. These are 299 changing pans × 255 people / 577 edges; the first sample reused the unchanged viewport.

`cargo test --release -j 1 --lib performance_photo_cold_cache -- --ignored --nocapture` exited 0 (1/1, 0.48 s). The synthetic 512×512 PNG cold-cache path decoded the same image twice: n=120, minimum 3.697 ms, median 3.856 ms, p95 4.085 ms. Ten thousand cached photo reads took 0.178 ms total. This measured a specific cold-photo bottleneck; the 5,000-person fixture intentionally uses name-only people, so its scene/pan results do not demonstrate photo performance.

### Retained optimization and final release scene gate

Only the measured cold-photo change was retained. Runtime PhotoCache now decodes the blob once, using that result both to validate it and construct the Slint RGBA pixel buffer. It preserves hidden photos at distant/medium LOD, name-only suppression, corrupt/missing placeholders, revision invalidation, and cached image reuse. Existing runtime photo/LOD tests cover these behaviors.

The same release photo command exited 0 (1/1, 0.24 s): n=120, minimum **1.895 ms**, median **1.947 ms**, p95 **2.058 ms**. Median and p95 improved approximately **50%** versus the double-decode baseline. Ten thousand cached reads took **0.181 ms**, effectively unchanged. No new edge/index/model optimization was added: those existing paths already met the gates.

The final release canvas command was repeated after the mechanical strict-lint cleanup and exited 0 cleanly (1/1, 4.42 s), including explicit assertions that selection changed and the first drag committed +10 world units before the alternating drags returned to the original position:

| Measured operation | Samples | Minimum (ms) | Median (ms) | p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Scene build | 300 | 0.058 | 0.067 | **0.086** |
| Buffered pan with model publication | 300 | <0.001 | 0.023 | 0.026 |
| Selection with inspector/model sync | 100 | 5.504 | 5.718 | 6.159 |
| Completed drag with commit/model sync | 100 | 1.709 | 2.172 | 2.932 |

SQLite save 1521.672 ms / load 913.512 ms; layout 6.269 ms; bulk indexes 5.964 ms. Max 255 people / 577 edges; zero buffered-pan reculls, index rebuilds, structural/reset notifications; 76,245 people-row / 172,523 edge-row changes. A concurrent single-job full-suite build was active. The name-only fixture's before/after timing differences are ordinary run variation, not evidence of photo-driven scene improvement.

### Historical post-optimization native run — workload qualification invalidated

The native dev command above was run once more with desktop escalation approval and the retained code, exiting 0 (1/1, whole test 26.33 s). pid 28784; winit/femtovg / NativeOpenGL / dev / scale 1. Its logged 1920×1080 was also the pre-event-loop controller size, not an asserted actual canvas; the same 2650×1182 request was subsequently proven to yield 1920×1060. These rates are reference only, not target-workload qualification. A concurrent single-job release target build was active.

- **462** rendered callbacks / ten seconds = **46.20 rendered callbacks/sec**.
- Frame intervals: n=461, median **21.606 ms**, p95 **23.822 ms**.
- BeforeRendering→AfterRendering: n=462, median **16.842 ms**, p95 **18.571 ms**.
- Max **255** people rows, **9** reculls, **0** index rebuilds.

### Corrected approved native gate — actual size continuously verified

Review caught the false workload pass: the strengthened gate with the old height exited 1 in 16.63 s, reported actual 1920×1060 and zero measured ticks, and self-terminated before asserting outside the callback. The native menu reserves another 20 logical pixels beyond the 30+44px headers and 28px status bar. Only the test window request changed to 2650×1202; no production code changed.

The same approved native dev command then exited 0 (1/1, whole test **26.75 s**). pid **8892**, winit/femtovg / NativeOpenGL / dev / scale **1**, logical window **2650×1202**. After warmup, sampling-start and final actual canvas were both **1920×1080**, with **454** validated timer ticks and no workload failure. A short targeted Clippy check overlapped startup, not the ten-second sampling interval.

- **452** rendered callbacks / ten seconds = **45.20 rendered callbacks/sec**, passing the fixed-zoom-1 pan workload gate only.
- Frame intervals: n=451, median **22.126 ms**, p95 **24.946 ms**.
- BeforeRendering→AfterRendering: n=452, median **17.303 ms**, p95 **19.606 ms**.
- Max **255** people rows, **9** reculls, **0** index rebuilds.

The focused size-validation regression failed before implementation by accepting 1280×720, then passed for valid/rounding sizes while rejecting smaller and nonfinite sizes (including 1920×1060). Targeted strict Clippy and formatting passed. The original 282-pass full-suite result applies to the production commit; only this harness and evidence changed afterward, and no full-suite rerun was requested. Scene p95, fixed-zoom-1 node bound, pan index stability, and size-qualified pan-only rendered-callback FPS passed on this provisional host. Zoom was not measured at this checkpoint; the separate measurement below supplies new evidence. These historical pan measurements use dev profile, not display-scanout FPS.

### Task 7 final UI preparation confirmation

On 2026-10-04, after the Help/About attribution and contextual date/menu translation changes, final-source strict Clippy and the complete all-target/all-feature debug suite passed (**284 ordinary passes / 0 failures / 3 ignored**). The Slint candidate built successfully. No canvas optimization or semantic Rust change was added; existing Rust changes for this checkpoint are mechanical repository-wide formatting.

`cargo test --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture` exited **0**, **1 passed**, test **4.12s**. The controller explicitly approved this same-fixture focused variant of the brief's broad release filter. Scene n=300 min/median/p95 **0.053/0.065/0.087 ms**, max **255 nodes/577 edges**; buffered-pan n=300 **0.001/0.020/0.021 ms**, **0 reculls / 0 index rebuilds**, **76,245 people-row / 172,523 edge-row notifications**, **0 structural/reset notifications**. SQLite save/load **1292.307/893.530 ms**, layout **6.476 ms**, indexes **5.450 ms**. Selection n=100 **5.379/5.590/5.929 ms**, committed drag n=100 **1.667/1.767/2.877 ms**. Timing differences from prior runs are ordinary variation; no speedup is claimed.

Fresh approved native `cargo test -j 1 --test canvas_render_performance rendered_pan_5000 -- --ignored --nocapture --test-threads=1` ran alone after Cargo build/scene work finished and exited **0**, **1 passed**, **26.66s**. pid **28200**, winit/femtovg, NativeOpenGL, dev profile, scale **1**, window **2650×1202**. Sampling-start/final actual canvas **1920×1080**, **456 validated ticks**, **no workload failure**. **454 completed rendering callbacks / ten seconds = 45.40 rendered callbacks/sec during pan only at fixed zoom 1**, max **255 nodes**, **9 reculls**, **0 index rebuilds**. Frame intervals n=453 median/p95 **22.075/25.060 ms**; BeforeRendering→AfterRendering n=454 **17.217/19.223 ms**, excluding buffer swap. It confirms final UI geometry/pan performance on the same provisional host and does not measure zoom FPS or inspect About artwork, other manual parity, or final distribution notices. Zoom was unmeasured at this checkpoint; representative-PC pan/zoom agreement/qualification remains pending.

### Separate native Ctrl-wheel zoom — dev failure and release comparison

Spec section 9 requires pan **and** zoom performance. The separate ignored `rendered_zoom_5000` uses the same deterministic 5,000-person/10,000-relation fixture and size-validated real native window. It invokes the bound Slint Ctrl-wheel callback around `(960,540)`, with `dx=0`, `control=true`, and `dy=600*ln(target/current)`, checking the resulting zoom and preservation of the world point under the pointer. Its logarithmic triangular profile is **0.3→3.0→0.3 every five seconds** on a requested 8ms timer. After at least one second warmup it samples two cycles for at least ten monotonic seconds, counts AfterRendering callbacks until the actual end, and calculates FPS as count / actual elapsed seconds. Delayed timer updates are not counted as frames. Actual canvas size is checked at sampling start, every tick, and completion; mismatch quits before assertions outside the callback.

Tested source: base **`0be5aa1`** plus the frozen test-only harness committed with this evidence. Obtain its checkpoint hash with `git log -1 --format=%H -- tests/canvas_render_performance.rs`. No production code or performance optimization changed. Both following runs used desktop escalation approval, the machine listed above, **winit/femtovg / NativeOpenGL / scale 1**, window **2650×1202**, and sampling-start/final actual canvas **1920×1080** with no workload failure. No other Cargo process was active during either native measurement.

| Measurement | Dev profile | Release profile |
| --- | ---: | ---: |
| Process / whole test | 25804 / 26.23s | 9816 / 13.47s |
| Completed render callbacks / actual sample seconds | 168 / 10.007179s | 377 / 10.065894s |
| Rendered callbacks/sec / ≥30 gate | **16.79 / FAIL** | **37.45 / PASS** |
| Frame intervals n / median / p95 | 167 / 37.279 / 187.874ms | 376 / 17.514 / 74.979ms |
| BeforeRendering→AfterRendering n / median / p95 | 168 / 33.411 / 128.381ms | 377 / 15.932 / 68.093ms |
| Validated timer ticks | 169 | 388 |
| Observed zoom min / max | 0.30000076 / 2.9914155 | 0.30000007 / 2.9935923 |
| Distant / medium / near update counts | 9 / 66 / 93 | 23 / 178 / 186 |
| LOD crossings | 8 | 8 |
| Maximum published people / reculls / index rebuilds | 2400 / 11 / 0 | 2400 / 11 / 0 |

Recull/index deltas cover warmup plus sampling; band/update counts cover sampling only. Final applied zoom was 0.3695432 (dev) / 0.3198298 (release), because rendering delays the requested timer and the last applied update precedes the monotonic sampling end; the mathematical profile endpoints and finite-input mapping are covered by focused tests. Both samples observed all three LOD bands and eight crossings. The fixed-zoom-1 pan bound **≤400 does not apply to zoom**: the world-space buffer expands at low zoom, publishing up to 2,400 people here, versus 255 in the pan fixture.

The dev command `cargo test -j 1 --test canvas_render_performance rendered_zoom_5000 -- --ignored --nocapture --test-threads=1` exited **1**, failing only the ≥30 FPS assertion after reporting all observations. Rendering callback median alone exceeded a 33.33ms frame budget; the enlarged visible workload and rendering durations implicate rendering cost, but these timings are not a CPU hot-function profile. The controller then requested the same frozen harness in the shipping performance profile. `cargo test --release -j 1 --test canvas_render_performance --no-run` compiled in **12.73s**, exit 0; the isolated approved release zoom command from Reproduction exited **0**. Dev failure is not hidden or relabeled a pass. Release average FPS passes on this provisional host, while its frame p95 remains recorded evidence, not an invented threshold. No production optimization was justified or performed in this round.

Targeted ordinary harness tests: **4 passed / 0 failed / 2 ignored**, covering size validation, logarithmic endpoints, invalid inputs, and real bound callback/pointer mapping. New helper tests first failed against stubs, then passed; no fabricated failing performance baseline was manufactured. Targeted strict Clippy and scoped rustfmt passed. After source checkpoint **`6aa226a`** was committed, the controller's fresh final-source `cargo test -j 1 --all-targets --all-features` exited **0**, **287 passed / 0 failed / 4 ignored** (62 library + 225 integration). The ignored measurements are cold-photo, release scene, native pan, and the new native zoom; the target's four ordinary helpers passed. Controller final all-target/all-feature strict Clippy and repository-wide formatting also exited 0. **Representative-machine agreement, agreed-machine pan/zoom qualification, subjective selection/drag latency, manual parity, and package notice inspection remain pending.** Rendered callbacks are not scanout FPS.

### Separate release pan regression and manual handoff

The shared test-only runner retains pan at fixed zoom 1, its ≤400 node assertion, and its original ten-second callback count. The controller requested a same-profile regression after adding zoom: `cargo test --release -j 1 --test canvas_render_performance rendered_pan_5000 -- --ignored --nocapture --test-threads=1` ran alone with desktop approval and exited **0**, **1 passed**, whole test **13.32s**. pid **28732**, **winit/femtovg / NativeOpenGL / release / scale 1**, window **2650×1202**, start/final actual canvas **1920×1080**, **601** validated ticks, no workload failure. **600 callbacks / ten seconds = 60.00/sec**, frame intervals n=599 median/p95 **16.537/18.643ms**, rendering callback n=600 **1.710/2.771ms**, max **255** people, **9** reculls, **0** index rebuilds. No overlapping Cargo workload was active.

Thus release **pan 60.00** and release **zoom 37.45** are separate provisional-host average-FPS passes; neither promises ≥30 FPS at every instant. Zoom's **74.979ms frame-interval p95** and LOD-dependent workload remain important observations. Dev zoom **16.79 FAIL** remains recorded. `cargo build --release -j 1 --bin slint_app` then exited **0** cleanly in **0.36s**, preparing `target/release/slint_app.exe` without launching it. Use `cargo run --release -j 1 --bin slint_app` for shipping-profile manual acceptance; dev builds remain suitable for functional diagnostics/debug telemetry but are not this shipping-performance result. Manual acceptance and representative-machine agreement remain pending.
