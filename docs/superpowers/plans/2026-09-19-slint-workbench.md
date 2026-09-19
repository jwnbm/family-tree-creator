# Slint Editing Workbench Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a bilingual Slint executable that supports project file operations and all person, relationship, visual-group, event, settings, and log workflows while the existing egui executable remains available.

**Architecture:** `.slint` files define layout and emit callbacks; `presentation::AppController` owns `DocumentSession` and updates focused Slint models. The initial center canvas is a non-interactive summary placeholder so CRUD can reach parity before custom canvas work begins.

**Tech Stack:** Slint 1.18, slint-build, rfd, bundled Slint translations, tracing, TOML settings

**Spec:** `docs/superpowers/specs/2026-09-19-slint-sqlite-redesign-design.md`

## Global Constraints

- Keep the egui binary runnable throughout this plan.
- Slint files contain no SQL and no genealogy validation rules.
- User-visible strings use Slint `@tr()` and bundled Japanese/English catalogs.
- Lists use Slint `ListView`, not a `ScrollView` containing every person.
- The center area remains visible while editing in the left navigator and right inspector.
- UI callbacks issue application commands; they do not mutate `TreeDocument` directly.
- User-facing failures become `UserNotice`; diagnostic details go through `tracing`.

## Review Focus

- Switching language at runtime must update visible labels without reopening the project.
- Selecting a person while an invalid edit is present must not silently discard the edit.
- Deleting a person with relations must show the impact and leave no stale selection.
- A failed open/save dialog or repository operation must retain the current document and path.
- Lists with 5,000 rows must use model notifications and visible-row virtualization rather than rebuild on every keystroke.

---

### Task 1: Compile a second Slint executable and three-pane shell

**Files:**
- Create: `build.rs`
- Create: `src/bin/slint_app.rs`
- Create: `src/presentation/mod.rs`
- Create: `src/presentation/controller.rs`
- Create: `ui/main-window.slint`
- Create: `ui/components/navigation.slint`
- Create: `ui/components/inspector.slint`
- Create: `ui/components/status-bar.slint`
- Create: `tests/presentation_controller.rs`
- Modify: `src/lib.rs`
- Modify: `Cargo.toml`

**Interfaces:**
- Consumes: `DocumentSession<SqliteDocumentRepository>`.
- Produces: `MainWindow`, `AppController::new`, `AppController::bind`, and a `slint_app` binary.

- [ ] **Step 1: Write a failing controller smoke test**

```rust
#[test]
fn new_controller_starts_with_empty_clean_document() {
    let controller = test_controller();
    assert_eq!(controller.person_count(), 0);
    assert!(!controller.is_dirty());
    assert_eq!(controller.active_section(), Section::People);
}
```

Define `test_controller` in the test with a fake `DocumentRepository` and expose read-only controller queries specifically for tests and UI binding.

- [ ] **Step 2: Run the test and verify presentation is missing**

Run: `cargo test --test presentation_controller`

Expected: FAIL with unresolved `presentation` module.

- [ ] **Step 3: Add Slint build wiring and shell**

Add:

```toml
slint = { version = "1.18", features = ["backend-winit", "renderer-femtovg"] }
tracing = "0.1"
tracing-subscriber = "0.3"

[build-dependencies]
slint-build = "1.18"
```

Compile `ui/main-window.slint` in `build.rs` with `slint_build::compile`. Create a window with menu/toolbar, left navigation, center placeholder, right inspector, and bottom status/log. Bind a weak `MainWindow` handle to controller callbacks to avoid reference cycles.

- [ ] **Step 4: Verify both binaries compile**

Run:

```powershell
cargo test --all-targets
cargo build --bin family-tree-creator
cargo build --bin slint_app
```

Expected: both binaries compile and all tests pass.

- [ ] **Step 5: Commit**

```powershell
git add Cargo.toml Cargo.lock build.rs src/lib.rs src/bin/slint_app.rs src/presentation ui tests/presentation_controller.rs
git commit -m "feat: add Slint editing workbench shell"
```

### Task 2: Add bundled translations, settings, and themes

**Files:**
- Create: `translations/ja/LC_MESSAGES/family-tree-creator.po`
- Create: `translations/en/LC_MESSAGES/family-tree-creator.po`
- Create: `ui/globals/app-settings.slint`
- Create: `tests/presentation_settings.rs`
- Modify: `build.rs`
- Modify: `ui/main-window.slint`
- Modify: `src/presentation/controller.rs`
- Modify: `src/application/app_settings.rs`

**Interfaces:**
- Consumes: existing TOML settings values.
- Produces: runtime Japanese/English selection and normal/high-contrast palette properties.

