# Document Undo / Redo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 文書編集を操作単位で戻す・やり直す機能を追加し、保存状態・下書き・画面を整合させる。

**Architecture:** アプリケーション層に上限付きスナップショット履歴を置き、`DocumentSession` が編集確定・保存・文書置換を区別する。プレゼンテーション層に履歴操作と専用の確認状態を置き、既存の下書き候補生成とモデル同期を必要な範囲で共有する。SQLite の形式は変更しない。

**Tech Stack:** Rust、Slint 1.18、既存の SQLite repository、Rust integration tests、Windows。

**Spec:** `docs/superpowers/specs/2026-10-05-document-undo-redo-design.md`

## Global Constraints

- 初期上限は100操作とし、上限を超えたら最古の操作を捨てる。
- 履歴はアプリケーション層で保持し、SQLite に保存しない。再起動後は履歴が空になる。DB のスキーマ変更は不要。
- 保存・名前を付けて保存は履歴を維持する。パス自体は履歴対象にしない。
- 文書が変わった場合は `revision` を単調増加させる。過去の revision 番号を復元しない。
- 文書 Undo は Ctrl+Z、Redo は Ctrl+Y とする。入力欄では文字編集用のキー処理を優先する。
- 新規・開くの成功時は履歴を空にし、新たな基準を設定する。
- 最終的に文書内容が変わらない操作は履歴に追加せず、Redo も失わせない。
- 既存のユーザー変更を上書き・取り消し・今回のコミットに混入させない。既存 SQLite を試験用に書き換えない。

## Review Focus

1. 保存点が古い履歴の削除や履歴分岐で到達不能になっても、実際の文書内容に基づいて未保存を判定する（Task 1）。
2. 保存する下書きに新規人物・グループ・イベントが含まれても、生成 UUID を再生成せず候補をそのまま確定する（Task 2）。
3. 警告確認中に revision が変わった場合、古い候補を反映しない（Task 3）。
4. 復元後に選択対象が消えた場合、フォーム・複数選択・年表に古い UUID を残さない（Task 3）。
5. 入力欄に文字を戻せる履歴がない場合も、Ctrl+Z / Ctrl+Y が文書操作に漏れない（Task 4）。

## File Structure

| ファイル | 責務 |
| --- | --- |
| 新規 `src/application/document_history.rs` | 上限100の過去・未来スナップショットと保存済み基準 |
| 変更 `src/application/mod.rs`, `document_session.rs` | 履歴確定、Undo / Redo、保存と置換の区別 |
| 新規 `src/presentation/draft_candidate.rs` | 既存 `prepare_file` を移して保存と履歴確認が共有する候補生成 |
| 新規 `src/presentation/history_controller.rs` | 履歴要求、下書き確認、警告確認、UI 状態同期 |
| 変更 `src/presentation/mod.rs`, `controller.rs`, `file_actions.rs` | モジュール登録、状態と binding、保存候補の反映 |
| 変更 `people_controller.rs`, `content_controller.rs`, `relationship_editor.rs` | 確定・復元後の履歴状態同期、フォーム再読込 |
| 変更 `src/presentation/canvas/bindings.rs`, `interaction.rs` | ドラッグ中の操作防止、復元後の選択整合 |
| 新規 `ui/globals/history-ui.slint` | メニュー状態と確認・警告用プロパティ／callback |
| 変更 `ui/main-window.slint`, 必要な入力コンポーネント | 編集メニュー、確認表示、入力フォーカスを尊重するキー処理 |
| 変更 `translations/{ja,en}/LC_MESSAGES/family-tree-creator.po` | 日英の操作名・確認文 |
| 新規 `tests/document_history.rs`, `tests/presentation_history.rs` | 履歴とコントローラーの回帰検証 |
| 変更 `tests/document_session.rs`, `tests/presentation_file_actions.rs`, `tests/canvas_drag.rs` | 既存フローとの連携検証 |
| 変更 `README.md`, `README_ja.md` | 操作方法と履歴の寿命 |

## Task 1: 履歴とセッションの操作単位

**Files:** `src/application/document_history.rs`, `src/application/mod.rs`, `src/application/document_session.rs`, `tests/document_history.rs`, `tests/document_session.rs`。

