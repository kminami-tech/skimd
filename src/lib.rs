//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::path::PathBuf;

use clap::Parser;

/// Markdown のドキュメントを、ブラウザで手早くプレビューする
#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Cli {
    /// プレビューする Markdown ファイル
    pub path: PathBuf,
}

/// CLI の本体。ドキュメントをブラウザでプレビューする。
///
/// # Errors
///
/// まだエラーを返す処理はない。
pub fn run(_cli: &Cli) -> anyhow::Result<()> {
    Ok(())
}

/// Markdown を HTML の断片に変換する。
#[must_use]
pub fn markdown_to_html(markdown: &str) -> String {
    let parser = pulldown_cmark::Parser::new(markdown);
    let mut html_output = String::new();
    pulldown_cmark::html::push_html(&mut html_output, parser);
    html_output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_to_html_converts_heading1_to_h1() {
        assert_eq!(markdown_to_html("# Hello"), "<h1>Hello</h1>\n");
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
