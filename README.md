# Simple PSD Mascot v1.1.0 — Rust版

PSDのレイヤーを組み合わせて、Windowsのデスクトップに立ち絵を表示するアプリです。

v1.1.0はRustで作り直した最初のGitHub向けプレビューです。Windows x64向け配布ZIPはPythonやQtをインストールせずに実行できます。[ダウンロードはGitHub Releases](https://github.com/Mat0Yashi81/Simple-PSD-Mascot/releases)から取得できます。

1. 書き込み可能なフォルダに配布ZIPを展開し、`Simple-PSD-Mascot.exe` を起動します。
2. 「PSDを開く」でRGBまたはグレースケールの8ビットPSDを選びます。
3. 「レイヤー」「服装」「動き」「表情」で立ち絵を設定し、「デスクトップに表示」を押します。
4. 「セリフ」で WAV・MP3・OGG を登録できます。「リアクション」で立ち絵に触れたときの動作、「放置」で待機中の動作を設定します。

レイヤーは名前で検索できます。プレビューの「透過グリッド」を切り替えると、透け方と暗い背景での見え方を確認できます。PSDを画面にドロップするか、Ctrl+Oで開くこともできます。

「リアクション」のプレビューでは、範囲の内部をドラッグすると移動し、右下をドラッグするとサイズが変わります。服装とセリフの「右クリックに表示」にチェックを入れると、デスクトップのマスコットから呼び出せます。

デスクトップ表示では、PSDの透明・半透明部分から背後の画面が見えます。完全に透明な部分のクリックは背後のウィンドウに届きます。

## 保存先

| データ | 保存先 |
| --- | --- |
| アプリ設定・PSDごとの設定 | `%APPDATA%/PSD Mascot/PSD Mascot/` |
| 音声 | exeと同じ階層の `voice/` |
| 画像キャッシュ | exeと同じ階層の `cache/rust-v1/` |
| 描画ログ | exeと同じ階層の `logs/` |

設定ファイルの読み込みでは共通の保存形式を使います。現在の保存先に設定がない場合は、読み込める旧バージョンのファイルをコピーします。既存の音声を使う場合は `voice/` フォルダをexeの隣に配置してください。PSDや音声素材は利用者が用意します。

### Python版からの移行

- [Python版 v1.0.1](https://github.com/Mat0Yashi81/Simple-PSD-Mascot/tree/v1.0.1) の展開先とは別のフォルダにRust版を展開します。
- 旧版の `voice/` をRust版のexeと同じ階層にコピーします。登録済み音声を引き継ぐには、音声ファイルと `presets.json` が必要です。
- 両版の設定保存先は共通です。更新前に設定フォルダをバックアップし、旧版を終了してからRust版を使ってください。PSD別設定はPSDのパスに紐づきます。
- 描画結果はPSDの構成により差が出ます。普段使うPSDで、レイヤーの表示やプリセットを確認してから切り替えてください。

配布ZIPには `voice/`、`cache/rust-v1/`、`logs/` の案内ファイルが入っています。音声ファイルは「セリフ」タブで取り込むと登録されます。「音声フォルダを開く」から登録済み音声の保存先を確認できます。

## 描画の対応範囲

RGB・グレースケール8ビットのPSDを対象にしています。通常のピクセルレイヤー、グループ、基本的な描画モード、ラスターのレイヤーマスクを扱います。一部の描画モード、複雑なクリッピング、ベクターマスク、レイヤー効果、調整レイヤーには再現差があります。16ビット・32ビットおよびPSBは対象外です。キャンバスは3,200万画素まで、展開済みのレイヤー画像は512 MiBまでです。

## ビルドとテスト

Windows x64用のRustと、Rustのターゲットに対応するリンカーを用意します。MSVCターゲットの場合はVisual StudioのC++ビルドツールとWindows SDKを使用します。GNUターゲットでは、exeのアイコンを埋め込むためにMinGWの `windres` をPATHに追加するか、`WINDRES` にそのパスを設定してください。

```powershell
cargo build --release --locked
cargo test --release --locked
cargo run --release --locked --features release-tools --bin release-tools -- check
```

リリース用exeは `target/release/simple-psd-mascot.exe` に作られます。配布時のファイル名は `Simple-PSD-Mascot.exe` です。

```powershell
cargo run --release --locked --features release-tools --bin release-tools -- package target/release/simple-psd-mascot.exe dist
cargo run --release --locked --features release-tools --bin release-tools -- audit 展開した配布フォルダ
cargo run --release --locked --features release-tools --bin release-tools -- benchmark 配布版.exe 入力.psd 出力.png
cargo run --release --locked --features release-tools --bin release-tools -- icon app-icon.png regenerated.ico
```

`--render 入力.psd 出力.png [表示状態.json]` をexeに渡すと、GUIを起動せず画像を生成します。表示状態JSONは `{"0":true,"1/0":false}` のようにレイヤー番号をキーに指定します。

`入力.psd --desktop` でPSDを開いてマスコットを表示できます。`--inspect-audio 音声ファイル` で音声デコーダーの読み込みを確認できます。

本体とアイコンのライセンスはMITです。第三者ライブラリと音声デコーダーのソース入手先については [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を参照してください。
