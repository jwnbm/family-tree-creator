# Slint parity acceptance — code cutover, acceptance pending

Status on 2026-10-04: **CODE CUTOVER IMPLEMENTED; ACCEPTANCE/DISTRIBUTION BLOCKED**. The user explicitly requested removal of all old eframe/egui code and replacement of the default entry point with Slint, superseding the original manual-before-deletion timing. Slint is now the sole `family-tree-creator` executable. No manual parity item has been accepted and the representative performance PC has not been agreed. Code deletion does not waive manual, performance/I/O or notice/package approval.

Record manual evidence per row as `PASS/FAIL`, tester, date, commit, steps/observations, and screenshot or recording path. All rows currently have manual status **PENDING**. Ordinary automated status means code-level assertions only, never visual inspection, native file-dialog acceptance, or manual sign-off. The separately recorded native pan and zoom harnesses exercise real rendering but do not approve manual feature parity. Fresh command evidence is committed below; the ignored local `.superpowers/sdd/2026-09-19-slint-canvas-cutover/task-7-report.md` is only an additional session record.

## Start an isolated acceptance session

Build/run from the redesign worktree (an interactive desktop launch requires execution approval in Codex):

```powershell
Set-Location 'D:\work\Rust\family-tree-creator\.worktrees\slint-sqlite-redesign'
cargo run --release -j 1
```

Use the release build for shipping-profile manual acceptance and performance observations; build it with `cargo build --release -j 1`. The current executable is `target/release/family-tree-creator.exe`. Earlier `slint_app` build/performance evidence below is historical pre-cutover evidence, not a claim that the renamed release executable has been rebuilt or manually accepted. A dev run (`cargo run -j 1`) is appropriate for functional diagnostics/debug telemetry, not representative shipping-performance qualification; dev zoom measured below 30 FPS while release passed on this provisional host.

Create an empty temporary acceptance folder with `New-Item -ItemType Directory`, and use copies of existing projects. Do not open the only copy of a real family tree. Settings normally persist to `%APPDATA%\FamilyTreeCreator\settings.toml`; retain a copy of existing settings before testing persisted language/theme/grid changes. In a fresh terminal you can instead set `$env:APPDATA` to an absolute acceptance folder before launch; this applies only to that process and its children.

Create three people named `Parent 日本語`, `Partner`, `Child`; record their UUIDs from the editor. Use them throughout; save as `acceptance.sqlite` and Save as `acceptance-copy.sqlite`. Import a local PNG/JPEG you can move out of the way later. Keep one extra person/group/event for deletion checks. Use Apply after each intended change. Switch Settings to English for the labels below; repeat specified checks in Japanese.

Use repeatable field values: person memo `acceptance 日本語` followed by a newline and `line 2`; photo scale `1.25`, parent bend `40`; set Parent's position to `-120,80`, Partner's to `280,80`, Child's to `80,400` so nodes do not overlap. For dates use Exact/Gregorian `1980,5,20`, then year-only `1980`, year-month `1980,5`, and BCE `0,1,1` (1 BCE); About/Before/After use year `1980`; Range uses start `1980` and end `1985`; Unknown clears the typed date. Try invalid month `13`, day `32`, and reversed range `1985` to `1980`. Set Death to `2000,6,21` and toggle Deceased independently. Use union start `1990,1,1`, end `1995,1,1`, end reason `test reason`, note `union 日本語`; group name `Acceptance group`, RGB `7,8,9`; event name `Acceptance event`, date `1843,1,1`, description `event 日本語`, RGB `1,2,3`, position `12,13`. Use a separate spare parent/child pair born in `2010`/`2000` for the age-gap warning, so the main saved fixture stays stable. Record the final values before restart checks.

## Manual parity rows and automated coverage

