# skimd

Markdown のドキュメントをブラウザで手早くプレビューする CLI。

## コマンド

- テストは `cargo nextest run` で実行する(`cargo test` ではない)。doc test だけは `cargo test --doc` で実行する。
- フォーマット、Clippy、テストをまとめて確かめるときは `mise run check`。

## 参照するもの

- GitHub の issue: やること。**セッションの開始時と、次の作業を決めるときに `gh issue list` で確かめる。** 大きな機能は、issue の本文に TDD の手順をチェックリストで書き、手順が終わったらチェックを付ける。
- `docs/spec.md`: 決定済みの仕様。仕様が決まったり変わったりしたら更新する。
- `GLOSSARY.md`: 用語の定義。会話でもコードでも、ここにある言葉を使う。
- `docs/adr/`: 設計判断の記録。決まった方式を変えたくなったら、まずここを読む。
