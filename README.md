# Family Tree Creator

A Rust/Slint desktop application for editing family trees and historical relationships. Windows is the current acceptance target; other platforms have not been qualified.

[日本語](README_ja.md)

## Run

Rust 1.92 or newer and Cargo are required. From this repository:

```powershell
cargo run --release -j 1
```

The only supported entry point is `src/main.rs`; the Windows executable is `target/release/family-tree-creator.exe`. The old eframe/egui UI and runtime JSON repositories were removed at the user's explicit request on 2026-10-04. This code cutover is **not manual acceptance or distribution approval**: all 27 parity checks, representative-PC performance/I/O qualification, actual About/native-runtime inspection and final dependency-notice sign-off remain pending. See the [acceptance checklist](docs/acceptance/slint-parity-checklist.md).

## Work with projects

The workbench opens on a wide family-tree canvas with an inspector on the right. The toolbar provides New, Open, Save, commands for adding people, groups and connections, tree/timeline switching, List and Settings. The row below controls inspector and grid visibility, zoom (25–300%) and Fit. List toggles a left panel with person search, generation/order filters and group/connection selection. The inspector has tabs for People, Kinship, Groups and Connections. The person editor has Basic, Relationships and Display tabs. Primary editing actions stay below the scrolling form.

Person and connection cards scale with the canvas. Names and photos retain their proportions as you zoom, and group frames leave compact margins around their members. Photos fit inside their frame at the chosen photo scale. Below 50% zoom, photo cards show a placeholder and fine date details are available on hover.

To register a group or connection, use New in its tab or the toolbar command, enter a name, then select Choose people. Check the people you want and select OK to apply the name and selection to the family tree. For connections, choose a plain line or either arrow direction for each person. Reopen the picker to add or remove people. Details contains additional fields such as dates, coordinates and colors.

The timeline places years horizontally and people vertically. All years fits the range. The focus-year slider and person selection reveal details. Signed inputs use `0` for 1 BCE and `-1` for 2 BCE.

Show events adds markers aligned to the timeline. Events in the same year share a marker. Hover to see the events, or select a marker to focus that year. A ranged event appears at its start year, and All years includes its end year.

Solid spans show certain intervals; hatching shows estimates. Unknown endpoints use short symbolic tails, and entirely unknown dates keep their row without a bar. About dates have no invented tolerance. Alive confirmation ends at an explicitly recorded year; missing death alone never implies alive. The axis uses source calendar years without calendar conversion or exact age calculation. The View menu controls List, inspector visibility, operation logs, compact mode and display layers. Open Settings from the Tools menu or the toolbar. The General tab contains language and theme settings, while the Display tab contains grid and name direction settings. Close or Esc returns to the current view with pending edits preserved. Hidden layers also lose their pointer targets. Switching tree/timeline for the same person, toggling the list and searching preserve drafts and do not edit the document; changing editor sections still resolves pending edits.

Basic forms and common actions remain visible and become disabled when no record is selected or a confirmation is pending. UI specific to a feature, such as tab contents, custom relationship labels, range end dates and group colors, appears when needed.

In Settings, choose Horizontal or Vertical under Name writing direction. The canvas updates immediately and each person keeps their top-left position. Vertical names read top to bottom, then right to left, in up to two columns of twelve grapheme clusters each. Longer names end in an ellipsis. Latin letters and digits stay upright, and dates stay horizontal below the name. Photos appear on the left with their longest side limited to 250 world units.

The display preference is saved in the application settings. SQLite schema 5 preserves the writing direction stored for each person in existing projects. Opening a v2 project from an earlier schema creates a backup before migration and initializes that field to horizontal. Updated projects require an application that supports schema 5.

Edit > Undo (Ctrl+Z) / Redo (Ctrl+Y) restores up to 100 document operations, including people, relationships, groups, events, photos and positions. A multi-person drag or a deletion with related records is one operation. Text inputs handle their own Undo/Redo. Pending edits offer Apply/Discard/Cancel; applying before Undo immediately undoes those newly applied edits.

Saving retains history, and returning to the saved document content clears the unsaved indicator. Save paths, search, themes and viewport settings are outside document history. A new committed change after Undo clears Redo. New/Open and restarting the application reset history; history is never stored in SQLite.