| ID | Manual reproduction and required observation | Automated coverage (fresh full-suite result below) | Manual |
| --- | --- | --- | --- |
| F1 | File > New and Ctrl+N create a clean empty project. With dirty person/group/event/relation drafts, repeat New; Cancel keeps all edits, Discard creates empty document, Save writes them before creating empty document. | `presentation_file_actions`: new/close dirty matrix, atomic all-editor save | PENDING |
| F2 | File > Open and Ctrl+O load `acceptance.sqlite`. Cancel the native dialog; current project and selection remain. Try an invalid/non-SQLite file: concise notice, no project replacement. Repeat while dirty, exercising Save/Discard/Cancel. | `presentation_file_actions`, `presentation_file_diagnostics`, `presentation_file_review` | PENDING |
| F3 | File > Save and Ctrl+S on untitled document choose `acceptance.sqlite`; edit each editor type, Save, reopen and check values. Cancel first Save leaves untitled document dirty. On a copied destination made read-only, failed Save keeps edits/dirty state; restore writability. | save/path failure tests, `sqlite_v2_transactions` | PENDING |
| F4 | File > Save as and Ctrl+Shift+S create `acceptance-copy.sqlite`; verify new destination becomes current, original remains readable. Cancel leaves current path unchanged. Repeat uppercase/shifted shortcuts with editor focused and verify one action each. | `presentation_file_review::uppercase_and_shifted_shortcuts_dispatch_each_action_exactly_once` | PENDING |
| F5 | File > Close and window X: clean close works; dirty drafts prompt. Cancel stays open; Save writes then closes; Discard closes. Reopen saved file after process restart. | `presentation_file_actions`: close matrix and reopening current file | PENDING |
| P1 | Add/select/rename person; gender Unknown/Male/Female/Non-binary; memo with Japanese/newline. Apply, change selection, return and reopen saved DB; all values remain. | `presentation_people::person_editor_round_trips_every_field_and_rejects_nonfinite_or_out_of_range_floats` | PENDING |
| P2 | Birth/death editor: exact/approximate/before/after/range/unknown, year-only/year-month/full date, BCE and Gregorian/Julian. Toggle Deceased; check death marker/date. Try invalid month/day/range; visible issue, original data retained. | `presentation_people`: historical-date round trips, `domain_date` | PENDING |
| P3 | Import photo; verify Photo media UUID, Name only/Name and photo, scales 1 and 1.25, bend 0/50/100, X/Y positive and negative. Try zero/negative/nonfinite scale, bend outside 0–100, nonfinite positions; rejected with preserved draft. Apply/reopen. | all-field person test, photo-import BLOB test, `canvas_view_models` | PENDING |
| P4 | Edit then select another person: Apply/Discard/Cancel each behaves correctly. Delete extra linked person: inspect impact counts, Cancel preserves, Confirm removes person and references while keeping shared group/event/media appropriately. | dirty-selection and delete-impact tests, `domain_commands` | PENDING |
| R1 | Select Child > Add parent > Parent 日本語; apply each Biological/Adoptive/Foster/Step/Guardian/Unknown/Custom (custom label), note, Valid from/to. Edit existing row, save/reopen. Add child from the parent, delete from parent/child views. | `presentation_relationships`: all kinds, dates/edit, callbacks | PENDING |
| R2 | Attempt self/duplicate/reverse-cycle parentages; each is rejected without mutation. Exercise age/ancestor warnings: Cancel preserves draft, Continue commits. Include a shared ancestor reached through two branches; valid pedigree collapse remains allowed. | cycle/duplicate, pedigree-collapse, warning-token tests | PENDING |
| R3 | Add union Parent/Partner: Marriage/Partnership/Custom with custom label, start/end historical dates, end reason and note. Add third participant, remove one, edit/reopen; delete whole union. Remove participation from a two-person union and verify explanatory policy deletes union. Duplicate/reversed pair rejected. | union exact-roundtrip/participant policy and callback tests | PENDING |
| R4 | Leave a relationship draft dirty; switch person/section or Save. Apply/Discard/Cancel and warning Continue/Cancel preserve all other drafts and reach the intended destination only after success. | dirty-switch/warning/atomic-save tests | PENDING |
| G1 | Groups > Add visual group; name, color on/off and RGB 7/8/9. Apply; add/remove two members; put one person in two groups, rename, change color, save/reopen; bounds and membership visible. Delete extra group. Invalid RGB rejected. | `presentation_groups_events`: RGB, membership, deletion | PENDING |
| E1 | Events > Add event; name, all historical-date modes incl. BCE, description/newline, RGB 1/2/3, X/Y. Apply/Discard, edit/save/reopen; delete extra event; invalid RGB/date/position retains draft. | event date, RGB and dirty-selection tests | PENDING |
| E2 | Add Parent/Partner/Child as event participants. Set one each Person to event, Event to person, Plain line with distinct memos. Check the two arrowheads point to the named destination; plain line has none. Update each direction/memo; remove participant, save/reopen, verify no duplicate participation. | `presentation_groups_events::participation_direction_update_duplicate_and_deletion`, `canvas_view_models` | PENDING |
| C1 | Drag background to pan; Ctrl+wheel at a person zooms around pointer, clamped limits behave. Fit and a double-click show all data. Grid on/off, size 10/50/200, Snap on/off are independent. Change grid visibility/size and Snap in Settings; restart preserves all three. Change name writing direction in Settings: every person switches immediately without dirtying the document; restart and opening another project keep the common direction. | `canvas_interaction`, `visible_scene`, settings tests | PENDING |
| C2 | Click person then drag it; Ctrl-click second person, drag selection and verify relative offsets. With snap use a non-grid initial offset; anchor snaps, relative offsets remain. During a drag move keyboard focus away from canvas (for example Tab to another control), then release: preview rolls back; pointer cancellation also rolls back. A click without drag makes no move. Save/reopen positions. | `canvas_drag::bound_node_drag_previews_commits_cancels_and_preserves_draft` | PENDING |
| C3 | Drag event; save/reopen coordinates. Single-click nodes/relations opens the correct editor, group/event/person/edge hits remain distinguishable. Double-click fits the scene. Dirty editor resolution prevents accidental drag/selection mutation. | `canvas_drag`, typed-hit/cross-editor guard tests | PENDING |
| C4 | Zoom distant/medium/near: labels/photos/relations follow LOD; parent/union/event edges and group bounds stay correct after pan, drag and Fit. Inspect text clipping at minimum 960×640 window size. | `canvas_view_models`, `visible_scene`; visual clipping untested | PENDING |
| U1 | Settings > Japanese then English changes title, menus, every editor, errors, warnings, About and logs labels without restart; restart preserves language. | bundled translation/controller/content/file callback assertions, About test | PENDING |
| U2 | Default/High contrast themes: verify text, buttons, focus ring, menus, grid and all canvas node/edge colors readable in both; tab to controls and apply keyboard activation. Restart retains theme. | `presentation_settings` palette/focus contrast; rendering remains manual | PENDING |
| U3 | Logs: New/Open/Save and a deliberate safe failure appear in oldest-first order; no private paths/names/raw SQL disclosed by sanitized notices. Scroll many rows and verify UI usable. | log 500-row/notification/privacy tests | PENDING |
| U4 | From top-level Help > About, verify application MIT notice and Slint Royalty-free 2.0 label, official Made with Slint badge/version/site; Close returns to same editor without data changes. Repeat in Japanese and high contrast. Inspect packaged notices using distribution instructions. | `presentation_about`; badge/menu rendering/package sign-off require manual inspection | PENDING |
| M1 | Use copied legacy DB described below. Open it; choose converted-copy destination. Cancel leaves current project/source unchanged. Complete conversion: warning is concise, data appears, source/backups remain intact, converted DB reopens after restart. | `presentation_file_actions::real_legacy_conversion_keeps_source_bytes_and_only_opens_valid_v2`, `sqlite_v2_legacy_conversion` | PENDING |
| M2 | Include valid, missing, unreadable photo paths; conversion warns for absent/corrupt images while persons remain usable. Verify valid imported photo survives moving original photo and process restart. Inspect the read-only preserved invalid legacy dates; editing other fields must not overwrite them. | read-only conversion, raw-date and shared-photo tests | PENDING |
| S1 | Save final acceptance project, terminate app, move original imported PNG/JPEG, restart and open DB. Verify every field, Parentage/Union, group/event/membership, three directions, photo, manual coordinates and persisted settings. | `sqlite_v2_round_trip`, media backup, domain and presentation round trips | PENDING |

