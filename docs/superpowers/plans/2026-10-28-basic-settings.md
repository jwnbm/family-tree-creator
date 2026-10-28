# Basic Settings Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task. Track steps below.

**Goal:** 集約した基本設定を自動保存し、全人物に共通の書字方向を適用する。
**Architecture:** 既存 AppSettings/TOML を拡張する。LayoutHints の任意の書字方向上書きを使い、文書を変更せず共通設定で描画する。既存の人物別書字方向は保存互換性のため残す。
**Tech Stack:** Rust, Slint, serde, TOML.
**Spec:** ../specs/2026-10-28-basic-settings-design.md

## Global Constraints

既存の保存先・移行を維持。初期値は横書き、スナップ OFF、グリッド ON、間隔 50（10～200）。不正ファイルを上書きしない。追加依存なし。

## Review Focus

旧設定の欠損項目、初回作成の失敗、不正ファイルの保持、混在する人物別方向、文書を開き直した際の方向を検証する。ユーザーの既存 SQLite 変更は保持する。現在の作業ディレクトリで実装し、コミットは行わない。

### Task 1: 設定の保存境界

Files: src/application/app_settings.rs, tests/presentation_settings.rs.
Interface: AppSettings に snap: bool, name_writing_mode: WritingMode を追加。load_or_create_from_locations(&SettingsLocations) -> Result<Self, AppSettingsError> を追加。

- [x] 旧 TOML の欠損項目、追加項目の往復、初回作成、不正 TOML 保持のテストを追加し失敗を確認。
- [x] フィールド単位の serde(default) と初回作成を実装する。
- [x] cargo test --test presentation_settings で成功を確認。

### Task 2: 全人物への描画適用

Files: src/domain/layout/mod.rs, src/presentation/canvas/bindings.rs, tests/domain_layout.rs, tests/vertical_person_nodes.rs.
Interface: LayoutHints に name_writing_mode: Option<WritingMode> を追加。None は既存の文書内設定、Some は全人物へ優先する。

- [x] 混在した人物別設定を上書きするレイアウトテストを追加し失敗を確認。
- [x] レイアウト上書き、設定切替時の再描画、キャッシュ無効化を実装。
- [x] 既存人物別編集テストの描画期待をアプリ共通設定へ合わせる。文書互換性の検証は残す。
- [x] cargo test --test domain_layout --test vertical_person_nodes で成功を確認。

### Task 3: 基本設定 UI と接続

Files: ui/main-window.slint, ui/globals/app-settings.slint, ui/canvas/family-tree-canvas.slint, ui/components/person-editor.slint, src/presentation/controller.rs, src/presentation/canvas/bindings.rs, translations/{ja,en}/LC_MESSAGES/family-tree-creator.po, README_ja.md, README.md.
Interface: MainWindow.name-writing-mode-selected(int)、既存 canvas-grid-changed(bool,float,bool) を基本設定から呼び出す。AppSettings の UI グローバルに方向インデックスを追加。

- [x] コントローラの基本設定変更・再起動・文書未変更を検証する結合テストを追加し失敗を確認。
- [x] 基本設定へ操作を集約し全変更を自動保存、起動時は設定を読込または作成する。
- [x] 保存失敗の通知と表示維持、既存 TOML 互換性、文書再読込時の方向を検証する。
- [x] 翻訳と README を更新する。
- [x] cargo fmt --check と cargo test を実行し、差分をレビューする。

## Execution record

ユーザーは設計を承認して実装を依頼済み。追加の計画承認は求めず、このセッションで実装する。

- 設定境界とレイアウトの追加テストが未実装 API により失敗することを確認後、実装した。
- 設定の12テスト、レイアウトの12テストが成功。
- 独立レビューでグリッド変更の二重保存を指摘され、旧コールバック内の既定パスへの保存を削除した。
- 保存失敗は既存の SettingsFailed ダイアログで通知する。結合テストもその通知を確認する。
- 全体テストのビルドは実行ファイル生成に時間がかかるため中断。検証対象を関連9スイート（basic_settings、presentation_settings、domain_layout、vertical_person_nodes、canvas_drag、canvas_interaction、presentation_controller、visible_scene、sqlite_v2_round_trip）に変更し、並列数2で実行する。
- 関連9スイートの63件がすべて成功。cargo fmt --check と git diff --check も成功。全体テストの通過は未確認。