Use File > New, add people in the person editor and Apply each edit. Add parentages and unions, visual groups and events through the editors; an event participation can point either way or use a plain line. Drag people/events on the canvas, Ctrl-click for multi-selection, Ctrl+wheel to zoom, and use Fit or double-click to fit the scene. Settings provide Japanese/English, default/dark/high-contrast themes, grid visibility, spacing, Snap and horizontal/vertical names. Name direction applies to every person in all family trees without changing project files. Photos are imported into project media, not left dependent on their original filesystem paths.

File > Save / Save as writes SQLite v2 projects (`.sqlite`). New/Open/Save/Save as shortcuts are Ctrl+N/Ctrl+O/Ctrl+S/Ctrl+Shift+S. Dirty editors use Apply/Discard/Cancel decisions. Always test with copies of real projects.

With the canvas focused, Ctrl+A selects all people and visible events. Select a group's label or border and press Ctrl+Shift+A to select its members. Both commands are also in the Edit menu. Use the arrow keys to move selected items by one world unit, or by the grid spacing when Snap is on. Hover over people, groups, events and relationship lines to see their details.

If another window saves changes to the same project first, the Save conflict dialog keeps your edits. Choose Save as and a different filename to keep your version, Discard edits and reload to open the latest saved version, or Keep editing to return to your draft.

An imported portrait stays in the person editor until you apply the edit or save the project. Discarding the edit also discards the pending image. When you open an older project with unsaved changes in your current window, the older file is backed up and upgraded only after you confirm the switch.

Opening a legacy SQLite v1 project offers conversion to a **separate** SQLite v2 copy. The converter preserves the source and reports missing/unreadable photos or legacy date issues. JSON files (including historical `examples/sample.json`) are **not supported runtime project input/output**; no standalone JSON converter is shipped. Legacy serializer compatibility types and JSON regressions remain test-only consumers, not a restored JSON repository.

Settings are stored at `%APPDATA%\FamilyTreeCreator\settings.toml` on Windows; `.family-tree-creator/settings.toml` is the fallback. The file is created on first launch. Language, theme, grid, Snap and name direction are saved automatically when changed. Existing settings files remain compatible. See the checklist for exact field/date/edit/cancellation/restart reproduction steps and safe isolated settings setup.

## Architecture and dependencies

`src/main.rs` starts Slint and binds `presentation::AppController` to `DocumentSession` and `sqlite_v2::SqliteDocumentRepository`. `ui/` contains Slint markup, `src/presentation/` adapts commands and visible canvas models, `src/domain/` owns typed graph/date/command rules, and `src/application/` owns sessions and settings. `src/core/tree.rs` and `domain::legacy` retain v1 compatibility for read-only conversion. They are not an old UI/runtime.

Slint/slint-build 1.18, rusqlite + rusqlite_migration, petgraph, rstar, image, rfd, chrono, uuid, serde/TOML and tracing remain live dependencies. Direct serde_json is dev-only for serializer regressions; build-tool transitive JSON dependencies, if any, are reported separately by Cargo.

```powershell
cargo fmt --all -- --check
cargo clippy -j 1 --all-targets --all-features -- -D warnings
cargo test -j 1 --all-targets --all-features
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-slint-cutover.ps1
```

## Screenshots

The Slint workbench follows the [canvas-centered design](docs/superpowers/specs/2026-10-27-canvas-centered-workbench-design.md). Its minimum window size is 1100 × 640 logical pixels; the default is 1280 × 800.

Native fixture screenshots are available in [light](docs/design/2026-10-27-canvas-workbench.png), [dark](docs/design/2026-10-27-canvas-workbench-dark.png), and [minimum-size English with the list open](docs/design/2026-10-27-canvas-workbench-minimum.png). They capture the client area, excluding the OS title bar and native menus. Full manual acceptance remains tracked separately in the checklist.

The existing [main canvas](screenshots/main-view.png), [person editor](screenshots/person-editor.png), [family groups](screenshots/family-groups.png) and [events](screenshots/events.png) screenshots are **historical egui UI**.

## License and release gates

Application sources remain [MIT](LICENSE). Slint uses the selected Royalty-free 2.0 desktop route, with the official AboutSlint widget at top-level Help > About. Keep application and third-party notices separate. See [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES.md), [distribution instructions](docs/slint-distribution.md) and the [notice inventory](docs/dependency-notice-inventory.md). Earlier local acceptance packages are pre-cutover artifacts; regenerate from the final executable and lock graph before shipment. No package has been distributed or approved.

Future requirements are recorded in [TODO.md](TODO.md) and the [redesign roadmap](docs/superpowers/plans/2026-09-19-family-tree-redesign-roadmap.md).