## Legacy fixture reproduction

Create `legacy.sqlite` only in the acceptance folder from `tests/fixtures/legacy_v1.sql` using the SQLite CLI (if installed):

```powershell
sqlite3 'D:/absolute/acceptance/legacy.sqlite' '.read tests/fixtures/legacy_v1.sql'
Get-FileHash -Algorithm SHA256 'D:/absolute/acceptance/legacy.sqlite'
```

Beside that DB create a `photos` directory containing a valid image named `readable.png`, no `missing.png`, and a text file named `unreadable.png`. The fixture should convert three persons (Ada/Babbage/Child), one adoptive parentage, one union, Pioneers group, Invention event, and three event relations with preserved memos/directions. Ada has a BCE birth; Child's malformed raw dates remain read-only and preserved in the candidate UI. Inspect source hash again after conversion. This step requires an available SQLite CLI or a copied existing v1 project with these photo cases; the removed legacy executable is no longer a supported fixture-creation route. Automated tests create temporary fixture DBs using test-only SQL/support but do not replace this manual check.

## Automated and performance gates

Run `./scripts/slint-pre-deletion-gate.ps1`; it fails immediately on any nonzero Cargo exit and never performs deletion. Single-job builds avoid linker memory exhaustion. The controller approved scoping the brief's broad release filter to `--test canvas_performance`: the full debug suite verifies all targets/features, while this release command executes the same named performance fixture and assertions without linking unrelated release integration targets. The deviation changes build breadth, not performance acceptance values. Other gate semantics are retained, with `-j 1` added to compile commands:

