# skimd

Claude Code などが生成した Markdown のドキュメントを、エディタを開かずにブラウザで手早く見るための CLI です。

```bash
skimd doc.md
```

ブラウザが開き、GitHub と同じような見た目でドキュメントを表示します。ファイルを保存すると、表示も自動で最新の内容に変わります。

## できること

- **ファイル一覧**: ディレクトリを指定すると、配下の Markdown をディレクトリごとの木の形で左に並べ、クリックで切り替えて表示します。`.gitignore` などで Git が無視するファイルは並べません
- **リンク**: 別の `.md` へのリンクを開くと、そのファイルもプレビューで表示します。見出しには GitHub と同じ規則で `id` を付けるので、`[概要](#概要)` のような目次のリンクで移動できます
- **GitHub 風の見た目**: [github-markdown-css](https://github.com/sindresorhus/github-markdown-css) を使います。OS の設定に合わせてダークモードにも切り替わります
- **ライブリロード**: ファイルを保存すると、すぐに本文だけが変わります。スクロール位置はそのまま残ります。ファイルが消えたときはエラーを表示し、ファイルが戻れば表示も戻ります
- **画像**: `![](img.png)` や `![](../images/a.png)` のような相対パスの画像を表示します
- **コードの色付け**: [highlight.js](https://highlightjs.org/) で、コードブロックに言語ごとの色を付けます
- **Mermaid**: ` ```mermaid ` のコードブロックを、[Mermaid](https://mermaid.js.org/) で図として表示します
- **GitHub の拡張記法**: 表、取り消し線、チェックボックス付きのリスト、脚注、注意書き(`> [!NOTE]` など)。フロントマターは表示しません

CSS と JS はバイナリに埋め込んであるので、インターネットにつながっていなくても表示できます。

## 使い方

### インストール

```bash
cargo install --path .
```

### 実行

```bash
skimd path/to/doc.md   # ファイルを開く
skimd path/to/docs/    # ディレクトリを開く(README.md、なければ一覧の先頭を表示)
```

- `127.0.0.1` の空いているポートでサーバーをバックグラウンドで起動し、ブラウザでプレビューを開きます。コマンドはすぐ戻るので、Claude Code などのエージェントから呼んでも止まりません
- ターミナルには、サーバーの ID と、開いた URL が表示されます
- 同じディレクトリのサーバーが動いていれば、新しく起動せずにそのサーバーで開きます
- ブラウザが開かないときは、表示された URL を手で開いてください。WSL2 から実行した場合は、Windows 側のブラウザが開きます
- Linux(WSL2 を含む)で動きます
- 存在しないファイルを渡すと、エラーメッセージを出して終了コード 1 で終わります

### サーバーの一覧と停止

```bash
skimd list            # 動いているサーバーの ID、URL、ディレクトリを並べる
skimd stop a3f9       # ID を指定して止める
skimd stop --all      # すべて止める
```

`list` や `stop` という名前のディレクトリを開くときは、`skimd ./list` のように書きます。

## 設計判断

主な判断は、ADR(設計判断の記録)として [`docs/adr/`](docs/adr/) に残しています。

| ADR | 決めたこと |
| --- | --- |
| [0001](docs/adr/0001-preview-in-browser-via-local-server.md) | ターミナルに表示するのではなく、ローカルサーバーを立ててブラウザでプレビューする |
| [0002](docs/adr/0002-use-sync-tiny-http-server.md) | (ADR 0009 で置き換え済み)サーバーには axum ではなく、同期処理の tiny_http を使う。ライブリロードはブラウザからのポーリングで実現する |
| [0003](docs/adr/0003-serve-images-outside-document-directory.md) | ドキュメントのディレクトリの中はすべて配信し、外は画像ファイルだけ配信する |
| [0009](docs/adr/0009-notify-file-changes-via-sse-on-axum.md) | ライブリロードは notify で変更を検知して SSE で知らせ、サーバーは axum + tokio にする |
| [0010](docs/adr/0010-swap-article-with-embedded-htmx.md) | 変更の通知を受けたら、埋め込んだ htmx で本文だけを差し替える |
| [0011](docs/adr/0011-split-urls-into-view-files-and-events.md) | URL の先頭を `/view/`、`/files/`、`/events/` に分け、axum のルーターで振り分ける |
| [0012](docs/adr/0012-vendor-frontend-libraries-and-serve-from-assets.md) | CSS と JS のライブラリは配布物を手でコピーして埋め込み、`/assets/` から返す |
| [0013](docs/adr/0013-run-server-in-background-with-record-files.md) | サーバーは自分自身を起動し直してバックグラウンドで動かし、記録のファイルで一覧と停止を行う |

ADR にするほどではない仕様は [`docs/spec.md`](docs/spec.md) にあります。やることは [GitHub の issue](https://github.com/kminami-tech/skimd/issues) で管理しています。用語は [`GLOSSARY.md`](GLOSSARY.md) で定義しています。

## しくみ

```text
src/
├── main.rs     # 入口。引数を解析して lib を呼ぶだけ
├── lib.rs      # CLI の定義と、全体の流れ(確かめる → サーバーをバックグラウンドで起動する、または使い回す → ブラウザを開く)
├── page.rs     # Markdown を HTML のページにする。ファイルもネットワークも扱わない
├── record.rs   # バックグラウンドで動くサーバーの記録(書く、読む、生きているか確かめる、止める)
└── server.rs   # ブラウザからのリクエストに答える
static/         # ページに埋め込む CSS と JS(include_str! でコンパイル時に埋め込む)
└── vendor/     # CSS と JS のライブラリの配布物とライセンス文(手でコピーしたもの。ADR 0012)
tests/
├── cli.rs      # バイナリを起動する結合テスト
└── fixtures/   # テスト用のドキュメントと画像
```

サーバーが返すのは、次の 4 種類です。

| URL | 返すもの |
| --- | --- |
| `/view/` + ファイルの絶対パス | `.md` のプレビュー。`.md` 以外は `/files/` にリダイレクトする |
| `/files/` + ファイルの絶対パス | ファイルそのもの(画像など)。ルートの外は画像だけ |
| `/events/` + ファイルの絶対パス | そのファイルの変更の通知(SSE)。ページはこれを受けて本文だけを差し替える |
| `/assets/` + ファイル名 | 埋め込んだ CSS と JS のライブラリ |

振り分けは axum のルーター(`server.rs` の `app`)に書いてあります。テストはルーターに直接リクエストを送るので、ネットワークを使いません。

## 開発

### 環境構築

[mise](https://mise.jdx.dev/) と [rustup](https://rustup.rs/) を使います。Rust の版は `rust-toolchain.toml` で、開発ツールの版は `mise.toml` で固定しています。

```bash
mise trust          # このリポジトリの mise.toml を信頼する
mise install        # 開発ツールと Rust をインストールする
lefthook install    # Git hooks を登録する
mise run check      # fmt、Clippy、テストが通ることを確かめる
```

### よく使うコマンド

```bash
mise run check                 # fmt、Clippy、テストをまとめて実行する
cargo nextest run              # テストだけを実行する(cargo test ではない)
cargo test --doc               # ドキュメントコメント内のコード例を実行する
cargo run -- path/to/doc.md    # 手で動きを確かめる
mise run install               # 今のコードで skimd をインストールし直す
```

Clippy は `pedantic` まで有効にし、警告もエラーとして扱います。

スナップショットテスト([insta](https://insta.rs/))を作る・更新するときは、次を実行します。普段の `cargo nextest run` では、差分を表示して失敗するだけです。

```bash
cargo insta test --test-runner nextest
cargo insta review
```

### 自動で行われるチェック

| いつ | 何をするか |
| --- | --- |
| コミット前(Lefthook) | シークレットの検出(Betterleaks)、`cargo fmt`、Clippy |
| プッシュ前(Lefthook) | Git 履歴全体のシークレットの検出、`mise run check` |
| `main` への push と pull request(GitHub Actions) | `cargo build --locked`、`mise run check` |
| Claude Code が `.rs` を書いたあと | `cargo fmt` |

依存クレート、Rust の版、GitHub Actions は、Dependabot が毎週更新の pull request を作ります。

## ライセンス

[MIT License](LICENSE-MIT)
