# Family Tree Creator Redesign Implementation Roadmap

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Preserve the current application while replacing its domain, persistence, and GUI incrementally with a Slint and SQLite architecture that supports 5,000-person historical family trees.

**Architecture:** Execute four separately reviewable plans in dependency order. The existing egui executable remains usable through Plans 1–3; Slint becomes the default only after feature-parity, migration, and performance gates pass in Plan 4.

**Tech Stack:** Rust 1.92+, Slint 1.18, rusqlite, rusqlite_migration, petgraph, rstar, chrono, image, rfd, serde, toml, thiserror, tracing, tempfile

**Spec:** `docs/superpowers/specs/2026-09-19-slint-sqlite-redesign-design.md`

## Implementation checkpoint — 2026-10-04

There are **24 tasks: 17 in Plans 1–3 plus 7 in Plan 4**. Domain foundation (5), SQLite v2 (6), and Slint workbench (6) are implemented/reviewed. Canvas Tasks 1–5 (overall 18–22) are implemented/reviewed. Task 6 (overall 23) engineering and separate release pan/zoom measurements are reviewed; user-agreed representative-machine qualification remains pending. Task 7 (overall 24) reversible acceptance/license/local-package preparation is implemented; manual parity, four concrete package-notice gaps/final inspection and representative acceptance still gate deletion/default-entrypoint cutover. Legacy code/dependencies remain. Existing checkbox steps below remain requirements, not retroactive claims of final acceptance. Durable status/evidence is in the [acceptance checklist](../../acceptance/slint-parity-checklist.md), [performance baseline](../../performance-baseline.md) and [notice inventory](../../dependency-notice-inventory.md); ignored session records are supplemental only.

## Global Constraints

- The application remains local-only, single-user, and Windows-first.
- One `.sqlite` file represents one family-tree project; per-user settings remain TOML.
- Keep the current egui application runnable until the Slint application passes the final cutover gate.
- Update the toolchain to Rust 1.92 or newer before adding Slint 1.18.
- Preserve UUID identity when converting current SQLite files.
- Store imported photos as SQLite BLOBs; do not retain a runtime dependency on the original path.
- Do not use WAL mode; preserve single-file behavior and transactional saves.
- Treat consanguineous ancestry as valid, but reject directed ancestry cycles.
- Do not add cloud sync, collaboration, authentication, Web/mobile targets, GEDCOM, printing, search, tags, timeline, or Undo/Redo in this program of work.
- Do not remove JSON/egui code until the final plan's explicit deletion task.

## Review Focus

- A legacy database with missing photo files must convert all non-photo data, keep the source untouched, and report every missing photo.
- Exact, partial, approximate, ranged, BCE, and unknown historical dates must round-trip without silently changing meaning.
- A pedigree-collapse graph must load and render, while a genuine directed ancestry cycle must be rejected with a useful path.
- A failed save or migration must leave the last valid database readable and the in-memory document dirty.
- A 5,000-person/10,000-relation fixture must render only the visible scene and sustain the specified interaction target before egui is removed.

---

## Plan Set

| Order | Plan | Independently testable outcome | Exit gate |
|---|---|---|---|
| 1 | [Domain foundation](./2026-09-19-domain-foundation.md) | GUI-independent historical genealogy model and validation coexist with the current app | All current tests plus new domain tests pass |
| 2 | [SQLite v2](./2026-09-19-sqlite-v2.md) | New schema, transactional differential saves, media BLOBs, and legacy conversion | Repository, rollback, backup, and legacy conversion tests pass |
| 3 | [Slint workbench](./2026-09-19-slint-workbench.md) | A second executable supports file operations and all non-canvas editing | CRUD and bilingual UI smoke tests pass while egui remains available |
| 4 | [Slint canvas and cutover](./2026-09-19-slint-canvas-cutover.md) | Virtualized canvas reaches parity and becomes the sole executable | Feature checklist, migration suite, and 5,000-person performance gate pass |