```powershell
cargo fmt --all -- --check
cargo clippy -j 1 --all-targets --all-features -- -D warnings
cargo test -j 1 --all-targets --all-features
cargo test --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture
cargo build -j 1 --bin family-tree-creator
```

### Historical pre-cutover preparation command evidence

Date: **2026-10-04**. Tested source revision: base **710e964** plus the frozen Task 7 preparation sources committed together with this checklist on `feat/slint-sqlite-redesign`. Source files stayed unchanged after the About-context fix throughout these final gates; subsequent changes only record evidence in documentation. Obtain the source checkpoint hash from repository history with `git log -1 --format=%H -- ui/main-window.slint`. Earlier superseded runs are not used for this table.

| Command | Exit / automated status | Observed result |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 / PASS | Repository-wide formatting clean |
| `cargo clippy -j 1 --all-targets --all-features -- -D warnings` | 0 / PASS | No warnings; 1m51s |
| `cargo test -j 1 --all-targets --all-features` | 0 / PASS | **284 passed, 0 failed, 3 ignored** (62 library + 222 integration); 12m03s compile |
| `cargo test -j 1 --test presentation_about -- --nocapture` | 0 / PASS | **1 passed**: lifecycle preserves editor; Japanese app About and date qualifier distinct; English both About |
| `cargo test --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture` | 0 / PASS | **1 passed**, 4.12s; scene p95 **0.087 ms**, max **255 nodes / 577 edges**, zero buffered-pan index rebuilds |
| `cargo build -j 1 --bin slint_app` | 0 / PASS | Candidate dev executable builds; 0.34s |
| `cargo test -j 1 --test canvas_render_performance rendered_pan_5000 -- --ignored --nocapture --test-threads=1` | 0 / PASS, approved desktop execution, pan-only | **1 passed**, 26.66s; **45.40 rendered callbacks/sec during pan at fixed zoom 1**; actual **1920×1080**, **456 validated ticks**, no workload failure; max **255 nodes**, 9 reculls, **0 index rebuilds**; zoom FPS not measured |

