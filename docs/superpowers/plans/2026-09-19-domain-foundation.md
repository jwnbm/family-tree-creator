# Historical Genealogy Domain Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a GUI-independent historical genealogy domain and validation layer while keeping the current egui application operational.

**Architecture:** Introduce the new model beside `core::tree::FamilyTree`, then bridge the legacy model through an explicit adapter. This strangler boundary prevents a simultaneous UI/DB rewrite and lets later plans depend only on `domain`.

**Tech Stack:** Rust 1.92+, serde, uuid, chrono, petgraph, thiserror

**Spec:** `docs/superpowers/specs/2026-09-19-slint-sqlite-redesign-design.md`

## Global Constraints

- Keep all existing egui behavior and the 55-test baseline working.
- Domain code must not import `egui`, `slint`, or `rusqlite`.
- Use astronomical years: `0` is 1 BCE and `-1` is 2 BCE.
- Permit pedigree collapse; reject only a directed path from a proposed child back to the proposed parent.
- Keep entity identifiers as UUIDs and preserve all legacy UUID values through conversion.
- Rust toolchain must be 1.92 or newer.

## Review Focus

- Reject a true ancestry cycle and include the offending IDs in the error, but accept shared ancestors reached through multiple branches.
- Round-trip exact, partial, approximate, before, after, ranged, BCE, and unknown dates.
- Deleting a person must remove parentages, union participation, visual-group membership, and event participation.
- Converting legacy spouses must create exactly one Union regardless of person order.
- A legacy person with an invalid date string must produce a conversion issue instead of panicking or disappearing.

---

### Task 1: Establish a library boundary and toolchain baseline

**Files:**
- Create: `rust-toolchain.toml`
- Create: `src/lib.rs`
- Modify: `src/main.rs:1-7`
- Modify: `Cargo.toml`

**Interfaces:**
- Consumes: existing `application`, `core`, `infrastructure`, `ui`, and `app` modules.
- Produces: the `family_tree_creator` library crate and unchanged egui binary entry point.

- [ ] **Step 1: Record the existing baseline**

Run: `cargo test --all-targets`

Expected: 55 tests pass. If the count differs, record the actual passing baseline in the commit message before continuing.

- [ ] **Step 2: Add the pinned toolchain and failing library smoke test**

Create `rust-toolchain.toml`:

```toml
[toolchain]
channel = "1.92.0"
components = ["clippy", "rustfmt"]
profile = "minimal"
```

Create `tests/library_smoke.rs`:

```rust
#[test]
fn library_exports_existing_modules() {
    let _ = family_tree_creator::core::tree::FamilyTree::default();
}
```

- [ ] **Step 3: Run the test and verify the library is missing**

Run: `cargo test --test library_smoke`

Expected: FAIL because no library target named `family_tree_creator` exists.

- [ ] **Step 4: Add `src/lib.rs` and make the binary import it**

Create `src/lib.rs`:

```rust
pub mod app;
pub mod application;
pub mod core;
pub mod infrastructure;
pub mod ui;
```

Remove the five `mod` declarations from `src/main.rs` and replace `use app::App;` with:

```rust
use family_tree_creator::app::App;
```

- [ ] **Step 5: Verify and commit**

Run: `cargo test --all-targets`

Expected: the baseline plus `library_smoke` pass.

```powershell
git add rust-toolchain.toml Cargo.toml src/lib.rs src/main.rs tests/library_smoke.rs
git commit -m "refactor: expose application as a library crate"
```

### Task 2: Add GUI-independent geometry and historical dates

**Files:**
- Create: `src/domain/mod.rs`
- Create: `src/domain/geometry.rs`
- Create: `src/domain/date.rs`
- Create: `tests/domain_date.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `chrono::NaiveDate` only for fully specified Gregorian validation.
- Produces: `Point`, `Size`, `Rect`, `HistoricalDate`, `DateValue`, `DateQualifier`, `DatePrecision`, `Calendar`.

- [ ] **Step 1: Write failing tests for BCE, partial, ranged, and invalid dates**

Create `tests/domain_date.rs`:

```rust
use family_tree_creator::domain::date::{
    Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate,
};

#[test]
fn one_bce_uses_astronomical_year_zero() {
    let date = HistoricalDate::exact(DateValue::year_month_day(0, 3, 15).unwrap());
    assert_eq!(date.start.unwrap().year, 0);
    assert_eq!(date.precision, DatePrecision::Day);
}

#[test]
fn partial_year_and_approximate_date_round_trip_as_values() {
    let date = HistoricalDate::new(
        DateQualifier::About,
        DateValue::year(-44),
        None,
        Calendar::ProlepticGregorian,
    ).unwrap();
    assert_eq!(date.qualifier, DateQualifier::About);
    assert_eq!(date.precision, DatePrecision::Year);
}

#[test]
fn range_requires_ordered_endpoints() {
    let result = HistoricalDate::new(
        DateQualifier::Range,
        DateValue::year(1200),
        Some(DateValue::year(1190)),
        Calendar::Unspecified,
    );
    assert!(result.is_err());
}

