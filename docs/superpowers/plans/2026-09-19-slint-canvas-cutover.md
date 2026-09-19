# Slint Canvas and Final Cutover Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a virtualized Slint family-tree canvas with full current interaction parity, prove 5,000-person performance, and remove the legacy egui/JSON runtime.

**Architecture:** GUI-independent layout computes stable world geometry. `SceneBuilder` indexes node rectangles in an R-tree and publishes only viewport-visible Slint models at a zoom-dependent detail level; Slint renders and reports pointer gestures back to the controller.

**Tech Stack:** Slint Path/TouchArea, rstar, petgraph, image, criterion-free release performance tests

**Spec:** `docs/superpowers/specs/2026-09-19-slint-sqlite-redesign-design.md`

## Global Constraints

- Support 5,000 people and 10,000 relations without instantiating every node as a Slint component.
- Target at least 30 FPS during pan/zoom on the agreed representative Windows machine.
- Preserve current pan, Ctrl+wheel zoom, grid, snap, fit, node/event drag, selection, and multi-select drag behavior.
- Render biological/adoptive Parentage, Union, EventParticipation, and VisualGroup as distinct layers.
- Keep selected entities represented even when their ordinary geometry is outside the viewport.
- Use zoom-level detail rules: distant, medium, and near.
- Remove egui and JSON code only after automated and manual parity gates pass.

## Review Focus

- A viewport containing no nodes, one huge group, or only one endpoint of an edge must render without invalid geometry.
- Zooming around the pointer must preserve the world point under the cursor and clamp to `0.3..=3.0`.
- Multi-drag with grid snap must preserve relative offsets and commit one domain command per gesture.
- Pedigree-collapse edges must remain distinct and selectable without duplicating a Person node.
- The 5,000-person fixture must use viewport culling, bounded Slint model sizes, and pass the performance gate before deletion of egui.

---

### Task 1: Port layout calculations to GUI-independent geometry

**Files:**
- Create: `src/domain/layout/mod.rs`
- Create: `src/domain/layout/generation.rs`
- Create: `src/domain/layout/node_geometry.rs`
- Create: `tests/domain_layout.rs`
- Modify: `src/domain/mod.rs`

**Interfaces:**
- Consumes: `TreeDocument`, photo dimensions, text measurement hints.
- Produces: `LayoutSnapshot`, `NodeGeometry`, `EdgeGeometry`, `snap_to_grid`, and generation assignments.

- [ ] **Step 1: Write failing parity tests from current layout behavior**

Port current tests for single person, parent/child, multiple generations, manual position, photo scale, event size, event position, and grid snap. Use `domain::geometry` values rather than `egui::Pos2`/`Rect`.

```rust
let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
assert!(snapshot.person(parent).unwrap().rect.min.y < snapshot.person(child).unwrap().rect.min.y);
assert_eq!(snap_to_grid(Point { x: 123.4, y: 567.8 }, 50.0), Point { x: 100.0, y: 550.0 });
```

- [ ] **Step 2: Run tests and verify new layout is absent**

Run: `cargo test --test domain_layout`

Expected: FAIL with unresolved domain layout module.

- [ ] **Step 3: Port computation without painting code**

Move generation and rectangle calculations from `core/layout.rs`. Accept a `TextMeasurer` trait or deterministic width hints instead of calling egui fonts. Do not move grid drawing, colors, or painter calls into the domain.

- [ ] **Step 4: Verify layout parity**

Run:

```powershell
cargo test --test domain_layout
cargo test --all-targets
```

Expected: new and legacy layout tests pass.

- [ ] **Step 5: Commit**

```powershell
git add src/domain/layout src/domain/mod.rs tests/domain_layout.rs
git commit -m "feat: add GUI-independent genealogy layout"
```

### Task 2: Build the R-tree visible-scene projection

**Files:**
- Create: `src/presentation/canvas/mod.rs`
- Create: `src/presentation/canvas/spatial_index.rs`
- Create: `src/presentation/canvas/scene.rs`
- Create: `src/presentation/canvas/view_model.rs`
- Create: `tests/visible_scene.rs`
- Modify: `src/presentation/mod.rs`
- Modify: `Cargo.toml`

