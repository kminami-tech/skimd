# Rust CLI Template

Rust で CLI ツールを作るためのテンプレートリポジトリです。

[mise](https://mise.jdx.dev/) と rustup をベースに、rustfmt、Clippy、cargo-nextest、insta、
Betterleaks、Lefthook、GitHub Actions を設定しています。

プロジェクトに合わせて設定を追加・更新して使用してください。

## このテンプレートについて

このテンプレートには、以下が設定されています。

- **rustup**(`rust-toolchain.toml`)による Rust のバージョン固定(Rust 1.100.0、edition 2024)
- **mise** による開発ツールのインストールとタスク実行
- **clap**(derive)による引数の解析、**anyhow** によるエラー処理
- **rustfmt** によるフォーマット
- **Clippy** による静的解析(`pedantic` まで有効)
- **cargo-nextest** によるテスト実行
- **assert_cmd** によるバイナリの結合テスト、**insta** によるスナップショットテスト
- **Betterleaks** によるシークレット検出
- **Lefthook** による Git hooks(pre-commit / pre-push)
- **Claude Code の hook** による、`.rs` 書き込み後の自動整形
- **GitHub Actions** による CI
- **Dependabot** による依存関係の自動更新(テンプレート管理用)

## ディレクトリ構成

```text
.
├── rust-toolchain.toml   # Rust のバージョンと部品(clippy, rustfmt)
├── Cargo.toml            # 依存クレート、Lint の設定([lints])
├── Cargo.lock
├── mise.toml             # 開発ツールの版、環境変数、タスク
├── lefthook.yml          # Git hooks
├── src/
│   ├── main.rs           # 入口。引数を解析して lib を呼ぶだけ
│   └── lib.rs            # 本体のロジックと単体テスト
├── tests/
│   ├── cli.rs            # バイナリを起動する結合テスト
│   └── snapshots/        # insta のスナップショット(コミットする)
├── .github/
│   ├── workflows/ci.yml
│   └── dependabot.yml
└── .claude/              # Claude Code の hook
```

処理の本体は `src/lib.rs` に置き、`src/main.rs` は薄く保ちます。`main.rs` に書いた関数は
テストから呼べないためです。

## 技術構成

### Rust

Rust のバージョンは `rust-toolchain.toml` で固定しています。rustup がこのファイルを読み、
指定のバージョンと部品を自動でインストールします。

| 項目                                                  | バージョン |
| ----------------------------------------------------- | ---------- |
| [Rust](https://www.rust-lang.org/)                    | 1.100.0    |
| [edition](https://doc.rust-lang.org/edition-guide/)   | 2024       |

mise で Rust を管理している環境では、mise が環境変数 `RUSTUP_TOOLCHAIN` を設定し、
`rust-toolchain.toml` より優先されてしまいます。そのため `mise.toml` で
`idiomatic_version_file_enable_tools = ["rust"]` を設定し、mise も `rust-toolchain.toml` を
読むようにしています。

### Lint / Format

フォーマットには rustfmt を使用しています。設定ファイル(`rustfmt.toml`)は置かず、
公式スタイルのまま使います。

静的解析には Clippy を使用しています。`Cargo.toml` の `[lints]` で `pedantic` グループまで
有効にし、`unsafe` を禁止しています。`restriction` グループは互いに矛盾するルールを含むため、
丸ごとは有効にせず、必要なルールだけを個別に追加してください。

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

### テスト

[cargo-nextest](https://nexte.st/) でテストを実行します。

| 種類             | 置き場所              | 使うもの                                        |
| ---------------- | --------------------- | ----------------------------------------------- |
| 単体テスト       | `src/lib.rs` の中     | 標準の `#[test]`                                |
| 結合テスト       | `tests/cli.rs`        | [assert_cmd](https://docs.rs/assert_cmd)        |
| スナップショット | `tests/snapshots/`    | [insta](https://insta.rs/)                      |

```bash
cargo nextest run
```

> cargo-nextest はドキュメントコメント内のコード例(doc test)を実行しません。
> コード例を書いた場合は `cargo test --doc` も実行してください。

#### スナップショットの作成・更新

`mise.toml` で `INSTA_UPDATE = "no"` を設定しているため、普段の `cargo nextest run` では
差分を表示して失敗するだけで、`.snap.new` は作られません。スナップショットを作る・更新する
ときは、以下を実行します。

```bash
cargo insta test --test-runner nextest   # 新しい・変化したスナップショットを集める
cargo insta review                       # 中身を読んで a(承認)/ r(却下)
```

### まとめて実行

fmt・Clippy・テストは、mise のタスクでまとめて実行できます。

```bash
mise run check
```

## 自動化・CI

### Git Hooks

[Lefthook](https://lefthook.dev/) を使用しています。`mise install` だけでは hooks は登録
されないため、`lefthook install` を実行してください。

pre-commit では以下を順に実行します。`.rs` を含まないコミットでは、fmt と Clippy は
スキップされます。

- `betterleaks git --pre-commit --staged --redact --verbose`
- `cargo fmt`(整形したファイルを再 stage)
- `cargo clippy --all-targets -- -D warnings`

pre-push では以下を順に実行します。

- `betterleaks git --redact --verbose .`(Git 履歴全体)
- `mise run check`(fmt・Clippy・テスト)

> cargo はビルド結果のフォルダをロックするため、cargo のコマンドを並列で実行しても速く
> なりません。そのため、hooks は順に実行しています。

### Agent Hooks

Claude Code が `.rs` ファイルを書き込んだ(`Write` / `Edit`)あとに、`cargo fmt` を自動で
実行する hook を設定しています(`.claude/settings.json`)。

`rustfmt` を単体で呼ぶと `Cargo.toml` の edition を読まないため、`cargo fmt` でクレート全体を
整形しています。

### GitHub Actions

[GitHub Actions](https://docs.github.com/actions) で CI を設定しています。

CI の実行対象は以下です。

- `main` への push
- `main` 向けの pull request

CI では以下を実行します。

- mise によるツールのインストール(`mise.toml` と `rust-toolchain.toml` の版を使うため、
  手元と同じ版になります)
- `cargo build --locked`(`Cargo.lock` が最新でなければ失敗)
- `mise run check`(fmt・Clippy・テスト)

### Dependabot

[Dependabot](https://docs.github.com/code-security/dependabot) で、以下を毎週月曜に自動更新します。

| 対象                         | 内容                                                  |
| ---------------------------- | ----------------------------------------------------- |
| cargo                        | 依存クレート(minor / patch をグループ化して PR を作成) |
| rust-toolchain               | `rust-toolchain.toml` の Rust のバージョン             |
| github-actions               | CI で使う Actions                                     |

`mise.toml` に書いた開発ツール(cargo-nextest、cargo-insta、Lefthook、Betterleaks)の版は、
Dependabot の対象外です。必要に応じて手で更新してください。

これはテンプレートリポジトリ自体を最新に保つための設定です。テンプレートから作成した
プロジェクトで不要な場合は `.github/dependabot.yml` を削除してください。

## 環境構築

### 前提条件

| ツール                          | バージョン | 用途             |
| ------------------------------- | ---------- | ---------------- |
| [mise](https://mise.jdx.dev/)   | 最新       | 開発ツールの管理 |
| [rustup](https://rustup.rs/)    | 最新       | Rust の管理      |
| Git                             | 最新       | バージョン管理   |

mise と rustup のインストール方法は、それぞれの公式ドキュメントを参照してください。

> Windows では、Lefthook と Claude Code の hook で bash を使うため、
> [Git for Windows](https://gitforwindows.org/) の Git Bash が必要です。

### セットアップ

```bash
mise trust          # このリポジトリの mise.toml を信頼する
mise install        # 開発ツールと Rust をインストールする
lefthook install    # Git hooks を登録する
mise run check      # fmt・Clippy・テストが通ることを確認する
```

## テンプレートから作成したあとにやること

1. パッケージ名を変更します。既定の `app` は以下の 4 か所にあります。

   | ファイル                               | 変更する箇所                       |
   | -------------------------------------- | ---------------------------------- |
   | `Cargo.toml`                           | `name = "app"`                     |
   | `src/main.rs`                          | `app::Cli` と `app::run`(`-` は `_` に置き換える) |
   | `tests/cli.rs`                         | `Command::cargo_bin("app")`        |
   | `tests/snapshots/cli__help_shows_usage.snap` | `Usage: app`(下の手順で更新) |

   変更したら、スナップショットを更新します。

   ```bash
   cargo insta test --test-runner nextest
   cargo insta review
   ```

2. `Cargo.toml` の `license` と、`LICENSE-MIT` / `LICENSE-APACHE` を、プロジェクトに合わせて
   変更または削除します。
3. この README を、プロジェクトの説明に書き換えます。
4. 不要であれば `.github/dependabot.yml` を削除します。

## ライセンス

以下のどちらかを選んで利用できます。

- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)