- [ ] **Step 1: Write failing settings mapping tests**

Test that Japanese and English map to the expected bundled language keys, grid size is clamped to `10.0..=200.0`, and `ThemePreset::HighContrast` maps to the high-contrast palette. Test invalid TOML returns an error without overwriting defaults, test the Windows settings path resolves below `%APPDATA%\FamilyTreeCreator`, and test a legacy working-directory settings file is copied there when the new file is absent.

- [ ] **Step 2: Run tests and verify mapping is missing**

Run: `cargo test --test presentation_settings`

Expected: FAIL because Slint settings mapping is absent.

- [ ] **Step 3: Add translation catalogs and settings global**

Configure:

```rust
let config = slint_build::CompilerConfiguration::new()
    .with_bundled_translations("translations");
slint_build::compile_with_config("ui/main-window.slint", config).unwrap();
```

Move the theme enum out of `ui::state` into `application::app_settings::ThemePreset`, so settings no longer depend on either GUI. Resolve the Windows settings file as `%APPDATA%\FamilyTreeCreator\settings.toml`. When that file is absent but the current working directory contains `.family-tree-creator/settings.toml`, load the legacy file and immediately save it to the new location. Use the legacy location directly only when `APPDATA` is unavailable.

Mark every visible Slint literal with `@tr()`. On language change, save TOML only after applying a valid selection and call `slint::select_bundled_translation`. Keep canvas grid size and palette in the exported Slint `AppSettings` global.

- [ ] **Step 4: Verify compilation and settings tests**

Run:

```powershell
cargo test --test presentation_settings
cargo test --all-targets
cargo build --bin slint_app
```

Expected: all pass and `.slint` translation references compile.

- [ ] **Step 5: Commit**

```powershell
git add build.rs translations ui src/presentation src/application/app_settings.rs tests/presentation_settings.rs
git commit -m "feat: add Slint translations and themes"
```

### Task 3: Add virtualized people list and person editor

**Files:**
- Create: `src/presentation/models.rs`
- Create: `src/presentation/person_editor.rs`
- Create: `ui/components/person-list.slint`
- Create: `ui/components/person-editor.slint`
- Create: `ui/components/historical-date-editor.slint`
- Create: `tests/presentation_people.rs`
- Modify: `src/presentation/mod.rs`
- Modify: `src/presentation/controller.rs`
- Modify: `ui/main-window.slint`

**Interfaces:**
- Produces: `PersonRowVm`, `PersonEditorVm`, `HistoricalDateVm`, `PersonListModel`, and person CRUD callbacks.

- [ ] **Step 1: Write failing model and edit-conflict tests**

Test stable UUID-to-row mapping, one-row notification after a rename, date conversion for 1 BCE, selection with a dirty editor, successful update, and deletion clearing selection.

```rust
controller.select_person(person_id).unwrap();
controller.edit_person_name("Unsaved");
assert_eq!(controller.select_person(other_id), Err(SelectionError::UnsavedEditor));
```

For 5,000 generated people, assert a rename emits one `row_changed` event in the test model observer rather than replacing the entire model.

- [ ] **Step 2: Run tests and verify missing view models**

Run: `cargo test --test presentation_people`

Expected: FAIL with unresolved presentation models.

- [ ] **Step 3: Implement models and Slint components**

Back the list with `Rc<VecModel<PersonRowVm>>` plus an ID-to-row index. `PersonEditorVm` owns draft strings and converts them into a `DomainCommand::UpdatePerson` only on Apply. On navigation with dirty fields, return `SelectionError::UnsavedEditor`; Slint opens Apply/Discard/Cancel confirmation.

Use `ListView` for people. The inspector includes name, gender, birth/death `HistoricalDateEditor`, deceased state, memo, photo import, display mode, scale, and parent-edge bend.

- [ ] **Step 4: Verify people workflow**

Run:

```powershell
cargo test --test presentation_people
cargo test --all-targets
cargo build --bin slint_app
```

Expected: all pass.

- [ ] **Step 5: Commit**

```powershell
git add src/presentation ui tests/presentation_people.rs
git commit -m "feat: add Slint people editor"
```

### Task 4: Add Parentage and Union editors

**Files:**
- Create: `src/presentation/relationship_editor.rs`
- Create: `ui/components/relationship-editor.slint`
- Create: `ui/components/union-editor.slint`
- Create: `tests/presentation_relationships.rs`
- Modify: `src/presentation/controller.rs`
- Modify: `ui/components/person-editor.slint`