The full-suite ignored tests are `performance_photo_cold_cache`, `performance_5000`, and `rendered_pan_5000`. Scene and native gates were explicitly run as shown; photo timing was not repeated because the photo implementation is unchanged and its prior release evidence remains in the baseline. Native final-source evidence: pid **28200**, winit/femtovg, NativeOpenGL, dev profile, scale **1**, window **2650×1202**, start/final canvas **1920×1080**, **454 completed render callbacks over ten seconds**, no overlapping Cargo workload. Render intervals n=453 median/p95 **22.075/25.060 ms**; BeforeRendering→AfterRendering n=454 **17.217/19.223 ms**, excluding buffer swap. This confirms the final UI's provisional native workload, not scanout FPS or representative-machine acceptance.

Automated release observations without agreed thresholds: SQLite save/load **1292.307/893.530 ms**; layout/index construction **6.476/5.450 ms**; selection median/p95 **5.590/5.929 ms**; committed drag median/p95 **1.767/2.877 ms**. The gate script parses successfully and never deletes files; the equivalent commands were executed individually above. Its focused release-target deviation is explicitly approved and documented.

The fixed pan workload is 5,000 people / 10,000 relationships, 1920×1080 actual canvas at zoom 1, buffer included, at most 400 published nodes, scene p95 at most 33 ms, no pan index rebuild, and at least 30 rendered callbacks/sec. The ≤400 node bound belongs to this fixed-zoom-1 fixture, not every zoom level: the world-space buffer and visible count change with zoom. [Performance baseline](../performance-baseline.md) records the prior size-qualified **45.20** result and the final UI's fresh **45.40 rendered callbacks/sec during dev pan only on the current provisional host**. The separate same-runner release measurements below add **pan 60.00 PASS** and **zoom 37.45 PASS**, with **dev zoom 16.79 FAIL**, not representative-machine approval or scanout FPS. The user must agree the representative Windows PC and load/save thresholds, then record both pan and zoom performance and perceived selection/drag-start latency there. The fresh native gates check actual final UI geometry; they remain automated provisional-host evidence, separate from manual parity.

When a representative PC is agreed, run these scene and **pan-only** commands alone on its interactive desktop and capture printed actual canvas size/backend/renderer/profile. Neither command measures rendered zoom FPS; use the separate ZP1 release command below:

```powershell
cargo test --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture
cargo test --release -j 1 --test canvas_render_performance rendered_pan_5000 -- --ignored --nocapture --test-threads=1
```

### ZP1 — measured zoom qualification: PENDING

C1/C4 test zoom function and LOD appearance, not the required **≥30 FPS during zoom**. `rendered_pan_5000` changes only pan; the gate script and commands above do not satisfy ZP1. The separate ignored rendering-notification harness **`rendered_zoom_5000` is now implemented and measured**. On the provisional host its **release average FPS passes (37.45)**, while **dev fails (16.79)**. ZP1 acceptance remains **PENDING** until the machine is agreed and qualified; neither automated measurement accepts manual parity.

On the user-agreed Windows machine, run the native zoom harness alone on the interactive desktop with the same deterministic **5,000 people / 10,000 relationships** fixture and an **actual 1920×1080 canvas** (±1 logical pixel, validated after layout, at sampling start/every update/end). Start at the central viewport without offscreen selection. Drive timed Ctrl+wheel-equivalent zoom around canvas center `(960,540)`, retaining the world point under the pointer: on an 8 ms requested timer cadence, sweep logarithmically **0.3 → 3.0 → 0.3 every five seconds**. Invoke the actual control-wheel callback with finite `dx=0`, `control=true`, and `dy=600*ln(next_zoom/current_zoom)`, rather than bypassing zoom behavior. Record observed zoom extrema and crossings of distant `<0.5`, medium `0.5..<1.5`, and near `≥1.5` LOD bands. Scheduling may delay timer ticks; count completed renders, not requested updates.

