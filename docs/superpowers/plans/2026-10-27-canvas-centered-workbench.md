# Canvas-centered Workbench Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 家系図を中心に、開閉可能な一覧と右側の編集欄を持つ現代的なSlint画面へ再構成する。

**Architecture:** 既存のコントローラー・編集トランザクション・Sectionを再利用する。表示切り替えは承認されたセクション移動と同期し、一覧開閉は文書から独立したUI状態とする。共通の編集外枠と各フォームを組み合わせる。

**Tech Stack:** Rust / Slint / SQLite、既存依存のみ。

**Spec:** `docs/superpowers/specs/2026-10-27-canvas-centered-workbench-design.md`

## Global Constraints

- 最小1100×640論理px、既定1280×800。右編集欄は320〜340px、一覧は240px。
- 初期表示は家系図・一覧非表示・編集欄表示。
- 用語やモデルは既存に従い、参考アプリの新機能やデータ項目を追加しない。
- 日本語／英語、標準／ダーク／高コントラスト、既存確認・Undo/Redo・保存を維持する。
- `docs/kkz/`、既存のTODO・IDE設定・サンプルの未コミット変更を保護する。
- ユーザーの進行承認に従い、このセッションで実装し、完了時に独立レビューを行う。

## Review Focus

- グループ・イベント編集から年表へ移る際、キャンセル・不正入力で元画面と編集対象を維持する（Task 1）。
- 編集欄を隠した状態で新しい図上対象を選択すると編集欄を再表示する（Task 1）。
- 一覧の開閉で検索・選択・下書き・文書位置が失われない（Task 1）。
- 長い関係・イベント・グループフォームで主要操作が最小高さでも到達可能（Task 2/3の描画検証）。
- 英語や高DPI・高コントラストで操作が隠れず、フォーカスを視認できる（Task 3の描画検証）。

### Task 1: 承認付き表示切り替えと初期状態

**Files:** `ui/main-window.slint`, `src/presentation/controller.rs`, `src/presentation/content_controller.rs`, `src/presentation/workbench.rs`, `src/presentation/canvas/bindings.rs`, `tests/presentation_workbench.rs`。

**Interfaces:** 既存の `navigation-selected(int)` と `selected-section` を維持。`list-visible: bool` と `workbench-view-requested(bool)`（trueは年表）を追加。承認待ちの中央ビューはコントローラーで管理し、取消時に保留を解除する。

- [x] 既存コールバックで検証できる初期家系図表示のテストを追加し、REDを確認する。追加インターフェースのテストで一覧開閉・未適用のグループから年表への取消／破棄・集中表示中の図上選択を検証する。
- [x] `cargo test --locked --offline -j 1 --test presentation_workbench` を実行して失敗理由を確認する。
- [x] 表示の要求・承認・取消の同期を実装し、表示変更が文書を変更しないことを確認する。
- [x] 上記テストと `presentation_controller`, `presentation_groups_events`, `canvas_interaction` を実行し全てPASSとする。

### Task 2: 外枠と編集パネルの再構成

**Files:** `ui/main-window.slint`, `ui/components/workbench-sections.slint`（新規）, `ui/components/relationship-actions.slint`（新規）, `ui/components/{person,group,event,relationship,union}-editor.slint`, `ui/components/status-bar.slint`, `ui/canvas/family-tree-canvas.slint`。

**Interfaces:** Task 1の表示要求をツールバーへ接続。新規 `WorkbenchSections` は `selected-index: int`, `selected(int)` を公開し、承認されたセクションだけを強調。グループ・イベント編集はスクロール本文＋固定フッターへ変更する。

- [x] Task 1の実挙動テストを維持して外枠を構築する。配置だけの変更にソース文字列テストは追加しない。
- [x] 重複タイトル帯を廃止し、主要操作・表示メニュー・家系図／年表切り替え・一覧開閉・設定の入口をまとめる。
- [x] 左一覧を初期非表示にし、右側の4セクション切り替えとグループ／イベントの対象選択を実装する。選択の変更は既存の確認処理へ渡す。
- [x] 各フォームの適用・破棄・削除を固定フッターに整理し、未選択時にも共通フォームを維持する。
- [x] グリッド間隔のラベル、倍率表示、レイヤー操作、設定から戻る操作とログ表示を接続する。
- [x] `cargo test --locked --offline -j 1 --test presentation_workbench --test presentation_groups_events --test workbench_navigation --test presentation_settings --test presentation_about` と通常ビルドがPASSする。

### Task 3: 配色・翻訳・描画・全体検証

**Files:** `src/presentation/controller.rs`（配色）, `ui/globals/app-settings.slint`, `ui/components/themed-button.slint`, `translations/{ja,en}/LC_MESSAGES/family-tree-creator.po`, `tests/workbench_preview.rs`, `README.md`, `README_ja.md`, 設計書／この計画。

**Interfaces:** 既存 `ThemePalette` と `AppSettings` から一貫して配色。プレビューは隔離したAPPDATAとサンプル文書のみ使用し、実ユーザーデータを開かない。

- [x] ライト／ダーク／高コントラストの色と密度を調整し、新しい文言の日英翻訳を追加する。
- [x] 既存プレビューを家系図／一覧／年表／未選択／グループ・イベント・関係／最小サイズ／英語／高コントラストを撮影できるよう更新する。ネイティブ実行が制限される場合は実描画できる代替と限界を記録する。
- [x] 各画像を確認し、見切れ・下部操作・タブや選択状態の不整合を修正する。
- [x] fmt、厳格Clippy、全対象・全機能テスト、通常ビルド、`scripts/test-slint-cutover.ps1` を実行してPASSを確認する。
- [x] スキル指定の独立コードレビューで重要な指摘を確認し、必要な修正と回帰テストを実施する。
- [x] READMEと設計／計画へ結果と残る制限を記録する。コミット・マージ・配布は環境の制約と既存変更の保護に従い、未実施なら明記する。