**Interfaces:**
- 内部 `DocumentHistory::new(saved: TreeDocument) -> Self`。
- 内部 `record(&mut self, before: &TreeDocument, after: &TreeDocument) -> bool`、`undo(&mut self, current: &TreeDocument) -> Option<TreeDocument>`、`redo(&mut self, current: &TreeDocument) -> Option<TreeDocument>`。
- 内部 `mark_saved(&mut self, document: &TreeDocument)`、`is_dirty(&self, current: &TreeDocument) -> bool`、`can_undo(&self) -> bool`、`can_redo(&self) -> bool`。
- 公開 `DocumentSession::{can_undo, can_redo}(&self) -> bool`、`DocumentSession::{undo, redo}(&mut self) -> bool`。
- crate 内部 `DocumentSession::commit_candidate(&mut self, document: TreeDocument) -> bool`。文書が変われば1操作として履歴を記録し revision を増やす。無変更なら false。

- [x] **Step 1: 失敗するテストを書く。** 既存 fake repository を利用し、`undo_redo_restores_document_and_ids` は追加→Undo→空文書→Redo→同じ UUID を検証。`transaction_is_one_history_entry` は2人物追加を1回で戻せることを検証。`failed_and_noop_edits_preserve_redo` は失敗した変更と同じ draft の再適用後も Redo 可能、revision 不変を検証する。

```rust
#[test]
fn undo_redo_restores_document_and_ids() {
    let mut session = DocumentSession::new(FakeRepository::default());
    let id = session.apply(add_person("神・人物")).unwrap().created[0];
    let expected = session.document().clone();
    let revision = session.revision();
    assert!(session.undo());
    assert_eq!(session.document(), &TreeDocument::default());
    assert!(!session.is_dirty());
    assert!(session.revision() > revision);
    assert!(session.redo());
    assert_eq!(session.document(), &expected);
    assert!(session.document().persons.contains_key(&id));
}
```
- [x] **Step 2: 失敗を確認する。** `cargo test -j 1 --test document_session`。新規 API 不在によるコンパイル失敗を確認する。
- [x] **Step 3: 履歴モジュールとセッション API を実装する。** 過去は `VecDeque<TreeDocument>`、未来は `Vec<TreeDocument>`。record は実変更の場合だけ過去へ before を追加して未来を空にし、100超の最古を削除する。Undo / Redo は current を反対側に移す。保存済み文書を別に保持し、dirty bool に代えて内容比較する。`apply` / `transact` の成功後は `commit_candidate` を通す。
- [x] **Step 4: 保存点・分岐・上限を検証する。** `saved_baseline_survives_eviction_and_branching` は保存後101操作を行い、Undo は100回まで、基準と異なる文書は dirty であることを検証。`same_content_via_new_branch_is_clean` は名前の編集を別経路で元に戻して clean を検証する。削除復元は親子・Union・グループ・イベント参加・写真を含む文書全体の等価比較を行う。
- [x] **Step 5: 関連テストを通す。** `cargo test -j 1 --test document_history --test document_session --test canvas_drag`。全件成功を確認し、ドラッグの確定1回が1履歴、キャンセルは0履歴というテストも追加する。
- [x] **Step 6: このタスクのファイルだけコミットする。** `feat: add bounded document undo and redo history`。

## Task 2: 保存と文書置換を区別する

**Files:** `src/application/document_session.rs`, `src/presentation/draft_candidate.rs`, `src/presentation/file_actions.rs`, `src/presentation/relationship_editor/bindings.rs`, `src/presentation/mod.rs`, `tests/document_session.rs`, `tests/presentation_file_actions.rs`。

**Interfaces:**
- crate 内部 `DocumentSession::publish_saved(&mut self, document: TreeDocument, path: PathBuf)`。候補を1操作として確定後、保存済み基準とパスを更新する。
- 既存 `DocumentSession::publish` は新規・開く用に限定し、履歴をリセットする。直接の `save` / `save_as` は成功時だけ基準を更新する。
- presentation 内部 `PreparedDrafts { document: TreeDocument, person: Option<Uuid>, group: Option<Uuid>, event: Option<Uuid>, warnings: Vec<RelationshipErrorCode> }`。
- presentation 内部 `AppController::prepare_drafts(&self, collect_warnings: bool) -> Result<PreparedDrafts, String>`。保存は false、履歴の下書き適用は true を渡す。候補の新しい Error はどちらも拒否し、Warning は false なら既存どおり明示的な関係確認を要求、true なら warnings に収集する。
- presentation 内部 `stage_relationships_for_review(&self, document: &TreeDocument) -> Result<(TreeDocument, Vec<RelationshipErrorCode>), String>`。既存 `stage_relationships` はこの処理を使い、新しい警告がある場合に拒否する互換 wrapper として残す。

