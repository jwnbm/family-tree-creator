# CAD Workbench and Person Timeline Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox tracking.

**Goal:** Implement the adopted HTML workbench and lifespan timeline in the existing Slint desktop application.

**Architecture:** Keep existing command transactions, selection confirmations and SQLite repository. Project HistoricalDate into a separate, pure timeline model; bind its normalized geometry to Slint. Consolidate navigation into one explorer and split the inspector into tabs without bypassing existing callbacks.

**Tech Stack:** Rust, Slint 1.18, SQLite, existing dependencies only.

**Spec:** `docs/design/2026-10-04-cad-workbench.html` (adopted by the user).

## Global Constraints

- Preserve historical date qualifiers, precision, calendar and legacy raw values.
- Missing death is never evidence of being alive. About never creates an invented error range.
- Persist optional confirmed-alive year with a nullable additive migration; older projects default to unknown.
- Preserve native File/Help, AboutSlint, settings, relationship/group/event editing and all confirmation paths.
- Keep unrelated user changes and sample databases untouched; use the existing checkout because Git metadata is read-only in this environment.
- Implement internally in this session; review the final diff independently. Do not publish, merge or commit.

## Review Focus

- Unknown/partial dates, same-year lifetimes and BCE year zero must not create fabricated intervals.
- Range overlap, Before/After and About must not claim a guaranteed lifespan that the source cannot establish.
- Older schema migration and confirmed-alive year must round-trip with the repository's existing backup-before-migration behavior.
- Selection from timeline/search, navigation and layer filtering must respect unapplied changes and preserve canvas hit testing.
- Large scenes must not recompute the complete timeline on every pointer movement or editor keystroke.

### Task 1: Temporal projection and confirmed-alive persistence

**Files:** `src/presentation/timeline.rs`, `src/domain/person.rs`, `src/domain/command.rs`, `src/domain/legacy.rs`, `src/presentation/person_editor.rs`, SQLite load/save/schema, `migrations/0004_alive_confirmed_year.sql`, `tests/person_timeline.rs`, `tests/timeline_persistence.rs`.

**Interfaces:** `TimelineRange::new(start: i32, end: i32) -> Option<Self>`; `project_person(person: &Person, range: TimelineRange) -> LifeProjection`. Geometry is normalized to 0..1, with separate possible and certain intervals, endpoint kinds and symbolic unknown tails. `Person` and `PersonDraft` carry `alive_confirmed_year: Option<i32>`.

- [x] Write tests for exact/unknown/range/about/before/after/same-year/clipped/contradictory/BCE inputs and confirmed-alive SQLite round-trip; observe failure.
- [x] Implement projection, migration and lossless editor integration; run these tests and schema/legacy tests.

### Task 2: Slint timeline and synchronized explorer

**Files:** `src/presentation/workbench.rs`, controller and people/content bindings, `ui/components/person-timeline.slint`, `ui/main-window.slint`, `tests/presentation_workbench.rs`.

**Interfaces:** MainWindow exposes timeline rows/ticks, validated range/filter callbacks and selected details. Workbench caches the document revision and query/range/sort parameters. Timeline uses existing person-selected callback. Search filters a separate view, preserving the original PersonListModel's UUID ordering contract.

- [x] Write binding tests for filtering, ordering, range validation, selection confirmation, data refresh after apply/delete/open and confirmed-alive editing; observe failure.
- [x] Implement year-axis controls, scrolling person rows, uncertainty symbols, selected details and focus mode.
- [x] Verify that filter changes do not mutate the document and unapplied edits never appear as applied bars.

### Task 3: Workbench shell, visual system and verification

**Files:** main shell, navigation/person editor/canvas components, AppSettings palette, translations, README and acceptance checklist.

- [x] Consolidate left navigation and lists at 232px; use a 296px inspector and central graph/timeline switch.
- [x] Split basic information, relationships and display into tabs; keep Apply/Discard at a fixed bottom location.
- [x] Add compact density, focused canvas, collapsible operation log and graph display layers with matching hit testing.
- [x] Preserve high contrast; add dark palette without changing the historical meaning of existing theme settings.
- [x] Translate all new UI strings to Japanese/English.
- [x] Run formatting, full tests, clippy, Slint cutover checks and release build; review independently and fix material findings.
- [x] Document actual controls and any native visual verification limits.

## Execution record

- Design approved by user on 2026-10-04. Implementation proceeds in the authorized workspace.
- Initial baseline run overlapped fixture edits and does not establish a clean baseline. Fresh final verification is required.
- Task 1 targeted verification: `cargo test -j 1 --test person_timeline --test timeline_persistence`: 9 projection and 2 persistence tests passed.
- Slint compile diagnostics identified unsupported rotated rectangles and a non-repeated ListView child; replaced with SVG Path hatching and ScrollView.
- Ruling: Keep existing backup-before-migration-on-open semantics; the initial plan assumed a read-only load that the repository does not provide. Schema 4 compatibility is documented.
- Ruling: Use fixed 232px/296px panels with a 1100px minimum width to remove Slint layout dependency loops. Narrower adaptive panels would require a separately validated layout.
- Ruling: Project source calendar years and label their calendar/precision explicitly; do not claim Gregorian conversion or exact ages.
- Final review: independent fresh-context reviewer found focus-mode confirmation visibility and controlled navigation issues. Both reproduced as failing executable tests before correction.
- Final review: explicit alive evidence in its confirmation year was regraded Important and reproduced (`Unknown` instead of `Inside`), without requiring any invented preceding span.
- Final: minor (deferred): a completely untouched unnamed new draft requires an edit before Apply is enabled; existing unnamed records remain supported.
- Canvas pointer regression tests now explicitly choose Family tree because the adopted shell defaults to Person timeline.
- Native preview revealed that standard LineEdit minimum widths made year/month/day overflow the 296px inspector. Set labeled input minimum width to 80px so three date or RGB fields fit; verify in the final native capture.
- A reproduced regression showed selecting a person from the Groups canvas switched to Timeline and could interrupt a drag. Canvas person selection now retains the tree view; timeline selection continues through its existing separate callback.
- Final verification uses two Cargo compile jobs after native layout corrections; preferences for tests and dark previews are isolated under target.
- Final native verification: the ignored `capture_native_workbench` test passed in light, dark and compact modes. Inspected the actual captures, including date input widths and the fixed action footer; copied them to `docs/design/2026-10-04-slint-workbench-native*.png` and linked from both READMEs. This fixture rendering check does not replace the existing full manual acceptance checklist.
- Final gates already passed: `cargo fmt --all -- --check`, strict all-target/all-feature Clippy, the three Slint cutover checks, and `cargo build --release -j 2` (exit 0).
- Full-suite correction: strict schema-column equality still expected schema 3's person columns. The failing assertion correctly identified the new `alive_confirmed_year` column; updated the expected schema 4 contract and reran the full suite.
- Final full suite: `cargo test -j 2 --all-targets --all-features` exited 0, with **271 passed / 0 failed / 5 ignored**, 37 target summaries (`target/workbench-final-tests.log`). The native preview was also executed separately, rather than treating its ignored status as a pass.
- Final verification evidence: strict Clippy exited 0 (`target/workbench-final-clippy.log`), release build exited 0 (`target/workbench-release.log`), final formatting exited 0, and Slint cutover checks passed 3/3. The executable is `target/release/family-tree-creator.exe`. No commit, merge, publication or sample database modification was performed.
- Tasks 1–3 are complete in the authorized checkout. Independent review findings affecting evidence or interaction were fixed and verified. The pristine blank-new-draft Minor remains deferred; all layout/calendar/migration rulings are recorded above.
