# 家系図作成ツール - Copilot指示書

## アーキテクチャ概要

このアプリケーションは、インタラクティブな家系図を作成するためのRust + eguiデスクトップアプリケーションです。コードベースは**トレイトベースUIアーキテクチャ**を採用しており、UIコンポーネントは中心的な`App`構造体に実装されたモジュラーなトレイトとして構成されています。

### コア構造

```
src/
├── main.rs              # エントリーポイント、フォント設定（Noto Sans JP）
├── app.rs               # App構造体とすべての状態、eframe::Appの実装
├── core/                # ドメインロジック（UIに依存しない）
│   ├── tree.rs          # データモデル（Person、Family、EventとUUID ID）
│   ├── layout.rs        # ノード配置とグリッドスナップのLayoutEngine
│   └── i18n/            # 国際化（モジュール化）
│       ├── mod.rs       # Language列挙型、Texts構造体、警告システム
│       ├── ja.rs        # 日本語翻訳
│       └── en.rs        # 英語翻訳
└── ui/                  # UIコンポーネント（トレイトベース、Appに依存）
    ├── state.rs         # すべてのUI状態構造体（PersonEditorState、CanvasStateなど）
    ├── *_tab.rs         # タブレンダラー（persons、families、events、settings）
    ├── file_menu.rs     # キーボードショートカット付きファイル操作
    ├── help_menu.rs     # バージョン情報/ライセンスダイアログ
    └── canvas/          # 責務ごとに分割されたキャンバスレンダリング
        ├── renderer.rs  # メインCanvasRendererがすべての描画を統括
        ├── node.rs      # 写真サポート付き人物ノードレンダリング
        ├── edge.rs      # 関係線（親/子/配偶者）
        ├── family_box.rs # 家族グループの色付き背景
        ├── event_node.rs # イベントノードレンダリング
        ├── event_relation.rs # イベント-人物関係線
        ├── node_interaction.rs # ドラッグと複数選択ロジック
        └── pan_zoom.rs  # Ctrl+Wheelによるキャンバスパン/ズーム
```

## 主要パターン

### トレイトベースUIコンポーネント

各UI機能は`App`上のトレイトとして実装されます。例:

```rust
pub trait PersonsTabRenderer {
    fn render_persons_tab(&mut self, ui: &mut egui::Ui);
}

impl PersonsTabRenderer for App {
    fn render_persons_tab(&mut self, ui: &mut egui::Ui) { /* ... */ }
}
```

**新しいUI機能を追加する場合:**
1. `ui/<feature>.rs`でトレイトを定義
2. `App`に実装
3. `ui/mod.rs`経由でエクスポート
4. `app.rs::eframe::App::update()`から呼び出し

### 状態管理

すべてのUI状態は`ui/state.rs`の別々の構造体に格納されます:
- `PersonEditorState` - フォームフィールド、選択された人物
- `FamilyEditorState` - 家族編集状態
- `EventEditorState` - イベント編集状態
- `CanvasState` - ズーム、パン、ドラッグ、グリッド設定、選択されたノード
- `FileState` - ファイルパス、ステータスメッセージ
- `UiState` - 現在のタブ、言語、ダイアログフラグ
- `LogState` - メモリ内ログと`logs/`へのファイル書き込み

**一時的なUI状態を`App`に直接格納しないこと** - 適切な状態構造体にフィールドを追加してください。

### キャンバスレンダリングパイプライン

`canvas/renderer.rs::render_canvas()`は以下の順序で処理を統括します:
1. 全領域を割り当て、ポインタ位置をキャプチャ
2. Ctrl+Wheelズームを処理（0.3-3.0にクランプ）
3. グリッドが有効な場合描画（`LayoutEngine::draw_grid()`経由）
4. レイアウトを計算（`LayoutEngine::compute_layout()`が`Vec<LayoutNode>`を返す）
5. すべてのノードの`screen_rects: HashMap<PersonId, Rect>`を構築
6. **描画順序がz-indexに重要:**
   - 家族の枠（背景）
   - エッジ（親/子/配偶者の線）
   - イベント関係
   - ノード（人物ボックス）
   - イベントノード（前景）
7. 別々のトレイト経由でインタラクション（ノードドラッグ、パン/ズーム）を処理

**変換関数:**
```rust
to_screen(p: Pos2, zoom, pan, origin) -> Pos2  // ワールド → スクリーン
from_screen(p: Pos2, zoom, pan, origin) -> Pos2 // スクリーン → ワールド
```

### データモデル (core/tree.rs)

- `Person` - UUID id、位置(f32, f32)、`Vec<(PersonId, kind)>`経由の関係、オプショナルなphoto_path
- `Family` - 色分けされたグループ、`Vec<PersonId>`経由のメンバー
- `Event` - UUID id、位置、`EventRelationType`(Line/ArrowToPerson/ArrowToEvent)での人物への関係
- `FamilyTree` - Vec<Person>、Vec<Family>、Vec<Event>を持つルート構造体