- [x] **Step 1: 失敗する連携テストを書く。** `save_preserves_undo_and_clean_marker`、`save_as_does_not_undo_path`、`failed_save_preserves_history_and_drafts`、`opening_and_new_reset_history` を既存の fake repository / dialogs で検証する。
- [x] **Step 2: 失敗を確認する。** `cargo test -j 1 --test document_session --test presentation_file_actions`。現在の保存反映が履歴と保存点を正しく扱わないことを確認する。
- [x] **Step 3: 候補生成を共有化する。** `prepare_file` の処理順を保持し、`draft_candidate.rs` に `prepare_drafts` と構造体を移す。`relationship_editor/bindings.rs` の関係候補生成を `stage_relationships_for_review` に抽出し、Error と Warning を分ける。保存は false を渡して従来の警告拒否を維持する。候補をコマンドで再生成しない。
- [x] **Step 4: 保存の反映を変更する。** repository 成功後だけ `publish_saved` を呼ぶ。新規・開くは履歴をリセットする `publish` を使う。pending Open の保存候補更新と、失敗時にライブ状態を保持する既存の保証を維持する。
- [x] **Step 5: UUID と原子性のテストを追加・実行する。** `saved_new_drafts_redo_with_original_ids` は保存で生成された UUID、Undo、Redo、保存済み基準の等価性を検証する。保存中の repository inspect で文書・履歴が未反映であることも確認する。`cargo test -j 1 --test document_session --test presentation_file_actions --test presentation_file_review --test presentation_file_diagnostics` を通す。
- [x] **Step 6: このタスクのファイルだけコミットする。** `feat: preserve document history across saves`。

## Task 3: コントローラー、下書き確認、復元後の同期

**Files:** `src/presentation/history_controller.rs`, `controller.rs`, `mod.rs`, `draft_candidate.rs`, `file_actions.rs`, `people_controller.rs`, `content_controller.rs`, `relationship_editor.rs`, `relationship_editor/bindings.rs`, `canvas/bindings.rs`, `canvas/interaction.rs`, `tests/presentation_history.rs`。

**Interfaces:**
- 公開 `HistoryAction { Undo, Redo }`、`HistoryOutcome { Applied, Unavailable, DraftConfirmation, WarningConfirmation, Blocked }`。
- 公開 `AppController::request_history(&self, action: HistoryAction) -> Result<HistoryOutcome, String>`。
- 公開 `AppController::resolve_history(&self, decision: SelectionDecision) -> Result<HistoryOutcome, String>`。
- 公開 `AppController::resolve_history_warning(&self, accept: bool) -> Result<HistoryOutcome, String>`。
- 公開 `AppController::{can_undo, can_redo}(&self) -> bool`。
- 内部 `HistoryState` は action、要求時 revision、下書き確認段階、必要なら `PreparedDrafts` と `Vec<RelationshipErrorCode>` を保持する。
- 内部 `sync_history(&self)`、`reconcile_history_models(&self)`、`history_pending(&self) -> bool`。