**Interfaces:**
- Consumes: `LayoutSnapshot` and `Viewport`.
- Produces: `SceneBuilder::build(&Viewport, &[Uuid]) -> VisibleScene`.

- [ ] **Step 1: Write failing viewport and LOD tests**

Generate a grid of 5,000 node rectangles. Assert a small viewport returns only intersecting nodes plus explicitly selected offscreen IDs, visible edges include only relevant endpoints, and LOD changes at exact thresholds.

```rust
assert!(scene.nodes.len() < 200);
assert!(scene.nodes.iter().any(|node| node.id == offscreen_selected));
assert_eq!(SceneDetail::for_zoom(0.49), SceneDetail::Distant);
assert_eq!(SceneDetail::for_zoom(1.0), SceneDetail::Medium);
assert_eq!(SceneDetail::for_zoom(1.6), SceneDetail::Near);
```

- [ ] **Step 2: Run tests and verify scene builder is missing**

Run: `cargo test --test visible_scene`

Expected: FAIL with unresolved canvas scene types.

- [ ] **Step 3: Implement spatial index and view models**

Add `rstar = "0.13"`. Bulk-load `GeomWithData<AABB<[f32; 2]>, Uuid>` entries after a full layout and update only moved entries after drag. Expand the viewport by one screen-width buffer to avoid pop-in. Produce node, edge, group, and event view models with world coordinates and `SceneDetail`.

- [ ] **Step 4: Verify scene sizes and full suite**

Run:

```powershell
cargo test --test visible_scene
cargo test --all-targets
```

Expected: all pass; the 5,000-node test exposes a bounded visible model.

- [ ] **Step 5: Commit**

```powershell
git add Cargo.toml Cargo.lock src/presentation/canvas tests/visible_scene.rs
git commit -m "feat: build viewport-cullable canvas scenes"
```

### Task 3: Render the Slint canvas layers

**Files:**
- Create: `ui/canvas/family-tree-canvas.slint`
- Create: `ui/canvas/person-node.slint`
- Create: `ui/canvas/event-node.slint`
- Create: `ui/canvas/relation-edge.slint`
- Create: `ui/canvas/group-region.slint`
- Create: `tests/canvas_view_models.rs`
- Modify: `ui/main-window.slint`
- Modify: `src/presentation/canvas/view_model.rs`

**Interfaces:**
- Consumes: `VisibleScene` converted to Slint models.
- Produces: layered rendering in the order group regions, edges, nodes, selection overlays.

- [ ] **Step 1: Write failing view-model geometry tests**

Test world-to-screen conversion at pan/zoom, Path command generation for straight/orthogonal/dual spouse lines and both arrow directions, clipped one-endpoint edges, group bounding boxes, and placeholder image selection.

- [ ] **Step 2: Run tests and verify conversions are missing**

Run: `cargo test --test canvas_view_models`

Expected: FAIL because Path and screen conversion functions are absent.

- [ ] **Step 3: Implement Slint canvas components**

Use repeaters over the already-culled models. Render edges with `Path`, nodes with explicit positioned components, and pointer capture with `TouchArea`. Distant detail omits photos and secondary text; medium shows names/dates; near shows photos and relation labels. Keep rendering properties declarative and send no domain commands from `.slint`.

- [ ] **Step 4: Verify Slint compilation and geometry tests**

Run:

```powershell
cargo test --test canvas_view_models
cargo test --all-targets
cargo build --bin slint_app
```

Expected: all pass and all `.slint` components compile.

- [ ] **Step 5: Commit**

```powershell
git add ui/canvas ui/main-window.slint src/presentation/canvas tests/canvas_view_models.rs
git commit -m "feat: render virtualized Slint family tree"
```

### Task 4: Implement pan, zoom, fit, grid, and selection

**Files:**
- Create: `src/presentation/canvas/interaction.rs`
- Create: `src/presentation/canvas/viewport.rs`
- Create: `tests/canvas_interaction.rs`
- Modify: `src/presentation/controller.rs`
- Modify: `ui/canvas/family-tree-canvas.slint`
- Modify: `ui/main-window.slint`