Warm up for at least one second, then sample a full **ten seconds** of continuous zoom (two complete five-second sweeps) using monotonic start/end timestamps and Slint `AfterRendering` notifications, requesting redraw after each update. Capture completed callback count and actual sample duration; calculate FPS as count / measured seconds, and require **≥30 completed rendered callbacks/sec during the measured zoom workload**. Record frame-interval median/p95, actual canvas size, machine/OS/GPU, backend, renderer/graphics API, build profile, scale, source commit, command/exit, zoom extrema/LOD crossings, max published nodes and scene/index activity. Frame p95 is recorded evidence, not a newly invented threshold; the fixed-zoom-1 ≤400 bound is not an all-zoom assertion. These notifications are the same rendered-FPS proxy used by the pan gate, not display-scanout FPS.

Ready-to-run shipping-profile command (interactive desktop approval required in Codex):

```powershell
cargo test --release -j 1 --test canvas_render_performance rendered_zoom_5000 -- --ignored --nocapture --test-threads=1
```

Source checkpoint: base **`0be5aa1`** plus the frozen harness committed with this evidence; obtain its hash with `git log -1 --format=%H -- tests/canvas_render_performance.rs`. On **2026-10-04**, the command above ran alone with desktop approval and exited **0** (1 passed, **13.47s** whole test): **377 callbacks / 10.065894s = 37.45/sec**, release / winit/femtovg / NativeOpenGL / scale **1**, pid **9816**, window **2650×1202**, actual start/final canvas **1920×1080**, **388 validated ticks**, no workload failure. Frame intervals n=376 median/p95 **17.514/74.979ms**; rendering callback n=377 **15.932/68.093ms**; zoom extrema **0.30000007/2.9935923**, distant/medium/near updates **23/178/186**, **8 LOD crossings**, max **2400 people**, **11 reculls** (warmup plus sample), **0 index rebuilds**. Full machine metadata and profile comparison are in the baseline.

The exact same frozen harness first ran in dev (`cargo test -j 1 --test canvas_render_performance rendered_zoom_5000 -- --ignored --nocapture --test-threads=1`) and exited **1** at the ≥30 FPS assertion: **168 callbacks / 10.007179s = 16.79/sec**, frame p95 **187.874ms**, rendering p95 **128.381ms**, max **2400 people**, no index rebuilds. It self-terminated normally. The release comparison was controller-requested because shipping performance does not require dev-profile 30 FPS. No production optimization was made, and the dev failure is retained rather than relabeled. Frame p95 is evidence without a new pass threshold; passing average release FPS does not promise uniformly smooth frames. Targeted ordinary helpers **4 passed / 2 native ignored**, strict targeted Clippy and scoped formatting passed; controller final-source verification subsequently ran the full suite as recorded below.

Separate same-runner **release pan** regression command above also ran alone with desktop approval and exited **0** (1 passed, **13.32s**): pid **28732**, release / winit/femtovg / NativeOpenGL / scale **1**, window **2650×1202**, start/final actual canvas **1920×1080**, **601 validated ticks**, no workload failure. **600 callbacks / ten seconds = 60.00/sec**, frame intervals n=599 median/p95 **16.537/18.643ms**, rendering callback n=600 **1.710/2.771ms**, max **255** people, **9** reculls, **0** index rebuilds. Both release samples use the same machine and frozen runner, without overlapping Cargo work. These average-FPS passes do not claim ≥30 FPS at every instant; zoom p95/LOD variation remains recorded. Release `slint_app` build exited 0; use the release launch at the start of this checklist for manual acceptance.