## Cross-Plan Interfaces

Plan 1 produces these stable domain interfaces for all later plans:

```rust
pub struct TreeDocument {
    pub persons: BTreeMap<PersonId, Person>,
    pub parentages: BTreeMap<ParentageId, Parentage>,
    pub unions: BTreeMap<UnionId, Union>,
    pub union_participants: BTreeSet<UnionParticipant>,
    pub visual_groups: BTreeMap<VisualGroupId, VisualGroup>,
    pub visual_group_members: BTreeSet<VisualGroupMember>,
    pub events: BTreeMap<EventId, Event>,
    pub event_participations: BTreeSet<EventParticipation>,
    pub media: BTreeMap<MediaId, Media>,
}

pub struct HistoricalDate {
    pub qualifier: DateQualifier,
    pub precision: DatePrecision,
    pub start: Option<DateValue>,
    pub end: Option<DateValue>,
    pub calendar: Calendar,
}
pub struct Point { pub x: f32, pub y: f32 }
pub struct Rect { pub min: Point, pub max: Point }
```

`TreeDocument` exposes `apply(DomainCommand) -> Result<ChangeSet, DomainError>` and `validate() -> Vec<ValidationIssue>`.

Plan 2 produces persistence and session interfaces for Plans 3–4:

```rust
pub trait DocumentRepository {
    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError>;
    fn save(&self, path: &Path, document: &TreeDocument) -> Result<(), RepositoryError>;
    fn save_as(&self, source: Option<&Path>, destination: &Path, document: &TreeDocument)
        -> Result<(), RepositoryError>;
}
```

`DocumentSession` exposes `open(R, &Path) -> Result<DocumentSession<R>, SessionError>`, `apply(DomainCommand) -> Result<ChangeSet, SessionError>`, `save()`, `save_as(&Path)`, `is_dirty()`, and `document()`.

Plan 3 produces presentation interfaces consumed by the canvas work:

The controller exposes `bind(&MainWindow)`, `select_person(PersonId) -> Result<(), SelectionError>`, and `apply_person_editor() -> Result<(), PresentationError>`.

```rust
pub struct PersonListModel;
pub struct EditorViewModel;
pub enum UserNotice { Info(String), Warning(String), Error(String) }
```

Plan 4 produces the final scene interface:

`SceneBuilder` exposes `rebuild(&LayoutSnapshot)`, `update_entity(Uuid, Rect)`, and `build(&Viewport, &[Uuid]) -> VisibleScene`.

```rust
pub struct Viewport { pub world: Rect, pub zoom: f32 }
pub struct VisibleScene { pub nodes: Vec<NodeVm>, pub edges: Vec<EdgeVm>, pub groups: Vec<GroupVm> }
```

## Program-Level Verification

- [ ] **Step 1: Record the starting baseline**

Run: `cargo test --all-targets`

Expected: `55 passed; 0 failed` before feature work begins.

- [ ] **Step 2: Execute Plans 1–4 in order**

Run each linked plan to its exit gate. Do not begin a later plan while the earlier plan has failing tests or unresolved review findings.

- [ ] **Step 3: Run final automated verification**

Run:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo test --release performance_5000 -- --ignored --nocapture
```

Expected: formatting and Clippy exit 0, all functional tests pass, and the performance test reports the thresholds specified in Plan 4.

- [ ] **Step 4: Run the final manual acceptance checklist**

Verify on Windows: create/open/save/save-as, current SQLite conversion, missing-photo warning, person/relationship/group/event CRUD, Japanese/English switch, high-contrast theme, pan/zoom/grid/snap/fit, multi-select drag, image rendering, and clean restart from the saved file.

- [ ] **Step 5: Commit the verified program state**

```powershell
git add Cargo.toml Cargo.lock rust-toolchain.toml build.rs src ui migrations tests docs
git commit -m "feat: complete Slint and SQLite redesign"
```

Expected: the commit contains only the reviewed redesign work and excludes unrelated pre-existing workspace changes.