**シリアライゼーション:** serde経由でJSON。位置データが永続化され、UUIDが安定した参照を保証。

### 国際化

i18nシステムはモジュール化されています（最近リファクタリング済み）:
- `core/i18n/mod.rs` - `Language`列挙型、`Texts::get(key, lang)`ディスパッチャー、警告システムを定義
- `core/i18n/ja.rs` - `pub fn translate(key: &str)`経由の日本語翻訳
- `core/i18n/en.rs` - `pub fn translate(key: &str)`経由の英語翻訳

**翻訳キーを追加する場合:**
1. `ja.rs`と`en.rs`の両方のmatch文に追加
2. `Texts::get("key", app.ui.language)`経由で使用
3. 存在しないキーはキー自体を返し、デバッグビルドで警告をログ

**新しい言語を追加する場合（例：フランス語）:**
1. `pub fn translate(key: &str)`を持つ`core/i18n/fr.rs`を作成
2. `core/i18n/mod.rs`に`mod fr;`を追加
3. `Language`列挙型に`French`バリアントを追加
4. `Texts::get()`に`Language::French => fr::translate(key)`を追加

## 開発ワークフロー

### ビルドと実行
```powershell
cargo run --release       # 最適化ありのプロダクションビルド
cargo check              # コード生成なしの高速構文/型チェック
cargo test               # 40以上のユニットテストを実行（core/tree.rs、core/layout.rs、core/i18n/mod.rs）
```

### デバッグ
- **ログ:** `logs/`ディレクトリに書き込まれ、`LogState`経由でアプリ内で表示可能
- **i18n警告:** 欠落した翻訳キーがstderrに表示（デバッグビルドのみ）
- **キャンバス問題:** `canvas.canvas_rect`、`canvas.canvas_origin`、zoom/pan値を確認

### ファイルフォーマット
- **保存/読込:** ユーザー指定パスでJSON（構造は`examples/sample.json`参照）
- **フォント:** 日本語テキスト用に`fonts/NotoSansJP-Regular.ttf`が必要（`include_bytes!()`で埋め込み）
- **写真:** `Person.photo_path`で絶対/相対パスで参照、`image`クレート経由で読込

### キーボードショートカット (file_menu.rs)
- `Ctrl+N` - 新規ツリー
- `Ctrl+O` - ファイルを開くダイアログ
- `Ctrl+S` - 保存（パスが未設定の場合プロンプト表示）

## よくあるタスク

### 新しい人物フィールドの追加
1. `core/tree.rs`の`Person`構造体にフィールドを追加（後方互換性のため`#[serde(default)]`を使用）
2. `ui/state.rs`の`PersonEditorState`に追加
3. `PersonsTabRenderer::render_persons_tab()`を更新してフィールドを表示/編集
4. `i18n/ja.rs`と`i18n/en.rs`に翻訳キーを追加
5. 表示に影響する場合は`core/layout.rs`の`LayoutNode`計算を更新

### 新しいキャンバスレンダラーの追加
1. `ui/canvas/mod.rs`でトレイトを作成（例：`trait MyFeatureRenderer`）
2. 新しいファイル`ui/canvas/my_feature.rs`で実装
3. `ui/canvas/mod.rs`で`mod my_feature;`経由でエクスポート
4. `canvas/renderer.rs`から適切な順序で呼び出し

### 複数選択ノードのロジック
- 選択は`canvas.selected_nodes: HashSet<PersonId>`に格納
- Ctrl+クリックで選択に追加/削除
- ドラッグで選択されたすべてのノードを一緒に移動（オフセットは`canvas.multi_drag_starts`に格納）
- 詳細は`canvas/node_interaction.rs::handle_node_interactions()`参照

## テストガイドライン

- **ユニットテスト:** `#[cfg(test)]`モジュール内で、`core/`ロジックに焦点（UIテストなし）
- **テストカバレッジ:** データモデル、レイアウト計算、i18nキーの存在
- **統合テストなし:** eguiアプリは簡単な統合テストインフラがない

## 依存関係と制約

- **プラットフォーム:** Windowsが主要ターゲット（他は未テストだが動作する可能性あり）
- **Rustエディション:** 2024
- **eguiバージョン:** 0.33.3（メジャーアップデートで破壊的変更の可能性あり）
- **UUID:** 新しいIDにはv4、serdeが有効でJSON永続化
- **rfd:** ネイティブファイルダイアログ（プラットフォームごとの癖あり）

## 設計判断

- **なぜトレイト?** `app.rs`をスリムに保ち、機能固有のロジックを機能コードの近くに配置
- **なぜ別々の状態構造体?** 明確な所有権、巨大なAppフィールドよりシリアライズ/デバッグが容易
- **なぜUUID?** 保存間で安定した参照、ツリー統合時のID競合なし
- **なぜワールド座標?** パン/ズームが保存された位置を無効化せず、ユーザーの手動レイアウトが永続化