Final-source automated verification after the zoom checkpoint **`6aa226a`**, reported by the controller on 2026-10-04 (source stayed frozen; this addition is evidence-only):

| Command | Exit / result |
| --- | --- |
| `cargo test -j 1 --all-targets --all-features` | **0 — 287 passed / 0 failed / 4 ignored** (62 library + 225 integration); harness target 4 ordinary passes / 2 native ignored |
| `cargo clippy -j 1 --all-targets --all-features -- -D warnings` | **0**, 0.49s |
| `cargo fmt --all -- --check` | **0** |
| `cargo build --release -j 1 --bin slint_app` | **0**, 0.45s |

The four ignored measurements are `performance_photo_cold_cache`, `performance_5000`, `rendered_pan_5000`, and `rendered_zoom_5000`. This supersedes only the earlier ordinary/ignored counts, not its recorded test revision or historical native measurements. Separate release pan/zoom passes above remain provisional-host evidence; manual and representative-machine gates are still pending.

Runtime `FAMILY_TREE_FRAME_TELEMETRY=1` only logs rolling 120-callback median/p95 intervals (which may include idle time); it cannot establish this ten-second FPS result. No pan command or rolling interval report may be relabeled a zoom pass. Keep ZP1 **PENDING** until the separate measurement passes on the agreed machine, alongside separate pan qualification and subjective selection/drag checks.

## Distribution and final cutover gates

Application code remains MIT. Slint desktop distribution uses **LicenseRef-Slint-Royalty-free-2.0**, selecting section 2(a) (official AboutSlint reachable from top-level Help/About). Full text, notice sources, package steps, and outstanding transitive-dependency notice verification are in [slint-distribution.md](../slint-distribution.md). Do not mark packaged notices confirmed before inspecting the actual release package and its dependency inventory.

| Gate | Status |
| --- | --- |
| Automated pre-deletion commands | PASS — final command evidence above; focused release variant approved |
| Every manual row F1–S1 | PENDING |
| Representative-PC agreement and performance qualification (pan and measured zoom) | PENDING |
| ZP1 ≥30 FPS zoom measurement harness + agreed-machine execution | PENDING — harness implemented; provisional release **37.45 PASS**, dev **16.79 FAIL**; agreed-machine qualification missing |
| Packaged dependency notices + actual Help/About inspection | PENDING — historical 460-package/859-text candidate is not the new executable/graph; final regeneration, four exact missing texts and manual inspection remain; see [inventory summary](../dependency-notice-inventory.md) |
| Replace entry point/delete obsolete modules/dependencies | IMPLEMENTED at explicit user request; Slint main, no egui/eframe, direct serde_json dev-only |
| Post-deletion fmt/strict Clippy/full suite and dependency checks | Current frozen cutover verification recorded separately below; historical table is not reused |
| Code-cutover commit | Subject to fresh review; does not approve manual acceptance or distribution |