- [x] **Step 1: 失敗するコントローラーテストを書く。** 既存テストと同じ方式の fake repository を使い、`undo_deletion_reconciles_every_model`、`draft_cancel_preserves_everything`、`draft_discard_then_undo`、`draft_apply_then_undo_is_atomic` を検証する。人物・関係・グループ・イベントの下書きをまとめて1操作にする。
- [x] **Step 2: 失敗を確認する。** `cargo test -j 1 --test presentation_history`。公開 API 不在による失敗を確認する。
- [x] **Step 3: 確認状態と候補の確定を実装する。** 下書きがなければ履歴を移動。下書きがあれば適用・破棄・キャンセルの確認へ進む。適用は `prepare_drafts(true)` の候補を使う。Error は反映せず表示、warnings は既存と同じラベルで確認する。確認成功後、要求時 revision の一致を検査し、候補を `commit_candidate` で一度だけ確定してから履歴を移動する。警告キャンセルは下書きを残して要求を取り消す。
- [x] **Step 4: 既存確認との排他を実装する。** ファイル・削除・選択・関係警告・コンテンツ確認またはドラッグが進行中なら Blocked。履歴確認中はそれらの新しい要求を止める。ファイル操作の busy と about 表示も UI 側で操作を止める。
- [x] **Step 5: 復元後の同期を実装する。** `reconcile_file_models` の一覧同期を共有し、存続するフォームを読み直し、消えた対象と複数選択は除去する。キャンバス revision を更新して年表も再生成する。ズーム、パン、検索、テーマを維持する。確定系 UI の同期経路に `sync_history` を追加して、全種類の変更後に menu 状態を更新する。
- [x] **Step 6: 警告と選択の回帰テストを追加する。** `stale_warning_never_publishes_candidate` は警告候補作成後の revision 不一致を検証。`undo_removes_missing_selection_without_resetting_view` は消えた UUID のフォーム・複数選択解除と表示位置維持を検証。`apply_drafts_invalidates_redo`、`invalid_drafts_and_warning_cancel_preserve_history`、`pending_dialog_or_drag_blocks_history` も検証する。
- [x] **Step 7: 関連テストを通す。** `cargo test -j 1 --test presentation_history --test presentation_people --test presentation_relationships --test presentation_groups_events --test canvas_interaction --test canvas_drag --test workbench_navigation --test person_timeline`。
- [x] **Step 8: このタスクのファイルだけコミットする。** `feat: coordinate history with drafts and selection`。

## Task 4: 編集メニュー、キー操作、説明と最終検証

**Files:** `ui/globals/history-ui.slint`, `ui/main-window.slint`, `ui/components/labeled-input.slint`, 必要な TextEdit / LineEdit 使用箇所、`src/presentation/history_controller.rs`, `controller.rs`, `mod.rs`, 翻訳2ファイル、`tests/presentation_history.rs`, `README.md`, `README_ja.md`。

**Interfaces:**
- Slint global `HistoryUi`: bool `can-undo`, `can-redo`, `blocked`, `confirmation`, `warning-confirmation`; string `error-message`; warnings model は `RelationshipErrorCode`。
- callbacks `requested(int)` (0 Undo / 1 Redo)、`resolved(int)` (0 Apply / 1 Discard / 2 Cancel)、`warning-resolved(bool)`。
- Rust binding `bind_history(&self, window: &MainWindow)` と Task 3 の `sync_history` を接続する。

- [x] **Step 1: UI 状態テストを追加する。** bound window で履歴ゼロの無効状態、編集・Undo・Redo・保存後の有効状態、確認 callback による原子性を検証する。既存 UI テストの Slint testing backend を使う。
- [x] **Step 2: 失敗を確認する。** `cargo test -j 1 --test presentation_history`。新規 global / callback 不在を確認する。
- [x] **Step 3: メニューと確認表示を実装する。** 編集メニューに日英の Undo / Redo を追加し、HistoryUi に従って有効化する。下書き確認は適用・破棄・キャンセル、警告確認は続行・キャンセル。既存関係警告と同じ `RelationshipUi.message` の表示を使う。ファイルの未保存確認とは別状態にする。
- [x] **Step 4: キー操作を実装する。** Ctrl+Z / Ctrl+Y を入力コンポーネントの処理後に扱う。入力フォーカス中は文書操作を明示的に抑制し、文字 Undo が利用不能な場合も文書へ漏らさない。ネイティブメニューの shortcut で入力を横取りしない。共通入力 wrapper と直接の TextEdit 使用箇所を確認し、必要なフォーカス情報を共通 global で集約する。
- [ ] **Step 5: キーの回帰テストと手動確認を行う。** フォーカスなしの Ctrl+Z / Ctrl+Y、文字編集可能な入力、文字履歴がない入力、複数の入力間のフォーカス移動、確認中を検証する。自動 key delivery で OS 固有動作を確認できない場合は Windows 実画面で検証し、未実施なら記録して完了扱いにしない。
- [x] **Step 6: README の日英説明を更新する。** 100操作、再起動で履歴が消えること、保存後も履歴が残ること、パス・ビュー設定は対象外、確認時の適用 Undo の意味を説明する。手動検証結果は実施した内容だけ記録する。
- [x] **Step 7: 最終チェックを実行する。** `cargo fmt --all -- --check`、`cargo clippy -j 1 --all-targets --all-features -- -D warnings`、`cargo test -j 1 --all-targets --all-features`、`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-slint-cutover.ps1`。実行環境や依存関係で実行できないチェックは理由と未検証範囲を報告する。
- [x] **Step 8: 差分を仕様と照合し、このタスクのファイルだけコミットする。** `feat: expose document undo and redo in the workbench`。全段階の成果と、後続7項目が未実装であることを報告する。