#[test]
fn invalid_gregorian_day_is_rejected() {
    assert!(DateValue::year_month_day(2025, 2, 29).is_err());
}
```

- [ ] **Step 2: Run tests to verify the module is missing**

Run: `cargo test --test domain_date`

Expected: FAIL with unresolved `family_tree_creator::domain`.

- [ ] **Step 3: Implement geometry and date value objects**

Expose `pub mod domain;` from `src/lib.rs`. Define geometry as plain serializable values:

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Point { pub x: f32, pub y: f32 }

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Size { pub width: f32, pub height: f32 }

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rect { pub min: Point, pub max: Point }
```

Implement `DateValue::year`, `year_month`, and `year_month_day`. Validate month/day with `NaiveDate::from_ymd_opt`; validate that a range has an end of equal or greater chronological value; derive `DatePrecision` from the populated components.

- [ ] **Step 4: Run focused and full tests**

Run:

```powershell
cargo test --test domain_date
cargo test --all-targets
```

Expected: all tests pass.

- [ ] **Step 5: Commit**

```powershell
git add src/lib.rs src/domain tests/domain_date.rs
git commit -m "feat: add historical date and geometry values"
```

### Task 3: Add typed genealogy entities and document commands

**Files:**
- Create: `src/domain/ids.rs`
- Create: `src/domain/person.rs`
- Create: `src/domain/relationship.rs`
- Create: `src/domain/event.rs`
- Create: `src/domain/group.rs`
- Create: `src/domain/document.rs`
- Create: `src/domain/command.rs`
- Create: `src/domain/error.rs`
- Create: `tests/domain_commands.rs`
- Modify: `src/domain/mod.rs`

**Interfaces:**
- Consumes: `HistoricalDate`, `Point`, UUID generation.
- Produces: `TreeDocument::apply(DomainCommand) -> Result<ChangeSet, DomainError>` and typed collections keyed by UUID aliases.

- [ ] **Step 1: Write failing command tests**

Create `tests/domain_commands.rs` with tests that call exact public commands:

```rust
use family_tree_creator::domain::{
    DomainCommand, ParentageKind, PersonDraft, TreeDocument,
};

fn add_person(document: &mut TreeDocument, name: &str) -> uuid::Uuid {
    let change = document
        .apply(DomainCommand::AddPerson(PersonDraft::named(name)))
        .unwrap();
    change.created[0]
}

#[test]
fn add_person_returns_created_id_and_marks_one_entity_changed() {
    let mut document = TreeDocument::default();
    let change = document.apply(DomainCommand::AddPerson(PersonDraft::named("Ada"))).unwrap();
    assert_eq!(document.persons.len(), 1);
    assert_eq!(change.created.len(), 1);
}

#[test]
fn deleting_person_removes_all_owned_relations() {
    let mut document = TreeDocument::default();
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");
    document.apply(DomainCommand::AddParentage {
        parent, child, kind: ParentageKind::Adoptive, note: String::new(), union: None,
    }).unwrap();
    document.apply(DomainCommand::RemovePerson(parent)).unwrap();
    assert!(document.parentages.is_empty());
}
```

Also test Union participant uniqueness, VisualGroup multiple membership, EventParticipation uniqueness, and Media reference clearing.

- [ ] **Step 2: Run tests to verify missing types**

Run: `cargo test --test domain_commands`

Expected: FAIL with unresolved domain entity and command types.

- [ ] **Step 3: Implement entities and command application**

Use `BTreeMap<Uuid, T>` for deterministic iteration and `BTreeSet` for relation keys. Define `DomainCommand` with concrete variants for add/update/remove operations. `TreeDocument::apply` must validate command-local invariants before mutation and return IDs grouped as created, updated, and deleted:

```rust
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeSet {
    pub created: Vec<uuid::Uuid>,
    pub updated: Vec<uuid::Uuid>,
    pub deleted: Vec<uuid::Uuid>,
}

impl TreeDocument {
    pub fn apply(&mut self, command: DomainCommand) -> Result<ChangeSet, DomainError> {
        command::apply(self, command)
    }
}
```

Ensure `RemovePerson` retains no record that references the deleted ID.

- [ ] **Step 4: Verify tests and formatting**

Run:

```powershell
cargo fmt --all -- --check
cargo test --test domain_commands
cargo test --all-targets
```

Expected: all pass.

- [ ] **Step 5: Commit**

```powershell
git add src/domain tests/domain_commands.rs
git commit -m "feat: add typed genealogy document commands"
```

### Task 4: Add graph validation and relationship queries

**Files:**
- Create: `src/domain/graph.rs`
- Create: `src/domain/validation.rs`
- Create: `tests/domain_graph.rs`
- Modify: `src/domain/command.rs`
- Modify: `src/domain/mod.rs`
- Modify: `Cargo.toml`

**Interfaces:**
- Consumes: `TreeDocument.persons` and `TreeDocument.parentages`.
- Produces: `would_create_ancestry_cycle`, `relationship_paths`, `common_ancestors`, `TreeDocument::validate`.

- [ ] **Step 1: Write failing cycle and pedigree-collapse tests**

Create `tests/domain_graph.rs`:

