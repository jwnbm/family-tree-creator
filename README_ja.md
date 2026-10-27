# 家系図クリエイター

Rust / Slint による家系図・歴史的関係の編集用デスクトップアプリです。現在の受け入れ対象は Windows です。他の OS は未検証です。

[English](README.md)

## 起動

Rust 1.92 以上と Cargo が必要です。リポジトリのルートから実行します。

```powershell
cargo run --release -j 1
```

唯一の対応エントリーポイントは `src/main.rs`、Windows 実行ファイルは `target/release/family-tree-creator.exe` です。2026-10-04 の明示的な依頼により旧 eframe / egui UI と実行時 JSON リポジトリを削除しました。ただし、これは**手動受け入れ・配布承認ではありません**。27 項目の手動確認、代表 PC の性能・入出力基準、About 表示・ネイティブ実行環境・配布ライセンス確認は未承認です。[受け入れチェックリスト](docs/acceptance/slint-parity-checklist.md)を参照してください。

## プロジェクトの編集と保存

人物画面は左の検索・世代・並び順、中央の家系図／人物年表、右の基本情報／関係／表示タブで構成します。年表は横軸が年、縦軸が人物です。「全期間」で年の範囲を合わせ、注目年のスライダーと人物のクリックで詳細を確認できます。紀元前の入力は `0`＝前1年、`-1`＝前2年です。

確定区間は実線、推定区間は斜線、片側不詳は短い記号的な斜線、両側不詳は棒を描かず表示します。「頃」に任意の誤差年数は加えません。存命確認年は任意の入力で、没年不詳だけでは存命と判定しません。年軸は原資料の暦表記で、暦変換や厳密な年齢計算は行いません。

上部でコンパクト表示・ダークテーマ・集中表示・操作ログを切り替えます。左下のレイヤーは図形の表示とクリック対象を一緒に切り替えます。人物の編集はタブ下部の適用／破棄で確定します。家系図／人物年表の切り替えや検索は文書を変更しません。

基本フォームと共通操作は表示を維持し、未選択時や確認待ちには無効化します。タブの内容、カスタム関係名、期間の終了日、グループ色など、特定機能に付随するUIは必要に応じて表示を切り替えます。

編集メニューの「元に戻す」（Ctrl+Z）／「やり直す」（Ctrl+Y）で、直近100操作まで文書編集を戻せます。人物・関係・グループ・イベント・写真・配置が対象で、複数人物のドラッグや関連情報を伴う削除は1操作です。入力欄では文字の Undo / Redo が優先されます。未適用の編集がある場合は適用／破棄／キャンセルを選び、適用後の Undo は今適用した編集を戻します。

保存後も履歴を保持し、保存した文書と同じ内容に戻ると未保存表示を解除します。保存先・検索・テーマ・ズーム等は履歴に含みません。Undo 後に新しい変更を確定すると Redo は消えます。新規作成・ファイルを開く・アプリの再起動で履歴をリセットし、履歴自体は SQLite に保存しません。

人物の「表示」タブで「氏名の書字方向」を横書き／縦書きから選び、「適用」で確定します。縦書きは上から下、最大12文字×2列を右から左へ表示し、長い氏名は末尾を省略します。英数字は1文字ずつ正立し、生没年月日は下部に横書きで表示します。写真付きでは写真を左、氏名を右に配置し、写真の長辺を最大250に収めます。文字方向の変更は左上座標を維持し、保存・Undo/Redoの対象になります。

書字方向の保存に伴い SQLite のスキーマは `user_version=5` です。既存の v2 プロジェクトは開く際にバックアップを作成して更新し、全人物を横書きとして読み込みます。更新後のファイルはスキーマ 4 までの旧アプリでは開けません。