## Execution ledger

- 2026-10-27: ユーザーが設計を承認し実装を依頼。これを実装開始の承認として扱い、計画に対する重複確認は行わない。
- Ruling: worktree作成は `.git/refs` の権限制限で失敗。スキルのsandbox fallbackに従い現作業ディレクトリで実施し、既存変更を保護する。自動コミットはせず差分を残す。
- Pre-flight: Task 2はTask 1の承認付きビュー要求を使用。Task 3はTask 2の見た目と操作を検証し、依存関係に衝突なし。

- Task 1: complete — startup test RED (timeline default); view transition RED (no pending decision); state/controller/groups/canvas regressions GREEN: 18 passed. Native window scenarios share one test thread because winit only permits one event loop per process.
- Task 2: complete — shell regression selection: 20 passed, 0 failed. Slint compile exposed a responsive-width binding loop; fixed with independent min/preferred/max constraints (320/340/340px).
- Ruling: pending view and toolbar creation requests use variants of the existing content-selection target, rather than a second pending-state field. This keeps Apply/Discard/Cancel atomic with existing editor validation.
- Baseline: all targets/all features 308 passed / 0 failed / 7 ignored.
- Final review: 独立した読み取り専用レビューを実施。Criticalなし、Important 2件、Minor 1件。表示だけの切り替えでの不要な編集確認と、保持された別セクションの下書きに対する追加操作の順序を、実際のコールバックの回帰テストで再現した（両方RED確認済み）。修正後の全体検証を実行中。
- Final review minor: レイヤーメニューを表示／非表示の状態が分かる文言にした。単純なラベル変更のためソース文字列テストは追加しない。
- 描画確認: 初回は標準、ダーク、高コントラスト、年表、未選択、コンパクト、最小サイズのグループ／イベント／関係、最小サイズ＋英語＋一覧の10モードが成功。Windows 150%表示で撮影。最新の外観修正後に再撮影する。
- Review disposition: 既存の種類別下書き保持ルールは今回変更しない。キーボードの一連の手動巡回とネイティブメニューの実操作はスクリーンショットから承認しない。既存のショートカット・フォーカス・確認関連の回帰テストを実行する。ユーザーの無関係な変更は対象外とする。
- 2026-10-28: 最終クライアント領域の10モード撮影が成功。標準・ダーク・最小サイズ英語のPNGを `docs/design/2026-10-27-canvas-workbench*.png` に保存。無効な主要ボタンのラベル色と未選択時の案内位置も確認した。
- 回帰テスト: `presentation_workbench` のネイティブ実行ファイルで表示だけの切り替え、保持された別セクションの下書き、Apply/Discard/Cancelを含むシナリオがGREEN。全体テストでは `canvas_interaction` の旧画面原点 (232,113) を使う入力座標が失敗したため、新しい原点 (0,48) に合わせてテストのポインター位置を更新した。期待する人物の移動量と複数選択の維持は変更していない。
- 実行環境: 全テストの再リンクが長いため、空きメモリ13GB以上と28論理CPUを確認し、並列数を1→2→4へ増やしてキャッシュを使って再開した。IDE側のCargo処理とのロック待ちも発生した。fmtチェックとSlint構成チェック3件は成功。

## 最終結果 — 2026-10-28

実装完了。2026-10-28のユーザー依頼により、画面再設計のコード・テスト・翻訳・説明資料・プレビュー画像の28ファイルをコミット対象とする。マージ・公開・配布は実施していない。ユーザーの既存の変更、IDE設定、サンプルデータと `docs/kkz/` はコミット対象に含めず保持する。

| 確認 | 結果 |
| --- | --- |
| `cargo test --locked --offline -j 4 --all-targets --all-features --no-fail-fast` | exit 0、308 passed / 0 failed / 7 ignored、43結果行。レビューの2件と新しい原点での実ポインター移動を含む |
| Clippyの既存警告の修正後 `cargo test --locked --offline -j 4 --lib --test vertical_person_nodes` | exit 0、46 passed / 0 failed / 1 ignored（ライブラリ39＋縦書き統合7） |
| `cargo clippy --locked --offline -j 4 --all-targets --all-features -- -D warnings` | exit 0、1m12s、警告なし |
| `cargo build --locked --offline -j 4` | exit 0、1m58s、`target/debug/family-tree-creator.exe` を更新 |
| `cargo fmt --all -- --check` | exit 0 |
| Slint構成チェック | 3 passed / 0 failed |
| Native preview | 10モード成功。全体テスト用の最新実行ファイルで標準・最小英語一覧・ダーク・高コントラスト・未選択の5モードも再撮影成功 |
| 変更ファイルの `git diff --check` | exit 0。WindowsのCRLF変換通知のみ |

全体テスト成功後、厳格Clippyで既存の `vertical_name.rs` の `manual_clamp` 警告を確認した。行数計算を `len.min(12).max(4)` から `len.clamp(4, 12)` に変更し、ライブラリ・縦書き統合の46件で再確認した。固定の上下限に対して計算結果は同じ。最後のこの1行に対して全43対象の再リンクは繰り返さず、上表の関連テスト、全対象Clippy、通常ビルドで検証した。

`tests/message_dialog.rs` には全体rustfmtによるインポート順と式の改行の整形だけが含まれる。動作やアサーションは変更していない。レビュー指摘の未対応項目はなし。ネイティブメニューの実操作やキーボードの一連の手動巡回、既存の配布承認などは、これらの自動検証・クライアント領域画像から完了としない。