**Interfaces:**
- Consumes: selected person and domain relationship commands.
- Produces: relation rows, target-person pickers, Parentage/Union create-edit-delete callbacks, warning/error notices.

- [ ] **Step 1: Write failing relationship presentation tests**

Test biological/adoptive/custom Parentage mapping, sorted target picker excluding self, cycle error notice, pedigree-collapse warning acceptance, Union edit, reverse-order duplicate rejection, and deleting the selected person's Union participant row.

- [ ] **Step 2: Run tests and verify editors are missing**

Run: `cargo test --test presentation_relationships`

Expected: FAIL with unresolved relationship editor types.

- [ ] **Step 3: Implement adapters and components**

Render existing parent, child, and Union rows below the person form. Map a custom relationship selection to `ParentageKind::Custom` plus a required custom label. Display domain errors inline; warnings require explicit Continue/Cancel but remain valid operations.

- [ ] **Step 4: Verify relationship workflows**

Run:

```powershell
cargo test --test presentation_relationships
cargo test --all-targets
cargo build --bin slint_app
```

Expected: all pass.

- [ ] **Step 5: Commit**

```powershell
git add src/presentation ui tests/presentation_relationships.rs
git commit -m "feat: add Slint genealogy relationship editors"
```

### Task 5: Add visual-group and event editors

**Files:**
- Create: `src/presentation/group_editor.rs`
- Create: `src/presentation/event_editor.rs`
- Create: `ui/components/group-editor.slint`
- Create: `ui/components/event-editor.slint`
- Create: `tests/presentation_groups_events.rs`
- Modify: `src/presentation/controller.rs`
- Modify: `ui/main-window.slint`

**Interfaces:**
- Produces: group membership CRUD, event CRUD, and event-participation line-direction CRUD.

- [ ] **Step 1: Write failing group/event tests**

Test multiple group membership, RGB conversion, group deletion, exact/BCE/partial event dates, each event line direction, duplicate participation rejection, and event deletion clearing selection.

- [ ] **Step 2: Run tests and verify missing editors**

Run: `cargo test --test presentation_groups_events`

Expected: FAIL with unresolved group and event adapters.

- [ ] **Step 3: Implement group and event sections**

Reuse `HistoricalDateEditor`. Keep `VisualGroup` wording distinct from future House membership. Event participation rows contain person name, direction, and memo; add/edit/remove operations issue domain commands and update only affected models.

- [ ] **Step 4: Verify group and event workflows**

Run:

```powershell
cargo test --test presentation_groups_events
cargo test --all-targets
cargo build --bin slint_app
```

Expected: all pass.

- [ ] **Step 5: Commit**

```powershell
git add src/presentation ui tests/presentation_groups_events.rs
git commit -m "feat: add Slint group and event editors"
```

### Task 6: Add file workflows, notices, and log panel

**Files:**
- Create: `src/presentation/file_actions.rs`
- Create: `src/presentation/notices.rs`
- Create: `ui/components/notice-dialog.slint`
- Create: `ui/components/log-panel.slint`
- Create: `tests/presentation_file_actions.rs`
- Modify: `src/presentation/controller.rs`
- Modify: `ui/main-window.slint`
- Modify: `src/bin/slint_app.rs`

**Interfaces:**
- Produces: New/Open/Save/SaveAs handlers, `UserNotice`, unsaved-close confirmation, and visible operation log.

- [ ] **Step 1: Write failing state-preservation tests**

Using fake dialogs and a fail-able repository, test canceled open, failed open, successful legacy conversion report, failed save, successful save-as, and close with unsaved changes. Assert failed operations do not replace the current document/path.

- [ ] **Step 2: Run tests and verify actions are missing**

Run: `cargo test --test presentation_file_actions`

Expected: FAIL with unresolved file action types.

- [ ] **Step 3: Implement dialog abstraction and actions**

Define a testable port:

```rust
pub trait FileDialogPort {
    fn pick_open(&self) -> Option<std::path::PathBuf>;
    fn pick_save(&self, current: Option<&std::path::Path>) -> Option<std::path::PathBuf>;
}
```

Use `rfd` in production. Convert repository/domain errors to `UserNotice::Error` while logging the full error chain with `tracing::error!`. Keep a bounded visible log model of the most recent 500 entries.

- [ ] **Step 4: Verify all non-canvas functionality**

Run:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo build --bin family-tree-creator
cargo build --bin slint_app
```

Expected: both binaries build and all tests pass.

- [ ] **Step 5: Commit the workbench milestone**

```powershell
git add src/presentation src/bin/slint_app.rs ui tests/presentation_file_actions.rs
git commit -m "feat: complete Slint editing workbench"
```