ファイルメニューから新規作成し、人物の編集内容を適用します。親子関係・Union、表示グループ、イベントを編集できます。イベントと人物の線は両方向の矢印または矢印なしを指定できます。人物・イベントのドラッグ、Ctrl+クリックによる複数選択、Ctrl+ホイールによるズーム、Fit / ダブルクリックによる全体表示に対応します。設定には日英切り替え、標準・高コントラストテーマ、グリッド表示・サイズがあります。Snap はセッション中のみ有効です。写真は元のパスへの依存ではなくプロジェクト内のメディアとして保存します。

保存・名前を付けて保存は SQLite v2 (`.sqlite`) 形式です。新規・開く・保存・名前を付けて保存のショートカットは Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S です。未適用の編集には適用・破棄・キャンセルの確認があります。実データの唯一のコピーで受け入れテストしないでください。

旧 SQLite v1 を開くと、元データを保持した**別ファイル**への SQLite v2 変換を選択できます。欠損・破損写真や旧日付の問題は警告として報告します。JSON（旧 `examples/sample.json` を含む）は実行時の読込・保存に**非対応**で、単独の JSON 変換ツールも配布しません。旧シリアライズ互換型と JSON 回帰テストは残しますが、旧 JSON リポジトリは残しません。

Windows の設定は `%APPDATA%\FamilyTreeCreator\settings.toml`、フォールバックは `.family-tree-creator/settings.toml` です。言語・テーマ・グリッドの設定を保持します。正確な各項目・日付・編集・キャンセル・再起動の手順と設定の隔離方法はチェックリストを参照してください。

## 構成と依存関係

`src/main.rs` が Slint を起動し、`presentation::AppController` を `DocumentSession` と `sqlite_v2::SqliteDocumentRepository` に接続します。`ui/` は Slint 定義、`src/presentation/` は表示・コマンド連携、`src/domain/` はグラフ・日付・コマンド規則、`src/application/` はセッション・設定です。`src/core/tree.rs` と `domain::legacy` は読み取り専用の旧 DB 変換用互換型として保持します。旧 UI ではありません。

Slint / slint-build 1.18、rusqlite / rusqlite_migration、petgraph、rstar、image、rfd、chrono、uuid、serde / TOML、tracing を使用します。直接の serde_json はシリアライズ回帰テスト用の dev-dependency のみです。ビルドツールの推移的 JSON 依存は Cargo のグラフで別途確認します。

```powershell
cargo fmt --all -- --check
cargo clippy -j 1 --all-targets --all-features -- -D warnings
cargo test -j 1 --all-targets --all-features
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-slint-cutover.ps1
```

## スクリーンショット

現在の画面は [HTML の採用案](docs/design/2026-10-04-cad-workbench.html)に基づく Slint ワークベンチです。最小ウィンドウサイズは論理ピクセルで 1100 × 640 です。

サンプルデータを表示した実際の Slint ウィンドウを撮影し、[ライト](docs/design/2026-10-04-slint-workbench-native.png)、[ダーク](docs/design/2026-10-04-slint-workbench-native-dark.png)、[コンパクト](docs/design/2026-10-04-slint-workbench-native-compact.png)の描画を確認しました。全機能の手動受け入れ結果は別途チェックリストで管理します。

既存の[キャンバス](screenshots/main-view.png)、[人物編集](screenshots/person-editor.png)、[家族グループ](screenshots/family-groups.png)、[イベント](screenshots/events.png)画像は**旧 egui UI の履歴資料**です。

## ライセンスと配布の承認

アプリのソースは [MIT](LICENSE) です。Slint は Royalty-free 2.0 デスクトップライセンスを選択し、トップレベルのヘルプ / About に公式 AboutSlint を表示します。[第三者通知](THIRD_PARTY_NOTICES.md)、[配布手順](docs/slint-distribution.md)、[通知インベントリ](docs/dependency-notice-inventory.md)を参照してください。既存のローカル候補パッケージは切り替え前の履歴資料です。最終実行ファイルとロック済み依存グラフから再生成・確認するまで配布を承認しません。

今後の要求は [TODO.md](TODO.md) と[再設計ロードマップ](docs/superpowers/plans/2026-09-19-family-tree-redesign-roadmap.md)に記録しています。