**Interfaces:**
- Produces: `CanvasInteraction`, `Viewport::zoom_at`, `Viewport::fit`, selection callbacks, and grid/snap state.

- [ ] **Step 1: Write failing mathematical interaction tests**

Test zoom-at-pointer invariance, `0.3..=3.0` clamping, empty-document fit, fit with negative coordinates, Ctrl multi-select add/remove ordering, background click clear, double-click fit, and grid values of 10 and 200.

```rust
let world_before = viewport.screen_to_world(pointer);
viewport.zoom_at(pointer, 1.25);
let world_after = viewport.screen_to_world(pointer);
assert!((world_after.x - world_before.x).abs() <= 0.001);
assert!((world_after.y - world_before.y).abs() <= 0.001);
```

Do not add a floating-point comparison dependency solely for these assertions.

- [ ] **Step 2: Run tests and verify interaction types are missing**

Run: `cargo test --test canvas_interaction`

Expected: FAIL with unresolved interaction methods.

- [ ] **Step 3: Implement controller-owned interaction state**

Slint reports pointer down/move/up, wheel delta, modifiers, and click count. Rust updates `Viewport` and selection, rebuilds the buffered visible scene only after crossing its buffer boundary, and requests lightweight screen-coordinate updates during movement inside the buffer.

- [ ] **Step 4: Verify interactions and build**

Run:

```powershell
cargo test --test canvas_interaction
cargo test --all-targets
cargo build --bin slint_app
```

Expected: all pass.

- [ ] **Step 5: Commit**

```powershell
git add src/presentation/canvas src/presentation/controller.rs ui tests/canvas_interaction.rs
git commit -m "feat: add Slint canvas navigation and selection"
```

### Task 5: Implement atomic person/event drag with snap

**Files:**
- Create: `src/application/move_entities.rs`
- Create: `tests/canvas_drag.rs`
- Modify: `src/domain/command.rs`
- Modify: `src/presentation/canvas/interaction.rs`
- Modify: `ui/canvas/person-node.slint`
- Modify: `ui/canvas/event-node.slint`

**Interfaces:**
- Produces: `DomainCommand::MoveEntities { positions: BTreeMap<Uuid, Point> }` and drag lifecycle methods.

- [ ] **Step 1: Write failing single/multi/event drag tests**

Test zoom-correct delta, preserved multi-selection offsets, snap at gesture end, no command for a click without movement, one command for the entire gesture, event movement, and cancellation restoring original positions.

- [ ] **Step 2: Run tests and verify atomic move is missing**

Run: `cargo test --test canvas_drag`

Expected: FAIL because `MoveEntities` and drag lifecycle are absent.

- [ ] **Step 3: Implement preview then commit behavior**

Store original positions at pointer-down, expose preview positions to the scene while moving, and issue exactly one `MoveEntities` command on pointer-up. Apply grid snap to the anchor delta so all selected nodes preserve relative offsets. Cancel on focus loss or pointer cancel.

- [ ] **Step 4: Verify drag semantics**

Run:

```powershell
cargo test --test canvas_drag
cargo test --all-targets
```

Expected: all pass.

- [ ] **Step 5: Commit**

```powershell
git add src/application/move_entities.rs src/domain/command.rs src/presentation/canvas ui/canvas tests/canvas_drag.rs
git commit -m "feat: add atomic canvas entity dragging"
```

### Task 6: Add the 5,000-person performance fixture and gate

**Files:**
- Create: `tests/support/large_fixture.rs`
- Create: `tests/canvas_performance.rs`
- Create: `docs/performance-baseline.md`
- Modify: `tests/visible_scene.rs`

**Interfaces:**
- Produces: deterministic `large_document(people, relations)` and ignored release performance test `performance_5000`.

- [ ] **Step 1: Add the deterministic fixture and failing limits**

Generate 5,000 people and 10,000 acyclic relations using a fixed formula, not randomness. Assert the central 1920×1080 viewport publishes no more than 400 nodes for the fixture layout and a pan step does not rebuild the spatial index.