## Execution Handoff

この計画は仕様書を読み直して、全要件のタスクへの割当、API と型の一貫性、Review Focus のテストへの割当を確認した。実装方法は、このセッションで同じ担当が順に実装する Native を推奨する。4タスクが候補文書・保存状態・確認状態の共通インターフェースに依存するため、同じ文脈で順に進める利点が大きい。

計画レビューと実行方法の選択が済んだら、Native は `superpowers:executing-plans`、分担方式は `superpowers:subagent-driven-development` に移る。実装前に `using-git-worktrees` に従って隔離環境を確認する。ユーザーの既存変更は持ち越し・コミットせず、必要な試験データは隔離して用意する。

## 実行記録

- 作業ブランチ: `feat/document-undo-redo`（基点 `8638be9`、`main`）。
- Task 1–4 の実装を一つの機能としてまとめた。履歴 API、保存候補の共有、下書き確認、警告確認、一覧・選択・編集フォームの同期、編集メニュー、キー処理、日英 README と翻訳を追加した。
- 最初の関連検証: document_session 20件、canvas_drag 5件、history_keyboard 1件、presentation_file_actions 19件、presentation_history 7件に成功。
- 独立レビューで確認ダイアログのキー漏れと、適用後に Redo できなくなった際の一覧更新漏れを発見。両方を失敗する回帰テストで再現して修正した。存続する関係フォームの復元と保存済み新規人物の UUID 維持も追加検証した。
- 修正後の関連検証: canvas_drag 5件、document_history 1件、history_keyboard 1件、presentation_history 8件に成功。さらに不正な下書き、ファイル確認中の操作遮断、保存失敗時の両方向履歴維持を全体テストに追加した。
- Windows 上の Slint コンポーネントへ WindowEvent を送る自動検証を実施した。実際の OS キー入力と画面の目視確認は未実施であり、手動受け入れ条件は完了扱いにしない。

実行上の調整:

1. worktree 作成がサンドボックスで拒否されたため、skill の代替手順で現在のフォルダーに機能ブランチを作った。個別ステージで既存ユーザー変更を保護する。誤ると変更が混入するリスクがある。
2. Unix 用の作業管理スクリプトに代えて PowerShell の専用台帳とログを使った。管理手順の差異が残る。
3. 関係の候補生成は文書を返し、候補全体の警告差分を共有処理で確認する。警告の抽出差は回帰検証で確認した。
4. 中間の未完成インターフェースを分割コミットせず、検証済みの機能としてまとめてコミットする。中間段階への個別ロールバックはできない。
5. TextEdit は公開 undo/redo 関数がないため、Slint の入力処理によるイベント消費を使う。空の文字履歴も自動キー検証した。Slint 更新時は再確認が必要。
6. 存続する関係フォームの消失は操作への影響があるため修正対象とした。追加の復元アサーションは成功を確認したが、そのアサーション単独の失敗は記録していない。
7. 作業中にユーザーが rust-toolchain.toml のコンポーネントを変更したため、検証は `cargo +1.92.0` を使った。ユーザー変更はコミットに含めず、新たなコンポーネントの同期は検証していない。

後続7項目（出典・異伝、任意関係、別名・同一性、絞り込み、エクスポート、配置支援、年代情報）は今回の実装範囲に含まない。

最終検証:

- `cargo +1.92.0 fmt --all -- --check`: 成功。
- `cargo +1.92.0 clippy -j 1 --all-targets --all-features -- -D warnings`: 成功（追加テスト後も再実行）。
- `cargo +1.92.0 test -j 1 --all-targets --all-features`: 292件成功、0件失敗、5件 ignored。ignored は機種依存の性能測定4件とネイティブ画面キャプチャ1件。
- `scripts/test-slint-cutover.ps1`: 3件成功。
- 最終差分レビュー: 確認中のキー漏れ、一覧更新漏れ、存続する関係フォームの復元を修正済み。保留した軽微な指摘はない。
- 手動受け入れ確認だけを未チェックとして残す。中間コミットの手順は、記録した調整に従い今回の機能コミットへ統合した。