Run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-slint-cutover.ps1` to check real locked Cargo targets/runtime graph and the direct dev-only serde_json declaration. `cargo tree --locked --offline -i egui` and `-i eframe` must report no matching package. `cargo tree --locked --offline -i serde_json` is intentionally not absent: serializer regressions use it as a dev-dependency, and Slint's `i-slint-core-macros` needs it in its host proc-macro dependency graph. No runtime JSON repository or standalone JSON converter remains. Old packages/inventory hashes are historical and must be regenerated from the final release executable/lock before shipping. No automated result or deletion is a manual parity or legal-compliance sign-off.

## Frozen code-cutover verification — 2026-10-04

Source checkpoint: base **1b58690** plus the frozen changes committed as `feat: switch Family Tree Creator to Slint`; locate the exact commit with `git log -1 --format=%H -- src/main.rs`. Source inputs were unchanged across these gates. No GUI was launched. Single-job locked/offline commands used existing cached dependencies, not network resolution.

| Command | Exit / result |
| --- | --- |
| `cargo fmt --all -- --check` | **0**, clean |
| `cargo clippy --locked --offline -j 1 --all-targets --all-features -- -D warnings` | **0**, no warnings, 2m10s |
| `cargo test --locked --offline -j 1 --all-targets --all-features` | **0**, **255 passed / 0 failed / 4 ignored**, 31 target summaries, compile 8m27s |
| `cargo build --locked --offline -j 1` | **0**, default Slint main builds, 2m55s |
| `cargo test --locked --offline --release -j 1 --test canvas_performance performance_5000 -- --ignored --nocapture` | **0**, 1 passed, compile 5m27s, test 4.75s; scene p95 **0.098 ms**, max **255 people / 577 edges**, buffered pan **0 index rebuilds** |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-slint-cutover.ps1` | **0**, **3/3** actual metadata/runtime-graph/dev-only checks (RED 0/3 before cutover) |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-notice-tools.ps1` | **0**, **18/18**; real fixture package contains hashed `family-tree-creator.exe`, not old executable name |
| `cargo tree --locked --offline -i egui`, `-i eframe` | Expected **101** each: package not present |
| `cargo tree --locked --offline -i serde_json` | **0**, root dev dependency and Slint host proc-macro paths, no production JSON repository |

The 32-test reduction from the pre-cutover **287** passes is exactly deleted obsolete-module unit tests: 22 legacy layout, 5 old i18n, 2 old SQLite writer, and 1 each JSON writer/photo texture/tree file service. All **225 integration passes** remain; three integration fixture consumers now use test-only frozen v1 SQL, retaining schema constraints/index checks and real source-preserving conversion regressions. Four ignored tests are photo cold-cache timing, scene performance, native pan and native zoom; only the non-GUI scene gate was explicitly rerun here. Release SQLite save/load **1384.885/957.805 ms**, selection median/p95 **6.452/8.384 ms**, committed drag **2.364/3.759 ms** are observations without agreed I/O/subjective thresholds, not representative-machine acceptance.

Cargo pruned **63** orphan package/version pairs (**696 → 633**, zero additions/version updates); current conservative Windows metadata has **411 packages**, not a collected/approved notice bundle. Cargo.lock SHA256: `E8C1C9A071370A1B552B1916954A3E175808DF2F0522D9BC12A62E0A462439E4`. Root `ui/` Slint sources are unchanged. No fresh production package/notices, native FPS or manual sign-off is inferred from these gates; all outstanding rows/gaps above remain open.

## Workbench rendering evidence — 2026-10-04

The adopted workbench replaces the preceding shell with a unified explorer, graph/timeline switch and tabbed person inspector. `tests/workbench_preview.rs` captures a real native Slint window containing six fixture persons: exact years, missing birth/death, both unknown, date ranges and explicit alive evidence. Native capture passed and the images were visually inspected in [light](../design/2026-10-04-slint-workbench-native.png), [dark](../design/2026-10-04-slint-workbench-native-dark.png) and [compact](../design/2026-10-04-slint-workbench-native-compact.png) modes. The date inputs fit the inspector and action buttons remain visible.

Preferences for these runs were isolated under `target/`; sample databases were not opened. These captures establish rendering for the fixture and current Windows environment. They do not close the existing full manual parity, representative-machine performance or distribution rows. Implementation decisions and final automated results are recorded in the [workbench implementation plan](../superpowers/plans/2026-10-04-cad-timeline-implementation.md).

Final workbench automated gates: `cargo test -j 2 --all-targets --all-features` exited **0**, **271 passed / 0 failed / 5 ignored**, with 37 target summaries. Strict all-target/all-feature Clippy, formatting and the release build exited **0**; the Slint cutover checks passed **3/3**. Native preview passed separately in the three modes above. These results supersede the older shell's automated results for this working checkout while leaving the manual acceptance rows open.