```rust
use family_tree_creator::domain::{
    DomainCommand, ParentageKind, PersonDraft, TreeDocument,
};

fn add_person(document: &mut TreeDocument, name: &str) -> uuid::Uuid {
    let change = document
        .apply(DomainCommand::AddPerson(PersonDraft::named(name)))
        .unwrap();
    change.created[0]
}

#[test]
fn pedigree_collapse_is_valid_but_reverse_ancestry_is_not() {
    let mut document = TreeDocument::default();
    let shared = add_person(&mut document, "Shared Ancestor");
    let left = add_person(&mut document, "Left Branch");
    let right = add_person(&mut document, "Right Branch");
    let descendant = add_person(&mut document, "Descendant");
    for (parent, child) in [(shared, left), (shared, right), (left, descendant), (right, descendant)] {
        document.apply(DomainCommand::AddParentage {
            parent, child, kind: ParentageKind::Biological, note: String::new(), union: None,
        }).unwrap();
    }
    assert!(document.validate().iter().all(|issue| issue.code != "ancestry_cycle"));
    assert!(document.would_create_ancestry_cycle(descendant, shared));
}

#[test]
fn cycle_error_contains_the_path() {
    let mut document = TreeDocument::default();
    let grandparent = add_person(&mut document, "Grandparent");
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");
    for (from, to) in [(grandparent, parent), (parent, child)] {
        document.apply(DomainCommand::AddParentage {
            parent: from, child: to, kind: ParentageKind::Biological,
            note: String::new(), union: None,
        }).unwrap();
    }
    let error = document.check_parentage(child, grandparent).unwrap_err();
    assert!(error.to_string().contains(&grandparent.to_string()));
    assert!(error.to_string().contains(&child.to_string()));
}
```

Add tests for two relationship paths through a shared ancestor and deterministic common-ancestor ordering.

- [ ] **Step 2: Run tests and verify failure**

Run: `cargo test --test domain_graph`

Expected: FAIL because graph query methods are missing.

- [ ] **Step 3: Implement graph projection and validation**

Add `petgraph = "0.8"` and use a directed graph containing only ancestry parentages. Before adding `parent -> child`, reject when `has_path_connecting(child, parent)` is true. Return `ValidationIssue` values with stable codes and severities:

```rust
pub enum IssueSeverity { Warning, Error }

pub struct ValidationIssue {
    pub code: &'static str,
    pub severity: IssueSeverity,
    pub entity_ids: Vec<uuid::Uuid>,
    pub message: String,
}
```

Age gaps and consanguinity produce warnings; cycles, missing references, self-relations, and empty Union membership produce errors.

- [ ] **Step 4: Verify focused and complete suites**

Run:

```powershell
cargo test --test domain_graph
cargo test --all-targets
```

Expected: all tests pass, including pedigree collapse acceptance.

- [ ] **Step 5: Commit**

```powershell
git add Cargo.toml Cargo.lock src/domain tests/domain_graph.rs
git commit -m "feat: validate genealogy graph relationships"
```

### Task 5: Bridge the legacy egui model to the new domain

**Files:**
- Create: `src/domain/legacy.rs`
- Create: `tests/legacy_domain_conversion.rs`
- Modify: `src/domain/mod.rs`
- Modify: `src/core/tree.rs:127-357`

**Interfaces:**
- Consumes: current `core::tree::FamilyTree` values.
- Produces: `LegacyConversion::from_tree(&FamilyTree) -> (TreeDocument, Vec<ConversionIssue>)` and `LegacyConversion::to_tree(&TreeDocument) -> Result<FamilyTree, ConversionError>`.

- [ ] **Step 1: Write failing full-fixture conversion tests**

Test exact preservation of person/event/family UUIDs and positions, spouse order normalization into one Union, parentage kinds, event arrows, BCE dates, and invalid-date issues. Include this required assertion:

```rust
let (document, issues) = LegacyConversion::from_tree(&legacy);
assert_eq!(document.persons.len(), legacy.persons.len());
assert_eq!(document.unions.len(), legacy.spouses.len());
assert!(issues.iter().any(|issue| issue.code == "invalid_legacy_date"));
```

- [ ] **Step 2: Verify the adapter is missing**

Run: `cargo test --test legacy_domain_conversion`

Expected: FAIL with unresolved `LegacyConversion`.

- [ ] **Step 3: Implement both conversion directions**

Parse valid legacy ISO dates through `HistoricalDate`; preserve invalid strings in the conversion issue with the entity ID and field name. Convert each spouse pair to one Union with sorted participant IDs. Map current `Family` to `VisualGroup`, and current `EventRelationType` to EventParticipation line direction.

Do not silently omit unsupported data. `to_tree` must return an error when a new-domain feature cannot be represented by the old model.

- [ ] **Step 4: Run the conversion and regression suites**

Run:

```powershell
cargo test --test legacy_domain_conversion
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
```

Expected: all pass; the egui binary still compiles and its original tests remain green.

- [ ] **Step 5: Commit the domain milestone**

```powershell
git add src/domain src/core/tree.rs tests/legacy_domain_conversion.rs
git commit -m "feat: bridge legacy trees to historical domain"
```