Measure 300 scene builds and write min/median/p95 durations. Fail when p95 exceeds 33 ms on the agreed baseline machine. Add debug-only frame telemetry around Slint's rendering notifications, perform a 10-second scripted pan on the baseline machine, and record rendered-frame median/p95 plus CPU, RAM, Windows version, renderer, build profile, and display scale in `docs/performance-baseline.md`.

- [ ] **Step 2: Run the release performance test**

Run: `cargo test --release performance_5000 -- --ignored --nocapture`

Expected before optimization: either the p95 limit or visible-model bound fails, giving a measured target.

- [ ] **Step 3: Remove measured bottlenecks without changing behavior**

Profile scene construction and rendered frames, cache edge geometry and image metadata, reuse Slint model rows, bulk-load the R-tree, and avoid allocation in viewport predicates. Keep each optimization only when the release measurement improves.

- [ ] **Step 4: Verify performance and correctness**

Run:

```powershell
cargo test --release performance_5000 -- --ignored --nocapture
cargo test --all-targets --all-features
```

Expected: p95 scene build is at most 33 ms, the 10-second pan reports at least 30 rendered FPS, the visible node bound holds, and all functional tests pass on the recorded baseline.

- [ ] **Step 5: Commit**

```powershell
git add src/presentation/canvas tests/support tests/canvas_performance.rs tests/visible_scene.rs docs/performance-baseline.md
git commit -m "perf: validate five-thousand-person canvas"
```

### Task 7: Perform feature-parity acceptance and remove legacy runtime

**Files:**
- Create: `docs/acceptance/slint-parity-checklist.md`
- Modify: `src/main.rs`
- Delete: `src/bin/slint_app.rs`
- Delete: `src/app.rs`
- Delete: `src/ui/`
- Delete: `src/core/layout.rs`
- Delete: `src/infrastructure/json_tree_repository.rs`
- Delete: `src/infrastructure/multi_format_tree_repository.rs`
- Delete: `src/infrastructure/photo_texture_cache.rs`
- Delete: `src/infrastructure/sqlite_tree_repository.rs`
- Modify: `src/core/mod.rs`
- Modify: `src/infrastructure/mod.rs`
- Modify: `src/lib.rs`
- Modify: `Cargo.toml`
- Modify: `README.md`
- Modify: `README_ja.md`

**Interfaces:**
- Consumes: every final Slint, domain, application, and SQLite interface.
- Produces: one supported Slint executable and optional standalone legacy JSON conversion command if retained by acceptance decision.

- [ ] **Step 1: Write and execute the parity checklist before deletion**

The checklist must exercise New/Open/Save/SaveAs and shortcuts; every person field; every Parentage and Union operation; VisualGroup and Event CRUD; all three event relation directions; photos; Japanese/English; themes; logs; pan/zoom/grid/snap/fit; single/multi person drag; event drag; legacy SQLite conversion; missing-photo warning; restart from saved data. It must also record the chosen Slint distribution license and confirm that the packaged notices satisfy that license.

Expected: every item passes in the Slint binary. Do not delete legacy files while any item fails.

- [ ] **Step 2: Run the complete pre-deletion gate**

Run:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo test --release performance_5000 -- --ignored --nocapture
```

Expected: all pass.

- [ ] **Step 3: Remove legacy modules and dependencies**

Replace the contents of `src/main.rs` with the verified Slint entry point, then delete `src/bin/slint_app.rs`. Remove `eframe`, `egui`, and runtime `serde_json`, and delete only the listed obsolete modules. Keep `core::i18n` only when the separately feature-gated converter imports it; otherwise delete it. Update README startup, file format, screenshots, dependency list, and migration behavior.

- [ ] **Step 4: Run the post-deletion gate and inspect dependencies**

Run:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo tree -i egui
cargo tree -i eframe
cargo tree -i serde_json
```

Expected: tests pass; each inverse dependency command reports that the package is not present, unless `serde_json` is confined to a separately feature-gated conversion binary documented in the acceptance checklist.

- [ ] **Step 5: Commit the cutover**

```powershell
git add Cargo.toml Cargo.lock src ui README.md README_ja.md docs/acceptance/slint-parity-checklist.md
git commit -m "feat: switch Family Tree Creator to Slint"
```
